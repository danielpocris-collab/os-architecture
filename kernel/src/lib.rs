//! AXON kernel — library crate.
//!
//! Architecture-specific entry stubs (in `arch::*::boot`) call into
//! [`kernel_main`] once the CPU is in long mode with a stack and a
//! minimal higher-half identity-plus-kernel mapping.
//!
//! Milestone progress:
//!   M1 — boot to UART (complete)
//!   M2 — PMM (buddy allocator, Multiboot2 region import) (complete)
//!   M3 — VMM (kernel page tables, section protection) (current)

#![no_std]
#![deny(unsafe_op_in_unsafe_fn)]
#![allow(clippy::missing_safety_doc)]

extern crate alloc;

pub mod arch;
pub mod boot;
pub mod drivers;
pub mod mm;
pub mod panic;
pub mod sched;
pub mod time;

/// Higher-half kernel virtual base.
///
/// Mirrors `KERNEL_VBASE` in `linker-x86_64.ld`.
pub const KERNEL_VBASE: usize = 0xFFFF_FFFF_8000_0000;

/// Architecture-independent kernel entry.
///
/// Invoked by every supported architecture's boot stub after:
///   * stack established in kernel space,
///   * long/64-bit execution mode active,
///   * BSS zeroed,
///   * interrupts disabled.
/// `handoff_ptr` — physical address of the Multiboot1/2 info structure (EBX).
/// `boot_magic`  — loader magic value that identifies the boot protocol (EAX).
#[unsafe(no_mangle)]
pub extern "C" fn kernel_main(handoff_ptr: usize, boot_magic: usize) -> ! {
    drivers::uart::init();

    let banner = concat!(
        "\r\n",
        "===============================================\r\n",
        " AXON kernel — codename: AXON\r\n",
        " milestone: M3 (VMM / kernel page tables)\r\n",
        " arch: x86_64  build: ", env!("CARGO_PKG_VERSION"), "\r\n",
        "===============================================\r\n",
    );
    drivers::uart::write_str(banner);

    // ------------------------------------------------------------------
    // M2: Initialize the Physical Memory Manager.
    // `handoff_ptr` is the physical address of the Multiboot2 info struct
    // as placed in EBX by GRUB / QEMU `-kernel`.
    // ------------------------------------------------------------------

    // SAFETY: handoff_ptr was set by the boot stub from the value in EBX
    // at the Multiboot2 entry point. The identity map covers at least the
    // first 1 GiB, and Multiboot2 info is always below 4 GiB.
    // SAFETY: handoff_ptr and boot_magic come directly from the boot loader.
    unsafe { mm::pmm::init(handoff_ptr, boot_magic) };

    // Quick self-test: allocate one page and immediately free it.
    pmm_selftest();

    // ------------------------------------------------------------------
    // M3: Build and install the permanent kernel page table.
    // ------------------------------------------------------------------
    // SAFETY: PMM is initialized; called once before any userspace exists.
    unsafe { mm::vmm::init() };

    mm::vmm::selftest();

    // ------------------------------------------------------------------
    // M4: Permanent GDT + TSS + IDT + PIC remap.
    // ------------------------------------------------------------------
    // SAFETY: VMM active; called once; interrupts currently disabled.
    unsafe { arch::x86_64::gdt::init() };
    unsafe { arch::x86_64::idt::init() };

    arch::x86_64::idt::selftest();

    // ------------------------------------------------------------------
    // M5: Kernel heap (GlobalAllocator → alloc crate enabled).
    // ------------------------------------------------------------------
    // SAFETY: PMM + VMM active; called once.
    unsafe { mm::heap::init() };

    mm::heap::selftest();

    // ------------------------------------------------------------------
    // M6: PIT timer + IRQ0 + monotonic clock + TSC calibration.
    // ------------------------------------------------------------------
    // SAFETY: IDT active, interrupts enabled (sti done in idt::init).
    unsafe { drivers::pit::init() };
    // Unmask IRQ0 (PIT timer) so ticks start arriving.
    unsafe { arch::x86_64::idt::unmask_irq(0) };

    // Calibrate TSC against PIT ticks.
    unsafe { time::calibrate_tsc() };

    time::selftest();

    // ------------------------------------------------------------------
    // M7: Cooperative scheduler — context switch, task spawn, yield.
    // ------------------------------------------------------------------
    sched::selftest();

    drivers::uart::write_str("[kernel] M7 complete — halting.\r\n");
    arch::halt_forever()
}

fn pmm_selftest() {
    use core::fmt::Write;
    use mm::pmm::{alloc_pages, free_pages, AllocFlags};

    let mut w = drivers::uart::Writer;

    let flags = AllocFlags { zero: true };
    match alloc_pages(0, flags) {
        None => {
            let _ = writeln!(w, "[pmm-test] FAIL: alloc_pages(0) returned None");
        }
        Some(handle) => {
            let pa = handle.phys.0;
            let _ = writeln!(w, "[pmm-test] alloc_pages(0) -> phys={:#x}", pa);

            // Verify the page was zeroed.
            let virt = (pa + KERNEL_VBASE) as *const u8;
            // SAFETY: pa is freshly allocated with zero=true and mapped at virt.
            let first_byte = unsafe { *virt };
            if first_byte != 0 {
                let _ = writeln!(w, "[pmm-test] FAIL: zero flag did not zero page");
            }

            // Free it back.
            // SAFETY: handle came from alloc_pages and has not been freed.
            unsafe { free_pages(handle) };

            let _ = writeln!(w, "[pmm-test] PASS");
        }
    }
}
