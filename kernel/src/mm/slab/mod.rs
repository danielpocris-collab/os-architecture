//! Slab allocator — M20.
//!
//! Provides fast fixed-size object allocation on top of the PMM.
//! Each `SlabCache<T>` manages a list of 4 KiB slabs; every slab is divided
//! into `PAGE_SIZE / size_of::<T>()` slots linked through a free list.
//!
//! # Design
//! - Zero external dependencies beyond PMM + spin::Mutex.
//! - Slots reuse their own memory for the free-list pointer when free.
//! - Thread-safety: the entire cache is protected by one `spin::Mutex`.
//! - Dropping a `SlabCache` leaks the PMM pages (acceptable for static
//!   caches); explicit `destroy()` is provided for dynamic ones.
//!
//! # Usage
//! ```
//! static MY_CACHE: SlabCache<MyStruct> = SlabCache::new();
//! let ptr = MY_CACHE.alloc().unwrap();      // returns *mut MyStruct
//! unsafe { MY_CACHE.free(ptr) };
//! ```

use core::mem;
use spin::Mutex;
use alloc::vec::Vec;

use crate::mm::pmm::{self, AllocFlags, PageHandle};
use crate::mm::types::PAGE_SIZE;
use crate::KERNEL_VBASE;

// ── Slab page ─────────────────────────────────────────────────────────────

struct Slab {
    handle:    PageHandle,
    free_head: *mut usize, // head of intrusive free-list (null = full)
    free_cnt:  usize,
    capacity:  usize,
}

// SAFETY: Slab is only accessed under SlabInner's Mutex.
unsafe impl Send for Slab {}

impl Slab {
    /// Initialise a fresh PMM page as a slab for objects of `obj_size` bytes.
    fn new(handle: PageHandle, obj_size: usize) -> Self {
        assert!(obj_size >= mem::size_of::<usize>(), "object too small for free-list pointer");
        assert!(obj_size <= PAGE_SIZE / 2, "object too large for slab");

        let base = (handle.phys.0 + KERNEL_VBASE) as *mut u8;
        let capacity = PAGE_SIZE / obj_size;

        // Build the intrusive free-list by writing the next-pointer into each slot.
        let mut prev: *mut usize = core::ptr::null_mut();
        for i in (0..capacity).rev() {
            let slot = unsafe { base.add(i * obj_size) as *mut usize };
            unsafe { slot.write(prev as usize) };
            prev = slot;
        }

        Slab {
            handle,
            free_head: prev,
            free_cnt:  capacity,
            capacity,
        }
    }

    fn alloc(&mut self) -> Option<*mut u8> {
        if self.free_head.is_null() { return None; }
        let slot = self.free_head as *mut u8;
        let next = unsafe { self.free_head.read() };
        self.free_head = next as *mut usize;
        self.free_cnt -= 1;
        Some(slot)
    }

    unsafe fn free(&mut self, ptr: *mut u8) {
        let slot = ptr as *mut usize;
        unsafe { slot.write(self.free_head as usize) };
        self.free_head = slot;
        self.free_cnt += 1;
    }

    fn is_full(&self)  -> bool { self.free_cnt == 0 }
    fn is_empty(&self) -> bool { self.free_cnt == self.capacity }

    fn contains(&self, ptr: *mut u8) -> bool {
        let base = (self.handle.phys.0 + KERNEL_VBASE) as usize;
        let p    = ptr as usize;
        p >= base && p < base + PAGE_SIZE
    }
}

// ── Inner state ───────────────────────────────────────────────────────────

struct SlabInner {
    slabs:    Vec<Slab>,
    obj_size: usize,
}

impl SlabInner {
    const fn new(obj_size: usize) -> Self {
        Self { slabs: Vec::new(), obj_size }
    }

    fn alloc(&mut self) -> Option<*mut u8> {
        // Try an existing non-full slab.
        for slab in self.slabs.iter_mut() {
            if !slab.is_full() {
                return slab.alloc();
            }
        }
        // Grow: allocate a new PMM page.
        let handle = pmm::alloc_pages(0, AllocFlags { zero: false })?;
        let mut slab = Slab::new(handle, self.obj_size);
        let ptr = slab.alloc().unwrap();
        self.slabs.push(slab);
        Some(ptr)
    }

    unsafe fn free(&mut self, ptr: *mut u8) {
        for slab in self.slabs.iter_mut() {
            if slab.contains(ptr) {
                unsafe { slab.free(ptr) };
                return;
            }
        }
        panic!("slab: free() called with pointer not owned by this cache");
    }

    /// Return fully-empty slabs to the PMM.
    fn reclaim(&mut self) {
        let mut i = 0;
        while i < self.slabs.len() {
            if self.slabs[i].is_empty() {
                let slab = self.slabs.remove(i);
                // SAFETY: page was allocated by this cache and is now empty.
                unsafe { pmm::free_pages(slab.handle) };
            } else {
                i += 1;
            }
        }
    }
}

// ── Public API ────────────────────────────────────────────────────────────

/// A thread-safe slab cache for objects of type `T`.
pub struct SlabCache<T> {
    inner: Mutex<SlabInner>,
    _phantom: core::marker::PhantomData<T>,
}

// SAFETY: SlabCache is protected by Mutex; T is only accessed through raw ptrs.
unsafe impl<T> Sync for SlabCache<T> {}

impl<T> SlabCache<T> {
    /// Create a new (empty) cache.  Safe to use as a static.
    pub const fn new() -> Self {
        let sz = mem::size_of::<T>();
        let min = mem::size_of::<usize>();
        let obj_size = if sz >= min { sz } else { min };
        Self {
            inner: Mutex::new(SlabInner::new(obj_size)),
            _phantom: core::marker::PhantomData,
        }
    }

    /// Allocate a slot and return an uninitialised pointer to it.
    pub fn alloc(&self) -> Option<*mut T> {
        self.inner.lock().alloc().map(|p| p as *mut T)
    }

    /// Allocate and initialise with `val`.
    pub fn alloc_init(&self, val: T) -> Option<*mut T> {
        let ptr = self.alloc()?;
        unsafe { ptr.write(val) };
        Some(ptr)
    }

    /// Return a slot to the cache.
    ///
    /// # Safety
    /// `ptr` must have been returned by `alloc()` on this cache and not
    /// freed before.  The caller is responsible for dropping `T` first.
    pub unsafe fn free(&self, ptr: *mut T) {
        unsafe { self.inner.lock().free(ptr as *mut u8) };
    }

    /// Return empty slab pages to the PMM.
    pub fn reclaim(&self) {
        self.inner.lock().reclaim();
    }

    /// Number of live allocations across all slabs.
    pub fn live_count(&self) -> usize {
        let g = self.inner.lock();
        g.slabs.iter().map(|s| s.capacity - s.free_cnt).sum()
    }
}
