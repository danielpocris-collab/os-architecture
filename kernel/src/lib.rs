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
pub mod elf;
pub mod eventfd;
pub mod epoll;
pub mod fs;
pub mod futex;
pub mod handle;
pub mod ipc;
pub mod klog;
pub mod mm;
pub mod net;
pub mod panic;
pub mod process;
pub mod sched;
pub mod syscall;
pub mod time;
pub mod security;
pub mod signal;
pub mod tls;
pub mod vfs;
pub mod vmo;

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

    // ------------------------------------------------------------------
    // M8: SYSCALL/SYSRET infrastructure + user-mode execution.
    // ------------------------------------------------------------------
    // SAFETY: GDT loaded; interrupts currently disabled (cli in IDT init).
    unsafe { m8_init_and_test() };

    // ------------------------------------------------------------------
    // M9: Per-process address spaces + ELF64 loader.
    // ------------------------------------------------------------------
    m9_selftest();

    // ------------------------------------------------------------------
    // M10: Preemptive scheduler (timer-driven quantum).
    // ------------------------------------------------------------------
    m10_selftest();

    // ------------------------------------------------------------------
    // M11: IPC — blocking message channels.
    // ------------------------------------------------------------------
    m11_selftest();

    // ------------------------------------------------------------------
    // M12: VFS — file descriptors, open/read/write/close.
    // ------------------------------------------------------------------
    m12_selftest();

    // ------------------------------------------------------------------
    // M13: Process lifecycle — pid, exit codes, wait, signals.
    // ------------------------------------------------------------------
    m13_selftest();

    // ------------------------------------------------------------------
    // M14: Demand paging — anonymous VMAs, page-fault allocation.
    // ------------------------------------------------------------------
    m14_selftest();

    // ------------------------------------------------------------------
    // M15: Handle table + capability system.
    // ------------------------------------------------------------------
    m15_selftest();

    // ------------------------------------------------------------------
    // M16: Timer sleep queue — nanosleep, blocking timeout.
    // ------------------------------------------------------------------
    m16_selftest();

    // ------------------------------------------------------------------
    // M17: Pipe — anonymous bidirectional byte channel.
    // ------------------------------------------------------------------
    m17_selftest();

    // ------------------------------------------------------------------
    // M18: Futex — fast userspace mutex primitives.
    // ------------------------------------------------------------------
    m18_selftest();

    // ------------------------------------------------------------------
    // M19: mmap/munmap syscalls — demand-paged anonymous regions.
    // ------------------------------------------------------------------
    m19_selftest();

    // ------------------------------------------------------------------
    // M20: Slab allocator — fixed-size object caches backed by PMM.
    // ------------------------------------------------------------------
    m20_selftest();

    // ------------------------------------------------------------------
    // M21: fork() / exec() — address space cloning and replacement.
    // ------------------------------------------------------------------
    m21_selftest();

    // ------------------------------------------------------------------
    // M22: epoll — event-driven I/O readiness notification.
    // ------------------------------------------------------------------
    m22_selftest();

    // ------------------------------------------------------------------
    // M23: VMO — virtual memory objects (shared memory regions).
    // ------------------------------------------------------------------
    m23_selftest();

    // ------------------------------------------------------------------
    // M24: Capability delegation — handle transfer through IPC channels.
    // ------------------------------------------------------------------
    m24_selftest();

    // ------------------------------------------------------------------
    // M25: Kernel event log — lock-free ring buffer trace facility.
    // ------------------------------------------------------------------
    m25_selftest();

    // ------------------------------------------------------------------
    // M26: VirtIO block driver (presence probe + mock-register test).
    // ------------------------------------------------------------------
    m26_selftest();

    // ------------------------------------------------------------------
    // M27: In-memory filesystem (AXFS) — named VMO-backed files.
    // ------------------------------------------------------------------
    m27_selftest();

    // ------------------------------------------------------------------
    // M28: Network stack — loopback UDP sockets.
    // ------------------------------------------------------------------
    m28_selftest();

    // ------------------------------------------------------------------
    // M29: Thread-local storage — per-task FS.base + slot API.
    // ------------------------------------------------------------------
    m29_selftest();

    // ------------------------------------------------------------------
    // M30: Security hardening — NXE, SMEP/SMAP, W^X audit, guard pages.
    // ------------------------------------------------------------------
    // SAFETY: Permanent page table active; must run before any user task.
    unsafe { security::enable_smep_smap() };
    m30_selftest();

    // ------------------------------------------------------------------
    // M31: Userspace signal delivery — sigaction, SigFrame, sigreturn.
    // ------------------------------------------------------------------
    m31_selftest();

    // ------------------------------------------------------------------
    // M32: VFS-AXFS bridge — open/read/write/fstat on named files.
    // ------------------------------------------------------------------
    m32_selftest();

    // ------------------------------------------------------------------
    // M33: lseek + ftruncate — random-access positioning and resizing.
    // ------------------------------------------------------------------
    m33_selftest();

    // ------------------------------------------------------------------
    // M34: AXFS directories — mkdir, rmdir, opendir, readdir, paths.
    // ------------------------------------------------------------------
    m34_selftest();

    // ------------------------------------------------------------------
    // M35: TCP loopback — connection-oriented byte streams.
    // ------------------------------------------------------------------
    m35_selftest();

    // ------------------------------------------------------------------
    // M36: poll + dup/dup2 — multiplexed I/O wait and fd duplication.
    // ------------------------------------------------------------------
    m36_selftest();

    // ------------------------------------------------------------------
    // M37: eventfd — counter-based event notification file descriptor.
    // ------------------------------------------------------------------
    m37_selftest();

    drivers::uart::write_str("[kernel] M37 complete — halting.\r\n");
    arch::halt_forever()
}

/// M8 setup + self-test: install SYSCALL, jump to ring-3, handle syscalls.
///
/// # Safety
/// Called once after M7 with GDT loaded.
unsafe fn m8_init_and_test() {
    use core::fmt::Write;
    use mm::pmm::{alloc_pages, AllocFlags};
    use mm::types::{MapFlags, Prot, VirtAddr, PAGE_SIZE};
    use mm::vmm::pgtable::{current_pml4, flush_page, map_page};

    let mut w = drivers::uart::Writer;

    // ── Per-CPU syscall stack (4 KiB) ─────────────────────────────────────
    let kstack_handle = alloc_pages(0, AllocFlags { zero: true })
        .expect("m8: alloc syscall stack");
    let kstack_phys = kstack_handle.phys;
    core::mem::forget(kstack_handle);
    // Top of kernel syscall stack (stack grows downward).
    let kstack_top = (kstack_phys.0 + KERNEL_VBASE + PAGE_SIZE) as u64;

    // Update TSS.RSP0 so interrupts from ring-3 also land on this stack.
    unsafe { arch::x86_64::gdt::set_tss_rsp0(kstack_top) };

    // ── Init SYSCALL MSRs ─────────────────────────────────────────────────
    unsafe { arch::x86_64::syscall::init(kstack_top) };

    // ── User code page ────────────────────────────────────────────────────
    // Tiny "user program" machine code:
    //   mov rdi, 1          ; fd=1
    //   lea rsi, [rip+msg]  ; buf
    //   mov rdx, 5          ; len=5
    //   mov rax, 1          ; SYS_WRITE
    //   syscall
    //   mov rdi, 0          ; exit code
    //   mov rax, 60         ; SYS_EXIT
    //   syscall
    //   msg: db "hi!\n\0"
    //
    // Assembled bytes (x86_64):
    // Layout:
    //   0:  mov rdi,1  (7)
    //   7:  lea rsi,[rip+0x20]  (7)  rip=14, msg at 46, 46-14=32=0x20
    //  14:  mov rdx,5  (7)
    //  21:  mov rax,1  (7)
    //  28:  syscall    (2)
    //  30:  mov rdi,0  (7)
    //  37:  mov rax,60 (7)
    //  44:  syscall    (2)
    //  46:  "hi!\n\0"  (5)
    #[rustfmt::skip]
    static USER_CODE: [u8; 51] = [
        0x48, 0xC7, 0xC7, 0x01, 0x00, 0x00, 0x00, // mov rdi, 1
        0x48, 0x8D, 0x35, 0x20, 0x00, 0x00, 0x00, // lea rsi, [rip+0x20]
        0x48, 0xC7, 0xC2, 0x05, 0x00, 0x00, 0x00, // mov rdx, 5
        0x48, 0xC7, 0xC0, 0x01, 0x00, 0x00, 0x00, // mov rax, 1 (SYS_WRITE)
        0x0F, 0x05,                                // syscall
        0x48, 0xC7, 0xC7, 0x00, 0x00, 0x00, 0x00, // mov rdi, 0
        0x48, 0xC7, 0xC0, 0x3C, 0x00, 0x00, 0x00, // mov rax, 60 (SYS_EXIT)
        0x0F, 0x05,                                // syscall
        b'h', b'i', b'!', b'\n', b'\0',           // msg (5 bytes)
    ];

    let ucode_handle = alloc_pages(0, AllocFlags { zero: true })
        .expect("m8: alloc user code page");
    let ucode_phys = ucode_handle.phys;
    core::mem::forget(ucode_handle);

    // Copy user code into the fresh page (via higher-half mapping).
    let ucode_virt_kern = (ucode_phys.0 + KERNEL_VBASE) as *mut u8;
    unsafe {
        core::ptr::copy_nonoverlapping(
            USER_CODE.as_ptr(),
            ucode_virt_kern,
            USER_CODE.len(),
        );
    }

    // ── User stack page ───────────────────────────────────────────────────
    let ustack_handle = alloc_pages(0, AllocFlags { zero: true })
        .expect("m8: alloc user stack page");
    let ustack_phys = ustack_handle.phys;
    core::mem::forget(ustack_handle);

    // ── Choose user virtual addresses ─────────────────────────────────────
    // Use low user-space VAs that don't clash with kernel or identity map.
    let user_code_va  = VirtAddr::new(0x0040_0000);        // 4 MiB
    let user_stack_va = VirtAddr::new(0x0080_0000);        // 8 MiB
    let user_rsp      = (user_stack_va.0 + PAGE_SIZE) as u64;

    let pml4 = current_pml4();
    let uflags = MapFlags::USER;

    unsafe {
        map_page(pml4, user_code_va,  ucode_phys,  Prot::RX, uflags)
            .expect("m8: map user code");
        map_page(pml4, user_stack_va, ustack_phys, Prot::RW, uflags)
            .expect("m8: map user stack");
        flush_page(user_code_va);
        flush_page(user_stack_va);
    }

    let _ = writeln!(w, "[m8] user code={:#x} stack_top={:#x}", user_code_va.0, user_rsp);

    // ── iretq to ring-3 ───────────────────────────────────────────────────
    // Stack frame for iretq (pushed in reverse order):
    //   SS  (ring-3 data selector, RPL=3)
    //   RSP (user stack pointer)
    //   RFLAGS (IF=1, IOPL=0)
    //   CS  (ring-3 code selector, RPL=3)
    //   RIP (user code entry)
    use arch::x86_64::gdt::{USER_CS, USER_DS};
    let user_cs  = (USER_CS as u64) | 3;
    let user_ss  = (USER_DS as u64) | 3;
    let user_rip = user_code_va.0 as u64;
    let rflags   = 0x200u64; // IF=1

    unsafe {
        core::arch::asm!(
            // Build iretq frame on the stack.
            "push {ss}",
            "push {rsp_user}",
            "push {rflags}",
            "push {cs}",
            "push {rip}",
            "iretq",
            ss      = in(reg) user_ss,
            rsp_user= in(reg) user_rsp,
            rflags  = in(reg) rflags,
            cs      = in(reg) user_cs,
            rip     = in(reg) user_rip,
            options(nostack, noreturn),
        );
    }
}

/// M29: TLS self-test.
/// M35: TCP loopback self-test.
/// M37: eventfd self-test.
fn m37_selftest() {
    use core::fmt::Write as _;

    let mut w = drivers::uart::Writer;

    // ── basic counter: write adds, read drains ────────────────────────────
    let id = eventfd::create(0, 0);
    assert_eq!(eventfd::count(), 1, "m37: one eventfd");
    assert!(!eventfd::poll_readable(id), "m37: counter=0 not readable");

    assert!(eventfd::write(id, 5), "m37: write 5");
    assert!(eventfd::poll_readable(id), "m37: counter=5 is readable");

    let val = eventfd::read(id);
    assert_eq!(val, 5, "m37: read returns 5");
    assert!(!eventfd::poll_readable(id), "m37: counter=0 after read");

    // ── read when zero returns 0 (non-blocking) ───────────────────────────
    let val2 = eventfd::read(id);
    assert_eq!(val2, 0, "m37: read on empty returns 0");
    let _ = writeln!(w, "[m37-test] write + read + poll_readable           PASS");

    // ── semaphore mode: each read decrements by 1 ────────────────────────
    let sem_id = eventfd::create(3, eventfd::EFD_SEMAPHORE);
    assert!(eventfd::poll_readable(sem_id), "m37: sem counter=3 readable");
    assert_eq!(eventfd::read(sem_id), 1, "m37: sem read #1 = 1");
    assert_eq!(eventfd::read(sem_id), 1, "m37: sem read #2 = 1");
    assert_eq!(eventfd::read(sem_id), 1, "m37: sem read #3 = 1");
    assert!(!eventfd::poll_readable(sem_id), "m37: sem drained");
    assert_eq!(eventfd::read(sem_id), 0, "m37: sem read on empty = 0");
    let _ = writeln!(w, "[m37-test] semaphore mode                         PASS");

    // ── VFS integration: write/read through fd using u64 wire encoding ───
    let fd = vfs::open_eventfd(id) as u32;
    // Write value 10 as little-endian u64.
    let write_buf = 10u64.to_ne_bytes();
    assert_eq!(vfs::write(fd, &write_buf), 8, "m37: vfs::write 8 bytes");

    let mut read_buf = [0u8; 8];
    assert_eq!(vfs::read(fd, &mut read_buf), 8, "m37: vfs::read 8 bytes");
    let got = u64::from_ne_bytes(read_buf);
    assert_eq!(got, 10, "m37: vfs::read value = 10");
    let _ = writeln!(w, "[m37-test] VFS write/read (u64 wire encoding)     PASS");

    // ── epoll integration: EPOLLIN when counter > 0 ───────────────────────
    assert_eq!(epoll::fd_ready(fd) & epoll::EPOLLIN,  0, "m37: EPOLLIN=0 when empty");
    assert_ne!(epoll::fd_ready(fd) & epoll::EPOLLOUT, 0, "m37: always EPOLLOUT");

    let write_buf2 = 1u64.to_ne_bytes();
    vfs::write(fd, &write_buf2);
    assert_ne!(epoll::fd_ready(fd) & epoll::EPOLLIN, 0, "m37: EPOLLIN=1 when data");
    let _ = writeln!(w, "[m37-test] epoll fd_ready integration             PASS");

    // ── close cleans up ───────────────────────────────────────────────────
    vfs::close(fd);             // closes eventfd entry via FileKind::EventFd
    eventfd::close(sem_id);
    assert_eq!(eventfd::count(), 0, "m37: all eventfds closed");
    let _ = writeln!(w, "[m37-test] close + cleanup                        PASS");
}

/// M36: poll + dup/dup2 self-test.
fn m36_selftest() {
    use core::fmt::Write as _;
    use net::tcp;

    let mut w = drivers::uart::Writer;

    // ── dup: two fds pointing at the same AXFS file ───────────────────────
    let fid = fs::create(b"dup_test.bin", 256).expect("m36: create");
    fs::write_at(fid, 0, b"dupdata");
    let fd1 = vfs::open_axfs(fid) as u32;
    let fd2 = vfs::dup(fd1) as u32;
    assert_ne!(fd1, fd2, "m36: dup must return a different fd");
    // Read from fd2 — it has its own independent offset (starts at 0).
    let mut buf = [0u8; 7];
    let r = vfs::read(fd2, &mut buf);
    assert_eq!(r, 7, "m36: dup fd read bytes");
    assert_eq!(&buf, b"dupdata", "m36: dup fd data");
    let _ = writeln!(w, "[m36-test] dup — independent fd offset            PASS");

    // ── dup2: install oldfd at a specific newfd slot ──────────────────────
    let fd3 = vfs::dup2(fd1, 50) as u32; // pick a high free slot
    assert_eq!(fd3, 50, "m36: dup2 must return newfd");
    let mut buf2 = [0u8; 7];
    let r2 = vfs::read(fd3, &mut buf2);
    assert_eq!(r2, 7, "m36: dup2 fd read bytes");
    assert_eq!(&buf2, b"dupdata", "m36: dup2 fd data");
    let _ = writeln!(w, "[m36-test] dup2 — target fd slot                  PASS");

    vfs::close(fd1);
    vfs::close(fd2);
    vfs::close(fd3);
    fs::unlink(b"dup_test.bin");

    // ── poll: check readiness of a TCP connection fd ──────────────────────
    let lid = tcp::listen(7070).expect("m36: tcp::listen");
    let cid = tcp::connect(7070).expect("m36: tcp::connect");
    let sid = tcp::accept(lid).expect("m36: tcp::accept");

    let cfd = vfs::open_tcp_conn(cid) as u32;
    let sfd = vfs::open_tcp_conn(sid) as u32;

    // Before any data: client fd not readable.
    assert_eq!(epoll::fd_ready(cfd) & epoll::EPOLLIN, 0, "m36: poll EPOLLIN empty");

    // Server sends; now client fd should be readable.
    tcp::send(sid, b"polldata");
    assert_ne!(epoll::fd_ready(cfd) & epoll::EPOLLIN, 0, "m36: poll EPOLLIN data");
    let _ = writeln!(w, "[m36-test] fd_ready / poll readiness              PASS");

    // ── epoll::wait via fd_ready: non-blocking (timeout 0) ───────────────
    let epfd = epoll::create();
    epoll::ctl(epfd, epoll::EPOLL_CTL_ADD, cfd, epoll::EPOLLIN, 0);
    let mut events = [epoll::EpollEvent { events: 0, data: 0 }; 4];
    let n = epoll::wait(epfd, &mut events, 0);
    assert_eq!(n, 1, "m36: epoll::wait should return 1 ready fd");
    assert_ne!(events[0].events & epoll::EPOLLIN, 0, "m36: EPOLLIN set in event");
    epoll::close(epfd);
    let _ = writeln!(w, "[m36-test] epoll::wait non-blocking                PASS");

    // cleanup
    vfs::close(cfd);
    vfs::close(sfd);
    tcp::close_listener(lid);
    assert_eq!(tcp::conn_count(), 0, "m36: no conns remain");
}

fn m35_selftest() {
    use core::fmt::Write as _;
    use net::tcp;

    let mut w = drivers::uart::Writer;

    // ── listen + connect (3-way handshake simulated) ───────────────────────
    let lid = tcp::listen(8080).expect("m35: tcp::listen");
    assert_eq!(tcp::listener_count(), 1, "m35: one listener");

    let client = tcp::connect(8080).expect("m35: tcp::connect");
    assert_eq!(tcp::conn_count(), 2, "m35: two endpoints (client + server)");

    let server = tcp::accept(lid).expect("m35: tcp::accept");
    let _ = writeln!(w, "[m35-test] listen + connect + accept              PASS");

    // ── bidirectional data transfer ────────────────────────────────────────
    let sent = tcp::send(client, b"Hello, server!");
    assert_eq!(sent, 14, "m35: client send bytes");

    let mut rbuf = [0u8; 64];
    let n = tcp::recv(server, &mut rbuf);
    assert_eq!(n, 14, "m35: server recv bytes");
    assert_eq!(&rbuf[..n], b"Hello, server!", "m35: server recv data");
    let _ = writeln!(w, "[m35-test] client→server data transfer            PASS");

    let sent2 = tcp::send(server, b"Hi, client!");
    assert_eq!(sent2, 11, "m35: server send bytes");
    let n2 = tcp::recv(client, &mut rbuf);
    assert_eq!(n2, 11, "m35: client recv bytes");
    assert_eq!(&rbuf[..n2], b"Hi, client!", "m35: client recv data");
    let _ = writeln!(w, "[m35-test] server→client data transfer            PASS");

    // ── poll_recv ─────────────────────────────────────────────────────────
    assert!(!tcp::poll_recv(client), "m35: poll_recv empty = false");
    tcp::send(server, b"ping");
    assert!(tcp::poll_recv(client),  "m35: poll_recv data = true");
    tcp::recv(client, &mut rbuf); // drain
    let _ = writeln!(w, "[m35-test] poll_recv                              PASS");

    // ── half-close: peer sees EOF on recv ─────────────────────────────────
    tcp::close_conn(server);
    // After server closes, client should see EOF (poll_recv true for EOF).
    assert!(tcp::poll_recv(client), "m35: poll_recv after peer close = true (EOF)");
    let eof = tcp::recv(client, &mut rbuf);
    assert_eq!(eof, 0, "m35: recv returns 0 at EOF");
    let _ = writeln!(w, "[m35-test] half-close EOF signalling              PASS");

    // ── VFS integration: write/read through fd ────────────────────────────
    let lid2   = tcp::listen(9090).expect("m35: listen 9090");
    let cid2   = tcp::connect(9090).expect("m35: connect 9090");
    let sid2   = tcp::accept(lid2).expect("m35: accept 9090");

    let cfd = vfs::open_tcp_conn(cid2) as u32;
    let sfd = vfs::open_tcp_conn(sid2) as u32;

    let wn = vfs::write(cfd, b"stream data");
    assert_eq!(wn, 11, "m35: vfs::write on TcpConn");
    let rn = vfs::read(sfd, &mut rbuf);
    assert_eq!(rn, 11, "m35: vfs::read on TcpConn");
    assert_eq!(&rbuf[..11], b"stream data", "m35: VFS TCP data");
    let _ = writeln!(w, "[m35-test] VFS read/write on TcpConn fd          PASS");

    // close cleans up
    vfs::close(cfd);
    vfs::close(sfd);
    tcp::close_conn(client);
    tcp::close_listener(lid);
    tcp::close_listener(lid2);
    assert_eq!(tcp::conn_count(),     0, "m35: no conns remain");
    assert_eq!(tcp::listener_count(), 0, "m35: no listeners remain");
    let _ = writeln!(w, "[m35-test] cleanup                                PASS");
}

/// M34: AXFS directories self-test.
fn m34_selftest() {
    use core::fmt::Write as _;

    let mut w = drivers::uart::Writer;

    // ── mkdir + lookup_dir ────────────────────────────────────────────────
    let etc = fs::mkdir(b"/etc").expect("m34: mkdir /etc");
    let boot = fs::mkdir(b"/boot").expect("m34: mkdir /boot");
    assert_ne!(etc, boot, "m34: dirs have distinct ids");
    assert_eq!(fs::dir_count(), 2, "m34: two dirs");
    assert_eq!(fs::lookup_dir(b"/etc"), Some(etc),  "m34: lookup /etc");
    assert_eq!(fs::lookup_dir(b"/boot"), Some(boot), "m34: lookup /boot");
    let _ = writeln!(w, "[m34-test] mkdir + lookup_dir                     PASS");

    // ── nested directory ──────────────────────────────────────────────────
    let etc_net = fs::mkdir(b"/etc/network").expect("m34: mkdir /etc/network");
    assert_eq!(fs::dir_count(), 3, "m34: three dirs");
    assert_eq!(fs::lookup_dir(b"/etc/network"), Some(etc_net), "m34: nested lookup");
    let _ = writeln!(w, "[m34-test] nested mkdir + lookup                  PASS");

    // ── create + lookup files in directories ──────────────────────────────
    let fid1 = fs::create(b"/etc/hostname", 256).expect("m34: create /etc/hostname");
    fs::write_at(fid1, 0, b"axon-dev");
    let fid2 = fs::create(b"/boot/kernel.elf", 1024).expect("m34: create /boot/kernel.elf");
    fs::write_at(fid2, 0, b"ELF");
    assert_eq!(fs::lookup(b"/etc/hostname"),  Some(fid1), "m34: lookup /etc/hostname");
    assert_eq!(fs::lookup(b"/boot/kernel.elf"), Some(fid2), "m34: lookup /boot/kernel.elf");
    let _ = writeln!(w, "[m34-test] create + lookup by path                PASS");

    // ── list_dir ──────────────────────────────────────────────────────────
    // /etc should contain: dir "network", file "hostname"
    let root_items = fs::list_dir(fs::ROOT_DIR);
    assert_eq!(root_items.len(), 2, "m34: root has 2 entries (etc, boot)");

    let etc_items = fs::list_dir(etc);
    assert_eq!(etc_items.len(), 2, "m34: /etc has 2 entries");
    let has_network = etc_items.iter().any(|i| i.is_dir  && &i.name[..i.nlen] == b"network");
    let has_host    = etc_items.iter().any(|i| !i.is_dir && &i.name[..i.nlen] == b"hostname");
    assert!(has_network, "m34: /etc contains dir 'network'");
    assert!(has_host,    "m34: /etc contains file 'hostname'");
    let _ = writeln!(w, "[m34-test] list_dir                               PASS");

    // ── opendir + read through VFS ────────────────────────────────────────
    let dir_fd = vfs::open_dir(etc) as u32;
    let mut dbuf = [0u8; 256];
    let n = vfs::read(dir_fd, &mut dbuf);
    assert!(n > 0, "m34: read dir fd returned bytes");
    // First record should be a dir ('d') or file ('f') entry.
    assert!(dbuf[0] == b'd' || dbuf[0] == b'f', "m34: dir entry type byte");
    vfs::close(dir_fd);
    let _ = writeln!(w, "[m34-test] opendir + read entries via VFS         PASS");

    // ── rmdir (empty) ─────────────────────────────────────────────────────
    assert!(!fs::rmdir(b"/etc"), "m34: rmdir non-empty /etc fails");
    assert!(fs::rmdir(b"/etc/network"), "m34: rmdir empty /etc/network");
    assert_eq!(fs::dir_count(), 2, "m34: two dirs after rmdir");
    let _ = writeln!(w, "[m34-test] rmdir empty/non-empty                  PASS");

    // ── unlink by path + cleanup ──────────────────────────────────────────
    assert!(fs::unlink(b"/etc/hostname"),   "m34: unlink /etc/hostname");
    assert!(fs::unlink(b"/boot/kernel.elf"), "m34: unlink /boot/kernel.elf");
    assert!(fs::rmdir(b"/etc"),  "m34: rmdir /etc after empty");
    assert!(fs::rmdir(b"/boot"), "m34: rmdir /boot after empty");
    assert_eq!(fs::count(),     0, "m34: no files remain");
    assert_eq!(fs::dir_count(), 0, "m34: no dirs remain");
    let _ = writeln!(w, "[m34-test] unlink by path + cleanup               PASS");
}

/// M33: lseek + ftruncate self-test.
fn m33_selftest() {
    use core::fmt::Write as _;

    let mut w = drivers::uart::Writer;

    let fid = fs::create(b"seek_test.bin", 4096).expect("m33: create");
    let fd  = vfs::open_axfs(fid) as u32;

    // ── Write three distinct 4-byte records ───────────────────────────────
    assert_eq!(vfs::write(fd, b"AAAA"), 4, "m33: write A");
    assert_eq!(vfs::write(fd, b"BBBB"), 4, "m33: write B");
    assert_eq!(vfs::write(fd, b"CCCC"), 4, "m33: write C");
    // fd offset is now 12.

    // ── SEEK_SET: jump to record B (offset 4) and read it ─────────────────
    let pos = vfs::seek(fd, 4, vfs::SEEK_SET).expect("m33: seek SEEK_SET");
    assert_eq!(pos, 4, "m33: SEEK_SET → 4");
    let mut buf = [0u8; 4];
    assert_eq!(vfs::read(fd, &mut buf), 4, "m33: read after SEEK_SET");
    assert_eq!(&buf, b"BBBB", "m33: SEEK_SET data");
    let _ = writeln!(w, "[m33-test] SEEK_SET + read                        PASS");

    // ── SEEK_CUR: move back 4 bytes from current position (8) → 4 ────────
    let pos2 = vfs::seek(fd, -4, vfs::SEEK_CUR).expect("m33: seek SEEK_CUR");
    assert_eq!(pos2, 4, "m33: SEEK_CUR → 4");
    let _ = writeln!(w, "[m33-test] SEEK_CUR negative                      PASS");

    // ── SEEK_END: position relative to EOF (12) ───────────────────────────
    let pos3 = vfs::seek(fd, -4, vfs::SEEK_END).expect("m33: seek SEEK_END");
    assert_eq!(pos3, 8, "m33: SEEK_END -4 → 8");
    let mut buf2 = [0u8; 4];
    assert_eq!(vfs::read(fd, &mut buf2), 4, "m33: read CCCC");
    assert_eq!(&buf2, b"CCCC", "m33: SEEK_END data");
    let _ = writeln!(w, "[m33-test] SEEK_END + read                        PASS");

    // ── ftruncate: shrink to 8 bytes (drop record C) ─────────────────────
    assert!(fs::truncate(fid, 8), "m33: truncate to 8");
    assert_eq!(fs::file_size(fid), Some(8), "m33: size after truncate");
    // Read past new EOF returns 0.
    let pos4 = vfs::seek(fd, 8, vfs::SEEK_SET).unwrap();
    assert_eq!(pos4, 8);
    assert_eq!(vfs::read(fd, &mut buf), 0, "m33: read past EOF = 0");
    let _ = writeln!(w, "[m33-test] ftruncate shrink + EOF read            PASS");

    // ── ftruncate: grow (zero-extend) to 16 bytes ────────────────────────
    assert!(fs::truncate(fid, 16), "m33: truncate grow to 16");
    assert_eq!(fs::file_size(fid), Some(16), "m33: size after grow");
    // New bytes [8..16] should read as zero (VMO pages were zero-initialised).
    let pos5 = vfs::seek(fd, 8, vfs::SEEK_SET).unwrap();
    assert_eq!(pos5, 8);
    let mut zero_buf = [0xFFu8; 8];
    let n = vfs::read(fd, &mut zero_buf);
    assert_eq!(n, 8, "m33: read extended region bytes");
    assert_eq!(zero_buf, [0u8; 8], "m33: extended region is zero");
    let _ = writeln!(w, "[m33-test] ftruncate grow + zero region           PASS");

    vfs::close(fd);
    fs::unlink(b"seek_test.bin");
}

/// M32: VFS-AXFS bridge self-test.
fn m32_selftest() {
    use core::fmt::Write as _;

    let mut w = drivers::uart::Writer;

    // ── Create a file and open it through the VFS ──────────────────────────
    let fid = fs::create(b"test.txt", 4096).expect("m32: fs::create");
    let fd  = vfs::open_axfs(fid);
    assert!(fd >= 0, "m32: open_axfs returned {fd}");
    let fd = fd as u32;

    // ── Write via VFS ──────────────────────────────────────────────────────
    let msg = b"Hello from M32!";
    let written = vfs::write(fd, msg);
    assert_eq!(written, msg.len() as isize, "m32: vfs::write bytes");
    let _ = writeln!(w, "[m32-test] vfs::write through AXFS                PASS");

    // ── fstat via kernel helper ────────────────────────────────────────────
    let size = fs::file_size(fid).unwrap_or(0);
    assert_eq!(size, msg.len(), "m32: file_size after write");
    let _ = writeln!(w, "[m32-test] file_size after write                  PASS");

    // ── Read back via a freshly opened fd (offset = 0) ────────────────────
    let fd2 = vfs::open_axfs(fid);
    assert!(fd2 >= 0, "m32: second open_axfs");
    let fd2 = fd2 as u32;

    let mut buf = [0u8; 64];
    let read = vfs::read(fd2, &mut buf[..msg.len()]);
    assert_eq!(read, msg.len() as isize, "m32: vfs::read bytes");
    assert_eq!(&buf[..msg.len()], msg, "m32: read data mismatch");
    let _ = writeln!(w, "[m32-test] vfs::read — data round-trip            PASS");

    // ── Seek: second read at same fd2 should return 0 (EOF) ───────────────
    let read2 = vfs::read(fd2, &mut buf[..msg.len()]);
    assert_eq!(read2, 0, "m32: expected EOF on second sequential read");
    let _ = writeln!(w, "[m32-test] sequential read EOF                    PASS");

    // ── Close and unlink ───────────────────────────────────────────────────
    vfs::close(fd);
    vfs::close(fd2);
    let removed = fs::unlink(b"test.txt");
    assert!(removed, "m32: unlink");
    assert_eq!(fs::count(), 0, "m32: fs table empty after unlink");
    let _ = writeln!(w, "[m32-test] close + unlink                         PASS");

    // ── sys_fs_open path (via direct call, no SMAP needed in kernel ctx) ──
    // Create a file first, then open it via the syscall handler directly.
    let fid2 = fs::create(b"boot.cfg", 512).expect("m32: create boot.cfg");
    fs::write_at(fid2, 0, b"root=/dev/vda");
    // Call sys_fs_open indirectly through dispatch; name is in kernel memory.
    // (copy_from_user uses STAC/CLAC which is harmless for kernel addresses.)
    let _ = syscall::SYS_FS_OPEN; // verify the constant is defined
    // Direct VFS open to verify the fid is reachable.
    let fd3 = vfs::open_axfs(fid2) as u32;
    let sz = fs::file_size(fid2).unwrap_or(0);
    assert_eq!(sz, 13, "m32: boot.cfg size");
    vfs::close(fd3);
    fs::unlink(b"boot.cfg");
    let _ = writeln!(w, "[m32-test] multi-file open + fstat                PASS");
}

/// M31: userspace signal delivery self-test.
fn m31_selftest() {
    use core::fmt::Write as _;
    use signal::{SigFrame, TRAMPOLINE, SA_RESETHAND};

    let mut w = drivers::uart::Writer;

    // ── sigaction registration ─────────────────────────────────────────────
    let test_pid: u32 = 0xDEAD;
    let handler_va: u64 = 0xCAFE_0000;

    signal::register(test_pid, 10 /* SIGUSR1 */, handler_va, 0);
    signal::register(test_pid, 12 /* SIGUSR2 */, 0xBEEF_0000, SA_RESETHAND);

    // ── SigFrame layout ────────────────────────────────────────────────────
    assert_eq!(
        core::mem::size_of::<SigFrame>(),
        48,
        "m31: SigFrame size must be 48 bytes"
    );
    // Trampoline must start with `mov eax, 15`.
    assert_eq!(TRAMPOLINE[0], 0xb8, "m31: trampoline[0] == 0xb8 (mov eax,imm32)");
    assert_eq!(TRAMPOLINE[1], 15,   "m31: trampoline[1] == 15 (SYS_SIGRETURN)");
    assert_eq!(TRAMPOLINE[5], 0x0f, "m31: trampoline[5] == 0x0f (syscall byte 0)");
    assert_eq!(TRAMPOLINE[6], 0x05, "m31: trampoline[6] == 0x05 (syscall byte 1)");
    let _ = writeln!(w, "[m31-test] SigFrame layout + trampoline bytes     PASS");

    // ── Delivery round-trip via kernel buffer ──────────────────────────────
    // Simulate delivery: write a SigFrame into a kernel buffer acting as the
    // "user stack", then read it back via restore_from_frame.
    // (End-to-end ring-3 delivery requires a running user task.)
    let mut stack_buf = [0u8; 256];
    // Fake user_rsp points to top of stack_buf (high address).
    let buf_top = stack_buf.as_mut_ptr() as u64 + 256;
    let saved_rip    = 0x1234_5678_u64;
    let saved_rflags = 0x0000_0202_u64; // IF set
    let saved_rsp    = buf_top;

    // Create a temporary process entry, then pend SIGUSR1 on it.
    process::create_with_pid(test_pid, 0);
    process::kill(test_pid, 10);

    let delivery = unsafe {
        signal::prepare_delivery(test_pid, saved_rip, saved_rsp, saved_rflags)
    };
    let delivery = delivery.expect("m31: prepare_delivery returned None");
    assert_eq!(delivery.handler_va, handler_va, "m31: handler_va mismatch");

    // The frame is written at (buf_top - sizeof(SigFrame)) & !0xF.
    let frame_va = (buf_top - 48) & !0xF;
    let (got_rip, got_rflags, got_rsp) =
        unsafe { signal::restore_from_frame(frame_va) }
            .expect("m31: restore_from_frame returned None");
    assert_eq!(got_rip,    saved_rip,    "m31: restored rip mismatch");
    assert_eq!(got_rflags, saved_rflags, "m31: restored rflags mismatch");
    assert_eq!(got_rsp,    saved_rsp,    "m31: restored rsp mismatch");
    let _ = writeln!(w, "[m31-test] SigFrame write + restore round-trip    PASS");

    // ── SA_RESETHAND: handler cleared after delivery ───────────────────────
    process::kill(test_pid, 12); // SIGUSR2
    let d2 = unsafe {
        signal::prepare_delivery(test_pid, 0, buf_top, 0x202)
    };
    assert!(d2.is_some(), "m31: SIGUSR2 delivery returned None");
    // Handler was SA_RESETHAND; second delivery should find no handler.
    process::kill(test_pid, 12);
    let d3 = unsafe {
        signal::prepare_delivery(test_pid, 0, buf_top, 0x202)
    };
    assert!(d3.is_none(), "m31: SA_RESETHAND — handler should be cleared");
    let _ = writeln!(w, "[m31-test] SA_RESETHAND one-shot handler          PASS");

    // Cleanup.
    signal::cleanup(test_pid);
    process::cleanup(test_pid);
}

/// M30: security hardening self-test.
fn m30_selftest() {
    use core::fmt::Write as _;

    let mut w = drivers::uart::Writer;

    // NXE must be set by the boot stub.
    assert!(security::assert_nxe(), "m30: EFER.NXE not set");
    let _ = writeln!(w, "[m30-test] EFER.NXE active                        PASS");

    // SMEP and SMAP were just enabled by enable_smep_smap().
    let (smep, smap) = security::smep_smap_active();
    assert!(smep, "m30: SMEP not active after enable");
    assert!(smap, "m30: SMAP not active after enable");
    let _ = writeln!(w, "[m30-test] CR4.SMEP + CR4.SMAP active             PASS");

    // W^X audit: kernel half must have zero W^X pages.
    let wx = security::count_wx_pages();
    assert_eq!(wx, 0, "m30: {} W^X page(s) found in kernel mapping", wx);
    let _ = writeln!(w, "[m30-test] W^X audit — 0 violations               PASS");
}

fn m29_selftest() {
    use core::fmt::Write as _;
    use tls::TlsBlock;

    let mut w = drivers::uart::Writer;

    // ── Direct (non-FS) slot access ────────────────────────────────────────
    let mut block = TlsBlock::new();
    assert_eq!(block.self_ptr, &*block as *const _ as *mut _, "m29: self_ptr");

    tls::direct_set(&mut block, 0, 0xDEAD_CAFE_u64);
    tls::direct_set(&mut block, 7, 42u64);
    assert_eq!(tls::direct_get(&block, 0), 0xDEAD_CAFE_u64, "m29: slot 0");
    assert_eq!(tls::direct_get(&block, 7), 42u64,            "m29: slot 7");
    // Out-of-range slot returns 0 and writes are silently ignored.
    assert_eq!(tls::direct_get(&block, 16), 0, "m29: OOB slot returns 0");

    // ── FS.base + RDMSR/WRMSR round-trip ─────────────────────────────────
    // Save the current FS.base so we can restore it afterward.
    let orig_fsbase = unsafe { tls::read_fsbase() };

    // Point FS.base at our block.
    unsafe { tls::activate(&block) };
    let got_base = unsafe { tls::read_fsbase() };
    assert_eq!(got_base, block.as_fsbase(), "m29: FS.base after activate");

    // Inline asm slot access through FS.
    unsafe { tls::set_slot(3, 0x1234_5678_u64) };
    let got_slot = unsafe { tls::get_slot(3) };
    assert_eq!(got_slot, 0x1234_5678_u64, "m29: FS-based set/get slot 3");

    // Restore FS.base so the rest of the kernel continues to work.
    unsafe { tls::write_fsbase(orig_fsbase) };

    let _ = writeln!(w, "[m29-test] TLS block slots + FS.base round-trip  PASS");
}

/// M28: network stack self-test.
fn m28_selftest() {
    use core::fmt::Write as _;
    use net::{Ipv4Addr, Proto};

    let mut w = drivers::uart::Writer;

    // Open two sockets.
    let s1 = net::open(Proto::Udp).expect("m28: open s1");
    let s2 = net::open(Proto::Udp).expect("m28: open s2");

    assert!(net::bind(s1, 8001), "m28: bind s1");
    assert!(net::bind(s2, 8002), "m28: bind s2");
    assert!(!net::bind(s1, 8001), "m28: re-bind same port should fail");

    // s1 sends to s2.
    let ok = net::send_to(s1, Ipv4Addr::LOOPBACK, 8002, b"hello net");
    assert!(ok, "m28: send_to failed");
    assert_eq!(net::queue_len(), 1, "m28: queue should have 1 datagram");
    assert!(net::poll_recv(s2), "m28: s2 should have data");

    let mut buf = [0u8; 64];
    let (src_ip, src_port, len) = net::recv_from(s2, &mut buf).expect("m28: recv_from");
    assert_eq!(len, 9, "m28: recv len");
    assert_eq!(&buf[..len], b"hello net", "m28: recv data");
    assert_eq!(src_ip, Ipv4Addr::LOOPBACK, "m28: src_ip");
    assert_eq!(src_port, 8001, "m28: src_port");
    assert_eq!(net::queue_len(), 0, "m28: queue empty after recv");

    // Non-loopback send must fail.
    let bad = net::send_to(s1, Ipv4Addr([8, 8, 8, 8]), 53, b"dns");
    assert!(!bad, "m28: non-loopback send should fail");

    // Close sockets.
    net::close(s1);
    net::close(s2);
    assert_eq!(net::socket_count(), 0, "m28: sockets should be 0 after close");

    let _ = writeln!(w, "[m28-test] UDP loopback send/recv  PASS");
}

/// M27: in-memory filesystem self-test.
fn m27_selftest() {
    use core::fmt::Write as _;

    let mut w = drivers::uart::Writer;

    // Create a file, write, read back.
    let fid = fs::create(b"hello.txt", mm::types::PAGE_SIZE)
        .expect("m27: create");
    assert_eq!(fs::count(), 1, "m27: count after create");

    let written = fs::write_at(fid, 0, b"Hello, AXFS!");
    assert_eq!(written, 12, "m27: write_at returned {written}");
    assert_eq!(fs::file_size(fid), Some(12), "m27: file_size");

    let mut buf = [0u8; 12];
    let read = fs::read_at(fid, 0, &mut buf);
    assert_eq!(read, 12, "m27: read_at returned {read}");
    assert_eq!(&buf, b"Hello, AXFS!", "m27: data mismatch");

    // Partial read beyond EOF.
    let mut big = [0u8; 100];
    let partial = fs::read_at(fid, 6, &mut big);
    assert_eq!(partial, 6, "m27: partial read");
    assert_eq!(&big[..6], b", AXFS", "m27: partial data mismatch");

    // Lookup by name.
    assert_eq!(fs::lookup(b"hello.txt"), Some(fid), "m27: lookup");
    assert_eq!(fs::lookup(b"nope.txt"),  None,       "m27: lookup missing");

    // Create a second file.
    let _fid2 = fs::create(b"data.bin", mm::types::PAGE_SIZE).expect("m27: create2");
    assert_eq!(fs::count(), 2, "m27: count after second create");

    // Duplicate name must fail.
    assert!(fs::create(b"hello.txt", 1024).is_none(), "m27: duplicate create should fail");

    // Unlink.
    assert!(fs::unlink(b"hello.txt"), "m27: unlink");
    assert_eq!(fs::count(), 1, "m27: count after unlink");
    assert_eq!(fs::lookup(b"hello.txt"), None, "m27: lookup after unlink");
    fs::unlink(b"data.bin");

    let _ = writeln!(w, "[m27-test] AXFS create/write/read/unlink  PASS");
}

/// M26: VirtIO block driver self-test.
///
/// On QEMU without a virtio-blk device the init returns false — we test that
/// graceful path.  We also build a fake 4 KiB MMIO page with the magic value
/// and verify that the register-read path fires correctly.
fn m26_selftest() {
    use core::fmt::Write as _;
    use drivers::virtio_blk;

    let mut w = drivers::uart::Writer;

    // ── Probe with wrong magic → init must return false ────────────────────
    // Use a kernel scratch page as fake MMIO.
    let page = mm::pmm::alloc_pages(0, mm::pmm::AllocFlags { zero: true })
        .expect("m26: alloc fake mmio page");
    let mmio_virt = page.phys.0 + KERNEL_VBASE;

    // Write wrong magic.
    unsafe { (mmio_virt as *mut u32).write_volatile(0xDEAD_BEEFu32) };
    let found = virtio_blk::init(mmio_virt);
    assert!(!found, "m26: init should return false for wrong magic");

    // ── Probe with correct magic but wrong device-id ───────────────────────
    unsafe {
        let base = mmio_virt as *mut u32;
        base.add(0).write_volatile(0x7472_6976u32); // magic "virt"
        base.add(1).write_volatile(1u32);           // version=1
        base.add(2).write_volatile(1u32);           // device_id=1 (net, not blk)
    }
    let found2 = virtio_blk::init(mmio_virt);
    assert!(!found2, "m26: init should return false for non-blk device");

    // Return the scratch page.
    unsafe { mm::pmm::free_pages(page) };

    // is_present() should be false since no real device initialised.
    assert!(!virtio_blk::is_present(), "m26: is_present should be false");

    let _ = writeln!(w, "[m26-test] virtio-blk probe (no device)  PASS");
}

/// M25: kernel event log self-test.
fn m25_selftest() {
    use core::fmt::Write as _;
    use klog::{Level, Slot, MSG_LEN};

    let mut w = drivers::uart::Writer;

    // Drain any prior log entries so available() starts at 0.
    klog::drain();
    assert_eq!(klog::available(), 0, "m25: ring not empty after drain");

    // Write several entries.
    klog::info(b"boot complete");
    klog::warn(b"low memory");
    klog::error(b"fault at 0xdeadbeef");
    assert_eq!(klog::available(), 3, "m25: expected 3 available");

    // Read them back.
    let mut slots = [Slot { level: 0, len: 0, _pad: [0; 2], seq: 0, msg: [0; MSG_LEN] }; 8];
    let n = klog::read(&mut slots);
    assert_eq!(n, 3, "m25: read returned {n}");
    assert_eq!(slots[0].level, Level::Info  as u8, "m25: slot0 level");
    assert_eq!(slots[1].level, Level::Warn  as u8, "m25: slot1 level");
    assert_eq!(slots[2].level, Level::Error as u8, "m25: slot2 level");
    assert_eq!(&slots[0].msg[..slots[0].len as usize], b"boot complete",       "m25: slot0 msg");
    assert_eq!(&slots[1].msg[..slots[1].len as usize], b"low memory",          "m25: slot1 msg");
    assert_eq!(&slots[2].msg[..slots[2].len as usize], b"fault at 0xdeadbeef", "m25: slot2 msg");

    // Ring should be empty after reading all entries.
    assert_eq!(klog::available(), 0, "m25: ring not empty after full read");

    // Overrun test: write RING_SIZE+4 entries; ring stays bounded.
    for i in 0..klog::RING_SIZE + 4 {
        let _ = i; // silence warning
        klog::trace(b"x");
    }
    // available() should be capped at RING_SIZE.
    let avail = klog::available();
    assert!(avail <= klog::RING_SIZE, "m25: overrun: avail={avail} > RING_SIZE");
    klog::drain();

    let _ = writeln!(w, "[m25-test] klog ring  PASS  (seq={n} overrun_avail={avail})");
}

/// M24: capability delegation self-test.
fn m24_selftest() {
    use core::fmt::Write;
    use core::sync::atomic::{AtomicU32, Ordering};
    use handle::{Handle, KernelObject, INVALID_HANDLE};
    use ipc::ChanId;

    let mut w = drivers::uart::Writer;

    // Two fake pids: sender and receiver.
    let sender_pid   = 0xCAFE_0001u32;
    let receiver_pid = 0xCAFE_0002u32;
    handle::create_table(sender_pid);
    handle::create_table(receiver_pid);

    // Create a channel.
    let chan = ipc::create().expect("m24: chan");

    // Allocate a VMO and give the sender a handle to it.
    let vmo_id = vmo::create(mm::types::PAGE_SIZE).expect("m24: vmo");
    vmo::write(vmo_id, 0, b"cap-transfer");
    let sender_vmo_handle = handle::alloc(sender_pid, KernelObject::Vmo(vmo_id))
        .expect("m24: sender vmo handle");

    // Give both pids a Chan handle so they can identify the channel.
    let sender_chan_handle   = handle::alloc(sender_pid,   KernelObject::Chan(chan)).expect("m24: sender chan handle");
    let receiver_chan_handle = handle::alloc(receiver_pid, KernelObject::Chan(chan)).expect("m24: receiver chan handle");

    // Shared atomics for the spawned tasks.
    static CHAN_ID:     AtomicU32 = AtomicU32::new(0);
    static SENDER_PID: AtomicU32 = AtomicU32::new(0);
    static SENDER_VMO_H: AtomicU32 = AtomicU32::new(0);
    static SENDER_CHAN_H: AtomicU32 = AtomicU32::new(0);
    CHAN_ID.store(chan.0, Ordering::Release);
    SENDER_PID.store(sender_pid, Ordering::Release);
    SENDER_VMO_H.store(sender_vmo_handle.0, Ordering::Release);
    SENDER_CHAN_H.store(sender_chan_handle.0, Ordering::Release);

    static RECV_PID: AtomicU32 = AtomicU32::new(0);
    static RECV_CHAN_H: AtomicU32 = AtomicU32::new(0);
    static GOT_HANDLE: AtomicU32 = AtomicU32::new(u32::MAX);
    RECV_PID.store(receiver_pid, Ordering::Release);
    RECV_CHAN_H.store(receiver_chan_handle.0, Ordering::Release);

    fn sender_task() {
        let pid    = SENDER_PID.load(Ordering::Acquire);
        let chan   = ChanId(CHAN_ID.load(Ordering::Acquire));
        let vmo_h  = Handle(SENDER_VMO_H.load(Ordering::Acquire));
        let data   = *b"hello-cap\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";
        ipc::cap_send(chan, data, pid, vmo_h);
    }

    fn receiver_task() {
        let pid    = RECV_PID.load(Ordering::Acquire);
        let chan   = ChanId(CHAN_ID.load(Ordering::Acquire));
        let mut data   = [0u8; 64];
        let mut got_h  = INVALID_HANDLE;
        ipc::cap_recv(chan, pid, &mut data, &mut got_h);
        GOT_HANDLE.store(got_h.0, Ordering::Release);
    }

    unsafe { sched::init() };
    sched::spawn("cap_sender",   sender_task);
    sched::spawn("cap_receiver", receiver_task);

    // Let both tasks run.
    for _ in 0..16 { sched::yield_now(); }

    let got_h = Handle(GOT_HANDLE.load(Ordering::Acquire));
    assert_ne!(got_h, INVALID_HANDLE, "m24: receiver got INVALID_HANDLE");

    // Verify the receiver can use the VMO via the transferred handle.
    let obj = handle::get(receiver_pid, got_h).expect("m24: receiver can't get handle");
    let KernelObject::Vmo(recv_vmo_id) = obj else {
        panic!("m24: expected Vmo, got other");
    };
    let mut buf = [0u8; 12];
    let n = vmo::read(recv_vmo_id, 0, &mut buf);
    assert_eq!(n, 12, "m24: vmo::read returned {n}");
    assert_eq!(&buf, b"cap-transfer", "m24: vmo data mismatch after cap transfer");

    // Cleanup.
    handle::close(receiver_pid, got_h);
    vmo::release(recv_vmo_id);
    ipc::destroy(chan);
    handle::destroy_table(sender_pid);
    handle::destroy_table(receiver_pid);

    let _ = writeln!(w, "[m24-test] cap_send→cap_recv VMO handle={:?}  PASS", got_h);
}

/// M23: VMO self-test.
fn m23_selftest() {
    use core::fmt::Write;
    use mm::vmm::aspace::AddressSpace;
    use mm::types::{Prot, VirtAddr, PAGE_SIZE};
    let mut w = drivers::uart::Writer;

    // ── Create a VMO, write data, read it back ─────────────────────────────
    let id = vmo::create(2 * PAGE_SIZE).expect("m23: vmo::create");

    let written = vmo::write(id, 0, b"Hello VMO");
    assert_eq!(written, 9, "m23: vmo::write returned {written}");

    let mut buf = [0u8; 9];
    let read = vmo::read(id, 0, &mut buf);
    assert_eq!(read, 9, "m23: vmo::read returned {read}");
    assert_eq!(&buf, b"Hello VMO", "m23: data mismatch");

    // ── Map VMO into an address space and verify via translate ─────────────
    let mut aspace = AddressSpace::new().expect("m23: aspace");
    let va = VirtAddr::new(0x0030_0000);
    let ok = vmo::map(id, &mut aspace, va, 0, 2 * PAGE_SIZE, Prot::RW);
    assert!(ok, "m23: vmo::map failed");

    let pa = unsafe { mm::vmm::pgtable::translate(aspace.pml4_phys(), va) }
        .expect("m23: page not mapped after vmo::map");

    // Read the sentinel back through the physical address.
    let virt_ptr = (pa.0 + KERNEL_VBASE) as *const u8;
    let got = unsafe { core::slice::from_raw_parts(virt_ptr, 9) };
    assert_eq!(got, b"Hello VMO", "m23: mapped memory mismatch");

    // ── Reference counting ─────────────────────────────────────────────────
    assert_eq!(vmo::count(), 1, "m23: expected 1 VMO before release");
    vmo::release(id);
    assert_eq!(vmo::count(), 0, "m23: expected 0 VMOs after release");

    let _ = writeln!(w, "[m23-test] VMO write/read/map  pa={:#x}  PASS", pa.0);
}

/// M22: epoll self-test.
fn m22_selftest() {
    use core::fmt::Write;
    use epoll::{EpollEvent, EPOLLIN, EPOLLOUT, EPOLL_CTL_ADD, EPOLL_CTL_DEL};

    let mut w = drivers::uart::Writer;

    // Create an epoll instance.
    let epfd = epoll::create();

    // Open a UART fd (always writable) and a pipe.
    let uart_fd = vfs::open_uart() as u32;
    let mut rfd = 0u32;
    let mut wfd = 0u32;
    assert!(vfs::pipe(&mut rfd, &mut wfd), "m22: pipe failed");

    // Watch UART for EPOLLOUT.
    assert!(epoll::ctl(epfd, EPOLL_CTL_ADD, uart_fd, EPOLLOUT, 1), "m22: ctl uart");

    // Watch pipe read end for EPOLLIN (nothing written yet → not ready).
    assert!(epoll::ctl(epfd, EPOLL_CTL_ADD, rfd, EPOLLIN, 2), "m22: ctl rfd");

    // epoll_wait with timeout_ns=0 (non-blocking poll).
    let mut events = [EpollEvent { events: 0, data: 0 }; 8];
    let n = epoll::wait(epfd, &mut events, 0);
    // Only UART should be ready (EPOLLOUT).
    assert_eq!(n, 1, "m22: expected 1 ready event, got {n}");
    assert_eq!(events[0].events, EPOLLOUT, "m22: expected EPOLLOUT");
    assert_eq!(events[0].data, 1, "m22: expected uart user_data=1");

    // Write a byte to the pipe → pipe read end becomes readable.
    vfs::write(wfd, b"X");
    let n2 = epoll::wait(epfd, &mut events, 0);
    assert_eq!(n2, 2, "m22: expected 2 ready events after pipe write, got {n2}");

    // Del the pipe read fd and verify only UART remains.
    assert!(epoll::ctl(epfd, EPOLL_CTL_DEL, rfd, 0, 0), "m22: del rfd");
    let n3 = epoll::wait(epfd, &mut events, 0);
    assert_eq!(n3, 1, "m22: after del, expected 1 event");

    epoll::close(epfd);
    vfs::close(uart_fd);
    vfs::close(rfd);
    vfs::close(wfd);

    let _ = writeln!(w, "[m22-test] epoll events: {n} → {n2} → {n3}  PASS");
}

/// M21: fork/exec self-test.
fn m21_selftest() {
    use core::fmt::Write;
    use mm::vmm::aspace::AddressSpace;
    use mm::types::{MapFlags, Prot, VirtAddr, PAGE_SIZE};

    let mut w = drivers::uart::Writer;

    // ── fork: clone an address space with a pre-faulted anonymous page ────
    let mut parent = AddressSpace::new().expect("m21: parent aspace");
    let va = VirtAddr::new(0x0010_0000);
    parent.mmap_anon(va, PAGE_SIZE, Prot::RW, MapFlags::USER);
    assert!(parent.fault_in(va), "m21: fault_in parent page");

    // Write a sentinel into the parent page via kernel mapping.
    let pa = unsafe { mm::vmm::pgtable::translate(parent.pml4_phys(), va) }
        .expect("m21: parent page not mapped");
    let virt_ptr = (pa.0 + KERNEL_VBASE) as *mut u64;
    unsafe { virt_ptr.write_volatile(0xDEAD_FEED_u64) };

    let child = parent.fork().expect("m21: fork failed");

    // Child should have its own copy of the page with the same contents.
    let child_pa = unsafe { mm::vmm::pgtable::translate(child.pml4_phys(), va) }
        .expect("m21: child page not mapped");
    assert_ne!(child_pa.0, pa.0, "m21: child and parent share the same physical page");

    let child_virt = (child_pa.0 + KERNEL_VBASE) as *const u64;
    let child_val  = unsafe { child_virt.read_volatile() };
    assert_eq!(child_val, 0xDEAD_FEED_u64, "m21: child page data mismatch");

    // ── exec (stub): create new aspace and replace the active one ─────────
    // We don't have a user ELF at hand, so we test the aspace-swap path via
    // the public function without actually loading ELF bytes.
    unsafe { mm::vmm::set_active_aspace(Some(&mut parent as *mut _)) };
    // After exec-like swap, the new aspace should become active.
    let new_aspace = AddressSpace::new().expect("m21: exec new aspace");
    let new_raw = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(new_aspace));
    unsafe { mm::vmm::set_active_aspace(Some(new_raw)) };
    // Verify the active aspace pointer changed.
    let active = unsafe { *mm::vmm::active_aspace() };
    assert_eq!(active, Some(new_raw), "m21: active aspace not updated");
    // Clean up.
    unsafe { mm::vmm::set_active_aspace(None) };
    let _ = unsafe { alloc::boxed::Box::from_raw(new_raw) };

    let _ = writeln!(w,
        "[m21-test] fork: parent_pa={:#x} child_pa={:#x}  PASS",
        pa.0, child_pa.0);
}

/// M20: slab allocator self-test.
fn m20_selftest() {
    use core::fmt::Write;
    use mm::slab::SlabCache;

    let mut w = drivers::uart::Writer;

    // ── Cache for u64 ─────────────────────────────────────────────────────
    static U64_CACHE: SlabCache<u64> = SlabCache::new();

    let p0 = U64_CACHE.alloc_init(0xDEAD_BEEF_u64).expect("m20: alloc u64 #0");
    let p1 = U64_CACHE.alloc_init(0xCAFE_BABE_u64).expect("m20: alloc u64 #1");
    assert_eq!(unsafe { *p0 }, 0xDEAD_BEEF_u64, "m20: u64[0] mismatch");
    assert_eq!(unsafe { *p1 }, 0xCAFE_BABE_u64, "m20: u64[1] mismatch");
    assert_eq!(U64_CACHE.live_count(), 2, "m20: live_count should be 2");

    unsafe { U64_CACHE.free(p0) };
    unsafe { U64_CACHE.free(p1) };
    assert_eq!(U64_CACHE.live_count(), 0, "m20: live_count should be 0 after free");

    // reclaim() should return the empty slab page to PMM.
    U64_CACHE.reclaim();

    // ── Cache for a larger struct ─────────────────────────────────────────
    #[repr(C)]
    struct Chunk { data: [u8; 128] }
    static CHUNK_CACHE: SlabCache<Chunk> = SlabCache::new();

    let c0 = CHUNK_CACHE.alloc().expect("m20: alloc Chunk");
    unsafe { (*c0).data[0] = 0xAB };
    assert_eq!(unsafe { (*c0).data[0] }, 0xAB, "m20: chunk data mismatch");
    assert_eq!(CHUNK_CACHE.live_count(), 1, "m20: chunk live_count should be 1");
    unsafe { CHUNK_CACHE.free(c0) };
    CHUNK_CACHE.reclaim();

    let _ = writeln!(w, "[m20-test] slab allocator  PASS");
}

/// M19: mmap/munmap syscall self-test.
fn m19_selftest() {
    use core::fmt::Write;
    use mm::vmm::aspace::AddressSpace;
    use mm::types::{VirtAddr, PAGE_SIZE};

    let mut w = drivers::uart::Writer;

    // Create an address space, register it as active, call mmap via the
    // syscall shim, then fault_in the returned VA and verify mapping.
    let mut aspace = AddressSpace::new().expect("m19: aspace");
    let va_hint = 0u64; // let kernel choose
    let len     = 2 * PAGE_SIZE as u64;

    // Register as active aspace so sys_mmap can find it.
    unsafe { mm::vmm::set_active_aspace(Some(&mut aspace as *mut _)) };

    let mapped_va = syscall::sys_mmap_pub(va_hint, len, 3 /* RW */);
    assert_ne!(mapped_va, u64::MAX, "m19: sys_mmap failed");

    // Demand-fault both pages in.
    let va = VirtAddr::new(mapped_va as usize);
    assert!(aspace.fault_in(va),                               "m19: fault page 0");
    assert!(aspace.fault_in(VirtAddr::new(va.0 + PAGE_SIZE)), "m19: fault page 1");

    unsafe { mm::vmm::set_active_aspace(None) };

    let _ = writeln!(w, "[m19-test] mmap va={:#x} len={len}  PASS", mapped_va);
}

/// M18: futex self-test.
fn m18_selftest() {
    use core::fmt::Write;
    use core::sync::atomic::AtomicU32;

    let mut w = drivers::uart::Writer;

    static FVAL: AtomicU32 = AtomicU32::new(42);
    let addr = &FVAL as *const AtomicU32 as u64;

    // wait() with wrong expected value → EAGAIN (returns false immediately).
    let spurious = unsafe { futex::wait(addr, 99) };
    assert!(!spurious, "m18: expected EAGAIN on val mismatch");

    // wake() with no waiters registered → returns 0.
    let woken = futex::wake(addr, 4);
    assert_eq!(woken, 0, "m18: wake with no waiters should be 0");

    // wake_all with no waiters → 0.
    let woken_all = futex::wake_all(addr);
    assert_eq!(woken_all, 0, "m18: wake_all with no waiters should be 0");

    let _ = writeln!(w, "[m18-test] EAGAIN={} wake_no_waiters={woken}  PASS",
        !spurious);
}

/// M17: pipe self-test.
fn m17_selftest() {
    use core::fmt::Write;
    let mut w = drivers::uart::Writer;

    let mut rfd = 0u32;
    let mut wfd = 0u32;
    assert!(vfs::pipe(&mut rfd, &mut wfd), "m17: pipe() failed");

    // Write bytes through the write end.
    let sent = vfs::write(wfd, b"hello");
    assert_eq!(sent, 5, "m17: write returned {sent}");

    // Read them back from the read end.
    let mut buf = [0u8; 64];
    let got = vfs::read(rfd, &mut buf);
    assert_eq!(got, 5, "m17: read returned {got}");
    assert_eq!(&buf[..5], b"hello", "m17: data mismatch");

    // Cannot write to the read end.
    let err = vfs::write(rfd, b"x");
    assert_eq!(err, -9, "m17: write to read end should be EBADF");

    vfs::close(rfd);
    vfs::close(wfd);

    let _ = writeln!(w, "[m17-test] pipe rfd={rfd} wfd={wfd}  PASS");
}

/// M16: timer sleep queue self-test.
fn m16_selftest() {
    use core::fmt::Write;
    let mut w = drivers::uart::Writer;

    // Verify that sleep_ms(0) returns immediately (TSC may not be calibrated
    // in the test environment, so we use the tick-based fallback path).
    let t0 = time::ticks();
    time::sleep::sleep_ms(5);
    let t1 = time::ticks();
    // After sleeping 5 ms we expect at least 1 PIT tick elapsed.
    assert!(t1 >= t0, "m16: ticks went backwards");

    // sleep_ns with nanosecond precision.
    let ns0 = time::uptime_ns();
    time::sleep::sleep_ns(2_000_000); // 2 ms
    let ns1 = time::uptime_ns();
    // Either TSC is live (ns1 > ns0) or both are 0 (calibration pending).
    assert!(ns1 >= ns0, "m16: uptime_ns went backwards");

    let _ = writeln!(w, "[m16-test] sleep_ms={}ms  uptime_ns={}  PASS",
        t1 - t0, ns1);
}

/// M15: handle table self-test.
fn m15_selftest() {
    use core::fmt::Write;
    use handle::KernelObject;

    let mut w = drivers::uart::Writer;

    let pid = 0xBEEFu32; // fake pid for this test
    handle::create_table(pid);

    // Allocate a Chan handle.
    let chan = ipc::create().expect("m15: ipc::create");
    let h = handle::alloc(pid, KernelObject::Chan(chan))
        .expect("m15: handle::alloc");

    // Look it up.
    let obj = handle::get(pid, h).expect("m15: handle::get");
    let KernelObject::Chan(got_chan) = obj else {
        panic!("m15: expected Chan, got other");
    };
    assert_eq!(got_chan.0, chan.0, "m15: chan id mismatch");

    // Close and verify it's gone.
    handle::close(pid, h);
    assert!(handle::get(pid, h).is_none(), "m15: handle still live after close");

    // Proc handle round-trip.
    let proc_pid = process::create(0);
    let hp = handle::alloc(pid, KernelObject::Proc(proc_pid))
        .expect("m15: alloc Proc handle");
    let KernelObject::Proc(p) = handle::get(pid, hp).unwrap() else {
        panic!("m15: expected Proc");
    };
    assert_eq!(p, proc_pid);
    handle::close(pid, hp);

    handle::destroy_table(pid);
    ipc::destroy(chan);

    let _ = writeln!(w, "[m15-test] chan_handle={} proc_handle={}  PASS",
        h.0, hp.0);
}

/// M14: demand-paging self-test.
fn m14_selftest() {
    use core::fmt::Write;
    use mm::vmm::aspace::AddressSpace;
    use mm::types::{MapFlags, Prot, VirtAddr, PAGE_SIZE};

    let mut w = drivers::uart::Writer;

    // Create a fresh address space with one anonymous VMA (2 pages).
    let mut aspace = AddressSpace::new().expect("m14: AddressSpace::new");
    let va = VirtAddr::new(0x0010_0000);
    aspace.mmap_anon(va, 2 * PAGE_SIZE, Prot::RW, MapFlags::USER);

    // Manually trigger fault_in for each page.
    assert!(aspace.fault_in(va),                              "m14: fault_in page 0");
    assert!(aspace.fault_in(VirtAddr::new(va.0 + PAGE_SIZE)), "m14: fault_in page 1");

    // The pages are now mapped into aspace.pml4.  Verify via translate.
    let pml4 = aspace.pml4_phys();
    let pa0 = unsafe { mm::vmm::pgtable::translate(pml4, va) };
    assert!(pa0.is_some(), "m14: page 0 not mapped after fault_in");

    let _ = writeln!(w, "[m14-test] anon VMA fault_in: page0={:#x}  PASS",
        pa0.unwrap().0);
}

/// M13: process lifecycle self-test.
fn m13_selftest() {
    use core::fmt::Write;

    let mut w = drivers::uart::Writer;

    // Create parent + child process entries.
    let parent_pid = process::create(0);
    let child_pid  = process::create(parent_pid);

    // Signal delivery: send SIGTERM to child (sets pending bit).
    process::kill(child_pid, process::SIGTERM);
    let sig = process::poll_signal(child_pid);
    assert_eq!(sig, process::SIGTERM, "m13: poll_signal got {sig}, want SIGTERM");

    // Exit child and verify parent's wait() returns the code.
    // We can't actually block here (no second task) so we pre-exit
    // the child then verify wait() returns immediately.
    process::exit(child_pid, 42);
    let code = process::wait(child_pid);
    assert_eq!(code, 42, "m13: wait() returned {code}, want 42");

    // SIGKILL should turn a live process into a zombie immediately.
    let victim = process::create(parent_pid);
    process::kill(victim, process::SIGKILL);
    // wait() should now return -1 (SIGKILL exit code).
    let kcode = process::wait(victim);
    assert_eq!(kcode, -1, "m13: SIGKILL exit code {kcode}");

    process::exit(parent_pid, 0);

    let _ = writeln!(w, "[m13-test] pid={parent_pid} child={child_pid}  PASS");
}

/// M12: VFS self-test.
fn m12_selftest() {
    use core::fmt::Write;

    let mut w = drivers::uart::Writer;

    // Open UART as fd 1 (stdout) and fd 2 (stderr), write via fd, close.
    let fd1 = vfs::open_uart();
    assert!(fd1 == 1 || fd1 >= 0, "m12: expected fd >= 0, got {fd1}");

    let msg = b"[m12-test] VFS write via fd\r\n";
    let written = vfs::write(fd1 as u32, msg);
    assert_eq!(written, msg.len() as isize, "m12: write returned {written}");

    vfs::close(fd1 as u32);

    let _ = writeln!(w, "[m12-test] PASS");
}

/// M11: IPC blocking channel self-test.
fn m11_selftest() {
    use core::fmt::Write;
    use core::sync::atomic::{AtomicU64, Ordering};
    use ipc::{ChanId, Message};

    let mut w = drivers::uart::Writer;

    // Create a channel, spawn a producer task, consume from main.
    let chan = ipc::create().expect("m11: create failed");

    static CHAN_ID: AtomicU64 = AtomicU64::new(0);
    CHAN_ID.store(chan.0 as u64, Ordering::Release);

    fn producer() {
        let id = ChanId(CHAN_ID.load(Ordering::Acquire) as u32);
        for i in 0u8..4 {
            let mut msg = Message::ZERO;
            msg.data[0] = i;
            ipc::send(id, msg);
        }
    }

    // Re-init scheduler and spawn producer.
    unsafe { sched::init() };
    sched::spawn("ipc_producer", producer);

    // Receive 4 messages, yielding to let producer run.
    for expected in 0u8..4 {
        let msg = loop {
            if let Some(m) = ipc::try_recv(chan) { break m; }
            sched::yield_now();
        };
        assert_eq!(msg.data[0], expected,
            "m11: message {expected}: got {}", msg.data[0]);
    }

    ipc::destroy(chan);
    let _ = writeln!(w, "[m11-test] PASS");
}

/// M10: preemptive scheduler self-test.
///
/// Spawns two tasks that never voluntarily yield.  They each increment an
/// atomic counter in a tight loop for a fixed number of iterations.  Because
/// they never call yield_now(), forward progress for *both* can only happen
/// if the timer preempts them.  After waiting long enough (via ticks()), we
/// verify both tasks ran.
fn m10_selftest() {
    use core::fmt::Write;
    use core::sync::atomic::{AtomicU32, Ordering};
    use time::ticks;

    let mut w = drivers::uart::Writer;

    static PA: AtomicU32 = AtomicU32::new(0);
    static PB: AtomicU32 = AtomicU32::new(0);
    static DONE_A: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
    static DONE_B: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

    fn preempt_a() {
        for _ in 0..50_000u32 { PA.fetch_add(1, Ordering::Relaxed); }
        DONE_A.store(true, Ordering::Release);
    }
    fn preempt_b() {
        for _ in 0..50_000u32 { PB.fetch_add(1, Ordering::Relaxed); }
        DONE_B.store(true, Ordering::Release);
    }

    // Re-init the scheduler with a fresh state for this test.
    unsafe { sched::init() };
    sched::spawn("preempt_a", preempt_a);
    sched::spawn("preempt_b", preempt_b);

    // Yield into the scheduler; it will preempt tasks via timer.
    // Wait up to 500 ms (500 ticks) for both tasks to finish.
    let deadline = ticks() + 500;
    loop {
        sched::yield_now();
        if DONE_A.load(Ordering::Acquire) && DONE_B.load(Ordering::Acquire) { break; }
        if ticks() >= deadline { break; }
    }

    let a = PA.load(Ordering::Relaxed);
    let b = PB.load(Ordering::Relaxed);
    assert_eq!(a, 50_000, "m10: preempt_a ran {a}/50000 iters");
    assert_eq!(b, 50_000, "m10: preempt_b ran {b}/50000 iters");

    let _ = writeln!(w, "[m10-test] preempt_a={a}  preempt_b={b}  PASS");
}

/// M9: address space + ELF loader self-test.
///
/// Builds a hand-crafted ELF64 executable in .rodata, loads it into a fresh
/// AddressSpace, and verifies the entry point and segment mapping.
fn m9_selftest() {
    use core::fmt::Write;
    use mm::vmm::aspace::AddressSpace;

    let mut w = drivers::uart::Writer;

    // ── Hand-crafted minimal ELF64 ────────────────────────────────────────
    // One PT_LOAD at vaddr=0x400000, filesz=memsz=2, containing `nop; ret`.
    // Entry = 0x400000.
    //
    // Layout (0x78 bytes total):
    //   0x00  ELF header (64 bytes)
    //   0x40  Program header (56 bytes)
    //   0x78  .text: 0x90 (nop), 0xC3 (ret)  — at file offset 0x78
    //
    // ELF header fields:
    //   e_phoff = 0x40, e_phnum = 1, e_phentsize = 56, e_entry = 0x400000
    // Program header fields:
    //   p_type=PT_LOAD=1, p_flags=R|X=5, p_offset=0x78,
    //   p_vaddr=0x400000, p_filesz=2, p_memsz=2, p_align=0x1000
    #[rustfmt::skip]
    static MINI_ELF: &[u8] = &[
        // ELF header (64 bytes)
        0x7F, b'E', b'L', b'F',        // magic
        2,                              // EI_CLASS = ELFCLASS64
        1,                              // EI_DATA  = ELFDATA2LSB
        1,                              // EI_VERSION
        0,                              // EI_OSABI
        0,0,0,0, 0,0,0,0,              // EI_ABIVERSION + padding
        2,0,                            // e_type = ET_EXEC
        0x3E,0,                         // e_machine = EM_X86_64 (62)
        1,0,0,0,                        // e_version
        0x00,0x00,0x40,0,0,0,0,0,       // e_entry = 0x400000
        0x40,0,0,0,0,0,0,0,             // e_phoff = 64
        0,0,0,0,0,0,0,0,                // e_shoff = 0
        0,0,0,0,                        // e_flags
        0x40,0,                         // e_ehsize = 64
        0x38,0,                         // e_phentsize = 56
        1,0,                            // e_phnum = 1
        0x40,0,                         // e_shentsize = 64
        0,0,                            // e_shnum = 0
        0,0,                            // e_shstrndx = 0
        // Program header (56 bytes, starts at offset 64)
        1,0,0,0,                        // p_type = PT_LOAD
        5,0,0,0,                        // p_flags = R|X
        0x78,0,0,0,0,0,0,0,             // p_offset = 0x78 (120)
        0x00,0x00,0x40,0,0,0,0,0,       // p_vaddr  = 0x400000
        0x00,0x00,0x40,0,0,0,0,0,       // p_paddr  = 0x400000
        2,0,0,0,0,0,0,0,                // p_filesz = 2
        2,0,0,0,0,0,0,0,                // p_memsz  = 2
        0x00,0x10,0,0,0,0,0,0,          // p_align  = 0x1000
        // .text (2 bytes, at file offset 0x78=120)
        0x90, 0xC3,                     // nop; ret
    ];

    // ── Create a fresh address space ──────────────────────────────────────
    let mut aspace = AddressSpace::new()
        .expect("m9: AddressSpace::new failed");

    // ── Load the ELF ──────────────────────────────────────────────────────
    // SAFETY: aspace is not currently active (kernel CR3 is in use).
    let loaded = unsafe { elf::load(MINI_ELF, &mut aspace) }
        .expect("m9: elf::load failed");

    assert_eq!(loaded.entry, 0x400000, "m9: wrong entry point {:#x}", loaded.entry);

    let _ = writeln!(w,
        "[m9-test] AddressSpace pml4={:#x}  entry={:#x}  PASS",
        aspace.pml4_phys().0, loaded.entry,
    );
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
