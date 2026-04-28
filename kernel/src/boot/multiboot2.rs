//! Minimal Multiboot2 info-structure parser.
//!
//! We only parse what M2 needs: the memory map tag (type 6).
//! Everything else is silently skipped.
//!
//! Reference: Multiboot2 spec §3.6 — Boot information format.
//! All multi-byte fields are little-endian.

/// Multiboot2 magic placed in EAX by the boot loader.
pub const MB2_MAGIC: usize = 0x36d76289;

/// Memory region types as defined by Multiboot2 §3.6.8.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum MemType {
    Available = 1,
    Reserved  = 2,
    AcpiData  = 3,
    AcpiNvs   = 4,
    BadRam    = 5,
    /// Any value not recognized above.
    Unknown,
}

impl From<u32> for MemType {
    fn from(v: u32) -> Self {
        match v {
            1 => Self::Available,
            2 => Self::Reserved,
            3 => Self::AcpiData,
            4 => Self::AcpiNvs,
            5 => Self::BadRam,
            _ => Self::Unknown,
        }
    }
}

/// A single Multiboot2 memory-map entry (after the per-entry-size header).
#[derive(Debug, Clone, Copy)]
pub struct MemRegion {
    pub base: u64,
    pub len:  u64,
    pub kind: MemType,
}

/// Parse a Multiboot2 info structure and yield every memory-map entry.
///
/// # Safety
/// `info_phys` must be the physical address of a valid Multiboot2 boot
/// information structure as placed by the loader (GRUB / QEMU `-kernel`).
/// The caller must ensure it is identity-mapped and readable.
pub unsafe fn parse_memory_map(info_phys: usize, mut f: impl FnMut(MemRegion)) {
    // The info structure layout:
    //   u32 total_size
    //   u32 reserved
    //   [tags …]
    //
    // Each tag:
    //   u32 type
    //   u32 size           (includes the 8-byte header)
    //   [payload …]
    //   [padding to align to 8 bytes]

    let base = info_phys as *const u8;

    // SAFETY: caller guarantees validity.
    let total_size = unsafe { (base as *const u32).read_unaligned() } as usize;

    let mut offset: usize = 8; // skip total_size + reserved

    while offset < total_size {
        let tag_ptr = unsafe { base.add(offset) };
        let tag_type = unsafe { (tag_ptr as *const u32).read_unaligned() };
        let tag_size = unsafe { (tag_ptr.add(4) as *const u32).read_unaligned() } as usize;

        if tag_type == 0 {
            // End tag.
            break;
        }

        if tag_type == 6 {
            // Memory map tag:
            //   u32 type=6
            //   u32 size
            //   u32 entry_size   (each entry is exactly this many bytes)
            //   u32 entry_version (0)
            //   [entries …]
            let entry_size =
                unsafe { (tag_ptr.add(8) as *const u32).read_unaligned() } as usize;
            // entry_version ignored (must be 0, but we don't gate on it).

            let entries_start = offset + 16; // skip tag header (8) + entry_size (4) + version (4)
            let entries_end   = offset + tag_size;
            let mut eoff      = entries_start;

            while eoff + entry_size <= entries_end {
                let ep = unsafe { base.add(eoff) };

                // Each entry: u64 base_addr, u64 length, u32 type, u32 reserved.
                let ebase = unsafe { (ep as *const u64).read_unaligned() };
                let elen  = unsafe { (ep.add(8) as *const u64).read_unaligned() };
                let etype = unsafe { (ep.add(16) as *const u32).read_unaligned() };

                f(MemRegion { base: ebase, len: elen, kind: MemType::from(etype) });

                eoff += entry_size;
            }
        }

        // Advance to next tag, aligned to 8 bytes.
        let raw_next = offset + tag_size;
        offset = (raw_next + 7) & !7;
    }
}
