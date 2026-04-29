//! Per-process address space — M9 kernel prerequisite.
//!
//! Each `AddressSpace` owns a PML4 page and the user mappings within it.
//! The kernel half (PML4 entries 256-511) is shared by copying the kernel
//! PML4 entries into every new address space at creation time, so kernel
//! code runs in any process without a separate CR3 switch.
//!
//! # Lifetime
//! `AddressSpace::drop` unmaps all user pages and frees the PML4.  The
//! kernel-half entries are NOT freed (they belong to the shared kernel AS).

use alloc::vec::Vec;

use crate::mm::pmm::{self, AllocFlags, PageHandle};
use crate::mm::types::{MapFlags, PhysAddr, Prot, VirtAddr};
use crate::mm::vmm::pgtable::{current_pml4, flush_all, flush_page, map_page};
use crate::KERNEL_VBASE;

// ── AddressSpace ──────────────────────────────────────────────────────────

/// A process address space backed by its own PML4.
pub struct AddressSpace {
    /// Physical address of this space's PML4 (top-level page table).
    pub pml4: PhysAddr,
    /// User pages owned by this space (freed on drop).
    pages: Vec<PageHandle>,
}

impl AddressSpace {
    /// Allocate a new address space, copying kernel PML4 entries from the
    /// currently active (kernel) address space.
    pub fn new() -> Option<Self> {
        let handle = pmm::alloc_pages(0, AllocFlags { zero: true })?;
        let pml4 = handle.phys;
        core::mem::forget(handle);

        // Copy upper 256 PML4 entries (kernel half) from the active PML4.
        let kernel_pml4 = current_pml4();
        let src = (kernel_pml4.0 + KERNEL_VBASE + 256 * 8) as *const u64;
        let dst = (pml4.0       + KERNEL_VBASE + 256 * 8) as *mut   u64;
        // SAFETY: both pages are mapped in the kernel higher half and are
        // exactly one page in size; non-overlapping by construction.
        unsafe { core::ptr::copy_nonoverlapping(src, dst, 256) };

        Some(Self { pml4, pages: Vec::new() })
    }

    /// Map a page of physical memory at `virt` with given `prot` and `flags`.
    /// The `PageHandle` is transferred to this space and freed on drop.
    pub fn map_owned(
        &mut self,
        virt:   VirtAddr,
        handle: PageHandle,
        prot:   Prot,
        flags:  MapFlags,
    ) -> Option<()> {
        let phys = handle.phys;
        unsafe { map_page(self.pml4, virt, PhysAddr(phys.0), prot, flags)? };
        unsafe { flush_page(virt) };
        self.pages.push(handle);
        Some(())
    }

    /// Map an existing (unowned) physical page — caller retains ownership.
    pub fn map_borrowed(
        &mut self,
        virt:  VirtAddr,
        phys:  PhysAddr,
        prot:  Prot,
        flags: MapFlags,
    ) -> Option<()> {
        unsafe { map_page(self.pml4, virt, phys, prot, flags)? };
        unsafe { flush_page(virt) };
        Some(())
    }

    /// Load this address space into CR3 (activates it on the current CPU).
    ///
    /// # Safety
    /// The PML4 must be fully set up. Caller must not hold references to
    /// virtual addresses from the outgoing address space.
    #[inline]
    pub unsafe fn activate(&self) {
        unsafe { flush_all(self.pml4) };
    }

    /// Physical address of the PML4 (for storing in `Task`).
    #[inline]
    pub fn pml4_phys(&self) -> PhysAddr { self.pml4 }
}

impl Drop for AddressSpace {
    fn drop(&mut self) {
        // Return all owned physical pages to the PMM.
        // Page-table pages (intermediate entries) are leaked here —
        // a full recursive teardown walker is deferred to a later milestone.
        for handle in self.pages.drain(..) {
            // SAFETY: handle came from alloc_pages and has not been freed.
            unsafe { pmm::free_pages(handle) };
        }
        // Free the PML4 page itself.
        // SAFETY: pml4 was allocated with order=0 and is no longer active.
        unsafe {
            pmm::free_pages(PageHandle { phys: crate::mm::pmm::PhysAddr(self.pml4.0), order: 0 });
        }
    }
}
