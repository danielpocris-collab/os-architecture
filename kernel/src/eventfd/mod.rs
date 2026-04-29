//! eventfd — counter-based event notification file descriptor — M37.
//!
//! An eventfd holds a 64-bit counter.  Writing adds to it; reading resets it
//! to zero (normal mode) or decrements by 1 (semaphore mode).  The fd is
//! readable (EPOLLIN) when the counter is non-zero, always writable (EPOLLOUT).
//!
//! # Syscall
//!   SYS_EVENTFD = 284   eventfd(initval, flags) → fd
//!
//! # flags
//!   EFD_SEMAPHORE = 1   read decrements by 1 instead of draining to zero
//!   EFD_NONBLOCK  = 2   (reserved; reads return 0 instead of blocking)

use core::sync::atomic::{AtomicU64, Ordering};
use alloc::vec::Vec;
use spin::Mutex;

pub const EFD_SEMAPHORE: u32 = 1;
pub const EFD_NONBLOCK:  u32 = 2;

pub type EventFdId = u32;

struct EventFd {
    id:        EventFdId,
    counter:   AtomicU64,
    semaphore: bool,
}

static TABLE: Mutex<Vec<EventFdEntry>> = Mutex::new(Vec::new());
static NEXT_ID: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// AtomicU64 is not Clone, so we box it inside the table entry.
struct EventFdEntry {
    id:        EventFdId,
    semaphore: bool,
    counter:   AtomicU64,
}

/// Create a new eventfd with an initial counter value.
/// Returns the EventFdId.
pub fn create(initval: u64, flags: u32) -> EventFdId {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    TABLE.lock().push(EventFdEntry {
        id,
        semaphore: flags & EFD_SEMAPHORE != 0,
        counter:   AtomicU64::new(initval),
    });
    id
}

/// Add `value` to the counter.  Returns false if it would overflow u64::MAX - 1.
pub fn write(id: EventFdId, value: u64) -> bool {
    if value == u64::MAX { return false; }
    let table = TABLE.lock();
    if let Some(e) = table.iter().find(|e| e.id == id) {
        let old = e.counter.load(Ordering::Relaxed);
        if old > u64::MAX - 1 - value { return false; } // overflow guard
        e.counter.fetch_add(value, Ordering::Relaxed);
        true
    } else {
        false
    }
}

/// Read (and consume) the counter.
/// Normal mode: returns current value and resets to 0.
/// Semaphore mode: returns 1 and decrements by 1.
/// Returns 0 if the counter is zero (non-blocking behaviour).
pub fn read(id: EventFdId) -> u64 {
    let table = TABLE.lock();
    if let Some(e) = table.iter().find(|e| e.id == id) {
        if e.semaphore {
            let prev = e.counter.load(Ordering::Relaxed);
            if prev == 0 { return 0; }
            e.counter.fetch_sub(1, Ordering::Relaxed);
            1
        } else {
            e.counter.swap(0, Ordering::Relaxed)
        }
    } else {
        0
    }
}

/// Return true if the counter is non-zero (EPOLLIN ready).
pub fn poll_readable(id: EventFdId) -> bool {
    let table = TABLE.lock();
    table.iter()
        .find(|e| e.id == id)
        .map(|e| e.counter.load(Ordering::Relaxed) > 0)
        .unwrap_or(false)
}

/// Destroy an eventfd entry.
pub fn close(id: EventFdId) {
    TABLE.lock().retain(|e| e.id != id);
}

/// Number of live eventfds (for tests).
pub fn count() -> usize {
    TABLE.lock().len()
}
