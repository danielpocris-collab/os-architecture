//! Memory management subsystem.
//!
//! M2 — PMM (buddy allocator, Multiboot2 region import).
//! M3 — VMM (kernel address space, 4 KiB page tables, section protection).
//! Slab, page cache — future milestones.

pub mod heap;
pub mod pmm;
pub mod slab;
pub mod types;
pub mod vmm;
