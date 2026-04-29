//! Sleep queue — M16.
//!
//! `sleep_ns(ns)` blocks the calling task until at least `ns` nanoseconds
//! have elapsed (measured by the TSC-based `uptime_ns()`).
//!
//! The sleep queue is a sorted list of `(deadline_ns, task_id)` pairs.
//! The PIT IRQ0 handler calls `tick_wakeups()` every millisecond to check
//! for expired entries and wake the corresponding tasks.

use alloc::vec::Vec;
use spin::Mutex;

struct Sleeper {
    deadline_ns: u64,
    task_id:     u64,
}

static QUEUE: Mutex<Vec<Sleeper>> = Mutex::new(Vec::new());

/// Block the calling task for at least `ns` nanoseconds.
///
/// Falls back to a busy-wait spin if TSC is not yet calibrated.
pub fn sleep_ns(ns: u64) {
    let start = crate::time::uptime_ns();
    if start == 0 {
        // TSC not calibrated — busy-wait using tick counter instead.
        let ticks_needed = (ns / 1_000_000).max(1); // ms
        let t0 = crate::time::ticks();
        while crate::time::ticks() - t0 < ticks_needed {}
        return;
    }

    let deadline = start + ns;
    let tid = crate::sched::current_id();

    // Register in the sleep queue.
    {
        let mut q = QUEUE.lock();
        let pos = q.partition_point(|s| s.deadline_ns <= deadline);
        q.insert(pos, Sleeper { deadline_ns: deadline, task_id: tid });
    }

    // Block until woken by tick_wakeups.
    crate::sched::block_current();
}

/// Called from PIT IRQ0 every 1 ms.  Wakes all tasks whose deadline has passed.
pub fn tick_wakeups() {
    let now = crate::time::uptime_ns();
    if now == 0 { return; } // not calibrated yet

    let mut to_wake: Vec<u64> = Vec::new();
    {
        let mut q = QUEUE.lock();
        while let Some(first) = q.first() {
            if first.deadline_ns <= now {
                to_wake.push(q.remove(0).task_id);
            } else {
                break;
            }
        }
    }
    for tid in to_wake {
        crate::sched::wake(tid);
    }
}

/// Millisecond sleep (convenience wrapper).
#[inline]
pub fn sleep_ms(ms: u64) {
    sleep_ns(ms * 1_000_000);
}
