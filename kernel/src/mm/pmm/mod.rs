//! Physical Memory Manager (PMM) — global singleton, spinlock-protected.
//!
//! Public API:
//!   `pmm::init(info_phys)` — call once from `kernel_main`.
//!   `pmm::alloc_pages(order, flags)` → `Option<PageHandle>`
//!   `pmm::free_pages(handle)`

pub mod buddy;
pub mod types;

pub use types::{AllocFlags, PageHandle, PhysAddr, PAGE_SIZE};

use buddy::BuddyAllocator;
use spin::Mutex;

use crate::boot::{multiboot1, multiboot2, MB1_MAGIC, MB2_MAGIC};
use crate::boot::multiboot2::MemType;
use crate::KERNEL_VBASE;

/// Physical memory below this address is never handed to the buddy allocator:
///   - 0x00000..0x01000  real-mode IVT / BIOS data
///   - 0x01000..0x100000 legacy VGA / ROM / ISA holes
///   - 0x100000..0x1000000 kernel image + Multiboot2 info + early stack + page tables
///
/// 16 MiB is conservative but safe for the sizes of the AXON early image.
const RESERVED_LOW: usize = 16 * 1024 * 1024;

static PMM: Mutex<Option<BuddyAllocator>> = Mutex::new(None);

/// Initialize the PMM from a boot-information pointer.
///
/// Supports both Multiboot1 (`boot_magic == MB1_MAGIC`) and
/// Multiboot2 (`boot_magic == MB2_MAGIC`).
///
/// # Safety
/// * `info_phys` is the physical address of the boot information structure
///   (EBX at loader entry, sign-extended and forwarded by the boot stub).
/// * `boot_magic` is the value of EAX at loader entry.
/// * Must be called exactly once, before any call to `alloc_pages`.
pub unsafe fn init(info_phys: usize, boot_magic: usize) {
    let mut alloc = BuddyAllocator::new(KERNEL_VBASE);

    let add_region = |alloc: &mut BuddyAllocator, base: u64, len: u64| {
        let b = (base as usize).max(RESERVED_LOW);
        let e = (base + len) as usize;
        if b < e {
            // SAFETY: Available RAM, excluded low reservation, identity+offset mapped.
            unsafe { alloc.add_region(b as u64, (e - b) as u64) };
        }
    };

    match boot_magic {
        MB1_MAGIC => {
            // SAFETY: info_phys is a valid Multiboot1 info struct.
            unsafe {
                multiboot1::parse_memory_map(info_phys, |base, len| {
                    add_region(&mut alloc, base, len);
                });
            }
        }
        MB2_MAGIC => {
            // SAFETY: info_phys is a valid Multiboot2 info struct.
            unsafe {
                multiboot2::parse_memory_map(info_phys, |region| {
                    if region.kind == MemType::Available {
                        add_region(&mut alloc, region.base, region.len);
                    }
                });
            }
        }
        other => {
            use core::fmt::Write;
            let mut w = crate::drivers::uart::Writer;
            let _ = writeln!(w, "[pmm] unknown boot magic {:#x} — PMM not initialized", other);
            return;
        }
    }

    let pages = alloc.free_pages();
    let mib   = (pages * PAGE_SIZE) / (1024 * 1024);

    *PMM.lock() = Some(alloc);

    use core::fmt::Write;
    let mut w = crate::drivers::uart::Writer;
    let _ = writeln!(w, "[pmm] init done: {} pages free ({} MiB)", pages, mib);
}

/// Allocate `2^order` contiguous 4 KiB pages.
pub fn alloc_pages(order: u8, flags: AllocFlags) -> Option<PageHandle> {
    let mut guard = PMM.lock();
    let alloc = guard.as_mut()?;

    let pa = alloc.alloc(order as usize)?;

    if flags.zero {
        let virt = (pa + KERNEL_VBASE) as *mut u8;
        // SAFETY: pa is freshly allocated, mapped at virt for 2^order pages.
        unsafe { core::ptr::write_bytes(virt, 0, PAGE_SIZE << order) };
    }

    Some(PageHandle { phys: PhysAddr(pa), order })
}

/// Free pages described by `handle`.
///
/// # Safety
/// `handle` must originate from `alloc_pages` and must not have been freed yet.
pub unsafe fn free_pages(handle: PageHandle) {
    let mut guard = PMM.lock();
    if let Some(alloc) = guard.as_mut() {
        // SAFETY: delegated to caller.
        unsafe { alloc.free(handle.phys.0, handle.order as usize) };
    }
}
