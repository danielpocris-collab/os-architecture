//! Handle table + capability system — M15.
//!
//! Every process owns a `HandleTable` that maps integer `Handle` values to
//! kernel objects.  Handles are unforgeable: user code can only obtain them
//! through syscalls that the kernel explicitly grants.
//!
//! # Kernel object types (M15)
//!   `Chan(ChanId)`   — IPC channel endpoint
//!   `Proc(u32)`      — process reference (for wait/kill)
//!   `Vmo(VirtAddr, usize, Prot)` — virtual memory object (anonymous region)
//!
//! # Global table
//! `PID_TABLES: Mutex<Vec<(pid, HandleTable)>>` — one entry per live process.
//! The kernel uses `pid=0` for the kernel itself.

use alloc::vec::Vec;
use spin::Mutex;

use crate::ipc::ChanId;
use crate::mm::types::{Prot, VirtAddr};
use crate::vmo::VmoId;

// ── Handle ────────────────────────────────────────────────────────────────

/// Opaque per-process handle (index into the process's handle table).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handle(pub u32);

pub const INVALID_HANDLE: Handle = Handle(u32::MAX);

// ── Kernel object ─────────────────────────────────────────────────────────

/// The typed kernel resource a handle refers to.
#[derive(Clone, Debug)]
pub enum KernelObject {
    Chan(ChanId),
    Proc(u32),
    /// Legacy anonymous region (pre-M23 placeholder).
    AnonRegion { base: VirtAddr, len: usize, prot: Prot },
    /// M23: Virtual Memory Object.
    Vmo(VmoId),
}

// ── Per-process handle table ──────────────────────────────────────────────

const MAX_HANDLES: usize = 256;

pub struct HandleTable {
    pub pid:   u32,
    slots:     Vec<Option<KernelObject>>,
}

impl HandleTable {
    fn new(pid: u32) -> Self {
        let mut slots = Vec::with_capacity(MAX_HANDLES);
        for _ in 0..MAX_HANDLES { slots.push(None); }
        Self { pid, slots }
    }

    /// Allocate a slot for `obj` and return its handle.
    pub fn alloc(&mut self, obj: KernelObject) -> Option<Handle> {
        for (i, slot) in self.slots.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(obj);
                return Some(Handle(i as u32));
            }
        }
        None
    }

    /// Look up a handle; returns a clone of the object.
    pub fn get(&self, h: Handle) -> Option<KernelObject> {
        self.slots.get(h.0 as usize)?.clone()
    }

    /// Close (free) a handle slot.
    pub fn close(&mut self, h: Handle) {
        if let Some(slot) = self.slots.get_mut(h.0 as usize) {
            *slot = None;
        }
    }

    /// Number of open handles.
    pub fn len(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }
}

// ── Global registry ───────────────────────────────────────────────────────

static TABLES: Mutex<Vec<HandleTable>> = Mutex::new(Vec::new());

/// Create a handle table for `pid`.  Called when a process is born.
pub fn create_table(pid: u32) {
    TABLES.lock().push(HandleTable::new(pid));
}

/// Destroy the handle table for `pid`.  Called when process exits.
pub fn destroy_table(pid: u32) {
    let mut t = TABLES.lock();
    if let Some(idx) = t.iter().position(|ht| ht.pid == pid) {
        t.remove(idx);
    }
}

/// Allocate a handle in `pid`'s table.
pub fn alloc(pid: u32, obj: KernelObject) -> Option<Handle> {
    TABLES.lock().iter_mut()
        .find(|ht| ht.pid == pid)
        .and_then(|ht| ht.alloc(obj))
}

/// Look up a handle in `pid`'s table.
pub fn get(pid: u32, h: Handle) -> Option<KernelObject> {
    TABLES.lock().iter()
        .find(|ht| ht.pid == pid)
        .and_then(|ht| ht.get(h))
}

/// Close a handle in `pid`'s table.
pub fn close(pid: u32, h: Handle) {
    if let Some(ht) = TABLES.lock().iter_mut().find(|ht| ht.pid == pid) {
        ht.close(h);
    }
}

/// Count open handles for `pid`.
pub fn handle_count(pid: u32) -> usize {
    TABLES.lock().iter()
        .find(|ht| ht.pid == pid)
        .map(|ht| ht.len())
        .unwrap_or(0)
}
