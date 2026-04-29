//! AXFS — hierarchical in-memory filesystem — M27/M34.
//!
//! # Namespace
//! Files live in a tree of directories.  The root directory (id=0) always
//! exists.  Paths use `/` as separator; a leading `/` is optional.
//!
//! # API
//! ```
//! fs::mkdir(b"/etc")?;
//! let fid = fs::create(b"/etc/hosts", 4096)?;
//! fs::write_at(fid, 0, b"127.0.0.1 localhost\n");
//! let did = fs::lookup_dir(b"/etc")?;
//! for item in fs::list_dir(did) { /* ... */ }
//! fs::unlink(b"/etc/hosts");
//! ```
//!
//! # Syscalls added (M34)
//!   SYS_FS_MKDIR   = 514  fs_mkdir(path_ptr, path_len)
//!   SYS_FS_RMDIR   = 515  fs_rmdir(path_ptr, path_len)
//!   SYS_FS_OPENDIR = 516  fs_opendir(path_ptr, path_len) → fd
//!   SYS_FS_READDIR = 517  fs_readdir(dir_fd, buf_ptr, buf_len) → bytes

use alloc::vec::Vec;
use spin::Mutex;

use crate::vmo::{self, VmoId};

// ── Limits ────────────────────────────────────────────────────────────────

pub const MAX_FILES: usize = 256;
pub const MAX_DIRS:  usize = 64;
pub const MAX_NAME:  usize = 64;

pub type FileId = u32;
pub type DirId  = u32;

/// The root directory always exists; its ID is never stored in the dir table.
pub const ROOT_DIR: DirId = 0;

// ── Directory entry ───────────────────────────────────────────────────────

struct Dir {
    id:     DirId,
    parent: DirId,
    name:   [u8; MAX_NAME],
    nlen:   usize,
}

// ── File entry ────────────────────────────────────────────────────────────

struct FsEntry {
    id:     FileId,
    parent: DirId,
    name:   [u8; MAX_NAME],
    nlen:   usize,
    vmo:    VmoId,
    size:   usize,
}

// ── Global tables ─────────────────────────────────────────────────────────

static DIRS:     Mutex<Vec<Dir>>     = Mutex::new(Vec::new());
static TABLE:    Mutex<Vec<FsEntry>> = Mutex::new(Vec::new());
static NEXT_DIR: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);
static NEXT_ID:  core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// ── Path resolution ───────────────────────────────────────────────────────

/// Split a path into components, stripping empty segments and a leading `/`.
fn components(path: &[u8]) -> impl Iterator<Item = &[u8]> {
    let path = if path.starts_with(b"/") { &path[1..] } else { path };
    path.split(|&b| b == b'/').filter(|c| !c.is_empty())
}

/// Find the DirId of the parent of `name_in_dir`, walking from ROOT_DIR.
/// Returns `(parent_dir, leaf_segment)` or None if an intermediate component
/// is not found.
fn resolve_parent<'a>(path: &'a [u8]) -> Option<(DirId, &'a [u8])> {
    let comps: Vec<&[u8]> = components(path).collect();
    let (leaf, parents) = comps.split_last()?;
    let mut cur = ROOT_DIR;
    let dirs = DIRS.lock();
    for &seg in parents {
        if seg == b"." { continue; }
        if seg == b".." {
            cur = dirs.iter().find(|d| d.id == cur).map_or(ROOT_DIR, |d| d.parent);
            continue;
        }
        cur = dirs.iter().find(|d| d.parent == cur && &d.name[..d.nlen] == seg)?.id;
    }
    drop(dirs);
    Some((cur, leaf))
}

/// Resolve a full directory path to its DirId.
fn resolve_dir(path: &[u8]) -> Option<DirId> {
    if path == b"/" || path.is_empty() { return Some(ROOT_DIR); }
    let (parent, leaf) = resolve_parent(path)?;
    if leaf == b"." { return Some(parent); }
    if leaf == b".." {
        let dirs = DIRS.lock();
        return Some(dirs.iter().find(|d| d.id == parent).map_or(ROOT_DIR, |d| d.parent));
    }
    let dirs = DIRS.lock();
    dirs.iter()
        .find(|d| d.parent == parent && &d.name[..d.nlen] == leaf)
        .map(|d| d.id)
}

// ── Directory operations ──────────────────────────────────────────────────

/// Create a directory at `path`.  All ancestor directories must already exist.
/// Returns the new `DirId`, or `None` on error.
pub fn mkdir(path: &[u8]) -> Option<DirId> {
    let (parent, leaf) = resolve_parent(path)?;
    if leaf.is_empty() || leaf.len() > MAX_NAME { return None; }
    let mut dirs = DIRS.lock();
    if dirs.len() >= MAX_DIRS { return None; }
    // Disallow duplicate names in the same parent.
    if dirs.iter().any(|d| d.parent == parent && &d.name[..d.nlen] == leaf) {
        return None;
    }
    let id = NEXT_DIR.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let mut entry = Dir { id, parent, name: [0u8; MAX_NAME], nlen: leaf.len() };
    entry.name[..leaf.len()].copy_from_slice(leaf);
    dirs.push(entry);
    Some(id)
}

/// Remove an empty directory at `path`.  Returns `false` if not found or non-empty.
pub fn rmdir(path: &[u8]) -> bool {
    let did = match resolve_dir(path) {
        Some(d) if d != ROOT_DIR => d,
        _ => return false,
    };
    // Non-empty check: any child file or child dir?
    {
        let dirs  = DIRS.lock();
        let files = TABLE.lock();
        if dirs.iter().any(|d| d.parent == did) { return false; }
        if files.iter().any(|f| f.parent == did) { return false; }
    }
    DIRS.lock().retain(|d| d.id != did);
    true
}

/// Resolve a path to its DirId.  Returns `None` if not found.
pub fn lookup_dir(path: &[u8]) -> Option<DirId> {
    resolve_dir(path)
}

// ── Directory item (for readdir) ──────────────────────────────────────────

pub struct DirItem {
    pub name:   [u8; MAX_NAME],
    pub nlen:   usize,
    pub is_dir: bool,
    pub id:     u32,
}

/// List all entries (files and subdirectories) directly inside `dir`.
pub fn list_dir(dir: DirId) -> Vec<DirItem> {
    let mut items: Vec<DirItem> = Vec::new();
    {
        let dirs = DIRS.lock();
        for d in dirs.iter().filter(|d| d.parent == dir) {
            let mut item = DirItem {
                name: [0u8; MAX_NAME], nlen: d.nlen, is_dir: true, id: d.id,
            };
            item.name[..d.nlen].copy_from_slice(&d.name[..d.nlen]);
            items.push(item);
        }
    }
    {
        let files = TABLE.lock();
        for f in files.iter().filter(|f| f.parent == dir) {
            let mut item = DirItem {
                name: [0u8; MAX_NAME], nlen: f.nlen, is_dir: false, id: f.id,
            };
            item.name[..f.nlen].copy_from_slice(&f.name[..f.nlen]);
            items.push(item);
        }
    }
    items
}

// ── File operations ───────────────────────────────────────────────────────

/// Create a new file at `path` with `capacity` bytes of VMO backing.
/// Parent directory must exist.  Returns the FileId or `None` on error.
pub fn create(path: &[u8], capacity: usize) -> Option<FileId> {
    let (parent, leaf) = resolve_parent(path)?;
    if leaf.is_empty() || leaf.len() > MAX_NAME { return None; }
    let mut table = TABLE.lock();
    if table.len() >= MAX_FILES { return None; }
    if table.iter().any(|e| e.parent == parent && &e.name[..e.nlen] == leaf) {
        return None;
    }
    let vmo = vmo::create(capacity)?;
    let id  = NEXT_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let mut entry = FsEntry {
        id, parent, name: [0u8; MAX_NAME], nlen: leaf.len(), vmo, size: 0,
    };
    entry.name[..leaf.len()].copy_from_slice(leaf);
    table.push(entry);
    Some(id)
}

/// Look up a file by path.  Returns its FileId or `None`.
pub fn lookup(path: &[u8]) -> Option<FileId> {
    let (parent, leaf) = resolve_parent(path)?;
    let table = TABLE.lock();
    table.iter()
        .find(|e| e.parent == parent && &e.name[..e.nlen] == leaf)
        .map(|e| e.id)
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
    let n = buf.len().min(size - off);
    vmo::read(vmo_id, off, &mut buf[..n])
}

/// Logical size (EOF) of file `id`.
pub fn file_size(id: FileId) -> Option<usize> {
    TABLE.lock().iter().find(|e| e.id == id).map(|e| e.size)
}

/// Delete a file by path.  Returns `true` if found and removed.
pub fn unlink(path: &[u8]) -> bool {
    let Ok((parent, leaf)) = resolve_parent(path).ok_or(()) else { return false };
    let mut table = TABLE.lock();
    let pos = table.iter().position(|e| {
        e.parent == parent && &e.name[..e.nlen] == leaf
    });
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
pub fn truncate(id: FileId, len: usize) -> bool {
    let mut table = TABLE.lock();
    let Some(e) = table.iter_mut().find(|e| e.id == id) else { return false };
    let capacity = vmo::capacity(e.vmo);
    if len > capacity { return false; }
    e.size = len;
    true
}

/// Number of live files.
pub fn count() -> usize {
    TABLE.lock().len()
}

/// Number of live directories (not counting root).
pub fn dir_count() -> usize {
    DIRS.lock().len()
}
