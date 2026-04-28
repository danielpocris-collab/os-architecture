//! Port I/O primitives for x86_64.
//!
//! Used by very-early drivers (UART, PIC remap, debug exit) before any
//! MMIO mapping is established. Kept minimal — the `safe-Rust` crates
//! `x86_64` / `volatile` are intentionally not pulled at this layer to
//! keep M1 dependency-free.

#[inline(always)]
pub unsafe fn outb(port: u16, value: u8) {
    // SAFETY: caller guarantees `port` is valid for an 8-bit write and
    // that the device backing it tolerates the value at this moment.
    unsafe {
        core::arch::asm!(
            "out dx, al",
            in("dx") port,
            in("al") value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

#[inline(always)]
pub unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    // SAFETY: caller guarantees `port` is valid for an 8-bit read.
    unsafe {
        core::arch::asm!(
            "in al, dx",
            out("al") value,
            in("dx") port,
            options(nomem, nostack, preserves_flags),
        );
    }
    value
}
