//! PMM-specific types.
//!
//! `PhysAddr` and `PAGE_SIZE` are re-exported from `mm::types` for
//! backwards-compatibility; all new code should import from `mm::types`.

pub use crate::mm::types::{PhysAddr, PAGE_SIZE};

/// Allocation flags for PMM.
#[derive(Debug, Clone, Copy, Default)]
pub struct AllocFlags {
    /// Zero the allocated pages before returning.
    pub zero: bool,
}

/// A handle to an allocated physical page block (order, base).
#[derive(Debug)]
pub struct PageHandle {
    pub phys:  PhysAddr,
    pub order: u8,
}
