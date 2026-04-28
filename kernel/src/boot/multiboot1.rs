//! Minimal Multiboot1 info-structure parser.
//!
//! We only parse what PMM needs: available memory regions from the mmap
//! table (flags bit 6) or, as fallback, the mem_lower/mem_upper fields
//! (flags bit 0).
//!
//! Reference: Multiboot1 spec §3.3 — Boot information format.

/// Multiboot1 magic placed in EAX by the loader.
pub const MB1_MAGIC: usize = 0x2BADB002;

/// Parse available physical memory regions from a Multiboot1 info struct.
///
/// # Safety
/// `info_phys` must be the physical address of a valid Multiboot1
/// `multiboot_info` structure, identity-mapped and readable.
pub unsafe fn parse_memory_map(info_phys: usize, mut f: impl FnMut(u64, u64)) {
    // multiboot_info layout (all u32, little-endian):
    //   +0   flags
    //   +4   mem_lower   (if bit 0)
    //   +8   mem_upper   (if bit 0)
    //   ...
    //   +44  mmap_length (if bit 6)
    //   +48  mmap_addr   (if bit 6)

    let base = info_phys as *const u32;

    // SAFETY: caller guarantees.
    let flags = unsafe { base.read() };

    if flags & (1 << 6) != 0 {
        // Full memory map available.
        let mmap_len  = unsafe { base.add(11).read() } as usize; // offset 44
        let mmap_addr = unsafe { base.add(12).read() } as usize; // offset 48

        let mut off = 0usize;
        while off < mmap_len {
            let entry = (mmap_addr + off) as *const u8;
            // Each entry: u32 entry_size (not counting this field), then:
            //   u64 base_addr, u64 length, u32 type
            let entry_size = unsafe { (entry as *const u32).read() } as usize;
            let ebase = unsafe { (entry.add(4) as *const u64).read_unaligned() };
            let elen  = unsafe { (entry.add(12) as *const u64).read_unaligned() };
            let etype = unsafe { (entry.add(20) as *const u32).read_unaligned() };

            if etype == 1 {
                // Type 1 = available RAM.
                f(ebase, elen);
            }

            // entry_size does not include the 4-byte size field itself.
            off += entry_size + 4;
        }
    } else if flags & (1 << 0) != 0 {
        // Only basic mem_lower / mem_upper available.
        // mem_lower = KB below 1 MiB (we skip this; PMM reserves <16 MiB anyway).
        // mem_upper = KB of contiguous RAM above 1 MiB.
        let mem_upper_kb = unsafe { base.add(2).read() } as u64; // offset 8
        let mem_upper_bytes = mem_upper_kb * 1024;
        // Start at 1 MiB; PMM will clamp to its RESERVED_LOW.
        f(0x100000, mem_upper_bytes);
    }
}
