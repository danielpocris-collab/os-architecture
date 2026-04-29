//! Virtual File System — M12/M17.
//!
//! Supported file kinds:
//!   Uart            — COM1 UART (write-only; fds 1/2 = stdout/stderr)
//!   Chan(ChanId)    — IPC channel (read/write)
//!   PipeRead(id)    — read end of a pipe  (M17)
//!   PipeWrite(id)   — write end of a pipe (M17)

use spin::Mutex;
use crate::ipc::{self, ChanId, Message};

// ── File kind ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
pub enum FileKind {
    Uart,
    Chan(ChanId),
    PipeRead(ChanId),
    PipeWrite(ChanId),
}

struct File {
    kind:   FileKind,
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
            *slot = Some(File { kind, refcnt: 1 });
            return Some(i as u32);
        }
    }
    None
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
    let kind = match get_kind(fd) {
        Some(k) => k,
        None    => return -9,
    };
    match kind {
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
    }
}

/// Read up to `buf.len()` bytes from `fd`.  Returns bytes read, or negative.
pub fn read(fd: u32, buf: &mut [u8]) -> isize {
    let kind = match get_kind(fd) {
        Some(k) => k,
        None    => return -9,
    };
    let chan_id = match kind {
        FileKind::Uart          => return 0, // no stdin
        FileKind::Chan(id)
        | FileKind::PipeRead(id) => id,
        FileKind::PipeWrite(_)  => return -9,
    };
    let msg = match ipc::recv(chan_id) {
        Some(m) => m,
        None    => return -9,
    };
    let n = buf.len().min(64);
    buf[..n].copy_from_slice(&msg.data[..n]);
    n as isize
}

/// Try to read without blocking.  Returns `None` if the pipe/channel is empty.
pub fn try_read(fd: u32, buf: &mut [u8]) -> Option<usize> {
    let chan_id = match get_kind(fd)? {
        FileKind::Chan(id) | FileKind::PipeRead(id) => id,
        _ => return None,
    };
    let msg = ipc::try_recv(chan_id)?;
    let n = buf.len().min(64);
    buf[..n].copy_from_slice(&msg.data[..n]);
    Some(n)
}

/// Close a file descriptor.
pub fn close(fd: u32) {
    let mut t = FD_TABLE.lock();
    if fd as usize >= MAX_FDS { return; }
    t.0[fd as usize] = None;
}
