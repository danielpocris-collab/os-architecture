//! Kernel syscall dispatch table — M8.
//!
//! Numbers follow Linux x86_64 convention for familiarity:
//!   SYS_WRITE = 1   write(fd, buf_ptr, len) → bytes written
//!   SYS_EXIT  = 60  exit(code) → !

use core::fmt::Write as _;

// ── Syscall numbers ───────────────────────────────────────────────────────

pub const SYS_WRITE: u64 = 1;
pub const SYS_EXIT:  u64 = 60;

// ── Dispatch ──────────────────────────────────────────────────────────────

/// Called from the assembly SYSCALL entry stub.
///
/// `a0..a2` carry the first three arguments (rdi, rsi, rdx from the stub
/// after it shuffles registers for the C call).
#[unsafe(no_mangle)]
pub extern "C" fn syscall_dispatch(nr: u64, a0: u64, a1: u64, a2: u64) -> u64 {
    match nr {
        SYS_WRITE => sys_write(a0, a1, a2),
        SYS_EXIT  => sys_exit(a0),
        _         => u64::MAX, // -ENOSYS
    }
}

// ── Implementations ───────────────────────────────────────────────────────

fn sys_write(fd: u64, buf_ptr: u64, len: u64) -> u64 {
    // Only fd=1 (stdout) supported; treat as UART.
    if fd != 1 { return u64::MAX; }
    // SAFETY: user passed buf_ptr/len; in this M8 test the "user" is kernel
    // code we placed there ourselves, so the pointer is valid.
    let bytes = unsafe {
        core::slice::from_raw_parts(buf_ptr as *const u8, len as usize)
    };
    if let Ok(s) = core::str::from_utf8(bytes) {
        crate::drivers::uart::write_str(s);
    }
    len
}

fn sys_exit(code: u64) -> ! {
    let mut w = crate::drivers::uart::Writer;
    let _ = writeln!(w, "[syscall] exit({code})");
    // In M8 the "user task" exits via the scheduler.
    crate::sched::exit();
}
