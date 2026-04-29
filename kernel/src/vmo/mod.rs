//! Virtual Memory Object (VMO) — M23.
//!
//! A VMO is a reference-counted set of physical pages that can be mapped into
//! one or more address spaces.  It is the OS primitive behind shared memory,
//! file-backed mappings, and device memory windows.
//!
//! # Design
//! - Each VMO owns `size / PAGE_SIZE` PMM pages (allocated lazily on first map).
//! - A global table maps `VmoId(u32)` → `Vmo`.  VMOs are reference-counted via
//!   a simple `Arc`-like `refcnt` field; `vmo_close` decrements and drops at 0.
//! - `vmo_map(id, aspace, va, offset, len, prot)` maps `len` bytes starting at
//!   `offset` within the VMO into `aspace` at virtual address `va`.
//! - Handles for VMOs are stored as `KernelObject::Vmo(VmoId)` in the handle table.
//!
//! # Syscalls added
//!   SYS_VMO_CREATE = 506   vmo_create(size) → handle
//!   SYS_VMO_MAP    = 507   vmo_map(handle, va, offset, len, prot) → 0 or MAX
//!   SYS_VMO_CLOSE  = 508   vmo_close(handle)

use alloc::vec::Vec;
use spin::Mutex;

use crate::mm::pmm::{self, AllocFlags, PageHandle};
use crate::mm::types::{MapFlags, PhysAddr, Prot, VirtAddr, PAGE_SIZE};
use crate::mm::vmm::aspace::AddressSpace;
use crate::mm::vmm::pgtable::{flush_page, map_page};
use crate::KERNEL_VBASE;

// ── VmoId ─────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VmoId(pub u32);

// ── Vmo ───────────────────────────────────────────────────────────────────

pub struct Vmo {
    pub id:     VmoId,
    pub size:   usize,           // total size in bytes (page-aligned)
    pages:      Vec<Option<PageHandle>>, // one slot per page; None = not yet committed
    pub refcnt: u32,
}

impl Vmo {
    fn new(id: VmoId, size: usize) -> Self {
        let npages = (size + PAGE_SIZE - 1) / PAGE_SIZE;
        let mut pages = Vec::with_capacity(npages);
        for _ in 0..npages { pages.push(None); }
        Self { id, size, pages, refcnt: 1 }
    }

    /// Commit (allocate) a specific page index if not already present.
    fn commit_page(&mut self, idx: usize) -> Option<PhysAddr> {
        if idx >= self.pages.len() { return None; }
        if self.pages[idx].is_none() {
            let h = pmm::alloc_pages(0, AllocFlags { zero: true })?;
            let phys = h.phys;
            self.pages[idx] = Some(h);
            Some(phys)
        } else {
            Some(self.pages[idx].as_ref().unwrap().phys)
        }
    }

    /// Physical address of page `idx` (None if not committed).
    pub fn page_phys(&self, idx: usize) -> Option<PhysAddr> {
        self.pages.get(idx)?.as_ref().map(|h| h.phys)
    }

    fn npages(&self) -> usize { self.pages.len() }
}

// ── Global VMO table ──────────────────────────────────────────────────────

static VMOS: Mutex<Vec<Vmo>> = Mutex::new(Vec::new());
static NEXT_VMO_ID: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(1);

// ── Public API ────────────────────────────────────────────────────────────

/// Create a new VMO of `size` bytes (rounded up to page boundary).
/// Returns the VMO id.
pub fn create(size: usize) -> Option<VmoId> {
    if size == 0 { return None; }
    let aligned = (size + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    let id = VmoId(NEXT_VMO_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed));
    VMOS.lock().push(Vmo::new(id, aligned));
    Some(id)
}

/// Return the allocated capacity (in bytes) of VMO `id`.
pub fn capacity(id: VmoId) -> usize {
    VMOS.lock().iter().find(|v| v.id == id).map_or(0, |v| v.size)
}

/// Increment the reference count of a VMO.
pub fn retain(id: VmoId) {
    let mut vmos = VMOS.lock();
    if let Some(v) = vmos.iter_mut().find(|v| v.id == id) {
        v.refcnt += 1;
    }
}

/// Decrement reference count; free pages when it reaches zero.
pub fn release(id: VmoId) {
    let mut vmos = VMOS.lock();
    let pos = vmos.iter().position(|v| v.id == id);
    if let Some(i) = pos {
        vmos[i].refcnt -= 1;
        if vmos[i].refcnt == 0 {
            let mut vmo = vmos.remove(i);
            for slot in vmo.pages.drain(..) {
                if let Some(h) = slot {
                    // SAFETY: page was allocated by this VMO and is not freed elsewhere.
                    unsafe { pmm::free_pages(h) };
                }
            }
        }
    }
}

/// Map `len` bytes of VMO `id` starting at `offset` into `aspace` at `va`.
///
/// Pages are committed (zero-filled) on demand at map time.
/// Returns `true` on success.
pub fn map(
    id:     VmoId,
    aspace: &mut AddressSpace,
    va:     VirtAddr,
    offset: usize,
    len:    usize,
    prot:   Prot,
) -> bool {
    if offset % PAGE_SIZE != 0 || len == 0 { return false; }

    let npages = (len + PAGE_SIZE - 1) / PAGE_SIZE;
    let start_page = offset / PAGE_SIZE;

    let mut vmos = VMOS.lock();
    let vmo = match vmos.iter_mut().find(|v| v.id == id) {
        Some(v) => v,
        None    => return false,
    };

    if start_page + npages > vmo.npages() { return false; }

    for i in 0..npages {
        let phys = match vmo.commit_page(start_page + i) {
            Some(p) => p,
            None    => return false,
        };
        let page_va = VirtAddr::new(va.0 + i * PAGE_SIZE);
        if unsafe { map_page(aspace.pml4_phys(), page_va, PhysAddr(phys.0), prot, MapFlags::USER) }.is_none() {
            return false;
        }
        unsafe { flush_page(page_va) };
    }

    // Register a Static VMA in the aspace so the kernel can track it.
    aspace.vmas.push(crate::mm::vmm::aspace::Vma {
        start: va,
        end:   VirtAddr::new(va.0 + len),
        prot,
        flags: MapFlags::USER,
        kind:  crate::mm::vmm::aspace::VmaKind::Static,
    });

    true
}

/// Write `data` into VMO `id` at byte `offset`.  Commits pages as needed.
/// Returns number of bytes written, or 0 on error.
pub fn write(id: VmoId, offset: usize, data: &[u8]) -> usize {
    let mut vmos = VMOS.lock();
    let vmo = match vmos.iter_mut().find(|v| v.id == id) {
        Some(v) => v,
        None    => return 0,
    };
    if offset + data.len() > vmo.size { return 0; }

    let mut written = 0;
    let mut remaining = data;
    let mut cur_off = offset;

    while !remaining.is_empty() {
        let page_idx  = cur_off / PAGE_SIZE;
        let page_off  = cur_off % PAGE_SIZE;
        let chunk_len = (PAGE_SIZE - page_off).min(remaining.len());

        let phys = match vmo.commit_page(page_idx) {
            Some(p) => p,
            None    => break,
        };

        let dst = (phys.0 + KERNEL_VBASE + page_off) as *mut u8;
        // SAFETY: physical page is mapped in kernel higher half.
        unsafe { core::ptr::copy_nonoverlapping(remaining.as_ptr(), dst, chunk_len) };

        written  += chunk_len;
        cur_off  += chunk_len;
        remaining = &remaining[chunk_len..];
    }
    written
}

/// Read from VMO `id` at byte `offset` into `buf`.
pub fn read(id: VmoId, offset: usize, buf: &mut [u8]) -> usize {
    let vmos = VMOS.lock();
    let vmo = match vmos.iter().find(|v| v.id == id) {
        Some(v) => v,
        None    => return 0,
    };
    if offset + buf.len() > vmo.size { return 0; }

    let mut read_bytes = 0;
    let mut cur_off    = offset;
    let mut dst        = &mut buf[..];

    while !dst.is_empty() {
        let page_idx  = cur_off / PAGE_SIZE;
        let page_off  = cur_off % PAGE_SIZE;
        let chunk_len = (PAGE_SIZE - page_off).min(dst.len());

        let phys = match vmo.page_phys(page_idx) {
            Some(p) => p,
            None    => {
                // Uncommitted page reads as zero.
                dst[..chunk_len].fill(0);
                read_bytes += chunk_len;
                cur_off    += chunk_len;
                dst         = &mut dst[chunk_len..];
                continue;
            }
        };

        let src = (phys.0 + KERNEL_VBASE + page_off) as *const u8;
        // SAFETY: physical page is mapped in kernel higher half.
        unsafe { core::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), chunk_len) };

        read_bytes += chunk_len;
        cur_off    += chunk_len;
        dst         = &mut dst[chunk_len..];
    }
    read_bytes
}

/// Number of live VMOs.
pub fn count() -> usize {
    VMOS.lock().len()
}
