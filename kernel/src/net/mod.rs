//! Minimal network stack — M28/M35.
//!
//! Implements a loopback-only UDP/IP stack in the kernel.  The goal is to
//! establish the data-path types and the socket API so that userspace can
//! exchange datagrams between processes without needing real NIC hardware.
//!
//! # Layers
//!   Socket API   → `UdpSocket` (bind, send_to, recv_from)
//!   Transport    → UDP (ports, checksum omitted for loopback)
//!   Network      → IPv4 (addresses, routing table — loopback only)
//!   Link         → loopback (software ring; no driver needed)
//!
//! # Limits
//!   - IPv4 only; no fragmentation.
//!   - Max datagram payload: `MAX_PAYLOAD` bytes.
//!   - Max open sockets: `MAX_SOCKETS`.
//!   - All addresses are in the loopback subnet 127.0.0.0/8.
//!
//! # Syscalls added
//!   SYS_SOCK_OPEN  = 514  sock_open(proto) → sock_fd
//!   SYS_SOCK_BIND  = 515  sock_bind(sock_fd, port)
//!   SYS_SOCK_SEND  = 516  sock_send(sock_fd, dst_ip, dst_port, buf, len)
//!   SYS_SOCK_RECV  = 517  sock_recv(sock_fd, buf, len) → (src_ip, src_port, len)

pub mod tcp;

use alloc::vec::Vec;
use spin::Mutex;

// ── Network types ─────────────────────────────────────────────────────────

/// IPv4 address.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ipv4Addr(pub [u8; 4]);

impl Ipv4Addr {
    pub const LOOPBACK: Self = Self([127, 0, 0, 1]);
}

/// UDP port.
pub type Port = u16;

// ── Datagram ──────────────────────────────────────────────────────────────

pub const MAX_PAYLOAD: usize = 1472; // MTU 1500 - IP(20) - UDP(8)

#[derive(Clone)]
pub struct Datagram {
    pub src_ip:   Ipv4Addr,
    pub src_port: Port,
    pub dst_ip:   Ipv4Addr,
    pub dst_port: Port,
    pub data:     Vec<u8>,
}

// ── Loopback packet queue ─────────────────────────────────────────────────

const LOOP_CAP: usize = 32;

static LOOP_Q: Mutex<Vec<Datagram>> = Mutex::new(Vec::new());

fn loopback_send(dg: Datagram) -> bool {
    let mut q = LOOP_Q.lock();
    if q.len() >= LOOP_CAP { return false; } // drop oldest
    q.push(dg);
    true
}

fn loopback_recv_for(ip: Ipv4Addr, port: Port) -> Option<Datagram> {
    let mut q = LOOP_Q.lock();
    let pos = q.iter().position(|d| d.dst_ip == ip && d.dst_port == port)?;
    Some(q.remove(pos))
}

// ── Socket ────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Proto {
    Udp,
}

pub type SockId = u32;

struct Socket {
    id:       SockId,
    proto:    Proto,
    local_ip: Ipv4Addr,
    local_port: Option<Port>,
}

const MAX_SOCKETS: usize = 32;

static SOCKETS: Mutex<Vec<Socket>> = Mutex::new(Vec::new());
static NEXT_SOCK: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// ── Public API ────────────────────────────────────────────────────────────

/// Open a new socket of `proto`.  Returns a SockId.
pub fn open(proto: Proto) -> Option<SockId> {
    let mut socks = SOCKETS.lock();
    if socks.len() >= MAX_SOCKETS { return None; }
    let id = NEXT_SOCK.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    socks.push(Socket {
        id,
        proto,
        local_ip:   Ipv4Addr::LOOPBACK,
        local_port: None,
    });
    Some(id)
}

/// Bind a socket to a local port.  Returns false if port already in use.
pub fn bind(sock: SockId, port: Port) -> bool {
    let mut socks = SOCKETS.lock();
    // Check for port conflict.
    if socks.iter().any(|s| s.local_port == Some(port)) { return false; }
    if let Some(s) = socks.iter_mut().find(|s| s.id == sock) {
        s.local_port = Some(port);
        true
    } else {
        false
    }
}

/// Send a datagram.  Only loopback addresses (127.x.x.x) are supported.
pub fn send_to(
    sock:     SockId,
    dst_ip:   Ipv4Addr,
    dst_port: Port,
    data:     &[u8],
) -> bool {
    let len = data.len().min(MAX_PAYLOAD);
    let (src_ip, src_port) = {
        let socks = SOCKETS.lock();
        let s = match socks.iter().find(|s| s.id == sock) {
            Some(s) => s,
            None    => return false,
        };
        (s.local_ip, s.local_port.unwrap_or(0))
    };

    // Only loopback routing for now.
    if dst_ip.0[0] != 127 { return false; }

    let dg = Datagram {
        src_ip,
        src_port,
        dst_ip,
        dst_port,
        data: data[..len].to_vec(),
    };
    loopback_send(dg)
}

/// Receive a datagram into `buf`.  Returns (src_ip, src_port, len) or None.
pub fn recv_from(
    sock:  SockId,
    buf:   &mut [u8],
) -> Option<(Ipv4Addr, Port, usize)> {
    let (ip, port) = {
        let socks = SOCKETS.lock();
        let s = socks.iter().find(|s| s.id == sock)?;
        (s.local_ip, s.local_port?)
    };

    let dg = loopback_recv_for(ip, port)?;
    let len = dg.data.len().min(buf.len());
    buf[..len].copy_from_slice(&dg.data[..len]);
    Some((dg.src_ip, dg.src_port, len))
}

/// Non-blocking poll: true if there is a pending datagram for this socket.
pub fn poll_recv(sock: SockId) -> bool {
    let socks = SOCKETS.lock();
    let s = match socks.iter().find(|s| s.id == sock) {
        Some(s) => s,
        None    => return false,
    };
    let port = match s.local_port {
        Some(p) => p,
        None    => return false,
    };
    let ip = s.local_ip;
    drop(socks);
    LOOP_Q.lock().iter().any(|d| d.dst_ip == ip && d.dst_port == port)
}

/// Close a socket.
pub fn close(sock: SockId) {
    SOCKETS.lock().retain(|s| s.id != sock);
}

/// Number of open sockets.
pub fn socket_count() -> usize {
    SOCKETS.lock().len()
}

/// Number of queued datagrams.
pub fn queue_len() -> usize {
    LOOP_Q.lock().len()
}
