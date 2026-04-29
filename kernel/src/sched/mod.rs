//! Kernel scheduler — M7/M9/M10 scope.
//!
//! M7:  cooperative (explicit yield), round-robin.
//! M9:  per-task address spaces, CR3 switching on context switch.
//! M10: preemptive — timer_tick() fires from PIT IRQ0 every 1 ms;
//!      each task gets QUANTUM_MS time-slices before forced preemption.
//!
//! # Usage
//! ```
//! sched::init();                      // initialise with idle task = kernel_main
//! sched::spawn("worker", worker_fn);  // enqueue a new task
//! sched::yield_now();                 // voluntarily give up the CPU
//! sched::exit();                      // current task is done (never returns)
//! ```

use core::arch::global_asm;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use alloc::vec::Vec;
use crate::mm::types::PhysAddr;

/// Time-slice length in PIT ticks (1 tick = 1 ms at 1000 Hz).
const QUANTUM_MS: u32 = 10;

/// Ticks remaining in the current task's quantum.
static QUANTUM_REMAIN: AtomicU32 = AtomicU32::new(QUANTUM_MS);

// ── Single-CPU cell ───────────────────────────────────────────────────────
// Safe to make Sync because all accesses disable IRQs first (single CPU).

struct CpuLocal<T>(UnsafeCell<T>);
unsafe impl<T> Sync for CpuLocal<T> {}
impl<T> CpuLocal<T> {
    const fn new(val: T) -> Self { Self(UnsafeCell::new(val)) }
    /// # Safety: caller must have IRQs disabled (single-CPU guarantee).
    #[allow(clippy::mut_from_ref)]
    unsafe fn get(&self) -> &mut T { unsafe { &mut *self.0.get() } }
}

// ── Task state ────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Runnable,
    Running,
    /// Waiting for an IPC message or other event; will be woken by `wake()`.
    Blocked,
    Dead,
}

// ── Context ───────────────────────────────────────────────────────────────

/// Minimal saved context for cooperative switch: just the stack pointer.
/// All callee-saved GPRs (rbp, rbx, r12-r15) are pushed onto the task's
/// own stack by `switch_to`, so we only need to snapshot RSP here.
#[repr(C)]
pub struct Context {
    pub rsp: u64,
}

// ── Task ──────────────────────────────────────────────────────────────────

pub struct Task {
    pub id:      u64,
    pub name:    &'static str,
    pub state:   State,
    pub context: Context,
    /// PML4 physical address for this task (None = use current kernel CR3).
    pub pml4:    Option<PhysAddr>,
    #[allow(dead_code)]
    stack:       Vec<u8>, // backing store (owned, never moved after init)
}

const STACK_SIZE: usize = 64 * 1024; // 64 KiB per task

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

// ── Assembly: context switch + task entry trampoline ─────────────────────
//
// switch_to(from: *mut Context, to: *const Context)
//   rdi = &from.rsp, rsi = &to.rsp
//
// Initial stack for a new task (bottom-to-top from RSP):
//   [rsp+0]  r15 = 0
//   [rsp+8]  r14 = 0
//   [rsp+16] r13 = 0
//   [rsp+24] r12 = fn_ptr  ← thread function passed via r12
//   [rsp+32] rbx = 0
//   [rsp+40] rbp = 0
//   [rsp+48] ret → task_entry

global_asm!(
    r#"
    .section .text

    // switch_to(from_rsp_ptr: *mut u64, to_rsp_ptr: *const u64)
    .global switch_to
    switch_to:
        pushq %rbp
        pushq %rbx
        pushq %r12
        pushq %r13
        pushq %r14
        pushq %r15
        movq  %rsp, (%rdi)    // save RSP → from.rsp
        movq  (%rsi), %rsp    // load RSP ← to.rsp
        popq  %r15
        popq  %r14
        popq  %r13
        popq  %r12
        popq  %rbx
        popq  %rbp
        retq                  // returns into the new task

    // task_entry: first PC of every new task.
    // r12 = fn_ptr (task function pointer), set by switch_to's pop r12.
    .global task_entry
    task_entry:
        callq *%r12           // run the task function
        // Function returned — mark task dead and reschedule.
        callq sched_exit_current
        ud2             // sched_exit_current is -> !; ud2 if somehow reached
    "#,
    options(att_syntax),
);

unsafe extern "C" {
    fn switch_to(from_rsp_ptr: *mut u64, to_rsp_ptr: *const u64);
}

/// Called from `task_entry` when a task function returns.
#[unsafe(no_mangle)]
pub extern "C" fn sched_exit_current() -> ! {
    exit();
}

// ── Scheduler state ───────────────────────────────────────────────────────
//
// Single-CPU: all access is protected by disabling IRQs.

struct Scheduler {
    tasks:   Vec<Task>,
    current: usize, // index of the currently running task
}

static SCHED: CpuLocal<Option<Scheduler>> = CpuLocal::new(None);

// ── Interrupt flag helpers ────────────────────────────────────────────────

#[inline]
fn save_and_disable_irqs() -> u64 {
    let rflags: u64;
    unsafe {
        core::arch::asm!(
            "pushfq",
            "pop {0}",
            "cli",
            out(reg) rflags,
            options(nomem, preserves_flags),
        );
    }
    rflags
}

#[inline]
fn restore_irqs(rflags: u64) {
    unsafe {
        core::arch::asm!(
            "push {0}",
            "popfq",
            in(reg) rflags,
            options(nomem),
        );
    }
}

// ── Public API ────────────────────────────────────────────────────────────

/// Initialise the scheduler.
///
/// The current execution context becomes task 0 ("kernel_main").
///
/// # Safety
/// Called once after heap is live. Interrupts may be enabled.
pub unsafe fn init() {
    let idle = Task {
        id:      0,
        name:    "kernel_main",
        state:   State::Running,
        context: Context { rsp: 0 }, // filled in on first yield
        pml4:    None,
        stack:   Vec::new(),          // no allocated stack; uses the existing kernel stack
    };

    // SAFETY: IRQs are disabled at this point (called before sti in M6 path,
    // and init() itself is called with interrupts enabled but we disable them).
    *unsafe { SCHED.get() } = Some(Scheduler {
        tasks:   alloc::vec![idle],
        current: 0,
    });
}

/// Spawn a new task and add it to the run queue.
///
/// # Panics
/// Panics if `init()` was not called first.
pub fn spawn(name: &'static str, func: fn()) {
    let flags = save_and_disable_irqs();

    // Allocate a zeroed stack.
    let mut stack = Vec::with_capacity(STACK_SIZE);
    stack.resize(STACK_SIZE, 0u8);

    // Set up the initial stack frame (grows downward):
    //   [stack_top - 8]  = 0           (r15)
    //   [stack_top - 16] = 0           (r14)
    //   [stack_top - 24] = 0           (r13)
    //   [stack_top - 32] = func as u64 (r12 — fn_ptr passed to task_entry)
    //   [stack_top - 40] = 0           (rbx)
    //   [stack_top - 48] = 0           (rbp)
    //   [stack_top - 56] = &task_entry (return address)
    let top = stack.as_ptr() as usize + STACK_SIZE;
    let rsp = top - 7 * 8;

    unsafe {
        let frame = rsp as *mut u64;
        *frame.add(0) = 0;                                // r15
        *frame.add(1) = 0;                                // r14
        *frame.add(2) = 0;                                // r13
        *frame.add(3) = func as u64;                      // r12 = fn_ptr
        *frame.add(4) = 0;                                // rbx
        *frame.add(5) = 0;                                // rbp
        *frame.add(6) = task_entry_addr();                // return → task_entry
    }

    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let task = Task {
        id,
        name,
        state:   State::Runnable,
        context: Context { rsp: rsp as u64 },
        pml4:    None,
        stack,
    };

    let sched = unsafe { SCHED.get().as_mut().expect("sched not init") };
    sched.tasks.push(task);

    restore_irqs(flags);
}

/// Spawn a new kernel task that will use a specific address space (PML4) when
/// running.  The scheduler will switch CR3 to `pml4_phys` before entering the
/// task and restore the kernel CR3 when it exits.
pub fn spawn_with_aspace(name: &'static str, func: fn(), pml4_phys: PhysAddr) {
    let flags = save_and_disable_irqs();

    let mut stack = Vec::with_capacity(STACK_SIZE);
    stack.resize(STACK_SIZE, 0u8);

    let top = stack.as_ptr() as usize + STACK_SIZE;
    let rsp = top - 7 * 8;

    unsafe {
        let frame = rsp as *mut u64;
        *frame.add(0) = 0;
        *frame.add(1) = 0;
        *frame.add(2) = 0;
        *frame.add(3) = func as u64;
        *frame.add(4) = 0;
        *frame.add(5) = 0;
        *frame.add(6) = task_entry_addr();
    }

    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let task = Task {
        id,
        name,
        state:   State::Runnable,
        context: Context { rsp: rsp as u64 },
        pml4:    Some(pml4_phys),
        stack,
    };

    let sched = unsafe { SCHED.get().as_mut().expect("sched not init") };
    sched.tasks.push(task);

    restore_irqs(flags);
}

/// Voluntarily yield the CPU to the next runnable task.
pub fn yield_now() {
    let flags = save_and_disable_irqs();

    let (from_ptr, to_ptr, next_pml4) = unsafe {
        let sched = SCHED.get().as_mut().expect("sched not init");
        let len = sched.tasks.len();
        if len <= 1 {
            restore_irqs(flags);
            return;
        }

        // Round-robin: find next Runnable task (skip Dead and Blocked).
        let old = sched.current;
        let mut next = (old + 1) % len;
        let mut found = false;
        for _ in 0..len {
            if sched.tasks[next].state == State::Runnable {
                found = true;
                break;
            }
            next = (next + 1) % len;
        }
        if !found {
            // No runnable peer — stay on current task (or spin on idle).
            if sched.tasks[old].state == State::Running {
                // Current task is still runnable (just a yield hint); stay.
                restore_irqs(flags);
                return;
            }
            // Current was blocked/dead; nothing to run — busy-wait on task 0.
            if sched.tasks[0].state == State::Dead {
                restore_irqs(flags);
                return;
            }
            sched.tasks[0].state = State::Running;
            sched.current = 0;
            restore_irqs(flags);
            return;
        }
        if next == old {
            restore_irqs(flags);
            return;
        }

        sched.tasks[old].state = State::Runnable;
        sched.tasks[next].state = State::Running;
        sched.current = next;

        let next_pml4 = sched.tasks[next].pml4;
        let from = &mut sched.tasks[old].context.rsp   as *mut u64;
        let to   = &    sched.tasks[next].context.rsp  as *const u64;
        (from, to, next_pml4)
    };

    // Switch address space if the incoming task has its own PML4.
    if let Some(pml4) = next_pml4 {
        unsafe { crate::mm::vmm::pgtable::flush_all(pml4) };
    }

    // Fresh quantum for the incoming task.
    QUANTUM_REMAIN.store(QUANTUM_MS, Ordering::Relaxed);

    // IRQs are still disabled here; switch_to will re-enable them on the
    // other side when restore_irqs fires after the next yield in that task.
    unsafe { switch_to(from_ptr, to_ptr) };

    restore_irqs(flags);
}

/// Mark the current task as dead and switch to the next runnable task.
///
/// Never returns.
pub fn exit() -> ! {
    let flags = save_and_disable_irqs();

    let (to_ptr, next_pml4) = unsafe {
        let sched = SCHED.get().as_mut().expect("sched not init");
        let cur = sched.current;
        sched.tasks[cur].state = State::Dead;

        // Find next runnable task.
        let len = sched.tasks.len();
        let mut next = (cur + 1) % len;
        for _ in 0..len {
            if sched.tasks[next].state == State::Runnable {
                break;
            }
            next = (next + 1) % len;
        }

        if sched.tasks[next].state != State::Runnable {
            // No other task — return to kernel_main (task 0).
            next = 0;
            sched.tasks[0].state = State::Running;
        }

        sched.tasks[next].state = State::Running;
        sched.current = next;

        let next_pml4 = sched.tasks[next].pml4;
        let from = &mut sched.tasks[cur].context.rsp as *mut u64;
        let to   = &    sched.tasks[next].context.rsp as *const u64;
        ((from, to), next_pml4)
    };

    if let Some(pml4) = next_pml4 {
        unsafe { crate::mm::vmm::pgtable::flush_all(pml4) };
    }

    unsafe { switch_to(to_ptr.0, to_ptr.1) };
    restore_irqs(flags);
    #[allow(unreachable_code)]

    // switch_to returned (impossible for exit), but we must satisfy `-> !`.
    loop { unsafe { core::arch::asm!("hlt", options(nomem, nostack)) }; }
}

// ── Helpers ───────────────────────────────────────────────────────────────

fn task_entry_addr() -> u64 {
    // Get the address of the `task_entry` symbol at runtime.
    let addr: u64;
    unsafe {
        core::arch::asm!(
            "lea {0}, [rip + task_entry]",
            out(reg) addr,
            options(nomem, nostack),
        );
    }
    addr
}

/// Block the current task until `wake(id)` is called for its ID.
///
/// Immediately yields to the next runnable task.
/// Returns `None` if there is no next runnable task (caller should retry).
pub fn block_current() {
    let flags = save_and_disable_irqs();
    unsafe {
        let sched = SCHED.get().as_mut().expect("sched not init");
        sched.tasks[sched.current].state = State::Blocked;
    }
    restore_irqs(flags);
    yield_now();
}

/// Wake the task with the given `id`, moving it from Blocked → Runnable.
///
/// No-op if the task is not currently Blocked.
pub fn wake(id: u64) {
    let flags = save_and_disable_irqs();
    unsafe {
        let sched = SCHED.get().as_mut().expect("sched not init");
        for t in sched.tasks.iter_mut() {
            if t.id == id && t.state == State::Blocked {
                t.state = State::Runnable;
                break;
            }
        }
    }
    restore_irqs(flags);
}

/// Return the ID of the currently running task.
pub fn current_id() -> u64 {
    let flags = save_and_disable_irqs();
    let id = unsafe {
        let sched = SCHED.get().as_mut().expect("sched not init");
        sched.tasks[sched.current].id
    };
    restore_irqs(flags);
    id
}

/// Called from the PIT IRQ0 handler every 1 ms.
///
/// Decrements the current task's quantum; when it reaches zero, performs a
/// forced preemption by calling `yield_now`.  Since this runs in IRQ context
/// with a proper kernel stack and interrupts disabled (interrupt gate), the
/// `switch_to` inside `yield_now` is safe.
#[inline]
pub fn timer_tick() {
    let prev = QUANTUM_REMAIN.fetch_sub(1, Ordering::Relaxed);
    if prev <= 1 {
        QUANTUM_REMAIN.store(QUANTUM_MS, Ordering::Relaxed);
        yield_now();
    }
}

// ── Self-test ─────────────────────────────────────────────────────────────

static TEST_A_COUNT: AtomicU32 = AtomicU32::new(0);
static TEST_B_COUNT: AtomicU32 = AtomicU32::new(0);

fn task_a() {
    for _ in 0..3 {
        TEST_A_COUNT.fetch_add(1, Ordering::Relaxed);
        yield_now();
    }
}

fn task_b() {
    for _ in 0..3 {
        TEST_B_COUNT.fetch_add(1, Ordering::Relaxed);
        yield_now();
    }
}

pub fn selftest() {
    use core::fmt::Write;
    let mut w = crate::drivers::uart::Writer;

    unsafe { init() };
    spawn("task_a", task_a);
    spawn("task_b", task_b);

    // Yield several times to let both tasks run.
    for _ in 0..10 {
        yield_now();
    }

    let a = TEST_A_COUNT.load(Ordering::Relaxed);
    let b = TEST_B_COUNT.load(Ordering::Relaxed);
    assert_eq!(a, 3, "sched: task_a ran {a} times, expected 3");
    assert_eq!(b, 3, "sched: task_b ran {b} times, expected 3");

    let _ = writeln!(w, "[sched-test] task_a={a}  task_b={b}  PASS");
}
