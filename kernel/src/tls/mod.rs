//! Thread-Local Storage (TLS) support — M29.
//!
//! On x86_64, TLS is accessed via the `%fs` segment base register (FS.base,
//! MSR `IA32_FS_BASE = 0xC000_0100`).  The kernel sets FS.base per task so
//! that thread-local variables are independent across tasks.
//!
//! # Design
//! - Each task gets a TLS block allocated from the kernel heap.
//! - The block starts with a `TlsBlock` header; user TLS variables live at
//!   fixed negative offsets from FS.base (System V ABI style) or positive
//!   offsets (our simplified kernel-mode layout).
//! - The scheduler saves/restores FS.base on context switch via WRFSBASE /
//!   RDFSBASE (or WRMSR/RDMSR if FSGSBASE is unavailable).
//! - A `tls_get::<T>(slot)` / `tls_set::<T>(slot, val)` API provides typed
//!   access for kernel code that needs task-private data.
//!
//! # TLS block layout (kernel-simplified)
//! ```
//!   offset 0   : *mut TlsBlock  (self-pointer for ABI compat)
//!   offset 8…  : user slots (each SLOT_SIZE bytes)
//! ```
//!
//! # Syscalls added
//!   SYS_TLS_SET = 518  tls_set(slot_idx, value_u64)
//!   SYS_TLS_GET = 519  tls_get(slot_idx) → value_u64

use alloc::boxed::Box;
use alloc::vec::Vec;

// ── TLS block ─────────────────────────────────────────────────────────────

pub const NUM_SLOTS: usize = 16;
pub const SLOT_SIZE: usize = 8; // one u64 per slot

/// Header of a per-task TLS block.
#[repr(C)]
pub struct TlsBlock {
    /// Self-pointer at offset 0 (System V ABI compatibility).
    pub self_ptr: *mut TlsBlock,
    /// User-visible slots.
    pub slots: [u64; NUM_SLOTS],
}

impl TlsBlock {
    /// Allocate a new zeroed TLS block.
    pub fn new() -> Box<Self> {
        let mut b = Box::new(TlsBlock {
            self_ptr: core::ptr::null_mut(),
            slots:    [0u64; NUM_SLOTS],
        });
        b.self_ptr = &mut *b as *mut TlsBlock;
        b
    }

    /// Physical address used to set FS.base for this block.
    pub fn as_fsbase(&self) -> u64 {
        self as *const _ as u64
    }
}

// ── MSR helpers ───────────────────────────────────────────────────────────

const IA32_FS_BASE: u32 = 0xC000_0100;

/// Read the current FS.base via RDMSR.
///
/// # Safety
/// Must run at CPL 0 with EFER.SCE set.
pub unsafe fn read_fsbase() -> u64 {
    let lo: u32;
    let hi: u32;
    unsafe {
        core::arch::asm!(
            "rdmsr",
            in("ecx") IA32_FS_BASE,
            out("eax") lo,
            out("edx") hi,
            options(nostack, nomem),
        );
    }
    ((hi as u64) << 32) | lo as u64
}

/// Write FS.base via WRMSR.
///
/// # Safety
/// Must run at CPL 0.
pub unsafe fn write_fsbase(val: u64) {
    let lo = val as u32;
    let hi = (val >> 32) as u32;
    unsafe {
        core::arch::asm!(
            "wrmsr",
            in("ecx") IA32_FS_BASE,
            in("eax") lo,
            in("edx") hi,
            options(nostack, nomem),
        );
    }
}

// ── Per-task TLS management ───────────────────────────────────────────────

/// Load the task's TLS block into FS.base.
///
/// Called by the scheduler on context switch.
///
/// # Safety
/// `block` must remain valid for the duration of the task.
pub unsafe fn activate(block: &TlsBlock) {
    unsafe { write_fsbase(block.as_fsbase()) };
}

/// Read a u64 slot from the currently active TLS block (via FS.base).
///
/// # Safety
/// FS.base must point to a valid `TlsBlock`.
pub unsafe fn get_slot(slot: usize) -> u64 {
    if slot >= NUM_SLOTS { return 0; }
    let offset = (core::mem::offset_of!(TlsBlock, slots) + slot * SLOT_SIZE) as u64;
    let val: u64;
    unsafe {
        core::arch::asm!(
            "mov {val}, qword ptr fs:[{off}]",
            off = in(reg) offset,
            val = out(reg) val,
            options(nostack, nomem),
        );
    }
    val
}

/// Write a u64 slot in the currently active TLS block.
///
/// # Safety
/// FS.base must point to a valid `TlsBlock`.
pub unsafe fn set_slot(slot: usize, val: u64) {
    if slot >= NUM_SLOTS { return; }
    let offset = (core::mem::offset_of!(TlsBlock, slots) + slot * SLOT_SIZE) as u64;
    unsafe {
        core::arch::asm!(
            "mov qword ptr fs:[{off}], {val}",
            off = in(reg) offset,
            val = in(reg) val,
            options(nostack, nomem),
        );
    }
}

// ── Selftest helpers (no FS.base involved) ────────────────────────────────

/// Direct (non-FS) access to a slot in a specific block.  Used in selftests
/// that cannot rely on FS.base being set correctly.
pub fn direct_get(block: &TlsBlock, slot: usize) -> u64 {
    if slot >= NUM_SLOTS { return 0; }
    block.slots[slot]
}

pub fn direct_set(block: &mut TlsBlock, slot: usize, val: u64) {
    if slot < NUM_SLOTS { block.slots[slot] = val; }
}
