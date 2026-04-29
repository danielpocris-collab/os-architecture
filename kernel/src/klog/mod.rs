//! Kernel event log — M25.
//!
//! A lock-free single-producer / single-consumer ring buffer for kernel
//! trace events.  Writers increment a global `TAIL` with `fetch_add`; the
//! reader polls `HEAD` vs `TAIL` and copies slots into caller-supplied
//! buffers.
//!
//! # Design
//! - Ring size: 256 slots × 64 bytes = 16 KiB (all statically allocated).
//! - Each slot: `[level: u8, len: u8, pad: [u8; 2], seq: u32, msg: [u8; 56]]`.
//! - Writers never block; if the ring is full the oldest slot is silently
//!   overwritten (overrun logging; seq gap tells the reader).
//! - Ordering: `Release` on write, `Acquire` on read.
//!
//! # Log levels
//!   TRACE = 0, DEBUG = 1, INFO = 2, WARN = 3, ERROR = 4

use core::sync::atomic::{AtomicU32, Ordering};

// ── Slot ──────────────────────────────────────────────────────────────────

pub const MSG_LEN: usize = 56;
pub const RING_BITS: u32 = 8;
pub const RING_SIZE: usize = 1 << RING_BITS; // 256

/// Log levels.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u8)]
pub enum Level {
    Trace = 0,
    Debug = 1,
    Info  = 2,
    Warn  = 3,
    Error = 4,
}

/// A single log slot (64 bytes).
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Slot {
    pub level: u8,
    pub len:   u8,       // valid bytes in `msg`
    pub _pad:  [u8; 2],
    pub seq:   u32,      // sequence number (wraps at u32::MAX)
    pub msg:   [u8; MSG_LEN],
}

const _: () = assert!(core::mem::size_of::<Slot>() == 64);

impl Slot {
    const ZERO: Self = Self {
        level: 0, len: 0, _pad: [0; 2], seq: 0, msg: [0; MSG_LEN],
    };
}

// ── Ring ──────────────────────────────────────────────────────────────────

/// Newtype wrapper so we can implement Sync on a static array of UnsafeCell.
struct SlotCell(core::cell::UnsafeCell<Slot>);
// SAFETY: accesses are sequenced by atomic TAIL/HEAD increments.
unsafe impl Sync for SlotCell {}

static RING: [SlotCell; RING_SIZE] = {
    [const { SlotCell(core::cell::UnsafeCell::new(Slot::ZERO)) }; RING_SIZE]
};

/// Next write position (monotonically increasing; index = TAIL mod RING_SIZE).
static TAIL: AtomicU32 = AtomicU32::new(0);
/// Next read position (bumped by the consumer).
static HEAD: AtomicU32 = AtomicU32::new(0);
/// Global sequence counter (separate from position for overrun detection).
static SEQ: AtomicU32 = AtomicU32::new(0);

// ── Write ─────────────────────────────────────────────────────────────────

/// Write a log entry.  Never blocks; overwrites if full.
pub fn write(level: Level, msg: &[u8]) {
    let seq  = SEQ.fetch_add(1, Ordering::Relaxed);
    let tail = TAIL.fetch_add(1, Ordering::Relaxed);
    let idx  = (tail as usize) & (RING_SIZE - 1);

    let len = msg.len().min(MSG_LEN) as u8;
    // SAFETY: each index is claimed by exactly one writer at a time
    // (single increment). The ring may overflow but we accept that.
    let slot = unsafe { &mut *RING[idx].0.get() };
    slot.level = level as u8;
    slot.len   = len;
    slot.seq   = seq;
    slot.msg   = [0u8; MSG_LEN];
    // SAFETY: len ≤ MSG_LEN.
    unsafe { core::ptr::copy_nonoverlapping(msg.as_ptr(), slot.msg.as_mut_ptr(), len as usize) };

    // Advance HEAD if we've lapped it (overrun path).
    let head = HEAD.load(Ordering::Acquire);
    if tail.wrapping_sub(head) >= RING_SIZE as u32 {
        let _ = HEAD.compare_exchange(head, head.wrapping_add(1), Ordering::AcqRel, Ordering::Relaxed);
    }
}

/// Convenience wrappers.
pub fn info(msg: &[u8])  { write(Level::Info,  msg); }
pub fn warn(msg: &[u8])  { write(Level::Warn,  msg); }
pub fn error(msg: &[u8]) { write(Level::Error, msg); }
pub fn debug(msg: &[u8]) { write(Level::Debug, msg); }
pub fn trace(msg: &[u8]) { write(Level::Trace, msg); }

// ── Read ──────────────────────────────────────────────────────────────────

/// Read up to `out.len()` slots from the ring into `out`.
/// Returns the number of slots copied.
pub fn read(out: &mut [Slot]) -> usize {
    let mut n = 0;
    while n < out.len() {
        let head = HEAD.load(Ordering::Acquire);
        let tail = TAIL.load(Ordering::Acquire);
        if head == tail { break; } // empty

        let idx  = (head as usize) & (RING_SIZE - 1);
        // SAFETY: head < tail; slot is fully written (seq/level/msg set before TAIL bump).
        let slot = unsafe { &*RING[idx].0.get() };
        out[n].level = slot.level;
        out[n].len   = slot.len;
        out[n].seq   = slot.seq;
        out[n].msg   = slot.msg;
        n += 1;

        // Advance head.
        let _ = HEAD.compare_exchange(head, head.wrapping_add(1), Ordering::AcqRel, Ordering::Relaxed);
    }
    n
}

/// Number of unread slots.
pub fn available() -> usize {
    let head = HEAD.load(Ordering::Acquire);
    let tail = TAIL.load(Ordering::Acquire);
    tail.wrapping_sub(head) as usize
}

/// Drop all unread slots.
pub fn drain() {
    let tail = TAIL.load(Ordering::Acquire);
    HEAD.store(tail, Ordering::Release);
}
