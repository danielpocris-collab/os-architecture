//! AXFS — simple in-memory flat filesystem — M27.
//!
//! Provides named file storage backed by VMOs.  Files live in a single
//! flat namespace (no directories).  The VFS layer is extended with a new
//! `FileKind::Fs(FileId)` variant for open file handles.
//!
//! # API
//! ```
//! let fid = fs::create("hello.txt", 4096)?;   // allocate file
//! fs::write_at(fid, 0, b"hello world");        // write data
//! let mut buf = [0u8; 11];
//! fs::read_at(fid, 0, &mut buf);               // read back
//! fs::unlink("hello.txt");                     // delete
//! ```
//!
//! # Design
//! - Each file is backed by a VMO (for reuse of the page-management code).
//! - Max `MAX_FILES` files, max `MAX_NAME` bytes per name.
//! - The table is protected by a single spin::Mutex.
//! - File IDs (u32) are stable handles into the table.
//!
//! # Syscalls added
//!   SYS_FS_OPEN   = 511  fs_open(name_ptr, name_len, flags) → fd
//!   SYS_FS_CLOSE  = 512  close via regular SYS_CLOSE
//!   SYS_FS_UNLINK = 513  fs_unlink(name_ptr, name_len)

use alloc::vec::Vec;
use spin::Mutex;

use crate::vmo::{self, VmoId};

// ── File entry ────────────────────────────────────────────────────────────

pub const MAX_FILES: usize = 64;
pub const MAX_NAME:  usize = 64;

pub type FileId = u32;

struct FsEntry {
    id:    FileId,
    name:  [u8; MAX_NAME],
    nlen:  usize,
    vmo:   VmoId,
    size:  usize,  // bytes written (logical EOF)
}

// ── Global table ──────────────────────────────────────────────────────────

static TABLE: Mutex<Vec<FsEntry>> = Mutex::new(Vec::new());
static NEXT_ID: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// ── Private helpers ───────────────────────────────────────────────────────

fn name_eq(entry: &FsEntry, name: &[u8]) -> bool {
    entry.nlen == name.len() && &entry.name[..entry.nlen] == name
}

// ── Public API ────────────────────────────────────────────────────────────

/// Create a new file of `capacity` bytes.  Returns the FileId.
/// Returns `None` if the name already exists or the table is full.
pub fn create(name: &[u8], capacity: usize) -> Option<FileId> {
    if name.is_empty() || name.len() > MAX_NAME { return None; }
    let mut table = TABLE.lock();
    if table.len() >= MAX_FILES { return None; }
    if table.iter().any(|e| name_eq(e, name)) { return None; }

    let vmo = vmo::create(capacity)?;
    let id  = NEXT_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);

    let mut entry = FsEntry {
        id,
        name:  [0u8; MAX_NAME],
        nlen:  name.len(),
        vmo,
        size:  0,
    };
    entry.name[..name.len()].copy_from_slice(name);
    table.push(entry);
    Some(id)
}

/// Look up a file by name.  Returns its FileId or `None`.
pub fn lookup(name: &[u8]) -> Option<FileId> {
    let table = TABLE.lock();
    table.iter().find(|e| name_eq(e, name)).map(|e| e.id)
}

/// Write `data` at byte offset `off` into file `id`.
/// Returns bytes written, or 0 on error.
pub fn write_at(id: FileId, off: usize, data: &[u8]) -> usize {
    let vmo_id = {
        let mut table = TABLE.lock();
        let e = match table.iter_mut().find(|e| e.id == id) {
            Some(e) => e,
            None    => return 0,
        };
        let end = off + data.len();
        if end > e.size { e.size = end; }
        e.vmo
    };
    vmo::write(vmo_id, off, data)
}

/// Read from file `id` at byte offset `off` into `buf`.
/// Returns bytes read (capped at logical EOF), or 0 on error.
pub fn read_at(id: FileId, off: usize, buf: &mut [u8]) -> usize {
    let (vmo_id, size) = {
        let table = TABLE.lock();
        match table.iter().find(|e| e.id == id) {
            Some(e) => (e.vmo, e.size),
            None    => return 0,
        }
    };
    if off >= size { return 0; }
    let len = buf.len().min(size - off);
    vmo::read(vmo_id, off, &mut buf[..len])
}

/// Logical size (EOF) of file `id`.
pub fn file_size(id: FileId) -> Option<usize> {
    let table = TABLE.lock();
    table.iter().find(|e| e.id == id).map(|e| e.size)
}

/// Delete a file by name.  Returns `true` if found and removed.
pub fn unlink(name: &[u8]) -> bool {
    let mut table = TABLE.lock();
    let pos = table.iter().position(|e| name_eq(e, name));
    if let Some(i) = pos {
        let vmo = table[i].vmo;
        table.remove(i);
        vmo::release(vmo);
        true
    } else {
        false
    }
}

/// Resize file `id` to exactly `len` bytes.
///
/// - Shrink: moves the logical EOF down; data beyond `len` becomes unreachable.
/// - Grow: advances EOF up to `len`; the VMO backing store was zero-initialised
///   at creation so the extended region already reads as zero.
///
/// Returns `false` if the file does not exist or `len` exceeds the VMO capacity.
pub fn truncate(id: FileId, len: usize) -> bool {
    let mut table = TABLE.lock();
    let Some(e) = table.iter_mut().find(|e| e.id == id) else { return false };
    // Check against the VMO capacity (file was created with a fixed capacity).
    let capacity = vmo::capacity(e.vmo);
    if len > capacity { return false; }
    e.size = len;
    true
}

/// Number of live files.
pub fn count() -> usize {
    TABLE.lock().len()
}
