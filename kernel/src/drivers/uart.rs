//! Polled 16550-compatible UART on COM1 (I/O port 0x3F8).
//!
//! This is *the* early console. It exists from the moment `kernel_main`
//! runs until the in-kernel logging service (axlog stub) takes over.
//! Polled, no interrupts, no buffering; bytes go straight onto the wire.
//!
//! QEMU exposes a virtual 16550 here with `-serial stdio`, which lets us
//! verify boot end-to-end without graphics.

use core::fmt;
use spin::Mutex;

use crate::arch::x86_64::io::{inb, outb};

const COM1: u16 = 0x3F8;

const REG_DATA: u16 = 0;
const REG_IER: u16 = 1;
const REG_FCR: u16 = 2;
const REG_LCR: u16 = 3;
const REG_MCR: u16 = 4;
const REG_LSR: u16 = 5;

const LSR_THR_EMPTY: u8 = 1 << 5;

/// Initialize COM1 to 115200 8N1, FIFOs enabled, loopback off, DTR/RTS asserted.
pub fn init() {
    // SAFETY: COM1 is a fixed legacy ISA UART. The sequence below is the
    // standard 16550 initialization and is safe at any point during boot.
    unsafe {
        outb(COM1 + REG_IER, 0x00); // disable IRQs
        outb(COM1 + REG_LCR, 0x80); // enable DLAB
        outb(COM1 + REG_DATA, 0x01); // divisor low (115200)
        outb(COM1 + REG_IER, 0x00); // divisor high
        outb(COM1 + REG_LCR, 0x03); // 8N1, DLAB off
        outb(COM1 + REG_FCR, 0xC7); // FIFO on, clear, 14-byte threshold
        outb(COM1 + REG_MCR, 0x0B); // DTR | RTS | OUT2
    }
}

#[inline(always)]
fn write_byte(byte: u8) {
    // SAFETY: COM1 is a fixed legacy ISA UART; LSR reads and DATA writes
    // are side-effect-free aside from the intended UART behavior.
    unsafe {
        while inb(COM1 + REG_LSR) & LSR_THR_EMPTY == 0 {
            core::hint::spin_loop();
        }
        outb(COM1 + REG_DATA, byte);
    }
}

pub fn write_str(s: &str) {
    let _guard = LOCK.lock();
    for &byte in s.as_bytes() {
        write_byte(byte);
    }
}

/// `core::fmt::Write` adapter so callers can use `write!` / `writeln!`.
pub struct Writer;

impl fmt::Write for Writer {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let _guard = LOCK.lock();
        for &byte in s.as_bytes() {
            write_byte(byte);
        }
        Ok(())
    }
}

/// Serializes concurrent writers. With a single CPU at M1 this is overkill,
/// but it makes the driver SMP-correct as soon as APs come online.
static LOCK: Mutex<()> = Mutex::new(());
