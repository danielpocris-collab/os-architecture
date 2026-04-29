//! Virtual File System — M12/M17/M32.
//!
//! Supported file kinds:
//!   Uart            — COM1 UART (write-only; fds 1/2 = stdout/stderr)
//!   Chan(ChanId)    — IPC channel (read/write)
//!   PipeRead(id)    — read end of a pipe  (M17)
//!   PipeWrite(id)   — write end of a pipe (M17)
//!   Axfs(FileId)    — AXFS named file (read/write with seek)  (M32)

use spin::Mutex;
use crate::ipc::{self, ChanId, Message};

// ── File kind ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
pub enum FileKind {
    Uart,
    Chan(ChanId),
    PipeRead(ChanId),
    PipeWrite(ChanId),
    /// An open AXFS file.  `offset` lives in `File` (not here, since FileKind is Copy).
    Axfs(crate::fs::FileId),
    /// An open AXFS directory.  `offset` is the readdir cursor (item index).
    Dir(crate::fs::DirId),
    /// An established TCP connection endpoint.
    TcpConn(crate::net::tcp::ConnId),
    /// A TCP listener (passive open).
    TcpListener(crate::net::tcp::ListenId),
    /// An eventfd counter.
    EventFd(crate::eventfd::EventFdId),
}

struct File {
    kind:   FileKind,
    /// Sequential read/write position; only meaningful for `FileKind::Axfs`.
    offset: usize,
    #[allow(dead_code)]
    refcnt: u32,
}

// ── Global fd table ───────────────────────────────────────────────────────

const MAX_FDS: usize = 64;

struct FdTable([Option<File>; MAX_FDS]);

impl FdTable {
    const fn empty() -> Self {
        unsafe { core::mem::MaybeUninit::zeroed().assume_init() }
    }
}

static FD_TABLE: Mutex<FdTable> = Mutex::new(FdTable::empty());

// ── Internal helpers ──────────────────────────────────────────────────────

fn alloc_fd(table: &mut FdTable, kind: FileKind) -> Option<u32> {
    for (i, slot) in table.0.iter_mut().enumerate() {
        if slot.is_none() {
            *slot = Some(File { kind, offset: 0, refcnt: 1 });
            return Some(i as u32);
        }
    }
    None
}

/// Execute `f` with mutable access to the `File` at `fd`.
fn with_fd<R, F: FnOnce(&mut File) -> R>(fd: u32, f: F) -> Option<R> {
    let mut t = FD_TABLE.lock();
    if fd as usize >= MAX_FDS { return None; }
    t.0[fd as usize].as_mut().map(f)
}

pub fn get_kind(fd: u32) -> Option<FileKind> {
    let t = FD_TABLE.lock();
    if fd as usize >= MAX_FDS { return None; }
    t.0[fd as usize].as_ref().map(|f| f.kind)
}

// ── Public API ────────────────────────────────────────────────────────────

/// Open the UART as a write-only file.  Returns the new fd or -1.
pub fn open_uart() -> i32 {
    match alloc_fd(&mut FD_TABLE.lock(), FileKind::Uart) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Open an IPC channel as a bidirectional file.  Returns the new fd or -1.
pub fn open_chan(id: ChanId) -> i32 {
    match alloc_fd(&mut FD_TABLE.lock(), FileKind::Chan(id)) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Open an fd for an established TCP connection.
pub fn open_tcp_conn(id: crate::net::tcp::ConnId) -> i32 {
    match alloc_fd(&mut FD_TABLE.lock(), FileKind::TcpConn(id)) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Open an fd for an eventfd.
pub fn open_eventfd(id: crate::eventfd::EventFdId) -> i32 {
    match alloc_fd(&mut FD_TABLE.lock(), FileKind::EventFd(id)) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Open an fd for a TCP listener.
pub fn open_tcp_listener(id: crate::net::tcp::ListenId) -> i32 {
    match alloc_fd(&mut FD_TABLE.lock(), FileKind::TcpListener(id)) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Open an AXFS directory by its `DirId`.  Returns the new fd or -1.
pub fn open_dir(id: crate::fs::DirId) -> i32 {
    match alloc_fd(&mut FD_TABLE.lock(), FileKind::Dir(id)) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Open an AXFS file by its `FileId`.  Returns the new fd or -1.
pub fn open_axfs(id: crate::fs::FileId) -> i32 {
    match alloc_fd(&mut FD_TABLE.lock(), FileKind::Axfs(id)) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Create a pipe.  Writes `(read_fd, write_fd)` and returns `true` on success.
///
/// The two fds share a single IPC channel: PipeWrite sends, PipeRead recvs.
pub fn pipe(read_fd: &mut u32, write_fd: &mut u32) -> bool {
    let chan = match ipc::create() {
        Some(c) => c,
        None    => return false,
    };
    let mut t = FD_TABLE.lock();
    let rfd = match alloc_fd(&mut t, FileKind::PipeRead(chan)) {
        Some(f) => f,
        None    => { drop(t); ipc::destroy(chan); return false; }
    };
    let wfd = match alloc_fd(&mut t, FileKind::PipeWrite(chan)) {
        Some(f) => f,
        None    => {
            t.0[rfd as usize] = None;
            drop(t);
            ipc::destroy(chan);
            return false;
        }
    };
    *read_fd  = rfd;
    *write_fd = wfd;
    true
}

/// Write `buf` to `fd`.  Returns bytes written, or negative errno.
pub fn write(fd: u32, buf: &[u8]) -> isize {
    with_fd(fd, |file| match file.kind {
        FileKind::Uart => {
            if let Ok(s) = core::str::from_utf8(buf) {
                crate::drivers::uart::write_str(s);
            }
            buf.len() as isize
        }
        FileKind::Chan(id) | FileKind::PipeWrite(id) => {
            let mut sent = 0usize;
            for chunk in buf.chunks(64) {
                let mut msg = Message::ZERO;
                msg.data[..chunk.len()].copy_from_slice(chunk);
                if !ipc::send(id, msg) { return sent as isize; }
                sent += chunk.len();
            }
            sent as isize
        }
        FileKind::PipeRead(_) => -9, // EBADF: can't write to read end
        FileKind::Axfs(id) => {
            let n = crate::fs::write_at(id, file.offset, buf);
            file.offset += n;
            n as isize
        }
        FileKind::Dir(_)         => -9, // EISDIR
        FileKind::TcpListener(_) => -9, // can't write to listener
        FileKind::TcpConn(id) => {
            crate::net::tcp::send(id, buf) as isize
        }
        FileKind::EventFd(id) => {
            if buf.len() < 8 { return -22; } // EINVAL
            let val = u64::from_ne_bytes(buf[..8].try_into().unwrap());
            if crate::eventfd::write(id, val) { 8 } else { -22 }
        }
    }).unwrap_or(-9)
}

/// Read up to `buf.len()` bytes from `fd`.  Returns bytes read, or negative.
pub fn read(fd: u32, buf: &mut [u8]) -> isize {
    with_fd(fd, |file| match file.kind {
        FileKind::Uart => 0, // no stdin
        FileKind::PipeWrite(_) => -9,
        FileKind::Chan(id) | FileKind::PipeRead(id) => {
            let msg = match ipc::recv(id) {
                Some(m) => m,
                None    => return -9,
            };
            let n = buf.len().min(64);
            buf[..n].copy_from_slice(&msg.data[..n]);
            n as isize
        }
        FileKind::Axfs(id) => {
            let n = crate::fs::read_at(id, file.offset, buf);
            file.offset += n;
            n as isize
        }
        // Reading a Dir fd serialises entries: [is_dir:u8][nlen:u8][name…]
        // offset tracks bytes already consumed from the serialised stream.
        FileKind::TcpListener(_) => 0, // accept via syscall, not read
        FileKind::TcpConn(id) => {
            let n = crate::net::tcp::recv(id, buf);
            n as isize
        }
        FileKind::EventFd(id) => {
            if buf.len() < 8 { return -22; } // EINVAL
            let val = crate::eventfd::read(id);
            buf[..8].copy_from_slice(&val.to_ne_bytes());
            8
        }
        FileKind::Dir(did) => {
            let items = crate::fs::list_dir(did);
            // Serialise all items into a temporary buffer.
            let mut serial: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
            for item in &items {
                serial.push(if item.is_dir { b'd' } else { b'f' });
                serial.push(item.nlen as u8);
                serial.extend_from_slice(&item.name[..item.nlen]);
            }
            serial.push(0); // terminating zero-length record
            let start = file.offset.min(serial.len());
            let available = &serial[start..];
            let n = buf.len().min(available.len());
            buf[..n].copy_from_slice(&available[..n]);
            file.offset += n;
            n as isize
        }
    }).unwrap_or(-9)
}

/// Try to read without blocking.  Returns `None` if the pipe/channel is empty.
pub fn try_read(fd: u32, buf: &mut [u8]) -> Option<usize> {
    with_fd(fd, |file| match file.kind {
        FileKind::Chan(id) | FileKind::PipeRead(id) => {
            let msg = ipc::try_recv(id)?;
            let n = buf.len().min(64);
            buf[..n].copy_from_slice(&msg.data[..n]);
            Some(n)
        }
        FileKind::Axfs(id) => {
            let n = crate::fs::read_at(id, file.offset, buf);
            if n == 0 { return None; }
            file.offset += n;
            Some(n)
        }
        FileKind::TcpConn(id) => {
            let n = crate::net::tcp::recv(id, buf);
            if n == 0 { None } else { Some(n) }
        }
        _ => None, // Uart, Chan, PipeWrite, Dir, TcpListener
    }).flatten()
}

/// `whence` values for `seek`.
pub const SEEK_SET: u32 = 0; // offset from file start
pub const SEEK_CUR: u32 = 1; // offset relative to current position
pub const SEEK_END: u32 = 2; // offset relative to EOF

/// Reposition the read/write offset of an AXFS fd.
///
/// Returns the new absolute offset, or `None` on error (non-Axfs fd, bad whence,
/// or resulting offset would be negative).
pub fn seek(fd: u32, offset: i64, whence: u32) -> Option<u64> {
    with_fd(fd, |file| {
        let FileKind::Axfs(id) = file.kind else { return None }; // Dir not seekable
        let eof = crate::fs::file_size(id).unwrap_or(0) as i64;
        let base: i64 = match whence {
            SEEK_SET => 0,
            SEEK_CUR => file.offset as i64,
            SEEK_END => eof,
            _        => return None,
        };
        let new_off = base.checked_add(offset)?;
        if new_off < 0 { return None; }
        file.offset = new_off as usize;
        Some(new_off as u64)
    }).flatten()
}

/// Duplicate `fd`, returning a new fd pointing to the same file kind.
pub fn dup(fd: u32) -> i32 {
    let mut t = FD_TABLE.lock();
    if fd as usize >= MAX_FDS { return -9; }
    let kind = match t.0[fd as usize].as_ref() {
        Some(f) => f.kind,
        None    => return -9,
    };
    alloc_fd(&mut t, kind).map(|n| n as i32).unwrap_or(-9)
}

/// `dup2`: install a copy of `oldfd` at exactly `newfd`, closing `newfd` first.
pub fn dup2(oldfd: u32, newfd: u32) -> i32 {
    if oldfd == newfd { return oldfd as i32; }
    let mut t = FD_TABLE.lock();
    if oldfd as usize >= MAX_FDS || newfd as usize >= MAX_FDS { return -9; }
    let kind = match t.0[oldfd as usize].as_ref() {
        Some(f) => f.kind,
        None    => return -9,
    };
    t.0[newfd as usize] = Some(File { kind, offset: 0, refcnt: 1 });
    newfd as i32
}

/// Close a file descriptor, releasing any associated kernel resource.
pub fn close(fd: u32) {
    let mut t = FD_TABLE.lock();
    if fd as usize >= MAX_FDS { return; }
    if let Some(file) = t.0[fd as usize].take() {
        drop(t);
        match file.kind {
            FileKind::TcpConn(id)     => crate::net::tcp::close_conn(id),
            FileKind::TcpListener(id) => crate::net::tcp::close_listener(id),
            FileKind::EventFd(id)     => crate::eventfd::close(id),
            _ => {}
        }
    }
}
