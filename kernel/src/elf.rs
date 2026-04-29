//! Minimal ELF64 loader — M9 kernel prerequisite.
//!
//! Parses an ELF64 executable embedded in the kernel image and loads its
//! `PT_LOAD` segments into a caller-supplied `AddressSpace`.
//!
//! Supported: ELF64 LE, exec + dyn (PIE), x86_64.
//! Not supported: relocations (static executables only for now), shared libs.

use crate::mm::pmm::{alloc_pages, AllocFlags};
use crate::mm::types::{MapFlags, Prot, VirtAddr, PAGE_SIZE};
use crate::mm::vmm::aspace::AddressSpace;
use crate::KERNEL_VBASE;

// ── ELF64 structures (packed, as in the spec) ─────────────────────────────

const ELFMAG:     [u8; 4] = [0x7F, b'E', b'L', b'F'];
const ELFCLASS64: u8      = 2;
const ELFDATA2LSB:u8      = 1; // little-endian
const EM_X86_64:  u16     = 62;
const ET_EXEC:    u16      = 2;
const ET_DYN:     u16      = 3;
const PT_LOAD:    u32      = 1;
const PF_X:       u32      = 1;
const PF_W:       u32      = 2;
const PF_R:       u32      = 4;

#[repr(C, packed)]
struct Elf64Ehdr {
    e_ident:     [u8; 16],
    e_type:      u16,
    e_machine:   u16,
    e_version:   u32,
    e_entry:     u64,
    e_phoff:     u64,
    e_shoff:     u64,
    e_flags:     u32,
    e_ehsize:    u16,
    e_phentsize: u16,
    e_phnum:     u16,
    e_shentsize: u16,
    e_shnum:     u16,
    e_shstrndx:  u16,
}

#[repr(C, packed)]
struct Elf64Phdr {
    p_type:   u32,
    p_flags:  u32,
    p_offset: u64,
    p_vaddr:  u64,
    p_paddr:  u64,
    p_filesz: u64,
    p_memsz:  u64,
    p_align:  u64,
}

// ── Public API ────────────────────────────────────────────────────────────

/// Result of a successful ELF load.
pub struct LoadedElf {
    /// Entry-point virtual address (as written in the ELF, plus `load_bias`).
    pub entry: u64,
    /// Applied base offset for PIE binaries (0 for ET_EXEC).
    pub load_bias: u64,
}

/// Load an ELF64 binary from `bytes` into `aspace`.
///
/// Returns the entry point VA and load bias, or an error string on failure.
///
/// # Safety
/// `aspace` must not be the currently active address space.
pub unsafe fn load(bytes: &[u8], aspace: &mut AddressSpace) -> Result<LoadedElf, &'static str> {
    if bytes.len() < core::mem::size_of::<Elf64Ehdr>() {
        return Err("elf: too small for header");
    }

    // SAFETY: bytes is at least sizeof(Elf64Ehdr); packed read via ptr.
    let ehdr = unsafe { &*(bytes.as_ptr() as *const Elf64Ehdr) };

    // Validate magic + class + data + machine.
    if ehdr.e_ident[0..4] != ELFMAG           { return Err("elf: bad magic"); }
    if ehdr.e_ident[4] != ELFCLASS64          { return Err("elf: not 64-bit"); }
    if ehdr.e_ident[5] != ELFDATA2LSB         { return Err("elf: not LE"); }
    let etype = { ehdr.e_type };  // packed field, copy out
    if etype != ET_EXEC && etype != ET_DYN    { return Err("elf: not exec/dyn"); }
    if { ehdr.e_machine } != EM_X86_64        { return Err("elf: not x86_64"); }

    let phoff    = { ehdr.e_phoff }    as usize;
    let phnum    = { ehdr.e_phnum }    as usize;
    let phentsz  = { ehdr.e_phentsize} as usize;
    let entry_va = { ehdr.e_entry };

    if phentsz < core::mem::size_of::<Elf64Phdr>() {
        return Err("elf: phentsize too small");
    }

    // For PIE (ET_DYN) we choose a load bias so the binary lands above 0x400000.
    let load_bias: u64 = if etype == ET_DYN { 0x0040_0000 } else { 0 };

    // Process PT_LOAD segments.
    for i in 0..phnum {
        let off = phoff + i * phentsz;
        if off + core::mem::size_of::<Elf64Phdr>() > bytes.len() {
            return Err("elf: phdr out of range");
        }
        let phdr = unsafe { &*(bytes.as_ptr().add(off) as *const Elf64Phdr) };
        if { phdr.p_type } != PT_LOAD { continue; }

        let file_off  = { phdr.p_offset } as usize;
        let file_sz   = { phdr.p_filesz } as usize;
        let mem_sz    = { phdr.p_memsz  } as usize;
        let vaddr     = { phdr.p_vaddr  } as usize + load_bias as usize;
        let flags     = { phdr.p_flags  };

        if mem_sz == 0 { continue; }
        if file_off.checked_add(file_sz).filter(|&e| e <= bytes.len()).is_none() {
            return Err("elf: segment file range out of bounds");
        }

        let prot = seg_prot(flags);

        // Number of pages needed, accounting for intra-page offset.
        let page_base   = vaddr & !(PAGE_SIZE - 1);
        let page_offset = vaddr - page_base;
        let total_bytes = page_offset + mem_sz;
        let n_pages     = (total_bytes + PAGE_SIZE - 1) / PAGE_SIZE;

        // Allocate and populate pages one by one.
        let mut bytes_copied = 0usize;
        for p in 0..n_pages {
            let handle = alloc_pages(0, AllocFlags { zero: true })
                .ok_or("elf: PMM exhausted")?;
            let kern_va = handle.phys.0 + KERNEL_VBASE;

            // How many file bytes land on this page?
            let page_start_in_seg  = if p == 0 { 0 } else { p * PAGE_SIZE - page_offset };
            let dest_offset        = if p == 0 { page_offset } else { 0 };
            let space_on_page      = PAGE_SIZE - dest_offset;
            let remaining_file     = file_sz.saturating_sub(bytes_copied);
            let copy_len           = remaining_file.min(space_on_page);

            if copy_len > 0 {
                let src  = unsafe { bytes.as_ptr().add(file_off + bytes_copied) };
                let dst  = (kern_va + dest_offset) as *mut u8;
                unsafe { core::ptr::copy_nonoverlapping(src, dst, copy_len) };
                bytes_copied += copy_len;
            }
            let _ = page_start_in_seg; // suppress unused warning

            let map_va = VirtAddr::new(page_base + p * PAGE_SIZE);
            aspace.map_owned(map_va, handle, prot, MapFlags::USER)
                .ok_or("elf: map_owned failed")?;
        }
    }

    Ok(LoadedElf { entry: entry_va + load_bias, load_bias })
}

// ── Helpers ───────────────────────────────────────────────────────────────

fn seg_prot(flags: u32) -> Prot {
    let mut p = Prot::empty();
    if flags & PF_R != 0 { p |= Prot::READ; }
    if flags & PF_W != 0 { p |= Prot::WRITE; }
    if flags & PF_X != 0 { p |= Prot::EXECUTE; }
    p
}
