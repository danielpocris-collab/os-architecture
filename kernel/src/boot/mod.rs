//! Boot-time infrastructure: handoff structures, Multiboot2 parser.

pub mod multiboot1;
pub mod multiboot2;

pub use multiboot1::MB1_MAGIC;
pub use multiboot2::MB2_MAGIC;
