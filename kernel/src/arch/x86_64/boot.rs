//! x86_64 boot stub: Multiboot2 entry → 32-bit protected → long mode.
//!
//! This file is the highest-density `unsafe` in the codebase by design;
//! it is part of OSTD per Part III.1 of the architecture spec and is
//! manually audited rather than verified by the compiler. The Rust side
//! is just the carrier: every byte of executable code is hand-written
//! assembly emitted via `global_asm!`.
//!
//! Boot flow:
//!   1. GRUB / QEMU `-kernel` enters at `_start` in 32-bit protected mode
//!      with paging disabled, EAX = 0x36d76289 and EBX = &MultibootInfo.
//!   2. We set up an early stack in `.boot.data`.
//!   3. Build a *boot* page table: identity-map the first 1 GiB AND map
//!      the same range at `KERNEL_VBASE = 0xFFFFFFFF_80000000`. The 1 GiB
//!      huge-page form is used; this requires CPU support for PDPE1GB,
//!      which every x86_64 CPU sold from 2010 onward exposes.
//!   4. Enable PAE + Long Mode + paging via the canonical sequence:
//!      `mov cr4, cr4 | PAE`; `wrmsr EFER.LME`; `mov cr3, pml4`;
//!      `mov cr0, cr0 | PG`. After paging-on we are in IA-32e *compat*
//!      mode (still 32-bit code).
//!   5. Far-jump through a 64-bit GDT into `_start64` at its higher-half
//!      address, fix segments, switch to a higher-half stack, zero BSS,
//!      and finally call `kernel_main`.
//!
//! All page-table memory is statically allocated in `.boot.data` so we
//! do not need a physical-memory allocator before paging is on.

use core::arch::global_asm;

global_asm!(include_str!("boot.S"), options(att_syntax));
