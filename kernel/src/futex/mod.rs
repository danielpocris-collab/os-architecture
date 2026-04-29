//! Futex (fast userspace mutex) — M18.
//!
//! A futex is a 32-bit word in user (or kernel) memory.
//! `wait(addr, expected)` — atomically check `*addr == expected`, then block.
//! `wake(addr, count)`    — wake up to `count` tasks waiting on `addr`.
//!
//! The futex table maps virtual addresses (u64) to lists of waiting task IDs.
//! All operations hold the spin lock for the minimum time needed.

use alloc::vec::Vec;
use spin::Mutex;

// ── Futex wait queue ──────────────────────────────────────────────────────

struct Waiter {
    addr:    u64,
    task_id: u64,
}

static WAITERS: Mutex<Vec<Waiter>> = Mutex::new(Vec::new());

// ── Public API ────────────────────────────────────────────────────────────

/// Block if `*addr == expected`.
///
/// The check and the enqueue are done under the lock, so there is no
/// window for a missed wakeup.
///
/// Returns `true` if the task was woken by `wake()`, `false` if the value
/// didn't match (spurious return).
///
/// # Safety
/// `addr` must be a valid, properly aligned pointer to a `u32`.
pub unsafe fn wait(addr: u64, expected: u32) -> bool {
    let tid = crate::sched::current_id();
    {
        let mut q = WAITERS.lock();
        // Atomic check: read *addr under the lock.
        let current = unsafe { (addr as *const core::sync::atomic::AtomicU32)
            .as_ref().unwrap()
            .load(core::sync::atomic::Ordering::Acquire) };
        if current != expected {
            return false; // value changed before we could sleep
        }
        q.push(Waiter { addr, task_id: tid });
    }
    crate::sched::block_current();
    true
}

/// Wake up to `count` tasks waiting on `addr`.
///
/// Returns the number of tasks actually woken.
pub fn wake(addr: u64, count: u32) -> u32 {
    let mut to_wake: Vec<u64> = Vec::new();
    {
        let mut q = WAITERS.lock();
        let mut woken = 0u32;
        q.retain(|w| {
            if woken < count && w.addr == addr {
                to_wake.push(w.task_id);
                woken += 1;
                false // remove from queue
            } else {
                true
            }
        });
    }
    let n = to_wake.len() as u32;
    for tid in to_wake {
        crate::sched::wake(tid);
    }
    n
}

/// Wake all tasks waiting on `addr`.
pub fn wake_all(addr: u64) -> u32 {
    wake(addr, u32::MAX)
}
