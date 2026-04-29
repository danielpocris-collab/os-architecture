//! Kernel security hardening — M30.
//!
//! # W^X enforcement
//! Verifies that every kernel page mapping is either writable OR executable,
//! never both simultaneously.  Checked at boot by scanning the kernel PML4.
//!
//! # SMEP / SMAP
//! Supervisor Mode Execution Prevention and Access Prevention are enabled by
//! setting CR4.SMEP (bit 20) and CR4.SMAP (bit 21) after page table setup.
//!
//! # NX / EFER.NXE
//! Extended Feature Enable Register bit 11 enables the No-Execute PTE bit.
//! The boot stub already sets this; we verify and assert it here.
//!
//! # Guard pages
//! A `guard_page` helper zeros PTE entries at a given virtual address,
//! turning them into unmapped guard pages that catch stack overflows.

use crate::mm::types::VirtAddr;
use crate::mm::vmm::pgtable::{self, current_pml4};
use crate::KERNEL_VBASE;

// ── CR4 / MSR helpers ─────────────────────────────────────────────────────

const CR4_SMEP: u64 = 1 << 20;
const CR4_SMAP: u64 = 1 << 21;

/// Read CR4.
unsafe fn read_cr4() -> u64 {
    let val: u64;
    unsafe { core::arch::asm!("mov {}, cr4", out(reg) val, options(nostack, nomem)) };
    val
}

/// Write CR4.
///
/// # Safety
/// Caller must ensure the new value is valid (e.g. SMEP requires correct PML4).
unsafe fn write_cr4(val: u64) {
    unsafe { core::arch::asm!("mov cr4, {}", in(reg) val, options(nostack, nomem)) };
}

const IA32_EFER: u32 = 0xC000_0080;
const EFER_NXE:  u64 = 1 << 11;

/// Read IA32_EFER via RDMSR.
unsafe fn read_efer() -> u64 {
    let lo: u32;
    let hi: u32;
    unsafe {
        core::arch::asm!(
            "rdmsr",
            in("ecx") IA32_EFER,
            out("eax") lo,
            out("edx") hi,
            options(nostack, nomem),
        );
    }
    ((hi as u64) << 32) | lo as u64
}

// ── Public API ────────────────────────────────────────────────────────────

/// Enable SMEP and SMAP in CR4.
///
/// # Safety
/// Must be called after the permanent page table is active.
/// User pages must NOT be mapped executable (SMEP would fault).
pub unsafe fn enable_smep_smap() {
    let cr4 = unsafe { read_cr4() };
    unsafe { write_cr4(cr4 | CR4_SMEP | CR4_SMAP) };
}

/// Verify that EFER.NXE is set (No-Execute enabled).
pub fn assert_nxe() -> bool {
    let efer = unsafe { read_efer() };
    efer & EFER_NXE != 0
}

/// Verify that SMEP and SMAP are active in CR4.
pub fn smep_smap_active() -> (bool, bool) {
    let cr4 = unsafe { read_cr4() };
    (cr4 & CR4_SMEP != 0, cr4 & CR4_SMAP != 0)
}

// ── PTE bit inspection ────────────────────────────────────────────────────

/// Bits in a PTE that concern W^X.
const PTE_PRESENT:  u64 = 1 << 0;
const PTE_WRITABLE: u64 = 1 << 1;
const PTE_NX:       u64 = 1 << 63;
const PTE_PS:       u64 = 1 << 7;   // huge page
const PTE_ADDR:     u64 = 0x000F_FFFF_FFFF_F000;

/// Check a leaf PTE for W^X violation.
/// Returns `true` if the page is both writable and executable (violation).
fn is_wx(pte: u64) -> bool {
    let present  = pte & PTE_PRESENT  != 0;
    let writable = pte & PTE_WRITABLE != 0;
    let exec     = pte & PTE_NX       == 0; // NX=0 means executable
    present && writable && exec
}

/// Walk the kernel PML4 and return the number of W^X pages found.
///
/// Only scans the kernel half (PML4 indices 256..512).
pub fn count_wx_pages() -> usize {
    let pml4_phys = current_pml4();
    let pml4_virt = (pml4_phys.0 + KERNEL_VBASE) as *const u64;

    let mut wx_count = 0usize;

    for pml4_i in 256..512 {
        let pml4e = unsafe { pml4_virt.add(pml4_i).read_volatile() };
        if pml4e & PTE_PRESENT == 0 { continue; }
        let pdpt_phys = (pml4e & PTE_ADDR) as usize;
        let pdpt_virt = (pdpt_phys + KERNEL_VBASE) as *const u64;

        for pdpt_i in 0..512 {
            let pdpte = unsafe { pdpt_virt.add(pdpt_i).read_volatile() };
            if pdpte & PTE_PRESENT == 0 { continue; }
            if pdpte & PTE_PS != 0 {
                // 1 GiB huge page — check directly.
                if is_wx(pdpte) { wx_count += 1; }
                continue;
            }
            let pd_phys = (pdpte & PTE_ADDR) as usize;
            let pd_virt = (pd_phys + KERNEL_VBASE) as *const u64;

            for pd_i in 0..512 {
                let pde = unsafe { pd_virt.add(pd_i).read_volatile() };
                if pde & PTE_PRESENT == 0 { continue; }
                if pde & PTE_PS != 0 {
                    // 2 MiB huge page.
                    if is_wx(pde) { wx_count += 1; }
                    continue;
                }
                let pt_phys = (pde & PTE_ADDR) as usize;
                let pt_virt = (pt_phys + KERNEL_VBASE) as *const u64;

                for pt_i in 0..512 {
                    let pte = unsafe { pt_virt.add(pt_i).read_volatile() };
                    if pte & PTE_PRESENT == 0 { continue; }
                    if is_wx(pte) { wx_count += 1; }
                }
            }
        }
    }
    wx_count
}

// ── SMAP-safe user-memory access ─────────────────────────────────────────

/// Copy bytes from a user virtual address into `dst`.
///
/// Uses STAC/CLAC to temporarily allow supervisor access to user pages
/// while SMAP is active.  Returns `false` if `src_va` is 0 (null).
///
/// # Safety
/// `src_va..(src_va + dst.len())` must be mapped and readable in the
/// current address space.
pub unsafe fn copy_from_user(dst: &mut [u8], src_va: u64) -> bool {
    if src_va == 0 { return false; }
    unsafe {
        core::arch::asm!("stac", options(nostack, nomem, preserves_flags));
        core::ptr::copy_nonoverlapping(src_va as *const u8, dst.as_mut_ptr(), dst.len());
        core::arch::asm!("clac", options(nostack, nomem, preserves_flags));
    }
    true
}

/// Copy bytes from `src` into a user virtual address.
///
/// # Safety
/// `dst_va..(dst_va + src.len())` must be mapped and writable in the
/// current address space.
pub unsafe fn copy_to_user(dst_va: u64, src: &[u8]) -> bool {
    if dst_va == 0 { return false; }
    unsafe {
        core::arch::asm!("stac", options(nostack, nomem, preserves_flags));
        core::ptr::copy_nonoverlapping(src.as_ptr(), dst_va as *mut u8, src.len());
        core::arch::asm!("clac", options(nostack, nomem, preserves_flags));
    }
    true
}

// ── Guard page ────────────────────────────────────────────────────────────

/// Unmap `va` in the current PML4 to create a guard page.
///
/// Any access to `va` will trigger a #PF, catching overflows early.
///
/// # Safety
/// `va` must be a page that is safe to unmap (not actively used).
pub unsafe fn install_guard_page(va: VirtAddr) {
    let pml4 = current_pml4();
    unsafe { pgtable::unmap_page(pml4, va) };
    unsafe { pgtable::flush_page(va) };
}
