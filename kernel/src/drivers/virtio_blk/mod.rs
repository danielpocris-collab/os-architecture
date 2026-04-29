//! VirtIO MMIO block device driver — M26.
//!
//! Implements the VirtIO 1.1 MMIO transport (legacy interface) for the
//! virtio-blk device type, as exposed by QEMU via `-device virtio-blk-device`.
//!
//! # VirtIO MMIO register layout (legacy, offset from MMIO base)
//! ```
//!   0x000  MagicValue      (R)  0x74726976 "virt"
//!   0x004  Version         (R)  1 (legacy) or 2
//!   0x008  DeviceID        (R)  2 = block device
//!   0x00C  VendorID        (R)
//!   0x010  DeviceFeatures  (R)
//!   0x020  DriverFeatures  (W)
//!   0x028  QueueSel        (W)  select queue index
//!   0x030  QueueNumMax     (R)
//!   0x038  QueueNum        (W)  set queue size
//!   0x044  QueueAlign      (W)  legacy: alignment of descriptor area
//!   0x040  QueuePFN        (W)  legacy: physical page number of queue
//!   0x060  QueueNotify     (W)  kick queue
//!   0x070  InterruptStatus (R)
//!   0x064  InterruptACK    (W)
//!   0x070  Status          (R/W)
//! ```
//!
//! # Queue layout (legacy)
//! The descriptor table, available ring, and used ring are packed into a
//! single PMM page:
//!   descriptor table: 16 * QUEUE_SIZE bytes
//!   available ring:   6 + 2*QUEUE_SIZE bytes
//!   used ring:        6 + 8*QUEUE_SIZE bytes (page-aligned from available)
//!
//! # Supported operations
//!   `read_sector(sector, buf)`  — 512-byte DMA read
//!   `write_sector(sector, buf)` — 512-byte DMA write
//!
//! # Safety model
//! The driver uses a single queue with one outstanding request at a time
//! (trivial synchronization).  The entire driver state is protected by a
//! spin::Mutex.

#![allow(dead_code)]

use spin::Mutex;
use crate::mm::pmm::{self, AllocFlags, PageHandle};
use crate::mm::types::{PhysAddr, PAGE_SIZE};
use crate::KERNEL_VBASE;

// ── MMIO registers ────────────────────────────────────────────────────────

const MAGIC_VALUE:       usize = 0x000;
const VERSION:           usize = 0x004;
const DEVICE_ID:         usize = 0x008;
const DEVICE_FEATURES:   usize = 0x010;
const DRIVER_FEATURES:   usize = 0x020;
const QUEUE_SEL:         usize = 0x028;
const QUEUE_NUM_MAX:     usize = 0x030;
const QUEUE_NUM:         usize = 0x038;
const QUEUE_ALIGN:       usize = 0x044;
const QUEUE_PFN:         usize = 0x040;
const QUEUE_NOTIFY:      usize = 0x060;
const INTERRUPT_STATUS:  usize = 0x060; // same addr — read vs write
const INTERRUPT_ACK:     usize = 0x064;
const STATUS:            usize = 0x070;

const MAGIC_EXPECTED: u32 = 0x7472_6976; // "virt"
const DEVICE_ID_BLK:  u32 = 2;

const STATUS_ACKNOWLEDGE: u32 = 1;
const STATUS_DRIVER:      u32 = 2;
const STATUS_DRIVER_OK:   u32 = 4;
const STATUS_FAILED:      u32 = 128;

// ── Virtqueue descriptors ─────────────────────────────────────────────────

const QUEUE_SIZE: usize = 8; // power-of-two; must match QueueNum
const VRING_DESC_F_NEXT:  u16 = 1;
const VRING_DESC_F_WRITE: u16 = 2; // device writes into this buffer

#[repr(C)]
struct VirtqDesc {
    addr:  u64,   // guest physical address
    len:   u32,
    flags: u16,
    next:  u16,
}

#[repr(C)]
struct VirtqAvail {
    flags:  u16,
    idx:    u16,
    ring:   [u16; QUEUE_SIZE],
    used_event: u16,
}

#[repr(C)]
struct VirtqUsedElem {
    id:  u32,
    len: u32,
}

#[repr(C)]
struct VirtqUsed {
    flags:  u16,
    idx:    u16,
    ring:   [VirtqUsedElem; QUEUE_SIZE],
    avail_event: u16,
}

// ── VirtIO block request header ───────────────────────────────────────────

const VIRTIO_BLK_T_IN:  u32 = 0; // read
const VIRTIO_BLK_T_OUT: u32 = 1; // write

#[repr(C)]
struct VirtioBlkReq {
    type_:   u32,
    _reserved: u32,
    sector:  u64,
}

pub const SECTOR_SIZE: usize = 512;

// ── Driver state ──────────────────────────────────────────────────────────

struct BlkDriver {
    mmio_base: usize,         // virtual address of MMIO region
    /// Single PMM page holding descriptors + avail + used rings.
    queue_page: PageHandle,
    avail_idx:  u16,          // next entry in avail ring
    last_used:  u16,          // last used index we processed
}

impl BlkDriver {
    fn mmio_read(&self, offset: usize) -> u32 {
        let ptr = (self.mmio_base + offset) as *const u32;
        // SAFETY: MMIO base is mapped as MMIO (uncached) by the platform.
        unsafe { ptr.read_volatile() }
    }

    fn mmio_write(&self, offset: usize, val: u32) {
        let ptr = (self.mmio_base + offset) as *mut u32;
        // SAFETY: same as read.
        unsafe { ptr.write_volatile(val) }
    }

    fn queue_virt(&self) -> usize {
        self.queue_page.phys.0 + KERNEL_VBASE
    }

    fn descs(&mut self) -> *mut VirtqDesc {
        self.queue_virt() as *mut VirtqDesc
    }

    fn avail(&mut self) -> *mut VirtqAvail {
        let base = self.queue_virt();
        let avail_off = core::mem::size_of::<VirtqDesc>() * QUEUE_SIZE;
        (base + avail_off) as *mut VirtqAvail
    }

    fn used(&mut self) -> *mut VirtqUsed {
        let base = self.queue_virt();
        let avail_off = core::mem::size_of::<VirtqDesc>() * QUEUE_SIZE
            + core::mem::size_of::<VirtqAvail>();
        // Align to 4 bytes.
        let used_off = (avail_off + 3) & !3;
        (base + used_off) as *mut VirtqUsed
    }

    /// Submit a 3-descriptor chain (req header → data → status) and poll for completion.
    ///
    /// Returns `true` on success.
    fn do_request(
        &mut self,
        type_:    u32,
        sector:   u64,
        data_phys: PhysAddr,
        write:    bool,
    ) -> bool {
        // Allocate scratch pages for the request header and status byte.
        // We reuse descriptor indices 0, 1, 2.
        let req_page = match pmm::alloc_pages(0, AllocFlags { zero: true }) {
            Some(p) => p,
            None    => return false,
        };
        let req_virt = req_page.phys.0 + KERNEL_VBASE;

        // Write VirtioBlkReq at start of page.
        let hdr = req_virt as *mut VirtioBlkReq;
        unsafe {
            (*hdr).type_     = type_;
            (*hdr)._reserved = 0;
            (*hdr).sector    = sector;
        }

        // Status byte at offset 16 (after the 16-byte header).
        let status_phys = PhysAddr(req_page.phys.0 + 16);
        let status_virt = (req_page.phys.0 + KERNEL_VBASE + 16) as *mut u8;
        unsafe { *status_virt = 0xFF }; // initialise to "unset"

        // Fill descriptors.
        let descs = self.descs();
        unsafe {
            // Desc 0: request header (device reads)
            (*descs.add(0)).addr  = req_page.phys.0 as u64;
            (*descs.add(0)).len   = 16;
            (*descs.add(0)).flags = VRING_DESC_F_NEXT;
            (*descs.add(0)).next  = 1;

            // Desc 1: data buffer (device reads or writes)
            (*descs.add(1)).addr  = data_phys.0 as u64;
            (*descs.add(1)).len   = SECTOR_SIZE as u32;
            (*descs.add(1)).flags = VRING_DESC_F_NEXT
                | if write { 0 } else { VRING_DESC_F_WRITE };
            (*descs.add(1)).next  = 2;

            // Desc 2: status byte (device always writes)
            (*descs.add(2)).addr  = status_phys.0 as u64;
            (*descs.add(2)).len   = 1;
            (*descs.add(2)).flags = VRING_DESC_F_WRITE;
            (*descs.add(2)).next  = 0;
        }

        // Add to available ring.
        let avail = self.avail();
        let ai    = self.avail_idx as usize % QUEUE_SIZE;
        unsafe {
            (*avail).ring[ai] = 0; // head desc = 0
            // Memory barrier before bumping idx.
            core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
            (*avail).idx = (*avail).idx.wrapping_add(1);
        }
        self.avail_idx = self.avail_idx.wrapping_add(1);

        // Kick the device.
        self.mmio_write(QUEUE_NOTIFY, 0);

        // Poll used ring until device consumes our request.
        // Busy-wait (acceptable for simple driver; no interrupt handler yet).
        let used = self.used();
        let expected = self.last_used.wrapping_add(1);
        let mut spins = 0u32;
        loop {
            core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
            let used_idx = unsafe { (*used).idx };
            if used_idx == expected { break; }
            spins += 1;
            if spins > 1_000_000 {
                // Timeout: device not responding (e.g. no virtio-blk in QEMU args).
                unsafe { pmm::free_pages(req_page) };
                return false;
            }
        }
        self.last_used = expected;

        let ok = unsafe { *status_virt == 0 };
        // SAFETY: req_page was allocated here and is no longer referenced.
        unsafe { pmm::free_pages(req_page) };
        ok
    }
}

// ── Global driver instance ────────────────────────────────────────────────

static DRIVER: Mutex<Option<BlkDriver>> = Mutex::new(None);

// ── Public API ────────────────────────────────────────────────────────────

/// QEMU default VirtIO MMIO base for the first device.
/// When using `-M virt` the first virtio-blk is usually at 0x0A00_0000.
/// For `-M pc` it varies; we expose a `set_mmio_base` for platform code.
pub const DEFAULT_MMIO_BASE: usize = 0x0A00_0000;

/// Initialise the driver at `mmio_base` (virtual address, mapped as MMIO).
///
/// Returns `true` if a VirtIO block device was found and configured.
pub fn init(mmio_base: usize) -> bool {
    let magic = {
        let ptr = mmio_base as *const u32;
        unsafe { ptr.read_volatile() }
    };
    if magic != MAGIC_EXPECTED { return false; }
    let dev_id = {
        let ptr = (mmio_base + DEVICE_ID) as *const u32;
        unsafe { ptr.read_volatile() }
    };
    if dev_id != DEVICE_ID_BLK { return false; }

    // Allocate a page for the virtqueue.
    let queue_page = match pmm::alloc_pages(0, AllocFlags { zero: true }) {
        Some(p) => p,
        None    => return false,
    };

    let mut drv = BlkDriver {
        mmio_base,
        queue_page,
        avail_idx: 0,
        last_used: 0,
    };

    // Negotiate features (no special features needed for basic R/W).
    drv.mmio_write(STATUS, 0); // reset
    drv.mmio_write(STATUS, STATUS_ACKNOWLEDGE);
    drv.mmio_write(STATUS, STATUS_ACKNOWLEDGE | STATUS_DRIVER);
    drv.mmio_write(DRIVER_FEATURES, 0);
    drv.mmio_write(STATUS, STATUS_ACKNOWLEDGE | STATUS_DRIVER | STATUS_DRIVER_OK);

    // Configure queue 0.
    drv.mmio_write(QUEUE_SEL, 0);
    let qmax = drv.mmio_read(QUEUE_NUM_MAX);
    if qmax == 0 || (QUEUE_SIZE as u32) > qmax { return false; }

    drv.mmio_write(QUEUE_NUM, QUEUE_SIZE as u32);
    drv.mmio_write(QUEUE_ALIGN, PAGE_SIZE as u32);
    drv.mmio_write(QUEUE_PFN, (drv.queue_page.phys.0 / PAGE_SIZE) as u32);

    *DRIVER.lock() = Some(drv);
    true
}

/// Read a 512-byte sector into `buf`.  Returns `true` on success.
pub fn read_sector(sector: u64, buf: &mut [u8; SECTOR_SIZE]) -> bool {
    let mut guard = DRIVER.lock();
    let drv = match guard.as_mut() {
        Some(d) => d,
        None    => return false,
    };

    // Allocate a bounce buffer page.
    let page = match pmm::alloc_pages(0, AllocFlags { zero: true }) {
        Some(p) => p,
        None    => return false,
    };
    let page_phys = page.phys;

    let ok = drv.do_request(VIRTIO_BLK_T_IN, sector, page_phys, false);

    if ok {
        let src = (page_phys.0 + KERNEL_VBASE) as *const u8;
        // SAFETY: page is mapped; buf has SECTOR_SIZE bytes.
        unsafe { core::ptr::copy_nonoverlapping(src, buf.as_mut_ptr(), SECTOR_SIZE) };
    }
    unsafe { pmm::free_pages(page) };
    ok
}

/// Write a 512-byte sector from `buf`.  Returns `true` on success.
pub fn write_sector(sector: u64, buf: &[u8; SECTOR_SIZE]) -> bool {
    let mut guard = DRIVER.lock();
    let drv = match guard.as_mut() {
        Some(d) => d,
        None    => return false,
    };

    let page = match pmm::alloc_pages(0, AllocFlags { zero: true }) {
        Some(p) => p,
        None    => return false,
    };
    let page_phys = page.phys;

    // Copy data into bounce buffer.
    let dst = (page_phys.0 + KERNEL_VBASE) as *mut u8;
    // SAFETY: page is mapped; buf has SECTOR_SIZE bytes.
    unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr(), dst, SECTOR_SIZE) };

    let ok = drv.do_request(VIRTIO_BLK_T_OUT, sector, page_phys, true);
    unsafe { pmm::free_pages(page) };
    ok
}

/// True if the driver is initialised (a device was found).
pub fn is_present() -> bool {
    DRIVER.lock().is_some()
}
