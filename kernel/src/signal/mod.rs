//! Userspace signal delivery — M31.
//!
//! # Delivery flow
//! 1. A signal becomes pending via `process::kill`.
//! 2. On every syscall return the assembly stub calls `signal_check`, which
//!    calls `prepare_delivery` for the current process.
//! 3. If a handler is registered, a `SigFrame` is written to the user stack
//!    and the syscall exit redirects to the handler (via CPU_SCRATCH).
//! 4. The handler runs in ring-3; `ret` falls into the inline trampoline:
//!    `mov eax, 15; syscall` — SYS_SIGRETURN.
//! 5. `sys_sigreturn` reads the saved context from the SigFrame and restores
//!    the original user RIP, RSP, and RFLAGS via CPU_SCRATCH.
//!
//! # SigFrame layout (user stack, grows down)
//! ```text
//! [frame_va +  0]  trampoline[16]   — inline sigreturn stub
//! [frame_va + 16]  saved_rip: u64
//! [frame_va + 24]  saved_rflags: u64
//! [frame_va + 32]  saved_rsp: u64
//! [frame_va + 40]  sig: u64
//! ```
//! Return address (→ frame_va) is pushed 8 bytes below frame_va.
//! Handler entry RSP = frame_va - 8 (points at return address).

use alloc::vec::Vec;
use spin::Mutex;

// ── Constants ─────────────────────────────────────────────────────────────

pub const NSIG: usize = 32;

/// Reset handler to SIG_DFL after first delivery.
pub const SA_RESETHAND: u32 = 1 << 0;

// ── SigAction ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy)]
pub struct SigAction {
    /// Userspace handler VA; 0 = SIG_DFL (signal consumed, ignored).
    pub handler_va: u64,
    pub flags:      u32,
}

impl SigAction {
    const DEFAULT: Self = Self { handler_va: 0, flags: 0 };
}

// ── Per-process sigaction table ───────────────────────────────────────────

struct ProcSigTable {
    pid:     u32,
    actions: [SigAction; NSIG],
}

static SIGTABLES: Mutex<Vec<ProcSigTable>> = Mutex::new(Vec::new());

/// Register a signal handler for `pid`.
pub fn register(pid: u32, sig: u8, handler_va: u64, flags: u32) {
    if sig == 0 || sig as usize > NSIG { return; }
    let idx = (sig - 1) as usize;
    let mut tables = SIGTABLES.lock();
    if let Some(t) = tables.iter_mut().find(|t| t.pid == pid) {
        t.actions[idx] = SigAction { handler_va, flags };
    } else {
        let mut actions = [SigAction::DEFAULT; NSIG];
        actions[idx] = SigAction { handler_va, flags };
        tables.push(ProcSigTable { pid, actions });
    }
}

/// Remove all sigaction entries for `pid` (call on process exit).
pub fn cleanup(pid: u32) {
    SIGTABLES.lock().retain(|t| t.pid != pid);
}

// ── SigFrame ──────────────────────────────────────────────────────────────

/// Signal frame written to the user stack on delivery.
#[repr(C)]
pub struct SigFrame {
    /// Inline trampoline: `mov eax, 15; syscall; ud2; nop...`
    pub trampoline:   [u8; 16],
    pub saved_rip:    u64,
    pub saved_rflags: u64,
    pub saved_rsp:    u64,
    pub sig:          u64,
}

/// Trampoline bytes: `mov eax, SYS_SIGRETURN(15)` + `syscall` + `ud2` + nop pad.
pub const TRAMPOLINE: [u8; 16] = [
    0xb8, 0x0f, 0x00, 0x00, 0x00, // mov eax, 15
    0x0f, 0x05,                   // syscall
    0x0f, 0x0b,                   // ud2  (never reached)
    0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, // nop × 7 (pad to 16)
];

// ── SigDelivery ───────────────────────────────────────────────────────────

/// Describes the redirected user context to apply on syscall exit.
pub struct SigDelivery {
    /// New user RIP — points to the registered handler.
    pub handler_va: u64,
    /// New user RSP — points at the pushed return address on the user stack.
    pub new_rsp:    u64,
}

// ── SMAP helpers ──────────────────────────────────────────────────────────

/// Allow supervisor access to user pages (clears SMAP protection).
#[inline(always)]
unsafe fn stac() {
    unsafe { core::arch::asm!("stac", options(nostack, nomem, preserves_flags)) };
}

/// Re-enable SMAP protection.
#[inline(always)]
unsafe fn clac() {
    unsafe { core::arch::asm!("clac", options(nostack, nomem, preserves_flags)) };
}

// ── Signal delivery ───────────────────────────────────────────────────────

/// Dequeue the next pending deliverable signal for `pid`, write a `SigFrame`
/// to the user stack, and return the delivery descriptor.
///
/// Returns `None` when there is no pending signal or no registered handler.
///
/// # Safety
/// `user_rsp` must point into a valid, writable user stack with at least
/// `size_of::<SigFrame>() + 8` bytes of headroom below it.
pub unsafe fn prepare_delivery(
    pid:         u32,
    user_rip:    u64,
    user_rsp:    u64,
    user_rflags: u64,
) -> Option<SigDelivery> {
    // Dequeue the lowest-priority pending signal for this process.
    let sig = crate::process::poll_signal(pid);
    if sig == 0 { return None; }

    // Look up and optionally reset the handler — all under one lock.
    let handler_va = {
        let mut tables = SIGTABLES.lock();
        let t = tables.iter_mut().find(|t| t.pid == pid)?;
        let action = t.actions[(sig - 1) as usize];
        if action.handler_va == 0 {
            // No handler; signal consumed with default action (ignored).
            return None;
        }
        if action.flags & SA_RESETHAND != 0 {
            t.actions[(sig - 1) as usize] = SigAction::DEFAULT;
        }
        action.handler_va
    };

    // Carve out 16-byte-aligned space for SigFrame on the user stack.
    let frame_va = user_rsp
        .wrapping_sub(core::mem::size_of::<SigFrame>() as u64) & !0xF;
    // Push return address (→ trampoline at frame_va) below the frame.
    let ret_addr_va = frame_va.wrapping_sub(8);

    // Write frame and return address to user stack (STAC for SMAP).
    unsafe {
        stac();
        core::ptr::write(frame_va as *mut SigFrame, SigFrame {
            trampoline:   TRAMPOLINE,
            saved_rip:    user_rip,
            saved_rflags: user_rflags,
            saved_rsp:    user_rsp,
            sig:          sig as u64,
        });
        core::ptr::write(ret_addr_va as *mut u64, frame_va);
        clac();
    }

    Some(SigDelivery { handler_va, new_rsp: ret_addr_va })
}

/// Read the saved context from a `SigFrame` on the user stack.
///
/// Called by `sys_sigreturn`. After the handler's `ret`, RSP == `frame_va`
/// (return-address pop advanced RSP by 8 from `ret_addr_va`).
///
/// Returns `(saved_rip, saved_rflags, saved_rsp)`.
///
/// # Safety
/// `frame_va` must be the base address of a valid `SigFrame`.
pub unsafe fn restore_from_frame(frame_va: u64) -> Option<(u64, u64, u64)> {
    let p = frame_va as *const SigFrame;
    unsafe {
        stac();
        let rip    = core::ptr::read(&(*p).saved_rip);
        let rflags = core::ptr::read(&(*p).saved_rflags);
        let rsp    = core::ptr::read(&(*p).saved_rsp);
        clac();
        Some((rip, rflags, rsp))
    }
}
