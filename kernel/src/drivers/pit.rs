//! PIT 8253/8254 driver — channel 0, mode 2 (rate generator), 1000 Hz.
//!
//! PIT input clock: 1,193,182 Hz.
//! Divisor for 1000 Hz: 1193 (1_193_182 / 1000 ≈ 1193).

use crate::arch::x86_64::io;

const PIT_CH0_DATA: u16 = 0x40;
const PIT_CMD:      u16 = 0x43;

/// PIT frequency (Hz). Fixed crystal.
pub const PIT_CLOCK_HZ: u32 = 1_193_182;

/// Target interrupt frequency (Hz).
pub const TICK_HZ: u32 = 1_000;

/// Initialize PIT channel 0 for `TICK_HZ` periodic interrupts.
///
/// # Safety
/// Must be called once with interrupts disabled.
pub unsafe fn init() {
    let divisor = (PIT_CLOCK_HZ / TICK_HZ) as u16; // 1193

    // Command byte:
    //   bits[7:6] = 00  channel 0
    //   bits[5:4] = 11  lobyte/hibyte access
    //   bits[3:1] = 010 mode 2 (rate generator)
    //   bit[0]   = 0   binary counting
    unsafe {
        io::outb(PIT_CMD,       0x34);              // 0b00_11_010_0
        io::outb(PIT_CH0_DATA, (divisor & 0xFF) as u8);
        io::outb(PIT_CH0_DATA, (divisor >> 8)   as u8);
    }
}
