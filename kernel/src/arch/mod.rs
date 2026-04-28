//! Architecture dispatch.
//!
//! Each supported architecture lives in its own submodule and is gated on
//! `target_arch`. Per the AXON spec (Part III.1) cross-architecture code
//! talks to arch only through this module's surface.

#[cfg(target_arch = "x86_64")]
pub mod x86_64;

#[cfg(target_arch = "x86_64")]
pub use x86_64::halt_forever;

#[cfg(not(target_arch = "x86_64"))]
compile_error!("AXON M1 only ships an x86_64 boot stub. ARM64 / RISC-V64 stubs land in M3.");
