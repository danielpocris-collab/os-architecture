//! AXON kernel entry binary.
//!
//! This binary embeds the kernel library and provides the freestanding
//! entry point. All real logic lives in `axon_kernel` (the lib crate).

#![no_std]
#![no_main]
#![deny(unsafe_op_in_unsafe_fn)]

use core::panic::PanicInfo;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    axon_kernel::panic::handle(info)
}
