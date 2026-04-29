//! TCP loopback streams — M35.
//!
//! Implements connection-oriented byte streams over the loopback interface.
//! Since both endpoints live in the same kernel address space, the "network"
//! is a pair of in-kernel ring buffers — one per direction.  This gives
//! correct TCP semantics (ordered, reliable, stream-oriented) without any
//! real segment serialisation.
//!
//! # Model
//! - `listen(port)` → `ListenId`   — passive open; queues accepted conns.
//! - `connect(dst_port)` → `ConnId` — active open; finds the listener and
//!   creates a `Pair` with two endpoints atomically (simulating 3-way HS).
//! - `accept(listen_id)` → `ConnId` — dequeue the next established conn.
//! - `send(conn, data)` / `recv(conn, buf)` — stream I/O.
//! - `close_conn(conn)` — half-close; EOF signalled to peer on recv.
//!
//! # Wire format (from VFS perspective)
//! read/write on a TcpConn fd go through `vfs::read` / `vfs::write`, which
//! dispatch to `tcp::recv` / `tcp::send`.

use alloc::collections::VecDeque;
use alloc::vec::Vec;
use spin::Mutex;

use super::Port;

// ── IDs ───────────────────────────────────────────────────────────────────

pub type ConnId   = u32;
pub type ListenId = u32;

// ── Limits ────────────────────────────────────────────────────────────────

const MAX_CONNS:     usize = 64;
const MAX_LISTENERS: usize = 16;
const MAX_BACKLOG:   usize = 8;
const STREAM_CAP:    usize = 64 * 1024; // 64 KiB per direction

// ── Pair (shared bidirectional buffers) ───────────────────────────────────

struct Pair {
    id:       u32,
    /// `buf[s]` holds bytes sent by side `s`, to be read by side `1-s`.
    buf:      [VecDeque<u8>; 2],
    /// `closed[s]` is true when side `s` has called close_conn.
    closed:   [bool; 2],
}

static PAIRS:     Mutex<Vec<Pair>>     = Mutex::new(Vec::new());
static NEXT_PAIR: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// ── Connection endpoint ───────────────────────────────────────────────────

pub struct TcpConn {
    pub id:         ConnId,
    pair_id:        u32,
    /// 0 = active (client), 1 = passive (server-side of accepted conn).
    side:           usize,
    pub local_port: Port,
    pub peer_port:  Port,
}

static CONNS:     Mutex<Vec<TcpConn>> = Mutex::new(Vec::new());
static NEXT_CONN: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// Ephemeral port counter for client-side connections.
static EPHEMERAL: core::sync::atomic::AtomicU16 =
    core::sync::atomic::AtomicU16::new(49152);

// ── Listener ─────────────────────────────────────────────────────────────

struct Listener {
    id:      ListenId,
    port:    Port,
    backlog: VecDeque<ConnId>,
}

static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());
static NEXT_LIST: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// ── Public API ────────────────────────────────────────────────────────────

/// Open a TCP listener on `port`.  Returns its ListenId or `None`.
pub fn listen(port: Port) -> Option<ListenId> {
    let mut ls = LISTENERS.lock();
    if ls.len() >= MAX_LISTENERS { return None; }
    if ls.iter().any(|l| l.port == port) { return None; } // port in use
    let id = NEXT_LIST.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    ls.push(Listener { id, port, backlog: VecDeque::new() });
    Some(id)
}

/// Actively connect to `dst_port` on loopback.
///
/// Finds a matching listener, creates a connection pair, and queues the
/// server-side endpoint in the listener's backlog (simulating the three-way
/// handshake completing in zero time on loopback).
///
/// Returns the client-side `ConnId` or `None` if no listener exists or
/// the backlog is full.
pub fn connect(dst_port: Port) -> Option<ConnId> {
    let local_port = EPHEMERAL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);

    // Allocate the pair.
    let pair_id = NEXT_PAIR.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    {
        let mut pairs = PAIRS.lock();
        if pairs.len() >= MAX_CONNS { return None; }
        pairs.push(Pair {
            id:      pair_id,
            buf:     [VecDeque::new(), VecDeque::new()],
            closed:  [false, false],
        });
    }

    // Client endpoint (side = 0).
    let client_id = NEXT_CONN.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    // Server endpoint (side = 1).
    let server_id = NEXT_CONN.fetch_add(1, core::sync::atomic::Ordering::Relaxed);

    {
        let mut conns = CONNS.lock();
        if conns.len() + 2 > MAX_CONNS {
            PAIRS.lock().retain(|p| p.id != pair_id);
            return None;
        }
        conns.push(TcpConn { id: client_id, pair_id, side: 0,
                             local_port, peer_port: dst_port });
        conns.push(TcpConn { id: server_id, pair_id, side: 1,
                             local_port: dst_port, peer_port: local_port });
    }

    // Enqueue server side into the listener's backlog.
    let mut ls = LISTENERS.lock();
    let listener = match ls.iter_mut().find(|l| l.port == dst_port) {
        Some(l) => l,
        None => {
            // No listener — clean up and fail.
            CONNS.lock().retain(|c| c.id != client_id && c.id != server_id);
            PAIRS.lock().retain(|p| p.id != pair_id);
            return None;
        }
    };
    if listener.backlog.len() >= MAX_BACKLOG {
        CONNS.lock().retain(|c| c.id != client_id && c.id != server_id);
        PAIRS.lock().retain(|p| p.id != pair_id);
        return None;
    }
    listener.backlog.push_back(server_id);

    Some(client_id)
}

/// Accept the next pending connection on `listen_id`.
/// Returns the server-side `ConnId` or `None` if the backlog is empty.
pub fn accept(listen_id: ListenId) -> Option<ConnId> {
    LISTENERS.lock()
        .iter_mut()
        .find(|l| l.id == listen_id)?
        .backlog.pop_front()
}

/// Write `data` into the connection's send buffer.
/// Returns bytes accepted (may be less than `data.len()` if buffer full).
pub fn send(conn_id: ConnId, data: &[u8]) -> usize {
    let (pair_id, side) = {
        let conns = CONNS.lock();
        match conns.iter().find(|c| c.id == conn_id) {
            Some(c) => (c.pair_id, c.side),
            None    => return 0,
        }
    };
    let mut pairs = PAIRS.lock();
    let pair = match pairs.iter_mut().find(|p| p.id == pair_id) {
        Some(p) => p,
        None    => return 0,
    };
    if pair.closed[side] { return 0; }
    let space = STREAM_CAP.saturating_sub(pair.buf[side].len());
    let n = data.len().min(space);
    pair.buf[side].extend(data[..n].iter().copied());
    n
}

/// Read from the connection's receive buffer into `buf`.
/// Returns bytes read.  Returns 0 at EOF (peer closed and buffer empty).
pub fn recv(conn_id: ConnId, buf: &mut [u8]) -> usize {
    let (pair_id, side) = {
        let conns = CONNS.lock();
        match conns.iter().find(|c| c.id == conn_id) {
            Some(c) => (c.pair_id, c.side),
            None    => return 0,
        }
    };
    let mut pairs = PAIRS.lock();
    let pair = match pairs.iter_mut().find(|p| p.id == pair_id) {
        Some(p) => p,
        None    => return 0,
    };
    let peer_buf = &mut pair.buf[1 - side];
    let n = buf.len().min(peer_buf.len());
    for (dst, src) in buf[..n].iter_mut().zip(peer_buf.drain(..n)) {
        *dst = src;
    }
    n
}

/// True if the connection has unread bytes in its receive buffer, or the peer
/// has closed (so the next recv will return 0/EOF).
pub fn poll_recv(conn_id: ConnId) -> bool {
    let (pair_id, side) = {
        let conns = CONNS.lock();
        match conns.iter().find(|c| c.id == conn_id) {
            Some(c) => (c.pair_id, c.side),
            None    => return false,
        }
    };
    let pairs = PAIRS.lock();
    match pairs.iter().find(|p| p.id == pair_id) {
        Some(p) => !p.buf[1 - side].is_empty() || p.closed[1 - side],
        None    => false,
    }
}

/// True if the listener has at least one connection ready to accept.
pub fn poll_accept(listen_id: ListenId) -> bool {
    LISTENERS.lock()
        .iter()
        .find(|l| l.id == listen_id)
        .map_or(false, |l| !l.backlog.is_empty())
}

/// Half-close a connection.  The peer will see EOF once it drains the buffer.
pub fn close_conn(conn_id: ConnId) {
    let (pair_id, side) = {
        let mut conns = CONNS.lock();
        let pos = conns.iter().position(|c| c.id == conn_id);
        match pos {
            Some(i) => {
                let c = &conns[i];
                let r = (c.pair_id, c.side);
                conns.remove(i);
                r
            }
            None => return,
        }
    };
    let mut pairs = PAIRS.lock();
    if let Some(p) = pairs.iter_mut().find(|p| p.id == pair_id) {
        p.closed[side] = true;
        // If both sides closed, drop the pair.
        if p.closed[0] && p.closed[1] {
            pairs.retain(|p| p.id != pair_id);
        }
    }
}

/// Close a listener.  Pending backlog connections are abandoned.
pub fn close_listener(listen_id: ListenId) {
    let mut ls = LISTENERS.lock();
    if let Some(pos) = ls.iter().position(|l| l.id == listen_id) {
        let backlog: Vec<ConnId> = ls[pos].backlog.iter().copied().collect();
        ls.remove(pos);
        drop(ls);
        for cid in backlog { close_conn(cid); }
    }
}

/// Number of open connection endpoints.
pub fn conn_count() -> usize { CONNS.lock().len() }

/// Number of open listeners.
pub fn listener_count() -> usize { LISTENERS.lock().len() }
