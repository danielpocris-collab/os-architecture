//! Memory management subsystem.
//!
//! M2 scope: PMM (buddy allocator, Multiboot2 region import).
//! VMM, slab, page cache — future milestones.

pub mod pmm;
