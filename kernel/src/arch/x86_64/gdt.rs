//! Permanent GDT + TSS for x86_64.
//!
//! Layout (M8):
//!   0x00  null
//!   0x08  kernel code 64-bit (CS)
//!   0x10  kernel data         (DS/SS)
//!   0x18  TSS descriptor low  (16-byte system descriptor)
//!   0x20  TSS descriptor high
//!   0x28  user data  DPL=3
//!   0x30  user code  DPL=3, L=1

use core::arch::global_asm;
use core::mem::size_of;

// ── Selector constants ────────────────────────────────────────────────────

pub const KERNEL_CS: u16 = 0x08;
pub const KERNEL_DS: u16 = 0x10;
pub const TSS_SEL:   u16 = 0x18;
pub const USER_DS:   u16 = 0x28;
pub const USER_CS:   u16 = 0x30;

/// IST slot for the double-fault handler (1-indexed by hardware).
pub const IST_DOUBLE_FAULT: u8 = 1;

// ── IST stack for #DF ─────────────────────────────────────────────────────

const IST_PAGES: usize = 4; // 16 KiB

#[repr(C, align(4096))]
struct IstStack([u8; IST_PAGES * 4096]);

static mut IST1: IstStack = IstStack([0u8; IST_PAGES * 4096]);

// ── TSS ───────────────────────────────────────────────────────────────────

/// 64-bit Task State Segment — Intel SDM Vol.3A §8.7.
#[repr(C, packed)]
struct Tss {
    _res0: u32,
    rsp:   [u64; 3],   // RSP0..RSP2 (privilege-level stacks)
    _res1: u64,
    ist:   [u64; 7],   // IST1..IST7 (index 0 = IST1)
    _res2: u64,
    _res3: u16,
    iopb:  u16,        // I/O permission bitmap offset (= sizeof(Tss) → no IOPB)
}

static mut TSS: Tss = Tss {
    _res0: 0,
    rsp:   [0; 3],
    _res1: 0,
    ist:   [0; 7],
    _res2: 0,
    _res3: 0,
    iopb:  size_of::<Tss>() as u16,
};

// ── GDT ───────────────────────────────────────────────────────────────────

#[repr(C, align(8))]
struct Gdt([u64; 7]);

static mut GDT: Gdt = Gdt([0u64; 7]);

// ── Table pointer (for lgdt / lidt) ──────────────────────────────────────

#[repr(C, packed)]
pub struct TablePtr {
    pub limit: u16,
    pub base:  u64,
}

// ── Assembly stub ─────────────────────────────────────────────────────────
// Loads a new GDT, reloads CS via far-return, and installs the TR.
//
// extern "C" fn gdt_load_and_reload(ptr, cs, ds, tss)
//   rdi = *TablePtr, rsi = CS selector, rdx = DS selector, rcx = TSS selector

global_asm!(
    r#"
    .global gdt_load_and_reload
    gdt_load_and_reload:
        lgdtq (%rdi)
        pushq %rsi
        leaq  .Lgdt_cs_reloaded(%rip), %rax
        pushq %rax
        lretq
    .Lgdt_cs_reloaded:
        movw  %dx, %ds
        movw  %dx, %es
        movw  %dx, %ss
        xorl  %eax, %eax
        movw  %ax,  %fs
        movw  %ax,  %gs
        ltrw  %cx
        retq
    "#,
    options(att_syntax),
);

unsafe extern "C" {
    fn gdt_load_and_reload(ptr: *const TablePtr, cs: u64, ds: u64, tss: u64);
}

// ── Public API ────────────────────────────────────────────────────────────

/// Install the permanent GDT + TSS.
///
/// # Safety
/// Must be called exactly once, after VMM is active (M3 complete).
pub unsafe fn init() {
    // IST1 top (stack grows downward).
    let ist1_top = core::ptr::addr_of!(IST1) as u64 + (IST_PAGES * 4096) as u64;
    unsafe {
        core::ptr::addr_of_mut!(TSS).cast::<u8>()
            .add(core::mem::offset_of!(Tss, ist))
            .cast::<u64>()
            .write(ist1_top);
    }

    let base  = core::ptr::addr_of!(TSS) as u64;
    let limit = (size_of::<Tss>() - 1) as u64;

    // 64-bit TSS system descriptor (16 bytes = 2 GDT slots).
    // Type=0x9 (64-bit available TSS), S=0, DPL=0, P=1.
    let tss_lo: u64 =
          (limit & 0xFFFF)
        | ((base & 0x0000_FFFF) << 16)
        | (((base >> 16) & 0xFF) << 32)
        | (0x9u64 << 40)
        | (1u64   << 47)
        | (((limit >> 16) & 0xF) << 48)
        | (((base >> 24) & 0xFF) << 56);
    let tss_hi: u64 = base >> 32;

    // 64-bit code: L=1, P=1, S=1, type=0xA (exec+read), G=1.
    let kcode: u64 = (1 << 43) | (1 << 44) | (1 << 47) | (1 << 53) | (1 << 55);
    // 64-bit data: W=1, P=1, S=1, G=1.
    let kdata: u64 = (1 << 41) | (1 << 44) | (1 << 47) | (1 << 55);
    // User data DPL=3: same as kdata but DPL bits (45,46) set.
    let udata: u64 = kdata | (3 << 45);
    // User code DPL=3: same as kcode but DPL bits (45,46) set.
    let ucode: u64 = kcode | (3 << 45);

    unsafe {
        GDT.0[0] = 0;
        GDT.0[1] = kcode;
        GDT.0[2] = kdata;
        GDT.0[3] = tss_lo;
        GDT.0[4] = tss_hi;
        GDT.0[5] = udata;
        GDT.0[6] = ucode;
    }

    let ptr = TablePtr {
        limit: (size_of::<Gdt>() - 1) as u16,
        base:  core::ptr::addr_of!(GDT) as u64,
    };

    unsafe {
        gdt_load_and_reload(
            &ptr,
            KERNEL_CS as u64,
            KERNEL_DS as u64,
            TSS_SEL   as u64,
        );
    }
}

/// Update TSS.RSP0 — the kernel stack pointer used when an interrupt fires
/// from ring-3. Must be called before switching to user mode.
///
/// # Safety
/// GDT/TSS must be loaded (`init()` called). Single-CPU, no races.
pub unsafe fn set_tss_rsp0(rsp: u64) {
    unsafe {
        core::ptr::addr_of_mut!(TSS).cast::<u8>()
            .add(core::mem::offset_of!(Tss, rsp))
            .cast::<u64>()
            .write(rsp);
    }
}
