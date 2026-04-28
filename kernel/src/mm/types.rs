//! Shared memory types used across PMM, VMM, and slab layers.

use core::fmt;
use core::ops::{Add, AddAssign};

// ── Physical address ──────────────────────────────────────────────────────

/// A physical (machine) address.
///
/// Guaranteed to be non-canonical-address-space; never a pointer.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct PhysAddr(pub usize);

impl PhysAddr {
    #[inline(always)]
    pub const fn new(addr: usize) -> Self { Self(addr) }

    #[inline(always)]
    pub const fn as_usize(self) -> usize { self.0 }

    /// Align down to `align` (must be a power of two).
    #[inline(always)]
    pub const fn align_down(self, align: usize) -> Self {
        Self(self.0 & !(align - 1))
    }

    /// Align up to `align` (must be a power of two).
    #[inline(always)]
    pub const fn align_up(self, align: usize) -> Self {
        Self((self.0 + align - 1) & !(align - 1))
    }

    #[inline(always)]
    pub const fn is_page_aligned(self) -> bool {
        self.0 & (PAGE_SIZE - 1) == 0
    }
}

impl Add<usize> for PhysAddr {
    type Output = Self;
    fn add(self, rhs: usize) -> Self { Self(self.0 + rhs) }
}

impl AddAssign<usize> for PhysAddr {
    fn add_assign(&mut self, rhs: usize) { self.0 += rhs; }
}

impl fmt::Debug for PhysAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PhysAddr({:#x})", self.0)
    }
}

impl fmt::Display for PhysAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

// ── Virtual address ───────────────────────────────────────────────────────

/// A virtual (canonical) address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct VirtAddr(pub usize);

impl VirtAddr {
    #[inline(always)]
    pub const fn new(addr: usize) -> Self { Self(addr) }

    #[inline(always)]
    pub const fn as_usize(self) -> usize { self.0 }

    #[inline(always)]
    pub const fn as_ptr<T>(self) -> *const T { self.0 as *const T }

    #[inline(always)]
    pub const fn as_mut_ptr<T>(self) -> *mut T { self.0 as *mut T }

    #[inline(always)]
    pub const fn align_down(self, align: usize) -> Self {
        Self(self.0 & !(align - 1))
    }

    #[inline(always)]
    pub const fn align_up(self, align: usize) -> Self {
        Self((self.0 + align - 1) & !(align - 1))
    }

    #[inline(always)]
    pub const fn is_page_aligned(self) -> bool {
        self.0 & (PAGE_SIZE - 1) == 0
    }
}

impl Add<usize> for VirtAddr {
    type Output = Self;
    fn add(self, rhs: usize) -> Self { Self(self.0 + rhs) }
}

impl AddAssign<usize> for VirtAddr {
    fn add_assign(&mut self, rhs: usize) { self.0 += rhs; }
}

impl fmt::Debug for VirtAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VirtAddr({:#x})", self.0)
    }
}

impl fmt::Display for VirtAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#x}", self.0)
    }
}

// ── Page size ─────────────────────────────────────────────────────────────

pub const PAGE_SIZE: usize = 4096;
pub const PAGE_SHIFT: usize = 12;

// ── Virtual range ─────────────────────────────────────────────────────────

/// A half-open virtual address range `[start, end)`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VirtRange {
    pub start: VirtAddr,
    pub end:   VirtAddr,
}

impl VirtRange {
    pub fn new(start: VirtAddr, end: VirtAddr) -> Self {
        debug_assert!(start <= end);
        Self { start, end }
    }

    pub fn from_start_len(start: VirtAddr, len: usize) -> Self {
        Self::new(start, VirtAddr(start.0 + len))
    }

    pub fn len(&self) -> usize { self.end.0 - self.start.0 }
    pub fn is_empty(&self) -> bool { self.start == self.end }

    pub fn contains(&self, addr: VirtAddr) -> bool {
        addr >= self.start && addr < self.end
    }
}

// ── Protection flags ──────────────────────────────────────────────────────

bitflags::bitflags! {
    /// Page protection flags (architecture-independent layer).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Prot: u8 {
        const READ    = 1 << 0;
        const WRITE   = 1 << 1;
        const EXECUTE = 1 << 2;
    }
}

impl Prot {
    pub const RX:  Self = Self::READ.union(Self::EXECUTE);
    pub const RW:  Self = Self::READ.union(Self::WRITE);
    pub const RWX: Self = Self::READ.union(Self::WRITE).union(Self::EXECUTE);
    pub const R:   Self = Self::READ;
}

// ── Map flags ─────────────────────────────────────────────────────────────

bitflags::bitflags! {
    /// Flags for VMM mapping operations.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct MapFlags: u16 {
        /// Mapping must succeed at the exact requested virtual address.
        const FIXED        = 1 << 0;
        /// Pages are global (survive CR3 reload, used for kernel mappings).
        const GLOBAL       = 1 << 1;
        /// Populate (pre-fault) all pages on map.
        const POPULATE     = 1 << 2;
        /// Write-combining cache policy (device/framebuffer memory).
        const WRITE_COMBINING = 1 << 3;
        /// Uncached (device MMIO).
        const UNCACHED     = 1 << 4;
        /// User-accessible (sets U/S bit in PTEs, required for ring-3 access).
        const USER         = 1 << 5;
    }
}
