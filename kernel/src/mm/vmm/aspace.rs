//! Per-process address space — M9/M14/M21.
//!
//! Each `AddressSpace` owns a PML4 and a list of VMAs (virtual memory areas).
//! VMAs describe mapped regions; pages within them are allocated on demand
//! by the page-fault handler (M14).
//!
//! # Kernel-half sharing
//! PML4 entries 256-511 are copied from the active kernel PML4 at creation
//! time.  Kernel code is always reachable without a CR3 switch.

use alloc::vec::Vec;

use crate::mm::pmm::{self, AllocFlags, PageHandle};
use crate::mm::types::{MapFlags, PhysAddr, Prot, VirtAddr, PAGE_SIZE};
use crate::mm::vmm::pgtable::{current_pml4, flush_all, flush_page, map_page};
use crate::KERNEL_VBASE;

// ── VMA ───────────────────────────────────────────────────────────────────

/// Kind of a virtual memory area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VmaKind {
    /// Zero-filled anonymous memory (demand-paged).
    Anon,
    /// Backed by an ELF segment already loaded into physical pages.
    /// Pages are pre-mapped at `map_owned` time; faults here are errors.
    Static,
}

/// A contiguous virtual memory area.
#[derive(Clone, Debug)]
pub struct Vma {
    pub start: VirtAddr,
    pub end:   VirtAddr, // exclusive
    pub prot:  Prot,
    pub flags: MapFlags,
    pub kind:  VmaKind,
}

impl Vma {
    pub fn contains(&self, va: VirtAddr) -> bool {
        va >= self.start && va < self.end
    }
}

// ── AddressSpace ──────────────────────────────────────────────────────────

/// A process address space backed by its own PML4.
pub struct AddressSpace {
    /// Physical address of this space's PML4 (top-level page table).
    pub pml4:  PhysAddr,
    /// Owned physical pages (ELF segments, anonymous faults, stacks).
    pages:     Vec<PageHandle>,
    /// Virtual memory areas; consulted by the page-fault handler.
    pub vmas:  Vec<Vma>,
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
        let dst = (pml4.0        + KERNEL_VBASE + 256 * 8) as *mut   u64;
        // SAFETY: both pages are mapped in the kernel higher half; non-overlapping.
        unsafe { core::ptr::copy_nonoverlapping(src, dst, 256) };

        Some(Self { pml4, pages: Vec::new(), vmas: Vec::new() })
    }

    // ── Explicit mappings ─────────────────────────────────────────────────

    /// Map a page of physical memory at `virt`.  Ownership transfers here.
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

    /// Map an existing physical page — caller retains ownership.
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

    // ── Anonymous VMAs (demand paging) ────────────────────────────────────

    /// Register an anonymous VMA without allocating pages.
    /// Pages are allocated lazily by `fault_in`.
    pub fn mmap_anon(
        &mut self,
        start: VirtAddr,
        len:   usize,
        prot:  Prot,
        flags: MapFlags,
    ) {
        let end = VirtAddr::new(start.0 + len);
        self.vmas.push(Vma { start, end, prot, flags, kind: VmaKind::Anon });
    }

    /// Handle a demand-paging fault at `va`.
    ///
    /// Finds the VMA covering `va`, allocates a zeroed PMM page, and maps it.
    /// Returns `true` on success, `false` if `va` is not in any Anon VMA.
    pub fn fault_in(&mut self, va: VirtAddr) -> bool {
        let page_va = VirtAddr::new(va.0 & !(PAGE_SIZE - 1));

        // Find a matching Anon VMA.
        let vma = match self.vmas.iter().find(|v| v.kind == VmaKind::Anon && v.contains(va)) {
            Some(v) => v.clone(),
            None    => return false,
        };

        // Allocate a zeroed page.
        let handle = match pmm::alloc_pages(0, AllocFlags { zero: true }) {
            Some(h) => h,
            None    => return false,
        };
        let phys = PhysAddr(handle.phys.0);
        self.pages.push(handle);

        // Map it.
        if unsafe { map_page(self.pml4, page_va, phys, vma.prot, vma.flags) }.is_none() {
            return false;
        }
        unsafe { flush_page(page_va) };
        true
    }

    // ── Fork (eager copy) ─────────────────────────────────────────────────

    /// Create a child address space as a full copy of this one (eager CoW).
    ///
    /// Every anonymous VMA is copied page-by-page; static VMAs share the same
    /// physical pages (read-only ELF segments — safe since they are immutable).
    /// The kernel PML4 entries are copied from the current kernel PML4.
    ///
    /// Returns `None` if PMM is exhausted.
    pub fn fork(&self) -> Option<AddressSpace> {
        let mut child = AddressSpace::new()?;

        // Duplicate VMAs.
        child.vmas = self.vmas.clone();

        // For each VMA, re-map all already-faulted pages into the child.
        // We iterate the parent's owned pages and identify which VMA each
        // belongs to, then copy the physical contents into a new page.
        for vma in &self.vmas {
            let mut va = vma.start;
            while va < vma.end {
                // Check if this page is mapped in the parent.
                let pa = unsafe { crate::mm::vmm::pgtable::translate(self.pml4, va) };
                if let Some(src_phys) = pa {
                    // Allocate a new page for the child.
                    let dst_handle = pmm::alloc_pages(0, AllocFlags { zero: false })?;
                    let dst_phys = dst_handle.phys;

                    // Copy contents via kernel higher-half mapping.
                    let src_virt = (src_phys.0 + KERNEL_VBASE) as *const u8;
                    let dst_virt = (dst_phys.0 + KERNEL_VBASE) as *mut u8;
                    // SAFETY: both pages are mapped in the kernel higher half.
                    unsafe { core::ptr::copy_nonoverlapping(src_virt, dst_virt, PAGE_SIZE) };

                    // Map into child.
                    if unsafe { map_page(child.pml4, va, PhysAddr(dst_phys.0), vma.prot, vma.flags) }.is_none() {
                        return None;
                    }
                    unsafe { flush_page(va) };
                    child.pages.push(dst_handle);
                }
                va = VirtAddr::new(va.0 + PAGE_SIZE);
            }
        }

        Some(child)
    }

    // ── CR3 control ───────────────────────────────────────────────────────

    /// Activate this address space (loads CR3).
    ///
    /// # Safety
    /// PML4 must be fully set up. No references to the outgoing space may exist.
    #[inline]
    pub unsafe fn activate(&self) {
        unsafe { flush_all(self.pml4) };
    }

    /// Physical address of the PML4.
    #[inline]
    pub fn pml4_phys(&self) -> PhysAddr { self.pml4 }
}

impl Drop for AddressSpace {
    fn drop(&mut self) {
        for handle in self.pages.drain(..) {
            // SAFETY: handle came from alloc_pages and is not freed elsewhere.
            unsafe { pmm::free_pages(handle) };
        }
        // Free the PML4 itself.
        // SAFETY: PML4 was allocated with order=0 and is no longer active.
        unsafe {
            pmm::free_pages(PageHandle {
                phys:  crate::mm::pmm::PhysAddr(self.pml4.0),
                order: 0,
            });
        }
    }
}
