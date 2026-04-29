//! Earliest drivers, used before MM / IPC / scheduler exist.
//!
//! At M1 there is exactly one: a polled COM1 UART for diagnostic output.
//! All real device drivers (Part IV of the architecture spec) live in
//! userspace and are not in this tree.

pub mod pit;
pub mod uart;
pub mod virtio_blk;
