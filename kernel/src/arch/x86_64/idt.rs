//! x86_64 IDT — exception stubs, common handler, PIC 8259 remapping.
//!
//! M4 scope:
//!   • 32 exception stubs (0-31) → common handler → `interrupt_dispatch`
//!   • PIC remapped to vectors 32-47, all IRQs masked
//!   • Interrupts enabled (sti) after IDT load
//!   • Self-test: `int3` → #BP handler → return

use core::arch::global_asm;
use core::mem::size_of;

use super::gdt::{TablePtr, IST_DOUBLE_FAULT, KERNEL_CS};
use super::io;

// ── IDT entry ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
#[repr(C)]
struct IdtEntry {
    offset_lo:  u16,
    selector:   u16,
    ist:        u8,        // bits[2:0] = IST index (0 = none)
    type_attr:  u8,        // gate type | P | DPL
    offset_mid: u16,
    offset_hi:  u32,
    _reserved:  u32,
}

impl IdtEntry {
    const MISSING: Self = Self {
        offset_lo: 0, selector: 0, ist: 0, type_attr: 0,
        offset_mid: 0, offset_hi: 0, _reserved: 0,
    };

    fn new(handler: u64, ist: u8, trap: bool) -> Self {
        // 0x8E = interrupt gate (clears IF), 0x8F = trap gate (preserves IF).
        let type_attr: u8 = if trap { 0x8F } else { 0x8E };
        Self {
            offset_lo:  (handler & 0xFFFF) as u16,
            selector:   KERNEL_CS,
            ist:        ist & 0x7,
            type_attr,
            offset_mid: ((handler >> 16) & 0xFFFF) as u16,
            offset_hi:  (handler >> 32) as u32,
            _reserved:  0,
        }
    }
}

// ── IDT ───────────────────────────────────────────────────────────────────

#[repr(C, align(16))]
struct Idt([IdtEntry; 256]);

static mut IDT: Idt = Idt([IdtEntry::MISSING; 256]);

// ── Interrupt frame ───────────────────────────────────────────────────────

/// Full CPU state saved by `isr_common`.
///
/// Memory layout at `rsp` after all GPR pushes (low → high):
///   r15, r14, r13, r12, r11, r10, r9, r8,
///   rbp, rdi, rsi, rdx, rcx, rbx, rax,
///   vector, error,          ← pushed by stub
///   rip, cs, rflags, rsp, ss  ← pushed by CPU
#[repr(C)]
pub struct InterruptFrame {
    pub r15:    u64,
    pub r14:    u64,
    pub r13:    u64,
    pub r12:    u64,
    pub r11:    u64,
    pub r10:    u64,
    pub r9:     u64,
    pub r8:     u64,
    pub rbp:    u64,
    pub rdi:    u64,
    pub rsi:    u64,
    pub rdx:    u64,
    pub rcx:    u64,
    pub rbx:    u64,
    pub rax:    u64,
    pub vector: u64,
    pub error:  u64,
    // CPU-pushed:
    pub rip:    u64,
    pub cs:     u64,
    pub rflags: u64,
    pub rsp:    u64,
    pub ss:     u64,
}

// ── Assembly: exception stubs + common handler ────────────────────────────
//
// Stubs with no error code: push $0 (dummy), push $vec, jmp isr_common.
// Stubs with error code:    push $vec, jmp isr_common (error on stack already).
//
// isr_common saves all GPRs, aligns rsp, calls `interrupt_dispatch`, restores.

global_asm!(
    r#"
    .section .text

    .macro isr_no_err vec
    .global isr_stub_\vec
    isr_stub_\vec:
        pushq $0
        pushq $\vec
        jmp   isr_common
    .endm

    .macro isr_err vec
    .global isr_stub_\vec
    isr_stub_\vec:
        pushq $\vec
        jmp   isr_common
    .endm

    // CPU exceptions 0-31
    isr_no_err 0    // #DE  Divide Error
    isr_no_err 1    // #DB  Debug
    isr_no_err 2    //      NMI
    isr_no_err 3    // #BP  Breakpoint  (trap gate, see init)
    isr_no_err 4    // #OF  Overflow
    isr_no_err 5    // #BR  Bound Range
    isr_no_err 6    // #UD  Invalid Opcode
    isr_no_err 7    // #NM  Device Not Available
    isr_err    8    // #DF  Double Fault        (has error code, IST1)
    isr_no_err 9    //      Coprocessor Overrun (legacy)
    isr_err    10   // #TS  Invalid TSS
    isr_err    11   // #NP  Segment Not Present
    isr_err    12   // #SS  Stack-Segment Fault
    isr_err    13   // #GP  General Protection
    isr_err    14   // #PF  Page Fault
    isr_no_err 15   //      Reserved
    isr_no_err 16   // #MF  x87 Math Fault
    isr_err    17   // #AC  Alignment Check
    isr_no_err 18   // #MC  Machine Check
    isr_no_err 19   // #XM  SIMD Floating-Point
    isr_no_err 20   // #VE  Virtualization Exception
    isr_err    21   // #CP  Control-Protection
    isr_no_err 22
    isr_no_err 23
    isr_no_err 24
    isr_no_err 25
    isr_no_err 26
    isr_no_err 27
    isr_no_err 28
    isr_no_err 29
    isr_no_err 30
    isr_no_err 31

    // Common handler: save GPRs, align stack, call Rust dispatch, restore.
    .global isr_common
    isr_common:
        pushq %rax
        pushq %rbx
        pushq %rcx
        pushq %rdx
        pushq %rsi
        pushq %rdi
        pushq %rbp
        pushq %r8
        pushq %r9
        pushq %r10
        pushq %r11
        pushq %r12
        pushq %r13
        pushq %r14
        pushq %r15

        movq  %rsp, %rdi        // arg0: *InterruptFrame
        movq  %rsp, %rbx        // rbx = frame ptr (callee-saved, survives call)
        andq  $-16, %rsp        // 16-byte alignment for ABI
        call  interrupt_dispatch
        movq  %rbx, %rsp        // restore rsp to frame start

        popq  %r15
        popq  %r14
        popq  %r13
        popq  %r12
        popq  %r11
        popq  %r10
        popq  %r9
        popq  %r8
        popq  %rbp
        popq  %rdi
        popq  %rsi
        popq  %rdx
        popq  %rcx
        popq  %rbx
        popq  %rax

        addq  $16, %rsp         // discard vector + error
        iretq

    // Stub address table (entries 0-31 only; 32-255 left absent in IDT).
    .section .rodata
    .global isr_stub_table
    isr_stub_table:
        .quad isr_stub_0
        .quad isr_stub_1
        .quad isr_stub_2
        .quad isr_stub_3
        .quad isr_stub_4
        .quad isr_stub_5
        .quad isr_stub_6
        .quad isr_stub_7
        .quad isr_stub_8
        .quad isr_stub_9
        .quad isr_stub_10
        .quad isr_stub_11
        .quad isr_stub_12
        .quad isr_stub_13
        .quad isr_stub_14
        .quad isr_stub_15
        .quad isr_stub_16
        .quad isr_stub_17
        .quad isr_stub_18
        .quad isr_stub_19
        .quad isr_stub_20
        .quad isr_stub_21
        .quad isr_stub_22
        .quad isr_stub_23
        .quad isr_stub_24
        .quad isr_stub_25
        .quad isr_stub_26
        .quad isr_stub_27
        .quad isr_stub_28
        .quad isr_stub_29
        .quad isr_stub_30
        .quad isr_stub_31
    "#,
    options(att_syntax),
);

unsafe extern "C" {
    static isr_stub_table: [u64; 32];
}

// ── Rust exception dispatcher ─────────────────────────────────────────────

#[unsafe(no_mangle)]
pub extern "C" fn interrupt_dispatch(frame: &InterruptFrame) {
    use core::fmt::Write;
    let mut w = crate::drivers::uart::Writer;

    match frame.vector {
        3 => {
            // #BP — Breakpoint. Used for the M4 self-test; just return.
            let _ = writeln!(w,
                "[idt] #BP at rip={:#x}", frame.rip);
        }
        14 => {
            // #PF — Page Fault.
            let cr2: u64;
            unsafe { core::arch::asm!("mov {0}, cr2", out(reg) cr2, options(nomem, nostack)) };
            let _ = writeln!(w,
                "[idt] #PF  cr2={:#x}  err={:#x}  rip={:#x}",
                cr2, frame.error, frame.rip);
            panic!("page fault");
        }
        v => {
            let _ = writeln!(w,
                "[idt] exception vec={v}  err={:#x}  rip={:#x}  rsp={:#x}",
                frame.error, frame.rip, frame.rsp);
            panic!("unhandled exception {v}");
        }
    }
}

// ── PIC 8259 helpers ──────────────────────────────────────────────────────

const PIC1_CMD:  u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD:  u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;

const ICW1_INIT: u8  = 0x11; // init + ICW4 needed
const ICW4_8086: u8  = 0x01; // 8086 mode

/// Remap PIC: master → vectors 32-39, slave → 40-47, then mask all IRQs.
unsafe fn pic_remap_and_mask() {
    // ICW1: start init sequence
    unsafe {
        io::outb(PIC1_CMD, ICW1_INIT);
        io::outb(PIC2_CMD, ICW1_INIT);
        // ICW2: vector offsets
        io::outb(PIC1_DATA, 32);  // master: IRQ0 → vector 32
        io::outb(PIC2_DATA, 40);  // slave:  IRQ8 → vector 40
        // ICW3: cascade
        io::outb(PIC1_DATA, 0x04); // master: slave on IRQ2 (bit 2)
        io::outb(PIC2_DATA, 0x02); // slave: cascade identity = 2
        // ICW4: 8086 mode
        io::outb(PIC1_DATA, ICW4_8086);
        io::outb(PIC2_DATA, ICW4_8086);
        // OCW1: mask all IRQs on both PICs
        io::outb(PIC1_DATA, 0xFF);
        io::outb(PIC2_DATA, 0xFF);
    }
}

// ── Public API ────────────────────────────────────────────────────────────

/// Install the IDT, remap the PIC, and enable interrupts.
///
/// # Safety
/// Must be called after GDT + VMM are active. Called once.
pub unsafe fn init() {
    let stubs = unsafe { &isr_stub_table };

    // Fill IDT entries 0-31.
    for (vec, &handler) in stubs.iter().enumerate() {
        let ist  = if vec == 8 { IST_DOUBLE_FAULT } else { 0 };
        let trap = vec == 3; // #BP uses a trap gate (preserves IF)
        let entry = IdtEntry::new(handler, ist, trap);
        unsafe { IDT.0[vec] = entry };
    }

    // Remap PIC and mask all hardware IRQs.
    unsafe { pic_remap_and_mask() };

    // Load IDT.
    let ptr = TablePtr {
        limit: (size_of::<Idt>() - 1) as u16,
        base:  core::ptr::addr_of!(IDT) as u64,
    };
    unsafe {
        core::arch::asm!(
            "lidt [{0}]",
            in(reg) &ptr,
            options(nostack, readonly),
        );
    }

    // Enable interrupts.
    unsafe { core::arch::asm!("sti", options(nomem, nostack)) };
}

/// Self-test: trigger a breakpoint and verify the handler returns.
pub fn selftest() {
    use core::fmt::Write;
    let mut w = crate::drivers::uart::Writer;

    // int3 → #BP (vector 3) → interrupt_dispatch → return here
    unsafe { core::arch::asm!("int3", options(nomem, nostack)) };

    let _ = writeln!(w, "[idt-test] PASS");
}
