//! x86_64 arch support.

pub mod boot;
pub mod gdt;
pub mod idt;
pub mod io;
pub mod syscall;

/// Disable interrupts and halt the CPU forever.
///
/// Used as the final action of `kernel_main`, panic, and any unrecoverable
/// fault. Wraps in a loop so spurious NMIs (which can wake `hlt`) cannot
/// resume execution.
#[inline(always)]
pub fn halt_forever() -> ! {
    // SAFETY: `cli` and `hlt` have no preconditions; we are running in
    // ring 0 with no caller relying on interrupts staying enabled.
    unsafe {
        core::arch::asm!("cli", options(nomem, nostack, preserves_flags));
        loop {
            core::arch::asm!("hlt", options(nomem, nostack, preserves_flags));
        }
    }
}
