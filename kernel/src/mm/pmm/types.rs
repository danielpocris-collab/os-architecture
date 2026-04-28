//! Core physical-memory types.

/// A physical address (machine address, not virtual).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(transparent)]
pub struct PhysAddr(pub usize);

/// 4 KiB page size — only page size supported in PMM layer.
pub const PAGE_SIZE: usize = 4096;

/// Allocation flags (placeholder; extended in later milestones).
#[derive(Debug, Clone, Copy, Default)]
pub struct AllocFlags {
    /// Zero the allocated pages before returning.
    pub zero: bool,
}

/// A handle to an allocated physical page block (order, base).
#[derive(Debug)]
pub struct PageHandle {
    pub phys: PhysAddr,
    pub order: u8,
}
