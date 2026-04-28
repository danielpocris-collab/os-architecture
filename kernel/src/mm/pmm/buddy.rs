//! Buddy allocator — orders 0..=MAX_ORDER.
//!
//! Order k represents a contiguous block of 2^k × 4 KiB = 2^(k+12) bytes.
//! MAX_ORDER = 10 → max block = 4 MiB.
//!
//! Free blocks use their own first bytes as an intrusive link node.
//! The allocator is NOT thread-safe on its own; the PMM layer wraps it
//! in a spinlock.

use super::types::PAGE_SIZE;

pub const MAX_ORDER: usize = 10;

/// First 8 bytes of every free block — the intrusive free-list link.
#[repr(C)]
struct FreeLink {
    /// Physical address of the next free block at this order, or `usize::MAX`
    /// to signal "end of list". We avoid `Option` here so the layout is a
    /// plain `usize` with no niche games across crate boundaries.
    next: usize,
}

const LIST_END: usize = usize::MAX;

pub struct BuddyAllocator {
    /// Physical address of the first free block at each order, or LIST_END.
    free_heads: [usize; MAX_ORDER + 1],
    /// Physical base of the managed region (page-aligned).
    phys_base: usize,
    /// Physical end of the managed region (exclusive, page-aligned).
    phys_end: usize,
    /// Offset added to a physical address to get its virtual (mapped) address.
    /// For M2: `KERNEL_VBASE` (the boot stub maps phys 0..1 GiB at that offset).
    pub(super) phys_to_virt: usize,
    /// Total free pages (not blocks — individual 4 KiB pages).
    free_pages: usize,
}

impl BuddyAllocator {
    pub const fn new(phys_to_virt: usize) -> Self {
        Self {
            free_heads: [LIST_END; MAX_ORDER + 1],
            phys_base: 0,
            phys_end: 0,
            phys_to_virt,
            free_pages: 0,
        }
    }

    // ------------------------------------------------------------------
    // Helpers
    // ------------------------------------------------------------------

    #[inline(always)]
    fn virt_of(&self, pa: usize) -> *mut u8 {
        (pa + self.phys_to_virt) as *mut u8
    }

    unsafe fn link_read(&self, pa: usize) -> usize {
        let ptr = self.virt_of(pa) as *const FreeLink;
        // SAFETY: caller guarantees pa is a valid free block.
        unsafe { (*ptr).next }
    }

    unsafe fn link_write(&self, pa: usize, next: usize) {
        let ptr = self.virt_of(pa) as *mut FreeLink;
        // SAFETY: caller guarantees pa is a valid free block.
        unsafe { (*ptr).next = next };
    }

    /// Push `pa` to the front of the free list at `order`.
    unsafe fn push(&mut self, pa: usize, order: usize) {
        let head = self.free_heads[order];
        // SAFETY: caller guarantees.
        unsafe { self.link_write(pa, head) };
        self.free_heads[order] = pa;
    }

    /// Pop the first block from `order`'s free list.
    fn pop(&mut self, order: usize) -> Option<usize> {
        let head = self.free_heads[order];
        if head == LIST_END {
            return None;
        }
        // SAFETY: head was pushed by us and is valid.
        let next = unsafe { self.link_read(head) };
        self.free_heads[order] = next;
        Some(head)
    }

    /// Remove a specific block `target` from `order`'s free list.
    /// Returns `true` if found and removed.
    fn remove(&mut self, order: usize, target: usize) -> bool {
        let mut prev_ptr: *mut usize = &mut self.free_heads[order];

        loop {
            // SAFETY: prev_ptr is always either &self.free_heads[order] or
            // the &mut .next inside a previously-validated free block.
            let cur = unsafe { *prev_ptr };
            if cur == LIST_END {
                return false;
            }
            if cur == target {
                // SAFETY: cur is a valid free block.
                let next = unsafe { self.link_read(cur) };
                // SAFETY: prev_ptr points into our own data structure.
                unsafe { *prev_ptr = next };
                return true;
            }
            // Advance prev_ptr to &cur->next.
            // SAFETY: cur is a valid free block with a FreeLink at offset 0.
            prev_ptr = self.virt_of(cur) as *mut usize;
        }
    }

    /// Buddy address for a block `pa` at `order`.
    fn buddy(&self, pa: usize, order: usize) -> usize {
        let offset = pa - self.phys_base;
        let block_bytes = PAGE_SIZE << order;
        self.phys_base + (offset ^ block_bytes)
    }

    // ------------------------------------------------------------------
    // Public interface (called with PMM lock held)
    // ------------------------------------------------------------------

    /// Register a physical RAM region as free.
    ///
    /// Both ends are aligned inward to page boundaries.
    ///
    /// # Safety
    /// The range must be usable RAM, mapped at `pa + phys_to_virt`.
    pub unsafe fn add_region(&mut self, base: u64, len: u64) {
        let start = ((base as usize) + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        let end   = ((base + len) as usize) & !(PAGE_SIZE - 1);
        if end <= start { return; }

        // Expand tracked range.
        if self.phys_base == 0 && self.phys_end == 0 {
            self.phys_base = start;
            self.phys_end  = end;
        } else {
            if start < self.phys_base { self.phys_base = start; }
            if end   > self.phys_end  { self.phys_end  = end;   }
        }

        // Free individual pages — they coalesce during free_one.
        let mut addr = start;
        while addr + PAGE_SIZE <= end {
            // SAFETY: addr is within the declared free region.
            unsafe { self.free_one(addr) };
            addr += PAGE_SIZE;
        }
    }

    /// Free a single page at `pa`, coalescing with buddies upward.
    ///
    /// # Safety
    /// `pa` must be page-aligned and within the managed region.
    unsafe fn free_one(&mut self, mut pa: usize) {
        let mut order = 0;
        while order < MAX_ORDER {
            let b = self.buddy(pa, order);
            // Buddy out of range → stop.
            if b < self.phys_base || b + (PAGE_SIZE << order) > self.phys_end {
                break;
            }
            if !self.remove(order, b) {
                break;
            }
            // Merge: take the lower address.
            if b < pa { pa = b; }
            order += 1;
        }
        // SAFETY: pa is valid at this order.
        unsafe { self.push(pa, order) };
        self.free_pages += 1; // one original page always
    }

    /// Allocate `2^order` contiguous pages.
    /// Returns the physical base, or `None` if not available.
    pub fn alloc(&mut self, order: usize) -> Option<usize> {
        if order > MAX_ORDER { return None; }

        // Find smallest order with a free block.
        let found = (order..=MAX_ORDER).find(|&o| self.free_heads[o] != LIST_END)?;
        let block = self.pop(found).unwrap();

        // Split down to requested order, returning remainder halves.
        let mut cur = found;
        while cur > order {
            cur -= 1;
            let split = block + (PAGE_SIZE << cur);
            // SAFETY: split is inside the just-popped block.
            unsafe { self.push(split, cur) };
        }

        self.free_pages -= 1 << order;
        Some(block)
    }

    /// Free `2^order` pages starting at `pa`.
    ///
    /// # Safety
    /// `pa` must have been returned by `alloc(order)` and not yet freed.
    pub unsafe fn free(&mut self, mut pa: usize, mut order: usize) {
        while order < MAX_ORDER {
            let b = self.buddy(pa, order);
            if b < self.phys_base || b + (PAGE_SIZE << order) > self.phys_end {
                break;
            }
            if !self.remove(order, b) {
                break;
            }
            if b < pa { pa = b; }
            order += 1;
        }
        // SAFETY: pa is valid.
        unsafe { self.push(pa, order) };
        self.free_pages += 1 << order;
    }

    /// Total free pages currently tracked.
    pub fn free_pages(&self) -> usize {
        self.free_pages
    }
}
