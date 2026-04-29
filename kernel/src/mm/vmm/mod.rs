//! Virtual Memory Manager — M3 scope: kernel address space.
//!
//! Builds a permanent kernel page table with per-section protection flags,
//! replacing the boot stub's temporary 1 GiB huge-page mapping.
//!
//! Kernel virtual layout (same as spec §3.2, arch x86_64):
//!
//!   [0x0000_0000_0000_0000 .. 0x0000_0000_0010_0000)  identity (boot legacy)
//!   [0xFFFF_FFFF_8000_0000 .. ...)                    kernel image
//!       .text   → R-X  (no write, execute)
//!       .rodata → R--  (no write, no execute)
//!       .data   → RW-  (write, no execute)
//!       .bss    → RW-  (write, no execute)
//!   [0xFFFF_FFFF_8000_0000 + RAM_SIZE)                (end of identity+HH map)
//!
//! Physical RAM 0..RAM_SIZE is also mapped in the higher half for PMM access.

pub mod aspace;
pub mod pgtable;

use core::fmt::Write as _;
use core::cell::UnsafeCell;

// ── Active address space for demand paging ────────────────────────────────
//
// Single-CPU: set by the scheduler before switching to a user task.
// The #PF handler reads this to call fault_in().

struct CpuLocal<T>(UnsafeCell<T>);
unsafe impl<T> Sync for CpuLocal<T> {}
impl<T> CpuLocal<T> {
    const fn new(v: T) -> Self { Self(UnsafeCell::new(v)) }
    // SAFETY: caller must guarantee single-CPU or IRQs-off exclusion.
    unsafe fn get(&self) -> &mut T { unsafe { &mut *self.0.get() } }
}

static ACTIVE_ASPACE: CpuLocal<Option<*mut aspace::AddressSpace>> = CpuLocal::new(None);

/// Return a raw pointer to the active address space slot (for syscall use).
///
/// # Safety
/// Caller must not hold this across a context switch.
pub unsafe fn active_aspace() -> *const Option<*mut aspace::AddressSpace> {
    unsafe { ACTIVE_ASPACE.get() as *const _ }
}

/// Set the address space that the #PF handler will use for demand paging.
///
/// # Safety
/// `ptr` must remain valid until the next call to `set_active_aspace(None)`.
/// Must be called with IRQs disabled or single-CPU guarantee.
pub unsafe fn set_active_aspace(ptr: Option<*mut aspace::AddressSpace>) {
    unsafe { *ACTIVE_ASPACE.get() = ptr };
}

/// Page-fault handler called from the IDT dispatcher.
///
/// Attempts to satisfy a demand-paging fault at `cr2`.
/// Returns `true` if the fault was resolved, `false` if it should panic.
pub fn handle_page_fault(cr2: u64) -> bool {
    let va = crate::mm::types::VirtAddr::new(cr2 as usize);
    // Only handle user-space faults (va < KERNEL_VBASE).
    if va.0 >= crate::KERNEL_VBASE { return false; }
    // SAFETY: single-CPU; ACTIVE_ASPACE is only written with IRQs disabled.
    let asp_ptr = unsafe { *ACTIVE_ASPACE.get() };
    match asp_ptr {
        None => false,
        Some(ptr) => {
            // SAFETY: ptr is valid per set_active_aspace contract.
            let asp = unsafe { &mut *ptr };
            asp.fault_in(va)
        }
    }
}


use pgtable::{current_pml4, flush_all, flush_page, map_page, translate};

use crate::mm::pmm::{self, AllocFlags};
use crate::mm::types::{MapFlags, PhysAddr, Prot, VirtAddr, PAGE_SIZE};
use crate::KERNEL_VBASE;

/// Global flags for all kernel page mappings: Global bit set so the TLB
/// entries survive CR3 reloads (used for future process switches).
const KFLAGS: MapFlags = MapFlags::GLOBAL;

// Linker-provided section boundary symbols (from linker-x86_64.ld).
// Each symbol is the virtual address of the respective boundary.
unsafe extern "C" {
    static __text_start:   u8;
    static __text_end:     u8;
    static __rodata_start: u8;
    static __rodata_end:   u8;
    static __data_start:   u8;
    static __bss_end:      u8;
}

/// Build and install the permanent kernel page table.
///
/// # Safety
/// * PMM must be initialized.
/// * Called once, before any userspace context exists.
/// * Execution continues at KERNEL_VBASE after CR3 switch.
pub unsafe fn init() {
    let mut w = crate::drivers::uart::Writer;

    // ── Allocate a fresh PML4 ─────────────────────────────────────────────
    let pml4_handle = pmm::alloc_pages(0, AllocFlags { zero: true })
        .expect("vmm::init: PMM exhausted allocating PML4");
    let pml4_phys = pml4_handle.phys;
    core::mem::forget(pml4_handle);

    let _ = writeln!(w, "[vmm] PML4 phys={}", pml4_phys);

    // ── Identity map: 0..1 MiB ────────────────────────────────────────────
    // Keep legacy regions accessible (VGA, BIOS, multiboot info already
    // consumed, but UART port-IO doesn't need this; still safe to keep).
    unsafe { map_range_phys(pml4_phys, VirtAddr(0), PhysAddr(0), 1024 * 1024, Prot::RW, KFLAGS) };

    // ── Map all physical RAM in higher half ───────────────────────────────
    // PMM needs phys_to_virt access to every managed page.
    // We read the current PDPT entry covering KERNEL_VBASE from the boot PML4
    // to know how much RAM the loader handed us.  Simpler: map a fixed
    // UPPER_RAM limit and let the PMM's alloc_pages drive demand.
    // We use 512 MiB as a safe upper bound; physical pages beyond available
    // RAM are never actually accessed by PMM.
    let upper_ram: usize = 512 * 1024 * 1024;
    unsafe { map_range_phys(
        pml4_phys,
        VirtAddr(KERNEL_VBASE),
        PhysAddr(0),
        upper_ram,
        Prot::RW,
        KFLAGS,
    )};

    // ── Re-map kernel sections with correct protection ────────────────────
    // These override the RW mapping just made for the RAM range at the
    // ranges occupied by the kernel image sections.

    // SAFETY: linker symbol addresses are valid after linking.
    let text_start   = unsafe { &__text_start   as *const u8 as usize };
    let text_end     = unsafe { &__text_end     as *const u8 as usize };
    let rodata_start = unsafe { &__rodata_start as *const u8 as usize };
    let rodata_end   = unsafe { &__rodata_end   as *const u8 as usize };
    let data_start   = unsafe { &__data_start   as *const u8 as usize };
    let bss_end      = unsafe { &__bss_end      as *const u8 as usize };

    let _ = writeln!(w,
        "[vmm] .text   {:#x}..{:#x}  .rodata {:#x}..{:#x}  .data..bss {:#x}..{:#x}",
        text_start, text_end, rodata_start, rodata_end, data_start, bss_end,
    );

    // .text — R-X
    if text_start < text_end {
        let phys = virt_to_phys_kernel(VirtAddr(text_start));
        unsafe { map_range_phys(pml4_phys, VirtAddr(text_start), phys,
            text_end - text_start, Prot::RX, KFLAGS) };
    }

    // .rodata — R--
    if rodata_start < rodata_end {
        let phys = virt_to_phys_kernel(VirtAddr(rodata_start));
        unsafe { map_range_phys(pml4_phys, VirtAddr(rodata_start), phys,
            rodata_end - rodata_start, Prot::R, KFLAGS) };
    }

    // .data + .bss — RW-
    if data_start < bss_end {
        let phys = virt_to_phys_kernel(VirtAddr(data_start));
        unsafe { map_range_phys(pml4_phys, VirtAddr(data_start), phys,
            bss_end - data_start, Prot::RW, KFLAGS) };
    }

    // ── Switch CR3 ───────────────────────────────────────────────────────
    let _ = writeln!(w, "[vmm] switching CR3 to {}", pml4_phys);
    unsafe { flush_all(pml4_phys) };
    let _ = writeln!(w, "[vmm] CR3 switched — permanent page table active");
}

/// Self-test: map a scratch page, write to it, read back, unmap.
pub fn selftest() {
    let mut w = crate::drivers::uart::Writer;

    // Allocate a physical page to map.
    let page_handle = pmm::alloc_pages(0, AllocFlags { zero: true })
        .expect("vmm::selftest: PMM exhausted");
    let page_phys = page_handle.phys;
    core::mem::forget(page_handle);

    // Pick a scratch virtual address in the kernel scratch window.
    // Use a deterministic address that isn't used by anything else yet.
    let scratch_va = VirtAddr(KERNEL_VBASE + 0x4000_0000); // KERNEL_VBASE + 1 GiB offset

    let pml4_phys = current_pml4();

    // Map it.
    let ok = unsafe {
        map_page(pml4_phys, scratch_va, page_phys, Prot::RW, KFLAGS)
    };
    assert!(ok.is_some(), "vmm::selftest: map_page failed");
    unsafe { flush_page(scratch_va) };

    // Write a sentinel value and read it back.
    const SENTINEL: u64 = 0xDEAD_BEEF_CAFE_BABEu64;
    let ptr = scratch_va.as_mut_ptr::<u64>();
    unsafe { ptr.write_volatile(SENTINEL) };
    let read_back = unsafe { ptr.read_volatile() };
    assert_eq!(read_back, SENTINEL, "vmm::selftest: read-back mismatch");

    // Verify translate() returns the right physical address.
    let translated = unsafe { translate(pml4_phys, scratch_va) };
    assert_eq!(translated, Some(page_phys), "vmm::selftest: translate mismatch");

    // Unmap.
    let unmapped = unsafe { pgtable::unmap_page(pml4_phys, scratch_va) };
    assert_eq!(unmapped, Some(page_phys), "vmm::selftest: unmap returned wrong phys");
    unsafe { flush_page(scratch_va) };

    // Verify translate() now returns None.
    let after = unsafe { translate(pml4_phys, scratch_va) };
    assert!(after.is_none(), "vmm::selftest: page still mapped after unmap");

    // Return the page to PMM.
    // SAFETY: page_phys was obtained from alloc_pages(0) and is not freed yet.
    unsafe {
        pmm::free_pages(crate::mm::pmm::PageHandle {
            phys:  crate::mm::pmm::PhysAddr(page_phys.0),
            order: 0,
        });
    }

    let _ = writeln!(w, "[vmm-test] PASS");
}

// ── Private helpers ───────────────────────────────────────────────────────

/// Map a contiguous range `virt..virt+len` → `phys..phys+len` using 4 KiB
/// pages.  `len` is rounded up to page boundaries.
///
/// # Safety
/// `pml4_phys` must be valid; `phys` must be physical RAM.
unsafe fn map_range_phys(
    pml4_phys: PhysAddr,
    mut virt:  VirtAddr,
    mut phys:  PhysAddr,
    len:       usize,
    prot:      Prot,
    flags:     MapFlags,
) {
    let pages = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    for _ in 0..pages {
        unsafe { map_page(pml4_phys, virt, phys, prot, flags) }
            .expect("vmm: PMM exhausted while mapping kernel");
        virt  += PAGE_SIZE;
        phys  += PAGE_SIZE;
    }
}

/// Convert a kernel virtual address (in the higher half) to its physical
/// address using the fixed KERNEL_VBASE offset.
#[inline]
fn virt_to_phys_kernel(va: VirtAddr) -> PhysAddr {
    debug_assert!(va.0 >= KERNEL_VBASE, "not a kernel VA");
    PhysAddr(va.0 - KERNEL_VBASE)
}
