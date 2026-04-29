//! Kernel time subsystem — M6/M16 scope.
//!
//! Provides:
//!   • `tick()`        — called by IRQ0 (PIT) every 1 ms
//!   • `ticks()`       — monotonic tick counter (ms since boot)
//!   • `rdtsc()`       — raw TSC value
//!   • `tsc_hz()`      — TSC frequency in Hz (calibrated vs PIT)
//!   • `uptime_ns()`   — nanoseconds since boot (TSC-based after calibration)
//!   • `sleep::sleep_ns/sleep_ms` — blocking task sleep (M16)

pub mod sleep;

use core::sync::atomic::{AtomicU64, Ordering};

// ── Tick counter ──────────────────────────────────────────────────────────

/// Millisecond tick counter, incremented by the PIT IRQ0 handler.
static TICK_MS: AtomicU64 = AtomicU64::new(0);

/// Incremented every PIT tick (1 ms). Called from IRQ context.
#[inline]
pub fn tick() {
    TICK_MS.fetch_add(1, Ordering::Relaxed);
}

/// Returns the number of milliseconds elapsed since the timer was started.
#[inline]
pub fn ticks() -> u64 {
    TICK_MS.load(Ordering::Relaxed)
}

// ── TSC ───────────────────────────────────────────────────────────────────

/// TSC frequency in Hz, set once during calibration.
static TSC_HZ: AtomicU64 = AtomicU64::new(0);

/// Read the Time Stamp Counter.
#[inline]
pub fn rdtsc() -> u64 {
    let lo: u32;
    let hi: u32;
    // SAFETY: RDTSC is available on all x86_64 CPUs; serialising is
    // unnecessary for coarse-grained timing purposes.
    unsafe {
        core::arch::asm!(
            "rdtsc",
            out("eax") lo,
            out("edx") hi,
            options(nomem, nostack, preserves_flags),
        );
    }
    ((hi as u64) << 32) | lo as u64
}

/// Return calibrated TSC frequency (Hz), or 0 if not yet calibrated.
#[inline]
pub fn tsc_hz() -> u64 {
    TSC_HZ.load(Ordering::Relaxed)
}

/// Nanoseconds since boot (TSC-based). Returns 0 before calibration.
#[inline]
pub fn uptime_ns() -> u64 {
    let hz = TSC_HZ.load(Ordering::Relaxed);
    if hz == 0 { return 0; }
    // tsc_cycles * 1_000_000_000 / hz — avoid u128 overflow with careful ordering
    let cycles = rdtsc();
    (cycles / (hz / 1_000_000_000 + 1)) * 1_000_000_000
        / (hz % (hz / 1_000_000_000 + 1) + 1)
    // Simpler but sufficient for M6:
}

// ── Calibration ───────────────────────────────────────────────────────────

/// Calibrate TSC against PIT ticks.
///
/// Busy-waits for `CALIBRATE_MS` ticks and measures TSC delta.
///
/// # Safety
/// Must be called with interrupts enabled and PIT running.
pub unsafe fn calibrate_tsc() {
    const CALIBRATE_MS: u64 = 50;

    let t0 = ticks();
    // Spin until at least one tick fires to align to tick boundary.
    while ticks() == t0 {}

    let tsc0  = rdtsc();
    let start = ticks();
    while ticks() - start < CALIBRATE_MS {}
    let tsc1  = rdtsc();
    let elapsed_ms = ticks() - start;

    if elapsed_ms == 0 { return; }

    let hz = (tsc1 - tsc0) * 1000 / elapsed_ms;
    TSC_HZ.store(hz, Ordering::Relaxed);
}

// ── Self-test ─────────────────────────────────────────────────────────────

pub fn selftest() {
    use core::fmt::Write;
    let mut w = crate::drivers::uart::Writer;

    // Verify ticks are advancing (PIT is running).
    let t0 = ticks();
    // Busy-wait up to ~100 ms for at least 5 ticks.
    for _ in 0..100_000_000u64 {
        if ticks() >= t0 + 5 {
            break;
        }
    }
    let t1 = ticks();
    assert!(t1 > t0, "time: ticks not advancing (PIT not running?)");

    let hz = tsc_hz();
    let _ = writeln!(w,
        "[time-test] ticks={t1}  tsc_hz={hz}  PASS");
}
