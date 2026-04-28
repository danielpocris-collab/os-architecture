//! Panic handler logic (shared implementation).
//!
//! The actual `#[panic_handler]` attribute lives in `main.rs` (the binary
//! root crate) and delegates here. This keeps the handler reachable from
//! assembly-level code while satisfying Rust's requirement that the attribute
//! appear in the root crate of each final artifact.

use core::fmt::Write;
use core::panic::PanicInfo;

use crate::{arch, drivers::uart};

/// Final-stop panic. Emits a diagnostic line on the early console and halts.
pub fn handle(info: &PanicInfo) -> ! {
    let mut w = uart::Writer;
    let _ = writeln!(w, "\r\n[AXON PANIC] {}", info);
    arch::halt_forever()
}
