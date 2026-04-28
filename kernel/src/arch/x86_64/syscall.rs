//! SYSCALL/SYSRET infrastructure — M8.
//!
//! Sets up the three MSRs required for SYSCALL:
//!   STAR   (0xC000_0081) — segment selectors for SYSCALL/SYSRET
//!   LSTAR  (0xC000_0082) — entry RIP for 64-bit SYSCALL
//!   FMASK  (0xC000_0084) — RFLAGS bits to clear on entry (clears IF)
//! and enables SCE (bit 0) in EFER (0xC000_0080).
//!
//! On SYSCALL entry the stub swaps to the per-CPU kernel stack via
//! SWAPGS + IA32_KERNEL_GS_BASE, saves the minimal user state, and
//! calls `syscall_dispatch(nr, a0, a1, a2)`.

use core::arch::global_asm;

// ── MSR addresses ─────────────────────────────────────────────────────────

const MSR_EFER:            u32 = 0xC000_0080;
const MSR_STAR:            u32 = 0xC000_0081;
const MSR_LSTAR:           u32 = 0xC000_0082;
const MSR_FMASK:           u32 = 0xC000_0084;
const MSR_KERNEL_GS_BASE:  u32 = 0xC000_0102;

// ── Per-CPU syscall scratch area ──────────────────────────────────────────
//
// Stored at the address loaded into IA32_KERNEL_GS_BASE.
// On SYSCALL, `swapgs` makes GS.base point here so we can stash user RSP
// and load the kernel RSP before touching the stack.

#[repr(C)]
pub struct CpuScratch {
    pub kernel_rsp: u64,   // [0]  loaded into RSP on entry
    pub user_rsp:   u64,   // [8]  where user RSP is saved
}

static mut CPU_SCRATCH: CpuScratch = CpuScratch {
    kernel_rsp: 0,
    user_rsp:   0,
};

// ── Inline MSR helpers ────────────────────────────────────────────────────

unsafe fn rdmsr(msr: u32) -> u64 {
    let lo: u32;
    let hi: u32;
    unsafe {
        core::arch::asm!(
            "rdmsr",
            in("ecx") msr,
            out("eax") lo,
            out("edx") hi,
            options(nomem, nostack, preserves_flags),
        );
    }
    ((hi as u64) << 32) | lo as u64
}

unsafe fn wrmsr(msr: u32, val: u64) {
    unsafe {
        core::arch::asm!(
            "wrmsr",
            in("ecx") msr,
            in("eax") val as u32,
            in("edx") (val >> 32) as u32,
            options(nomem, nostack, preserves_flags),
        );
    }
}

// ── Assembly entry stub ───────────────────────────────────────────────────
//
// ABI on SYSCALL:
//   rcx  = user RIP (saved by CPU)
//   r11  = user RFLAGS (saved by CPU)
//   rax  = syscall number
//   rdi  = arg0
//   rsi  = arg1
//   rdx  = arg2
//
// We preserve rcx/r11 across the call so SYSRETQ works.

global_asm!(
    r#"
    .section .text
    .global syscall_entry
    syscall_entry:
        // swap GS: kernel GS base now points at CPU_SCRATCH
        swapgs
        // save user RSP into scratch[8]
        movq  %rsp,  %gs:8
        // load kernel RSP from scratch[0]
        movq  %gs:0, %rsp

        // Build a minimal frame: save registers clobbered by C call
        pushq %rcx        // user RIP
        pushq %r11        // user RFLAGS
        pushq %rbp
        pushq %rbx
        pushq %r12
        pushq %r13
        pushq %r14
        pushq %r15

        // syscall_dispatch(nr=rax, a0=rdi, a1=rsi, a2=rdx)
        movq  %rax, %rdi
        // rsi, rdx already correct (arg1, arg2)
        // arg3 unused; move arg2 from rdx into rcx for 4th param slot
        movq  %rdx, %rcx
        movq  %rsi, %rdx
        movq  %rdi, %rsi
        // rdi = nr (was rax)
        callq syscall_dispatch

        // restore
        popq  %r15
        popq  %r14
        popq  %r13
        popq  %r12
        popq  %rbx
        popq  %rbp
        popq  %r11        // user RFLAGS
        popq  %rcx        // user RIP

        // restore user RSP
        movq  %gs:8, %rsp
        swapgs
        sysretq
    "#,
    options(att_syntax),
);

#[allow(dead_code)]
unsafe extern "C" {
    fn syscall_entry();
}

// ── Public init ───────────────────────────────────────────────────────────

/// Set up SYSCALL/SYSRET MSRs.
///
/// `kernel_rsp` is the top of the per-CPU kernel syscall stack.
///
/// # Safety
/// Must be called after GDT is loaded. Interrupts should be disabled.
pub unsafe fn init(kernel_rsp: u64) {
    use super::gdt::KERNEL_CS;

    unsafe {
        // Point kernel GS base at our scratch area.
        CPU_SCRATCH.kernel_rsp = kernel_rsp;
        wrmsr(MSR_KERNEL_GS_BASE, core::ptr::addr_of!(CPU_SCRATCH) as u64);

        // STAR[63:48] = sysret base (user CS = USER_CS|3, DS = USER_DS|3)
        //   sysret loads CS from [63:48]+16, SS from [63:48]+8
        //   => set [63:48] = USER_DS (0x28); hardware adds 8→SS=0x30? No:
        //   Intel: SYSRETQ sets CS = STAR[63:48]+16, SS = STAR[63:48]+8
        //   So to get CS=0x30 (USER_CS) we need STAR[63:48] = 0x20.
        //   And SS = 0x28 = USER_DS ✓
        // STAR[47:32] = syscall base: CS = [47:32], SS = [47:32]+8
        //   => KERNEL_CS=0x08, KERNEL_DS=0x10 = 0x08+8 ✓  set [47:32]=0x08
        let star: u64 = ((KERNEL_CS as u64) << 32)
                      | (0x0020u64            << 48); // sysret: CS=0x30, SS=0x28
        wrmsr(MSR_STAR, star);

        // LSTAR = syscall_entry address
        let entry_addr: u64;
        core::arch::asm!(
            "lea {0}, [rip + syscall_entry]",
            out(reg) entry_addr,
            options(nomem, nostack),
        );
        wrmsr(MSR_LSTAR, entry_addr);

        // FMASK: clear IF on SYSCALL so kernel runs with interrupts off.
        wrmsr(MSR_FMASK, 1 << 9); // IF bit

        // Enable SCE in EFER.
        let efer = rdmsr(MSR_EFER);
        wrmsr(MSR_EFER, efer | 1);
    }
}
