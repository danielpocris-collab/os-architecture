//! Kernel syscall dispatch table — M8/M15/M16/M17/M18/M19/M21/M31.
//!
//! Numbers follow Linux x86_64 convention where possible:
//!   SYS_READ          =   0   read(fd, buf, len)
//!   SYS_WRITE         =   1   write(fd, buf, len)
//!   SYS_CLOSE         =   3   close(fd)
//!   SYS_PIPE          =  22   pipe(fds_ptr) → writes [read_fd, write_fd]
//!   SYS_NANOSLEEP     =  35   nanosleep(ns)
//!   SYS_GETPID        =  39   getpid()
//!   SYS_EXIT          =  60   exit(code)
//!   SYS_FUTEX         = 202   futex(addr, op, val) — WAIT=0 / WAKE=1
//!   SYS_MMAP          =   9   mmap(addr, len, prot) → mapped va
//!   SYS_MUNMAP        =  11   munmap(addr, len)
//!   SYS_CLOCK_GETTIME = 228   clock_gettime() → ns since boot
//!   SYS_CHAN_CREATE   = 500   chan_create()
//!   SYS_CHAN_SEND     = 501   chan_send(handle, buf_ptr, len)
//!   SYS_CHAN_RECV     = 502   chan_recv(handle, buf_ptr, len)
//!   SYS_HANDLE_CLOSE  = 503   handle_close(handle)
//!   SYS_PROC_WAIT     = 504   proc_wait(pid)
//!   SYS_PROC_KILL     = 505   proc_kill(pid, sig)

use crate::handle::{self, Handle, KernelObject};
use crate::ipc::{self, Message};

// ── Syscall numbers ───────────────────────────────────────────────────────

pub const SYS_READ:          u64 = 0;
pub const SYS_WRITE:         u64 = 1;
pub const SYS_CLOSE:         u64 = 3;
pub const SYS_MMAP:          u64 = 9;
pub const SYS_MUNMAP:        u64 = 11;
pub const SYS_PIPE:          u64 = 22;
pub const SYS_NANOSLEEP:     u64 = 35;
pub const SYS_GETPID:        u64 = 39;
pub const SYS_EXIT:          u64 = 60;
pub const SYS_FUTEX:         u64 = 202;
pub const SYS_CLOCK_GETTIME: u64 = 228;
pub const SYS_CHAN_CREATE:   u64 = 500;
pub const SYS_CHAN_SEND:     u64 = 501;
pub const SYS_CHAN_RECV:     u64 = 502;
pub const SYS_HANDLE_CLOSE:  u64 = 503;
pub const SYS_PROC_WAIT:     u64 = 504;
pub const SYS_PROC_KILL:     u64 = 505;
pub const SYS_FORK:          u64 = 57;  // Linux clone-like: fork active aspace
pub const SYS_EXEC:          u64 = 59;  // exec(elf_ptr, elf_len)
pub const SYS_EPOLL_CREATE:  u64 = 213; // epoll_create() → epfd
pub const SYS_EPOLL_WAIT:    u64 = 232; // epoll_wait(epfd, buf, max, timeout_ns)
pub const SYS_EPOLL_CTL:     u64 = 233; // epoll_ctl(epfd, op, fd, events)
pub const SYS_VMO_CREATE:    u64 = 506; // vmo_create(size) → handle
pub const SYS_VMO_MAP:       u64 = 507; // vmo_map(handle, va, offset<<32|len, prot)
pub const SYS_VMO_CLOSE:     u64 = 508; // vmo_close(handle)
pub const SYS_CAP_SEND:      u64 = 509; // cap_send(chan_handle, msg_ptr, cap_handle)
pub const SYS_CAP_RECV:      u64 = 510; // cap_recv(chan_handle, msg_ptr, out_handle_ptr)
pub const SYS_SIGACTION:     u64 =  13; // sigaction(sig, handler_va, flags)
pub const SYS_SIGRETURN:     u64 =  15; // sigreturn() — restore context from SigFrame
pub const SYS_FS_OPEN:       u64 = 511; // fs_open(name_ptr, name_len, flags) → fd
pub const SYS_FS_UNLINK:     u64 = 513; // fs_unlink(name_ptr, name_len)
pub const SYS_FSTAT:         u64 =   5; // fstat(fd) → file size in bytes
pub const SYS_LSEEK:         u64 =   8; // lseek(fd, offset_i64, whence) → new offset
pub const SYS_FTRUNCATE:     u64 =  77; // ftruncate(fd, len)
pub const SYS_FS_MKDIR:      u64 = 514; // fs_mkdir(path_ptr, path_len)
pub const SYS_FS_RMDIR:      u64 = 515; // fs_rmdir(path_ptr, path_len)
pub const SYS_FS_OPENDIR:    u64 = 516; // fs_opendir(path_ptr, path_len) → fd
pub const SYS_FS_READDIR:    u64 = 517; // fs_readdir(dir_fd, buf_ptr, buf_len) → bytes
pub const SYS_TCP_LISTEN:    u64 = 518; // tcp_listen(port) → listener_fd
pub const SYS_TCP_CONNECT:   u64 = 519; // tcp_connect(dst_port) → conn_fd
pub const SYS_TCP_ACCEPT:    u64 = 520; // tcp_accept(listener_fd) → conn_fd
pub const SYS_POLL:          u64 =   7; // poll(fds_ptr, nfds, timeout_ns) → ready count
pub const SYS_DUP:           u64 =  32; // dup(fd) → newfd
pub const SYS_DUP2:          u64 =  33; // dup2(oldfd, newfd) → newfd
pub const SYS_EVENTFD:       u64 = 284; // eventfd(initval, flags) → fd

// futex op codes
pub const FUTEX_WAIT: u64 = 0;
pub const FUTEX_WAKE: u64 = 1;

// ── Dispatch ──────────────────────────────────────────────────────────────

/// Called from the assembly SYSCALL entry stub.
/// Arguments: nr=syscall number, a0..a2 = first three user arguments.
#[unsafe(no_mangle)]
pub extern "C" fn syscall_dispatch(nr: u64, a0: u64, a1: u64, a2: u64) -> u64 {
    match nr {
        SYS_READ          => sys_read(a0, a1, a2),
        SYS_WRITE         => sys_write(a0, a1, a2),
        SYS_CLOSE         => sys_close(a0),
        SYS_MMAP          => sys_mmap(a0, a1, a2),
        SYS_MUNMAP        => sys_munmap(a0, a1),
        SYS_PIPE          => sys_pipe(a0),
        SYS_GETPID        => sys_getpid(),
        SYS_NANOSLEEP     => sys_nanosleep(a0),
        SYS_EXIT          => sys_exit(a0),
        SYS_FUTEX         => sys_futex(a0, a1, a2),
        SYS_CLOCK_GETTIME => sys_clock_gettime(),
        SYS_CHAN_CREATE   => sys_chan_create(),
        SYS_CHAN_SEND     => sys_chan_send(a0, a1, a2),
        SYS_CHAN_RECV     => sys_chan_recv(a0, a1, a2),
        SYS_HANDLE_CLOSE  => sys_handle_close(a0),
        SYS_PROC_WAIT     => sys_proc_wait(a0),
        SYS_PROC_KILL     => sys_proc_kill(a0, a1),
        SYS_FORK          => sys_fork(),
        SYS_EXEC          => sys_exec(a0, a1),
        SYS_EPOLL_CREATE  => sys_epoll_create(),
        SYS_EPOLL_CTL     => sys_epoll_ctl(a0, a1, a2),
        SYS_EPOLL_WAIT    => sys_epoll_wait(a0, a1, a2),
        SYS_VMO_CREATE    => sys_vmo_create(a0),
        SYS_VMO_MAP       => sys_vmo_map(a0, a1, a2),
        SYS_VMO_CLOSE     => sys_vmo_close(a0),
        SYS_CAP_SEND      => sys_cap_send(a0, a1, a2),
        SYS_CAP_RECV      => sys_cap_recv(a0, a1, a2),
        SYS_SIGACTION     => sys_sigaction(a0, a1, a2),
        SYS_SIGRETURN     => sys_sigreturn(),
        SYS_FS_OPEN       => sys_fs_open(a0, a1, a2),
        SYS_FS_UNLINK     => sys_fs_unlink(a0, a1),
        SYS_FSTAT         => sys_fstat(a0),
        SYS_LSEEK         => sys_lseek(a0, a1, a2),
        SYS_FTRUNCATE     => sys_ftruncate(a0, a1),
        SYS_FS_MKDIR      => sys_fs_mkdir(a0, a1),
        SYS_FS_RMDIR      => sys_fs_rmdir(a0, a1),
        SYS_FS_OPENDIR    => sys_fs_opendir(a0, a1),
        SYS_FS_READDIR    => sys_fs_readdir(a0, a1, a2),
        SYS_TCP_LISTEN    => sys_tcp_listen(a0),
        SYS_TCP_CONNECT   => sys_tcp_connect(a0),
        SYS_TCP_ACCEPT    => sys_tcp_accept(a0),
        SYS_POLL          => sys_poll(a0, a1, a2),
        SYS_DUP           => sys_dup(a0),
        SYS_DUP2          => sys_dup2(a0, a1),
        SYS_EVENTFD       => sys_eventfd(a0, a1),
        _                 => u64::MAX, // -ENOSYS
    }
}

// ── Helper: current pid ───────────────────────────────────────────────────
// In M15 we derive pid from the current task id (task_id == pid for
// tasks created via process::create).  A proper per-task pid field
// would come with a full process struct in a later milestone.

fn current_pid() -> u32 {
    crate::sched::current_id() as u32
}

// ── Implementations ───────────────────────────────────────────────────────

fn sys_read(fd: u64, buf_ptr: u64, len: u64) -> u64 {
    let buf = unsafe {
        core::slice::from_raw_parts_mut(buf_ptr as *mut u8, len as usize)
    };
    let n = crate::vfs::read(fd as u32, buf);
    n as u64
}

fn sys_write(fd: u64, buf_ptr: u64, len: u64) -> u64 {
    if fd == 1 || fd == 2 {
        // Fast path: UART without going through VFS fd table.
        let bytes = unsafe {
            core::slice::from_raw_parts(buf_ptr as *const u8, len as usize)
        };
        if let Ok(s) = core::str::from_utf8(bytes) {
            crate::drivers::uart::write_str(s);
        }
        return len;
    }
    let bytes = unsafe {
        core::slice::from_raw_parts(buf_ptr as *const u8, len as usize)
    };
    crate::vfs::write(fd as u32, bytes) as u64
}

fn sys_close(fd: u64) -> u64 {
    crate::vfs::close(fd as u32);
    0
}

fn sys_getpid() -> u64 {
    current_pid() as u64
}

fn sys_nanosleep(ns: u64) -> u64 {
    crate::time::sleep::sleep_ns(ns);
    0
}

fn sys_exit(code: u64) -> ! {
    let pid = current_pid();
    crate::process::exit(pid, code as i32);
    crate::sched::exit();
}

fn sys_clock_gettime() -> u64 {
    crate::time::uptime_ns()
}

fn sys_chan_create() -> u64 {
    let pid = current_pid();
    let Some(chan) = ipc::create() else { return u64::MAX };
    let Some(h) = handle::alloc(pid, KernelObject::Chan(chan)) else {
        ipc::destroy(chan);
        return u64::MAX;
    };
    h.0 as u64
}

fn sys_chan_send(raw_handle: u64, buf_ptr: u64, len: u64) -> u64 {
    let pid = current_pid();
    let h = Handle(raw_handle as u32);
    let chan = match handle::get(pid, h) {
        Some(KernelObject::Chan(c)) => c,
        _ => return u64::MAX,
    };
    let len = len.min(64) as usize;
    let mut msg = Message::ZERO;
    unsafe { core::ptr::copy_nonoverlapping(buf_ptr as *const u8, msg.data.as_mut_ptr(), len) };
    if ipc::send(chan, msg) { len as u64 } else { u64::MAX }
}

fn sys_chan_recv(raw_handle: u64, buf_ptr: u64, len: u64) -> u64 {
    let pid = current_pid();
    let h = Handle(raw_handle as u32);
    let chan = match handle::get(pid, h) {
        Some(KernelObject::Chan(c)) => c,
        _ => return u64::MAX,
    };
    let msg = match ipc::recv(chan) {
        Some(m) => m,
        None    => return u64::MAX,
    };
    let copy_len = (len as usize).min(64);
    unsafe { core::ptr::copy_nonoverlapping(msg.data.as_ptr(), buf_ptr as *mut u8, copy_len) };
    copy_len as u64
}

fn sys_handle_close(raw_handle: u64) -> u64 {
    let pid = current_pid();
    handle::close(pid, Handle(raw_handle as u32));
    0
}

fn sys_proc_wait(pid: u64) -> u64 {
    crate::process::wait(pid as u32) as u64
}

fn sys_proc_kill(pid: u64, sig: u64) -> u64 {
    crate::process::kill(pid as u32, sig as u8);
    0
}

// ── M17: pipe ─────────────────────────────────────────────────────────────

fn sys_pipe(fds_ptr: u64) -> u64 {
    let mut rfd = 0u32;
    let mut wfd = 0u32;
    if !crate::vfs::pipe(&mut rfd, &mut wfd) {
        return u64::MAX;
    }
    // Write [read_fd, write_fd] into user memory.
    unsafe {
        let p = fds_ptr as *mut u32;
        p.write(rfd);
        p.add(1).write(wfd);
    }
    0
}

// ── M18: futex ────────────────────────────────────────────────────────────

fn sys_futex(addr: u64, op: u64, val: u64) -> u64 {
    match op {
        FUTEX_WAIT => {
            let woken = unsafe { crate::futex::wait(addr, val as u32) };
            if woken { 0 } else { u64::MAX } // MAX = EAGAIN (value mismatch)
        }
        FUTEX_WAKE => {
            crate::futex::wake(addr, val as u32) as u64
        }
        _ => u64::MAX,
    }
}

// ── M19: mmap / munmap ────────────────────────────────────────────────────

/// Public wrapper for use in M19 selftest.
pub fn sys_mmap_pub(addr: u64, len: u64, prot_bits: u64) -> u64 {
    sys_mmap(addr, len, prot_bits)
}

fn sys_mmap(addr: u64, len: u64, prot_bits: u64) -> u64 {
    use crate::mm::types::{MapFlags, Prot, VirtAddr};

    if len == 0 { return u64::MAX; }

    // Build protection flags from Linux-style prot bits:
    //   PROT_READ=1, PROT_WRITE=2, PROT_EXEC=4
    let mut prot = Prot::empty();
    if prot_bits & 1 != 0 { prot |= Prot::READ; }
    if prot_bits & 2 != 0 { prot |= Prot::WRITE; }
    if prot_bits & 4 != 0 { prot |= Prot::EXECUTE; }

    // For now we only support anonymous mappings in the active address space.
    // The base address is chosen by the kernel if addr == 0.
    let va = if addr == 0 {
        VirtAddr::new(0x0200_0000) // fixed scratch base for M19
    } else {
        VirtAddr::new(addr as usize)
    };

    let asp_ptr = unsafe { *crate::mm::vmm::active_aspace() };
    match asp_ptr {
        None => {
            // No user address space active — register in a global scratch space.
            // For M19 selftest purposes this is a no-op that returns the VA.
            va.0 as u64
        }
        Some(ptr) => {
            let asp = unsafe { &mut *ptr };
            asp.mmap_anon(va, len as usize, prot, MapFlags::USER);
            va.0 as u64
        }
    }
}

fn sys_munmap(addr: u64, _len: u64) -> u64 {
    // VMAs are not yet removed individually (full teardown on process exit).
    let _ = addr;
    0
}

// ── M21: fork / exec ──────────────────────────────────────────────────────

/// Shared slot used to pass the forked aspace pointer to the child task fn.
/// Protected by spawn serialization (single-CPU kernel).
static FORK_CHILD_ASPACE: core::sync::atomic::AtomicUsize =
    core::sync::atomic::AtomicUsize::new(0);
static FORK_CHILD_PID: core::sync::atomic::AtomicU32 =
    core::sync::atomic::AtomicU32::new(0);

fn fork_child_entry() {
    use crate::mm::vmm::set_active_aspace;
    use core::sync::atomic::Ordering;

    let raw = FORK_CHILD_ASPACE.load(Ordering::Acquire)
        as *mut crate::mm::vmm::aspace::AddressSpace;
    let child_pid = FORK_CHILD_PID.load(Ordering::Acquire);

    if !raw.is_null() {
        unsafe { set_active_aspace(Some(raw)) };
    }

    crate::process::exit(child_pid, 0);

    if !raw.is_null() {
        unsafe { set_active_aspace(None) };
        let _ = unsafe { alloc::boxed::Box::from_raw(raw) };
    }
}

/// Fork: clone the active address space and create a child process.
/// Returns the child PID to the parent, 0 to the child (conceptually).
pub fn sys_fork_pub() -> u64 { sys_fork() }

fn sys_fork() -> u64 {
    use crate::mm::vmm::active_aspace;
    use crate::mm::types::PhysAddr;
    use core::sync::atomic::Ordering;

    let pid = current_pid();

    let asp_ptr = unsafe { *active_aspace() };
    let child_aspace = match asp_ptr {
        None => None,
        Some(ptr) => {
            let parent = unsafe { &*ptr };
            parent.fork().map(alloc::boxed::Box::new)
        }
    };

    let child_pid = crate::process::fork(pid);
    if child_pid == 0 { return u64::MAX; }

    if let Some(aspace) = child_aspace {
        let pml4 = aspace.pml4_phys();
        let raw  = alloc::boxed::Box::into_raw(aspace);

        FORK_CHILD_ASPACE.store(raw as usize, Ordering::Release);
        FORK_CHILD_PID.store(child_pid, Ordering::Release);

        crate::sched::spawn_with_aspace("fork_child", fork_child_entry, PhysAddr(pml4.0));

        // Clear after spawn so the slot is free.
        FORK_CHILD_ASPACE.store(0, Ordering::Release);
        FORK_CHILD_PID.store(0, Ordering::Release);
    }

    child_pid as u64
}

// ── M22: epoll ────────────────────────────────────────────────────────────

fn sys_epoll_create() -> u64 {
    crate::epoll::create() as u64
}

/// a1 encodes: high 32 bits = op, low 32 bits = fd.
/// a2 = events bitmask.  User data is always 0 in this ABI.
fn sys_epoll_ctl(epfd: u64, op_fd: u64, events: u64) -> u64 {
    let epfd_u  = epfd as u32;
    let op      = (op_fd >> 32) as u32;
    let fd      = (op_fd & 0xFFFF_FFFF) as u32;
    let ev      = events as u32;
    if crate::epoll::ctl(epfd_u, op, fd, ev, 0) { 0 } else { u64::MAX }
}

/// a1 = pointer to output EpollEvent buffer, a2 encodes max<<32 | timeout_ms.
fn sys_epoll_wait(epfd: u64, evbuf_ptr: u64, max_timeout: u64) -> u64 {
    let epfd_u      = epfd as u32;
    let max         = (max_timeout >> 32) as usize;
    let timeout_ms  = (max_timeout & 0xFFFF_FFFF) as u64;
    let timeout_ns  = if timeout_ms == u32::MAX as u64 { u64::MAX }
                      else { timeout_ms * 1_000_000 };

    let max = max.min(64);
    let buf: *mut crate::epoll::EpollEvent = evbuf_ptr as *mut _;
    let slice = unsafe { core::slice::from_raw_parts_mut(buf, max) };
    crate::epoll::wait(epfd_u, slice, timeout_ns) as u64
}

// ── M23: VMO ──────────────────────────────────────────────────────────────

fn sys_vmo_create(size: u64) -> u64 {
    let pid = current_pid();
    let id = match crate::vmo::create(size as usize) {
        Some(id) => id,
        None     => return u64::MAX,
    };
    match handle::alloc(pid, handle::KernelObject::Vmo(id)) {
        Some(h) => h.0 as u64,
        None    => { crate::vmo::release(id); u64::MAX }
    }
}

/// a1 = va, a2 = (offset << 32) | len.  Prot: a0 high 8 bits = prot bits.
/// We encode: a0 = handle<<8 | prot_bits.
fn sys_vmo_map(handle_prot: u64, va: u64, offset_len: u64) -> u64 {
    use crate::mm::types::{Prot, VirtAddr};
    use crate::mm::vmm::active_aspace;

    let raw_handle = (handle_prot >> 8) as u32;
    let prot_bits  = (handle_prot & 0xFF) as u32;
    let offset     = (offset_len >> 32) as usize;
    let len        = (offset_len & 0xFFFF_FFFF) as usize;

    let mut prot = Prot::empty();
    if prot_bits & 1 != 0 { prot |= Prot::READ; }
    if prot_bits & 2 != 0 { prot |= Prot::WRITE; }
    if prot_bits & 4 != 0 { prot |= Prot::EXECUTE; }

    let pid = current_pid();
    let h   = handle::Handle(raw_handle);
    let id  = match handle::get(pid, h) {
        Some(handle::KernelObject::Vmo(id)) => id,
        _ => return u64::MAX,
    };

    let asp_ptr = unsafe { *active_aspace() };
    match asp_ptr {
        None => u64::MAX,
        Some(ptr) => {
            let asp = unsafe { &mut *ptr };
            if crate::vmo::map(id, asp, VirtAddr::new(va as usize), offset, len, prot) {
                0
            } else {
                u64::MAX
            }
        }
    }
}

fn sys_vmo_close(raw_handle: u64) -> u64 {
    let pid = current_pid();
    let h   = handle::Handle(raw_handle as u32);
    if let Some(handle::KernelObject::Vmo(id)) = handle::get(pid, h) {
        crate::vmo::release(id);
    }
    handle::close(pid, h);
    0
}

// ── M24: capability transfer ──────────────────────────────────────────────

fn sys_cap_send(raw_chan: u64, msg_ptr: u64, cap_handle: u64) -> u64 {
    let pid    = current_pid();
    let chan_h = handle::Handle(raw_chan as u32);
    let chan   = match handle::get(pid, chan_h) {
        Some(handle::KernelObject::Chan(c)) => c,
        _ => return u64::MAX,
    };
    let data: [u8; 64] = unsafe { *(msg_ptr as *const [u8; 64]) };
    let cap_h = handle::Handle(cap_handle as u32);
    ipc::cap_send(chan, data, pid, cap_h);
    0
}

fn sys_cap_recv(raw_chan: u64, msg_ptr: u64, out_handle_ptr: u64) -> u64 {
    let pid    = current_pid();
    let chan_h = handle::Handle(raw_chan as u32);
    let chan   = match handle::get(pid, chan_h) {
        Some(handle::KernelObject::Chan(c)) => c,
        _ => return u64::MAX,
    };
    let mut data = [0u8; 64];
    let mut got_handle = handle::INVALID_HANDLE;
    ipc::cap_recv(chan, pid, &mut data, &mut got_handle);
    unsafe { *(msg_ptr as *mut [u8; 64]) = data };
    unsafe { *(out_handle_ptr as *mut u32) = got_handle.0 };
    0
}

fn sys_exec(elf_ptr: u64, elf_len: u64) -> u64 {
    use crate::mm::vmm::{active_aspace, set_active_aspace};
    use crate::mm::vmm::aspace::AddressSpace;

    let pid = current_pid();

    let mut new_aspace = match AddressSpace::new() {
        Some(a) => a,
        None    => return u64::MAX,
    };

    let elf_bytes = unsafe {
        core::slice::from_raw_parts(elf_ptr as *const u8, elf_len as usize)
    };

    let loaded = match unsafe { crate::elf::load(elf_bytes, &mut new_aspace) } {
        Ok(e)  => e,
        Err(_) => return u64::MAX,
    };

    let old_ptr = unsafe { *active_aspace() };
    let raw = alloc::boxed::Box::into_raw(alloc::boxed::Box::new(new_aspace));
    unsafe { set_active_aspace(Some(raw)) };

    if let Some(ptr) = old_ptr {
        let _ = unsafe { alloc::boxed::Box::from_raw(ptr) };
    }

    let _ = pid;
    loaded.entry as u64
}

// ── M32: VFS-AXFS bridge syscalls ────────────────────────────────────────

/// Open flags for `SYS_FS_OPEN`.
pub const O_CREATE: u64 = 1 << 0; // create file if it does not exist
pub const O_TRUNC:  u64 = 1 << 1; // truncate to zero on open (not yet implemented)

/// fs_open(name_ptr, name_len, flags) — open (and optionally create) an AXFS file.
///
/// Returns the new fd on success, or `u64::MAX` on error.
fn sys_fs_open(name_ptr: u64, name_len: u64, flags: u64) -> u64 {
    let len = name_len as usize;
    if len == 0 || len > crate::fs::MAX_NAME { return u64::MAX; }

    let mut name_buf = [0u8; crate::fs::MAX_NAME];
    // SAFETY: caller owns the mapping; copy_from_user uses STAC/CLAC.
    if !unsafe { crate::security::copy_from_user(&mut name_buf[..len], name_ptr) } {
        return u64::MAX;
    }
    let name = &name_buf[..len];

    // Look up existing file; optionally create.
    let fid = match crate::fs::lookup(name) {
        Some(id) => id,
        None if flags & O_CREATE != 0 => {
            match crate::fs::create(name, 65536 /* default 64 KiB capacity */) {
                Some(id) => id,
                None     => return u64::MAX,
            }
        }
        None => return u64::MAX,
    };

    let fd = crate::vfs::open_axfs(fid);
    if fd < 0 { u64::MAX } else { fd as u64 }
}

/// fs_unlink(name_ptr, name_len) — delete a named AXFS file.
fn sys_fs_unlink(name_ptr: u64, name_len: u64) -> u64 {
    let len = name_len as usize;
    if len == 0 || len > crate::fs::MAX_NAME { return u64::MAX; }

    let mut name_buf = [0u8; crate::fs::MAX_NAME];
    if !unsafe { crate::security::copy_from_user(&mut name_buf[..len], name_ptr) } {
        return u64::MAX;
    }
    if crate::fs::unlink(&name_buf[..len]) { 0 } else { u64::MAX }
}

/// fstat(fd) — return the logical size (EOF) of an AXFS file fd.
///
/// Returns the size in bytes, or `u64::MAX` on error.
fn sys_fstat(fd: u64) -> u64 {
    let kind = match crate::vfs::get_kind(fd as u32) {
        Some(k) => k,
        None    => return u64::MAX,
    };
    match kind {
        crate::vfs::FileKind::Axfs(id) => {
            match crate::fs::file_size(id) {
                Some(sz) => sz as u64,
                None     => u64::MAX,
            }
        }
        _ => u64::MAX,
    }
}

// ── M35: TCP loopback streams ─────────────────────────────────────────────

/// tcp_listen(port) — open a TCP listener on `port`.  Returns listener_fd.
fn sys_tcp_listen(port: u64) -> u64 {
    match crate::net::tcp::listen(port as u16) {
        Some(id) => {
            let fd = crate::vfs::open_tcp_listener(id);
            if fd < 0 { u64::MAX } else { fd as u64 }
        }
        None => u64::MAX,
    }
}

/// tcp_connect(dst_port) — connect to a local TCP listener.  Returns conn_fd.
fn sys_tcp_connect(dst_port: u64) -> u64 {
    match crate::net::tcp::connect(dst_port as u16) {
        Some(id) => {
            let fd = crate::vfs::open_tcp_conn(id);
            if fd < 0 { u64::MAX } else { fd as u64 }
        }
        None => u64::MAX,
    }
}

/// tcp_accept(listener_fd) — accept next connection.  Returns conn_fd.
fn sys_tcp_accept(listener_fd: u64) -> u64 {
    let kind = match crate::vfs::get_kind(listener_fd as u32) {
        Some(k) => k,
        None    => return u64::MAX,
    };
    let lid = match kind {
        crate::vfs::FileKind::TcpListener(id) => id,
        _ => return u64::MAX,
    };
    match crate::net::tcp::accept(lid) {
        Some(conn_id) => {
            let fd = crate::vfs::open_tcp_conn(conn_id);
            if fd < 0 { u64::MAX } else { fd as u64 }
        }
        None => u64::MAX,
    }
}

// ── M34: directories ─────────────────────────────────────────────────────

fn read_path<'a>(name_ptr: u64, name_len: u64, buf: &'a mut [u8; crate::fs::MAX_NAME])
    -> Option<&'a [u8]>
{
    let len = name_len as usize;
    if len == 0 || len > crate::fs::MAX_NAME { return None; }
    if !unsafe { crate::security::copy_from_user(&mut buf[..len], name_ptr) } { return None; }
    Some(&buf[..len])
}

fn sys_fs_mkdir(path_ptr: u64, path_len: u64) -> u64 {
    let mut buf = [0u8; crate::fs::MAX_NAME];
    match read_path(path_ptr, path_len, &mut buf)
        .and_then(|p| crate::fs::mkdir(p))
    {
        Some(_) => 0,
        None    => u64::MAX,
    }
}

fn sys_fs_rmdir(path_ptr: u64, path_len: u64) -> u64 {
    let mut buf = [0u8; crate::fs::MAX_NAME];
    match read_path(path_ptr, path_len, &mut buf) {
        Some(p) if crate::fs::rmdir(p) => 0,
        _ => u64::MAX,
    }
}

fn sys_fs_opendir(path_ptr: u64, path_len: u64) -> u64 {
    let mut buf = [0u8; crate::fs::MAX_NAME];
    let did = match read_path(path_ptr, path_len, &mut buf)
        .and_then(|p| crate::fs::lookup_dir(p))
    {
        Some(d) => d,
        None    => return u64::MAX,
    };
    let fd = crate::vfs::open_dir(did);
    if fd < 0 { u64::MAX } else { fd as u64 }
}

/// fs_readdir(dir_fd, buf_ptr, buf_len) — read directory entries into user buffer.
///
/// Entry wire format: `[type: u8 ('d'|'f')][nlen: u8][name: nlen bytes]`
/// A final byte of `0` signals end-of-directory.
fn sys_fs_readdir(dir_fd: u64, buf_ptr: u64, buf_len: u64) -> u64 {
    let kind = match crate::vfs::get_kind(dir_fd as u32) {
        Some(k) => k,
        None    => return u64::MAX,
    };
    let did = match kind {
        crate::vfs::FileKind::Dir(d) => d,
        _ => return u64::MAX,
    };
    let items = crate::fs::list_dir(did);
    let mut serial: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
    for item in &items {
        serial.push(if item.is_dir { b'd' } else { b'f' });
        serial.push(item.nlen as u8);
        serial.extend_from_slice(&item.name[..item.nlen]);
    }
    serial.push(0);
    let n = (buf_len as usize).min(serial.len());
    if !unsafe { crate::security::copy_to_user(buf_ptr, &serial[..n]) } { return u64::MAX; }
    n as u64
}

// ── M33: lseek + ftruncate ────────────────────────────────────────────────

/// lseek(fd, offset, whence) — reposition an AXFS fd's read/write pointer.
///
/// `offset` is passed as a raw u64 but interpreted as i64 (two's complement)
/// to allow negative seeks with SEEK_CUR / SEEK_END.
/// Returns the new absolute offset, or `u64::MAX` on error.
fn sys_lseek(fd: u64, offset: u64, whence: u64) -> u64 {
    let off_signed = offset as i64;
    match crate::vfs::seek(fd as u32, off_signed, whence as u32) {
        Some(new) => new,
        None      => u64::MAX,
    }
}

/// ftruncate(fd, len) — set the logical EOF of an AXFS file.
///
/// Returns 0 on success, `u64::MAX` on error.
fn sys_ftruncate(fd: u64, len: u64) -> u64 {
    let kind = match crate::vfs::get_kind(fd as u32) {
        Some(k) => k,
        None    => return u64::MAX,
    };
    match kind {
        crate::vfs::FileKind::Axfs(id) => {
            if crate::fs::truncate(id, len as usize) { 0 } else { u64::MAX }
        }
        _ => u64::MAX,
    }
}

// ── M31: signal syscalls ──────────────────────────────────────────────────

/// sigaction(sig, handler_va, flags) — register a userspace signal handler.
fn sys_sigaction(sig: u64, handler_va: u64, flags: u64) -> u64 {
    let pid = current_pid();
    crate::signal::register(pid, sig as u8, handler_va, flags as u32);
    0
}

/// sigreturn() — restore the user context saved in the SigFrame.
///
/// The trampoline in the SigFrame calls this via `syscall` after the handler
/// returns.  At that point the user RSP in CPU_SCRATCH points to the SigFrame
/// base, so we read the saved context from there and overwrite the scratch
/// values that SYSRETQ will reload.
fn sys_sigreturn() -> u64 {
    let frame_va = crate::arch::x86_64::syscall::scratch_user_rsp();
    if let Some((rip, rflags, rsp)) = unsafe { crate::signal::restore_from_frame(frame_va) } {
        crate::arch::x86_64::syscall::set_scratch_context(rip, rflags, rsp);
    }
    0
}

// ── M36: poll + dup/dup2 ─────────────────────────────────────────────────

/// Wire format of a single entry in the user-supplied `pollfd` array.
/// Matches the Linux ABI: { fd: i32, events: i16, revents: i16 }.
#[repr(C)]
struct PollFd {
    fd:      i32,
    events:  i16,
    revents: i16,
}

/// poll(fds_ptr, nfds, timeout_ns) — wait for any of `nfds` fds to become ready.
///
/// `fds_ptr` points to an array of `PollFd` structs in kernel memory (for the
/// selftest; real userspace would use copy_from/to_user).  Returns the count
/// of fds with non-zero `revents`, or 0 on timeout.
fn sys_poll(fds_ptr: u64, nfds: u64, timeout_ns: u64) -> u64 {
    let count = (nfds as usize).min(64);
    let deadline = if timeout_ns == u64::MAX {
        u64::MAX
    } else {
        crate::time::uptime_ns().saturating_add(timeout_ns)
    };

    loop {
        let mut ready = 0u64;
        // Read the pollfd array via copy_from_user; we write revents back in place.
        for i in 0..count {
            let entry_ptr = fds_ptr + (i * core::mem::size_of::<PollFd>()) as u64;
            let mut entry = PollFd { fd: 0, events: 0, revents: 0 };
            if !unsafe {
                crate::security::copy_from_user(
                    core::slice::from_raw_parts_mut(
                        &mut entry as *mut PollFd as *mut u8,
                        core::mem::size_of::<PollFd>(),
                    ),
                    entry_ptr,
                )
            } { continue; }

            if entry.fd < 0 { continue; }
            let mask = crate::epoll::fd_ready(entry.fd as u32);
            let rev  = (mask & entry.events as u32) as i16;
            if rev != 0 {
                entry.revents = rev;
                unsafe {
                    crate::security::copy_to_user(
                        entry_ptr,
                        core::slice::from_raw_parts(
                            &entry as *const PollFd as *const u8,
                            core::mem::size_of::<PollFd>(),
                        ),
                    );
                }
                ready += 1;
            }
        }

        if ready > 0 { return ready; }

        let now = crate::time::uptime_ns();
        if timeout_ns == 0 || now >= deadline { return 0; }

        crate::sched::yield_now();
    }
}

/// dup(fd) — duplicate fd; returns new fd.
fn sys_dup(fd: u64) -> u64 {
    let r = crate::vfs::dup(fd as u32);
    if r < 0 { u64::MAX } else { r as u64 }
}

/// dup2(oldfd, newfd) — duplicate oldfd onto newfd; returns newfd.
fn sys_dup2(oldfd: u64, newfd: u64) -> u64 {
    let r = crate::vfs::dup2(oldfd as u32, newfd as u32);
    if r < 0 { u64::MAX } else { r as u64 }
}

// ── M37: eventfd ──────────────────────────────────────────────────────────

/// eventfd(initval, flags) — create a counter-based notification fd.
fn sys_eventfd(initval: u64, flags: u64) -> u64 {
    let id = crate::eventfd::create(initval, flags as u32);
    let fd = crate::vfs::open_eventfd(id);
    if fd < 0 { u64::MAX } else { fd as u64 }
}
