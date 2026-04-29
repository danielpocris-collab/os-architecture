//! Virtual File System — M12.
//!
//! Minimal VFS layer: file descriptor table + pluggable file kinds.
//!
//! Supported file kinds (M12):
//!   • Uart  — wraps COM1 UART (write-only; fd 1/2 = stdout/stderr)
//!   • Chan  — wraps an IPC channel (read/write)
//!
//! File descriptor 0 (stdin) returns EOF on read in M12.
//! The fd table is global (kernel-wide) for now; per-process tables come
//! with a proper process struct in a later milestone.

use spin::Mutex;
use crate::ipc::{self, ChanId, Message};

// ── File kind ─────────────────────────────────────────────────────────────

enum FileKind {
    Uart,
    Chan(ChanId),
}

struct File {
    kind:   FileKind,
    #[allow(dead_code)]
    refcnt: u32,
}

// ── Global fd table ───────────────────────────────────────────────────────

const MAX_FDS: usize = 64;

struct FdTable([Option<File>; MAX_FDS]);

// Manually implement Default because File is not Copy.
impl FdTable {
    const fn empty() -> Self {
        // SAFETY: Option<File> with discriminant None is all-zero bytes.
        // We initialise every slot manually below.
        unsafe {
            let t: FdTable = core::mem::MaybeUninit::zeroed().assume_init();
            // MaybeUninit::zeroed gives us None for every Option<File>.
            t
        }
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

// ── Public API ────────────────────────────────────────────────────────────

/// Open the UART as a write-only file.  Returns the new file descriptor.
pub fn open_uart() -> i32 {
    let mut t = FD_TABLE.lock();
    match alloc_fd(&mut t, FileKind::Uart) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Open an IPC channel as a file.  Returns the new fd or -1.
pub fn open_chan(id: ChanId) -> i32 {
    let mut t = FD_TABLE.lock();
    match alloc_fd(&mut t, FileKind::Chan(id)) {
        Some(fd) => fd as i32,
        None     => -1,
    }
}

/// Write `buf` to `fd`.  Returns bytes written, or negative errno.
pub fn write(fd: u32, buf: &[u8]) -> isize {
    let kind = {
        let t = FD_TABLE.lock();
        if fd as usize >= MAX_FDS { return -9; } // EBADF
        match t.0[fd as usize].as_ref() {
            None    => return -9,
            Some(f) => match f.kind {
                FileKind::Uart      => 0u8,  // sentinel: uart
                FileKind::Chan(id)  => { let _ = id; 1u8 } // sentinel: chan
            }
        }
    };

    // Re-lock to get the channel id if needed — avoids holding lock across I/O.
    match kind {
        0 => {
            // UART
            if let Ok(s) = core::str::from_utf8(buf) {
                crate::drivers::uart::write_str(s);
            }
            buf.len() as isize
        }
        _ => {
            // IPC channel
            let chan_id = {
                let t = FD_TABLE.lock();
                match t.0[fd as usize].as_ref() {
                    Some(f) => match f.kind { FileKind::Chan(id) => id, _ => return -9 }
                    None => return -9,
                }
            };
            // Pack bytes into 64-byte messages.
            let mut sent = 0usize;
            for chunk in buf.chunks(64) {
                let mut msg = Message::ZERO;
                msg.data[..chunk.len()].copy_from_slice(chunk);
                if !ipc::send(chan_id, msg) { return sent as isize; }
                sent += chunk.len();
            }
            sent as isize
        }
    }
}

/// Read up to `buf.len()` bytes from `fd`.  Returns bytes read, or negative.
pub fn read(fd: u32, buf: &mut [u8]) -> isize {
    let t = FD_TABLE.lock();
    if fd as usize >= MAX_FDS { return -9; }
    let chan_id = match t.0[fd as usize].as_ref() {
        None    => return -9,
        Some(f) => match f.kind {
            FileKind::Uart     => return 0, // stdin/UART: no input in M12
            FileKind::Chan(id) => id,
        }
    };
    drop(t);

    let msg = match ipc::recv(chan_id) {
        Some(m) => m,
        None    => return -9,
    };
    let n = buf.len().min(64);
    buf[..n].copy_from_slice(&msg.data[..n]);
    n as isize
}

/// Close a file descriptor.
pub fn close(fd: u32) {
    let mut t = FD_TABLE.lock();
    if fd as usize >= MAX_FDS { return; }
    t.0[fd as usize] = None;
}
