//! x86_64 4-level page-table walker and mapper.
//!
//! Supports 4 KiB pages only (no huge pages created here; the boot stub uses
//! 1 GiB pages for its temporary map, but the permanent kernel page table
//! built in `vmm::init` uses 4 KiB entries for correct per-section protection).
//!
//! # Page table structure
//! ```
//! CR3 → PML4 [512 × 8 B] → PDPT [512 × 8 B] → PD [512 × 8 B] → PT [512 × 8 B]
//! ```
//! Each PTE is a u64 with the following bits used here:
//!   [0]  Present (P)
//!   [1]  Writable (W)
//!   [2]  User-accessible (U)  — 0 for all kernel pages
//!   [7]  Page-Size (PS)       — 1 for 2 MiB/1 GiB pages (we never set this here)
//!   [8]  Global (G)           — 1 so TLB entry survives CR3 reload (kernel pages)
//!  [12..51] Physical address of the next-level table / page frame
//!  [63]  No-Execute (NX)      — EFER.NXE is set by the boot stub (via WRMSR)

use crate::mm::pmm::{self, AllocFlags};
use crate::mm::types::{MapFlags, PhysAddr, Prot, VirtAddr, PAGE_SIZE};
use crate::KERNEL_VBASE;

// ── PTE bit masks ─────────────────────────────────────────────────────────

const PTE_PRESENT:   u64 = 1 << 0;
const PTE_WRITABLE:  u64 = 1 << 1;
const PTE_USER:      u64 = 1 << 2;
const PTE_GLOBAL:    u64 = 1 << 8;
const PTE_NX:        u64 = 1 << 63;

/// Mask for the physical-address field of a PTE (bits 12..51, page-aligned).
const PTE_ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;

// ── PTE ──────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
#[repr(transparent)]
pub struct Pte(pub u64);

impl Pte {
    pub const EMPTY: Self = Self(0);

    #[inline]
    pub fn is_present(self) -> bool { self.0 & PTE_PRESENT != 0 }

    /// True if this entry is a huge (2 MiB or 1 GiB) page.
    #[inline]
    pub fn is_huge(self) -> bool { self.0 & (1 << 7) != 0 }

    /// Physical address of the next-level page table pointed to by this entry.
    #[inline]
    pub fn table_phys(self) -> PhysAddr {
        PhysAddr((self.0 & PTE_ADDR_MASK) as usize)
    }

    /// Physical address of the mapped page frame (for a leaf PTE).
    #[inline]
    pub fn page_phys(self) -> PhysAddr { self.table_phys() }

    /// Build an intermediate-table PTE (points to a child page table).
    #[inline]
    pub fn new_table(child_phys: PhysAddr) -> Self {
        // Present | Writable | User: all three must be set in every level for
        // user-mode access to reach the leaf. Kernel protection is enforced by
        // the leaf PTE (U=0 there unless MapFlags::USER is set).
        Self(child_phys.0 as u64 | PTE_PRESENT | PTE_WRITABLE | PTE_USER)
    }

    /// Build a leaf 4 KiB page PTE from a physical address + protection.
    #[inline]
    pub fn new_page(phys: PhysAddr, prot: Prot, flags: MapFlags) -> Self {
        let mut bits = phys.0 as u64 | PTE_PRESENT;
        if prot.contains(Prot::WRITE)   { bits |= PTE_WRITABLE; }
        if !prot.contains(Prot::EXECUTE) { bits |= PTE_NX; }
        if flags.contains(MapFlags::GLOBAL) { bits |= PTE_GLOBAL; }
        if flags.contains(MapFlags::USER)   { bits |= PTE_USER; }
        if flags.contains(MapFlags::UNCACHED) {
            bits |= 1 << 4; // PCD (Cache-Disable)
        }
        if flags.contains(MapFlags::WRITE_COMBINING) {
            bits |= 1 << 3 | 1 << 7; // PWT + PAT bit — WC in PAT entry 1
        }
        Self(bits)
    }
}

// ── PageTable ─────────────────────────────────────────────────────────────

/// A single 4 KiB page-table page (512 PTEs).
#[derive(Debug)]
pub struct PageTable {
    phys: PhysAddr,
}

impl PageTable {
    /// Allocate a new zeroed page-table page from PMM.
    pub fn alloc() -> Option<Self> {
        let handle = pmm::alloc_pages(0, AllocFlags { zero: true })?;
        let phys = handle.phys;
        // Leak the handle intentionally — page tables are freed explicitly
        // when an AddressSpace is torn down, not via RAII.
        core::mem::forget(handle);
        Some(Self { phys })
    }

    /// Wrap an existing physical page (already zeroed) as a `PageTable`.
    pub const fn from_phys(phys: PhysAddr) -> Self { Self { phys } }

    /// Physical address of this table (for loading into CR3 or parent PTE).
    pub fn phys(&self) -> PhysAddr { self.phys }

    fn virt_base(&self) -> *mut u64 {
        (self.phys.0 + KERNEL_VBASE) as *mut u64
    }

    /// Read entry at `index` (0..512).
    ///
    /// # Safety
    /// The physical page must be mapped at `phys + KERNEL_VBASE`.
    pub unsafe fn read(&self, index: usize) -> Pte {
        debug_assert!(index < 512);
        // SAFETY: caller guarantees mapping; index is in bounds.
        Pte(unsafe { self.virt_base().add(index).read_volatile() })
    }

    /// Write entry at `index`.
    ///
    /// # Safety
    /// Same as `read`.
    pub unsafe fn write(&mut self, index: usize, pte: Pte) {
        debug_assert!(index < 512);
        // SAFETY: same.
        unsafe { self.virt_base().add(index).write_volatile(pte.0) };
    }
}

// ── Index calculations ────────────────────────────────────────────────────

#[inline] pub fn pml4_index(va: VirtAddr) -> usize { (va.0 >> 39) & 0x1FF }
#[inline] pub fn pdpt_index(va: VirtAddr) -> usize { (va.0 >> 30) & 0x1FF }
#[inline] pub fn pd_index  (va: VirtAddr) -> usize { (va.0 >> 21) & 0x1FF }
#[inline] pub fn pt_index  (va: VirtAddr) -> usize { (va.0 >> 12) & 0x1FF }

// ── Walker ────────────────────────────────────────────────────────────────

/// Map a single 4 KiB page `virt` → `phys` in the page table rooted at
/// `pml4_phys`, allocating intermediate tables as needed.
///
/// Returns `None` if PMM is exhausted.
///
/// # Safety
/// * `pml4_phys` must be the physical address of a valid PML4 table,
///   mapped at `pml4_phys + KERNEL_VBASE`.
/// * `virt` must be page-aligned.
/// * Must not be called concurrently for the same page table root without
///   external synchronization.
pub unsafe fn map_page(
    pml4_phys: PhysAddr,
    virt:      VirtAddr,
    phys:      PhysAddr,
    prot:      Prot,
    flags:     MapFlags,
) -> Option<()> {
    debug_assert!(virt.is_page_aligned());
    debug_assert!(phys.is_page_aligned());

    let mut pml4 = PageTable::from_phys(pml4_phys);

    // Level 4 → 3
    let pdpt_phys = ensure_child(&mut pml4, pml4_index(virt))?;
    let mut pdpt = PageTable::from_phys(pdpt_phys);

    // Level 3 → 2
    let pd_phys = ensure_child(&mut pdpt, pdpt_index(virt))?;
    let mut pd = PageTable::from_phys(pd_phys);

    // Level 2 → 1 (only if not already a 2 MiB huge page)
    let pd_entry = unsafe { pd.read(pd_index(virt)) };
    if pd_entry.is_present() && pd_entry.is_huge() {
        // Existing 2 MiB huge page — caller must split it first if 4 KiB is
        // needed.  For the kernel boot path we never encounter this because we
        // allocate fresh tables.
        return None;
    }
    let pt_phys = ensure_child(&mut pd, pd_index(virt))?;
    let mut pt = PageTable::from_phys(pt_phys);

    // Level 1 — leaf
    let leaf = Pte::new_page(phys, prot, flags);
    unsafe { pt.write(pt_index(virt), leaf) };

    Some(())
}

/// Unmap a single 4 KiB page; returns the previously-mapped physical address
/// (or `None` if it was not mapped).
///
/// Does NOT free intermediate page-table pages even if they become empty.
///
/// # Safety
/// Same as `map_page`.
pub unsafe fn unmap_page(pml4_phys: PhysAddr, virt: VirtAddr) -> Option<PhysAddr> {
    let pml4 = PageTable::from_phys(pml4_phys);
    let e4 = unsafe { pml4.read(pml4_index(virt)) };
    if !e4.is_present() { return None; }

    let pdpt = PageTable::from_phys(e4.table_phys());
    let e3 = unsafe { pdpt.read(pdpt_index(virt)) };
    if !e3.is_present() || e3.is_huge() { return None; }

    let pd = PageTable::from_phys(e3.table_phys());
    let e2 = unsafe { pd.read(pd_index(virt)) };
    if !e2.is_present() || e2.is_huge() { return None; }

    let mut pt = PageTable::from_phys(e2.table_phys());
    let e1 = unsafe { pt.read(pt_index(virt)) };
    if !e1.is_present() { return None; }

    unsafe { pt.write(pt_index(virt), Pte::EMPTY) };
    Some(e1.page_phys())
}

/// Walk the page table and return the physical address mapped at `virt`,
/// or `None` if not mapped.
///
/// # Safety
/// Same as `map_page`.
pub unsafe fn translate(pml4_phys: PhysAddr, virt: VirtAddr) -> Option<PhysAddr> {
    let pml4 = PageTable::from_phys(pml4_phys);
    let e4 = unsafe { pml4.read(pml4_index(virt)) };
    if !e4.is_present() { return None; }

    let pdpt = PageTable::from_phys(e4.table_phys());
    let e3 = unsafe { pdpt.read(pdpt_index(virt)) };
    if !e3.is_present() { return None; }
    if e3.is_huge() {
        // 1 GiB page
        let page_off = virt.0 & ((1 << 30) - 1);
        return Some(PhysAddr(e3.page_phys().0 + page_off));
    }

    let pd = PageTable::from_phys(e3.table_phys());
    let e2 = unsafe { pd.read(pd_index(virt)) };
    if !e2.is_present() { return None; }
    if e2.is_huge() {
        // 2 MiB page
        let page_off = virt.0 & ((1 << 21) - 1);
        return Some(PhysAddr(e2.page_phys().0 + page_off));
    }

    let pt = PageTable::from_phys(e2.table_phys());
    let e1 = unsafe { pt.read(pt_index(virt)) };
    if !e1.is_present() { return None; }
    let page_off = virt.0 & (PAGE_SIZE - 1);
    Some(PhysAddr(e1.page_phys().0 + page_off))
}

// ── Helpers ───────────────────────────────────────────────────────────────

/// Read the child-table physical address from `table[idx]`, allocating and
/// installing a new zeroed page if the entry is absent.
fn ensure_child(table: &mut PageTable, idx: usize) -> Option<PhysAddr> {
    let entry = unsafe { table.read(idx) };
    if entry.is_present() {
        if entry.is_huge() {
            // Can't descend into a huge page via a normal table walk.
            return None;
        }
        return Some(entry.table_phys());
    }

    // Allocate a fresh zeroed page table page.
    let child = PageTable::alloc()?;
    let child_phys = child.phys();
    // Leak: lifetime managed by the AddressSpace, not by RAII.
    core::mem::forget(child);

    unsafe { table.write(idx, Pte::new_table(child_phys)) };
    Some(child_phys)
}

// ── TLB ──────────────────────────────────────────────────────────────────

/// Flush the TLB entry for a single virtual address.
///
/// # Safety
/// Caller must ensure no concurrent use of `virt` that could race with the
/// flush (i.e., hold the address-space lock).
#[inline]
pub unsafe fn flush_page(virt: VirtAddr) {
    // SAFETY: invlpg is a privileged instruction with no memory side-effects
    // beyond invalidating the named TLB entry.
    unsafe {
        core::arch::asm!(
            "invlpg [{0}]",
            in(reg) virt.0,
            options(nostack, preserves_flags),
        );
    }
}

/// Reload CR3, flushing all non-global TLB entries.
///
/// # Safety
/// `pml4_phys` must be the physical address of a valid PML4 table.
#[inline]
pub unsafe fn flush_all(pml4_phys: PhysAddr) {
    unsafe {
        core::arch::asm!(
            "mov cr3, {0}",
            in(reg) pml4_phys.0,
            options(nostack, preserves_flags),
        );
    }
}

/// Read the current CR3 value (physical address of the active PML4).
#[inline]
pub fn current_pml4() -> PhysAddr {
    let val: usize;
    // SAFETY: reading CR3 is a privileged but side-effect-free operation.
    unsafe {
        core::arch::asm!(
            "mov {0}, cr3",
            out(reg) val,
            options(nostack, nomem, preserves_flags),
        );
    }
    PhysAddr(val & !0xFFF) // strip PCID bits
}
