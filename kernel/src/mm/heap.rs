//! Kernel heap — GlobalAllocator backed by PMM.
//!
//! M5 scope: allocate a single 2 MiB region (PMM order 9) from the buddy
//! allocator, hand it to `linked_list_allocator::LockedHeap`, and register
//! it as the `#[global_allocator]`.  This enables `alloc::{Box, Vec, ...}`
//! throughout the kernel.

use linked_list_allocator::LockedHeap;

use crate::mm::pmm::{self, AllocFlags};
use crate::mm::types::PAGE_SIZE;
use crate::KERNEL_VBASE;

/// Heap backing store: PMM order 9 = 512 pages = 2 MiB.
const HEAP_ORDER: u8 = 9;

#[global_allocator]
static ALLOCATOR: LockedHeap = LockedHeap::empty();

/// Initialize the kernel heap.
///
/// Must be called after PMM and VMM are active.
///
/// # Safety
/// Called once; PMM must be initialized.
pub unsafe fn init() {
    let handle = pmm::alloc_pages(HEAP_ORDER, AllocFlags { zero: false })
        .expect("heap: PMM exhausted allocating heap region");

    let virt = handle.phys.0 + KERNEL_VBASE;
    let size = (1usize << HEAP_ORDER) * PAGE_SIZE;

    // Leak handle: heap memory is never returned to PMM.
    core::mem::forget(handle);

    // SAFETY: `virt` is valid mapped memory (VMM maps all of physical RAM
    // in the higher half); `size` matches the allocation.
    unsafe { ALLOCATOR.lock().init(virt as *mut u8, size) };
}

/// Quick smoke-test: Box + Vec round-trips through the allocator.
pub fn selftest() {
    use alloc::boxed::Box;
    use alloc::vec::Vec;
    use core::fmt::Write;

    let mut w = crate::drivers::uart::Writer;

    // Box alloc + dealloc.
    let b = Box::new(0xCAFE_BABEu64);
    assert_eq!(*b, 0xCAFE_BABEu64, "heap: Box value mismatch");
    drop(b);

    // Vec grow + index.
    let mut v: Vec<u32> = Vec::new();
    for i in 0..128u32 {
        v.push(i);
    }
    assert_eq!(v.len(), 128, "heap: Vec len mismatch");
    assert_eq!(v[127], 127, "heap: Vec value mismatch");
    drop(v);

    let _ = writeln!(w, "[heap-test] PASS");
}
