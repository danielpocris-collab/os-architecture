//! Process lifecycle — M13/M21.
//!
//! Tracks per-process state: pid, parent, exit code, signal mask.
//! The global process table is a `spin::Mutex<Vec<Proc>>`.
//!
//! # API
//! ```
//! let pid = process::create(parent_pid);   // allocate a new process
//! process::exit(pid, code);                // mark zombie, wake parent
//! let code = process::wait(parent, child); // block until child exits
//! process::kill(pid, sig);                 // deliver signal
//! ```

use alloc::vec::Vec;
use spin::Mutex;

// ── Signal numbers ────────────────────────────────────────────────────────

pub const SIGKILL: u8 = 9;
pub const SIGTERM: u8 = 15;
pub const SIGCHLD: u8 = 17;

// ── Process state ─────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProcState {
    Running,
    Zombie { code: i32 },
}

// ── Process descriptor ────────────────────────────────────────────────────

pub struct Proc {
    pub pid:     u32,
    pub ppid:    u32,
    pub state:   ProcState,
    /// Bit i set ⟹ signal i+1 is pending.
    pub pending: u32,
    /// Kernel task ID that should be woken when this process becomes a zombie.
    /// Set by `wait()`, cleared after wake.
    wait_waker: Option<u64>,
}

// ── Global process table ──────────────────────────────────────────────────

static PROCS: Mutex<Vec<Proc>> = Mutex::new(Vec::new());
static NEXT_PID: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// ── Public API ────────────────────────────────────────────────────────────

/// Insert a process entry with a specific PID (used by tests and init).
///
/// Silently returns if `pid` is already in the table.
pub fn create_with_pid(pid: u32, ppid: u32) {
    let mut procs = PROCS.lock();
    if procs.iter().any(|p| p.pid == pid) { return; }
    procs.push(Proc { pid, ppid, state: ProcState::Running, pending: 0, wait_waker: None });
}

/// Remove the process entry for `pid` regardless of its state.
///
/// Used by tests to clean up ephemeral process entries.
pub fn cleanup(pid: u32) {
    PROCS.lock().retain(|p| p.pid != pid);
}

/// Allocate a new process entry and return its PID.
pub fn create(ppid: u32) -> u32 {
    let pid = NEXT_PID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    PROCS.lock().push(Proc {
        pid,
        ppid,
        state:      ProcState::Running,
        pending:    0,
        wait_waker: None,
    });
    pid
}

/// Mark a process as a zombie with exit code `code`, then wake the parent
/// waiter (if any) and deliver SIGCHLD to the parent.
pub fn exit(pid: u32, code: i32) {
    let waker = {
        let mut procs = PROCS.lock();
        let Some(p) = procs.iter_mut().find(|p| p.pid == pid) else { return };
        p.state = ProcState::Zombie { code };
        let w = p.wait_waker.take();
        // Set SIGCHLD pending on parent.
        let ppid = p.ppid;
        if let Some(parent) = procs.iter_mut().find(|p| p.pid == ppid) {
            parent.pending |= 1 << (SIGCHLD - 1);
        }
        w
    };
    if let Some(tid) = waker {
        crate::sched::wake(tid);
    }
}

/// Block until `child_pid` becomes a zombie; return its exit code.
///
/// Registers the calling task as the waiter and blocks via the scheduler.
pub fn wait(child_pid: u32) -> i32 {
    loop {
        let tid = crate::sched::current_id();
        {
            let mut procs = PROCS.lock();
            let Some(child) = procs.iter_mut().find(|p| p.pid == child_pid)
                else { return -1 };
            if let ProcState::Zombie { code } = child.state {
                // Reap: remove from table.
                let idx = procs.iter().position(|p| p.pid == child_pid).unwrap();
                procs.remove(idx);
                return code;
            }
            // Register ourselves as waiter and block.
            child.wait_waker = Some(tid);
        }
        crate::sched::block_current();
    }
}

/// Deliver signal `sig` to process `pid`.
///
/// SIGKILL immediately moves the process to Zombie state (code = -1).
/// Other signals set the pending bit; the process must poll `pending_signal`.
pub fn kill(pid: u32, sig: u8) {
    if sig == SIGKILL {
        exit(pid, -1);
        return;
    }
    let mut procs = PROCS.lock();
    if let Some(p) = procs.iter_mut().find(|p| p.pid == pid) {
        if sig >= 1 && sig <= 32 {
            p.pending |= 1 << (sig - 1);
        }
    }
}

/// Check and clear a pending signal for `pid`.  Returns the signal number
/// (1-32) or 0 if no signal is pending.
pub fn poll_signal(pid: u32) -> u8 {
    let mut procs = PROCS.lock();
    let Some(p) = procs.iter_mut().find(|p| p.pid == pid) else { return 0 };
    if p.pending == 0 { return 0; }
    let bit = p.pending.trailing_zeros() as u8;
    p.pending &= !(1 << bit);
    bit + 1
}

/// Return the current state of a process, or None if not found.
pub fn state(pid: u32) -> Option<ProcState> {
    PROCS.lock().iter().find(|p| p.pid == pid).map(|p| p.state)
}

/// Number of live processes.
pub fn count() -> usize {
    PROCS.lock().len()
}

/// Create a child process entry that is a clone of `parent_pid`.
/// Returns the new child PID, or 0 if the parent is not found.
pub fn fork(parent_pid: u32) -> u32 {
    let ppid = {
        let procs = PROCS.lock();
        match procs.iter().find(|p| p.pid == parent_pid) {
            Some(p) => p.pid,
            None    => return 0,
        }
    };
    create(ppid)
}
