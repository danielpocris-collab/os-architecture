//! epoll — event-driven I/O readiness notification — M22.
//!
//! # Design
//! - `EpollInstance` holds a list of watched (fd, mask) pairs.
//! - `epoll_wait` polls each watched fd for readiness; if none is ready
//!   it yields once and retries, up to a deadline derived from `timeout_ns`.
//! - Readiness is defined per file kind:
//!   - UART/PipeWrite: always writable.
//!   - Chan/PipeRead: readable when the channel ring buffer is non-empty.
//! - A global table maps epoll-fds (u32) → EpollInstance.
//!
//! # Events (Linux-compatible bit flags)
//!   EPOLLIN  = 0x001  — data available for reading
//!   EPOLLOUT = 0x004  — space available for writing
//!
//! # Syscall numbers (added to dispatch table)
//!   SYS_EPOLL_CREATE = 213   epoll_create() → epfd
//!   SYS_EPOLL_CTL    = 233   epoll_ctl(epfd, op, fd, events)
//!   SYS_EPOLL_WAIT   = 232   epoll_wait(epfd, evbuf_ptr, max, timeout_ns)
//!
//! # epoll_ctl ops
//!   EPOLL_CTL_ADD = 1
//!   EPOLL_CTL_MOD = 2
//!   EPOLL_CTL_DEL = 3

use alloc::vec::Vec;
use spin::Mutex;

// ── Event flags ───────────────────────────────────────────────────────────

pub const EPOLLIN:  u32 = 0x001;
pub const EPOLLOUT: u32 = 0x004;

// ── epoll_ctl ops ─────────────────────────────────────────────────────────

pub const EPOLL_CTL_ADD: u32 = 1;
pub const EPOLL_CTL_MOD: u32 = 2;
pub const EPOLL_CTL_DEL: u32 = 3;

// ── Watched fd entry ──────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct Interest {
    fd:     u32,
    events: u32, // requested event mask
    data:   u64, // opaque user data (returned in ready events)
}

// ── EpollInstance ─────────────────────────────────────────────────────────

struct EpollInstance {
    id:        u32,
    interests: Vec<Interest>,
}

impl EpollInstance {
    fn new(id: u32) -> Self {
        Self { id, interests: Vec::new() }
    }

    fn ctl(&mut self, op: u32, fd: u32, events: u32, data: u64) -> bool {
        match op {
            EPOLL_CTL_ADD => {
                if self.interests.iter().any(|i| i.fd == fd) { return false; }
                self.interests.push(Interest { fd, events, data });
                true
            }
            EPOLL_CTL_MOD => {
                if let Some(i) = self.interests.iter_mut().find(|i| i.fd == fd) {
                    i.events = events;
                    i.data   = data;
                    true
                } else {
                    false
                }
            }
            EPOLL_CTL_DEL => {
                let before = self.interests.len();
                self.interests.retain(|i| i.fd != fd);
                self.interests.len() < before
            }
            _ => false,
        }
    }
}

// ── Global instance table ─────────────────────────────────────────────────

static INSTANCES: Mutex<Vec<EpollInstance>> = Mutex::new(Vec::new());
static NEXT_EPFD: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1000); // epfds start at 1000

// ── Readiness check ───────────────────────────────────────────────────────

/// Return the current ready event mask for `fd` (EPOLLIN / EPOLLOUT bits).
/// Used by both epoll and `sys_poll`.
pub fn fd_ready(fd: u32) -> u32 {
    match crate::vfs::get_kind(fd) {
        None => 0,
        Some(kind) => {
            use crate::vfs::FileKind;
            match kind {
                FileKind::Uart | FileKind::PipeWrite(_) => EPOLLOUT,
                FileKind::Chan(id) | FileKind::PipeRead(id) => {
                    if crate::ipc::poll_readable(id) { EPOLLIN } else { 0 }
                }
                // AXFS files and directories are always ready (no blocking I/O).
                FileKind::Axfs(_) | FileKind::Dir(_) => EPOLLIN | EPOLLOUT,
                FileKind::TcpConn(id) => {
                    if crate::net::tcp::poll_recv(id) { EPOLLIN } else { 0 }
                }
                FileKind::TcpListener(id) => {
                    if crate::net::tcp::poll_accept(id) { EPOLLIN } else { 0 }
                }
                FileKind::EventFd(id) => {
                    let r = if crate::eventfd::poll_readable(id) { EPOLLIN } else { 0 };
                    r | EPOLLOUT
                }
            }
        }
    }
}

// ── Public API ────────────────────────────────────────────────────────────

/// Allocate a new epoll instance; returns its epfd.
pub fn create() -> u32 {
    let id = NEXT_EPFD.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    INSTANCES.lock().push(EpollInstance::new(id));
    id
}

/// Add/modify/delete a watched fd.  Returns true on success.
pub fn ctl(epfd: u32, op: u32, fd: u32, events: u32, data: u64) -> bool {
    let mut table = INSTANCES.lock();
    if let Some(ep) = table.iter_mut().find(|ep| ep.id == epfd) {
        ep.ctl(op, fd, events, data)
    } else {
        false
    }
}

/// Ready event written into user-supplied buffer.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct EpollEvent {
    pub events: u32,
    pub data:   u64,
}

/// Poll for ready events.  Writes up to `max` events into `out`.
/// Spins/yields until at least one event fires or `timeout_ns` elapses.
/// `timeout_ns == u64::MAX` means block indefinitely.
/// Returns the number of events written.
pub fn wait(epfd: u32, out: &mut [EpollEvent], timeout_ns: u64) -> usize {
    let deadline = if timeout_ns == u64::MAX {
        u64::MAX
    } else {
        crate::time::uptime_ns().saturating_add(timeout_ns)
    };

    loop {
        let mut n = 0usize;
        {
            let table = INSTANCES.lock();
            if let Some(ep) = table.iter().find(|ep| ep.id == epfd) {
                for interest in &ep.interests {
                    if n >= out.len() { break; }
                    let ready = fd_ready(interest.fd) & interest.events;
                    if ready != 0 {
                        out[n] = EpollEvent { events: ready, data: interest.data };
                        n += 1;
                    }
                }
            }
        }

        if n > 0 { return n; }

        // Check deadline.
        let now = crate::time::uptime_ns();
        if timeout_ns == 0 || now >= deadline { return 0; }

        crate::sched::yield_now();
    }
}

/// Close an epoll instance.
pub fn close(epfd: u32) {
    let mut table = INSTANCES.lock();
    table.retain(|ep| ep.id != epfd);
}
