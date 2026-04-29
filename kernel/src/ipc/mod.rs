//! Kernel IPC — synchronous message channels — M11.
//!
//! Each `Channel` is a bounded MPSC queue (capacity `CAP`).
//! - `send` blocks the calling task if the queue is full.
//! - `recv` blocks the calling task if the queue is empty.
//!
//! All channels live in a global table indexed by `ChanId` (u32).
//! Max `MAX_CHANS` channels system-wide (expandable later).

use alloc::vec::Vec;
use spin::{Mutex, Once};

// ── Message ───────────────────────────────────────────────────────────────

/// Fixed-size IPC message payload (64 bytes).
#[derive(Clone, Copy)]
pub struct Message {
    pub data: [u8; 64],
}

impl Message {
    pub const ZERO: Self = Self { data: [0u8; 64] };
}

// ── Channel ───────────────────────────────────────────────────────────────

const CAP: usize = 16; // ring-buffer capacity per channel

struct Channel {
    buf:    [Message; CAP],
    head:   usize,  // next read position
    tail:   usize,  // next write position
    count:  usize,
    /// Task IDs waiting to send (full queue) or recv (empty queue).
    /// Positive = waiting to recv, negative (stored as high bit) = waiting to send.
    waiters_send: Vec<u64>,
    waiters_recv: Vec<u64>,
}

impl Channel {
    const fn new() -> Self {
        Self {
            buf:          [Message::ZERO; CAP],
            head:         0,
            tail:         0,
            count:        0,
            waiters_send: Vec::new(),
            waiters_recv: Vec::new(),
        }
    }
}

// ── Global channel table ──────────────────────────────────────────────────

pub const MAX_CHANS: usize = 64;

type ChanTable = Mutex<Vec<Option<Channel>>>;
static CHANNELS: Once<ChanTable> = Once::new();

fn channels() -> &'static ChanTable {
    CHANNELS.call_once(|| {
        let mut v = Vec::with_capacity(MAX_CHANS);
        for _ in 0..MAX_CHANS { v.push(None); }
        Mutex::new(v)
    })
}

// ── Public ID type ────────────────────────────────────────────────────────

/// Opaque handle to a kernel channel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChanId(pub u32);

// ── Public API ────────────────────────────────────────────────────────────

/// Allocate a new channel and return its ID.
pub fn create() -> Option<ChanId> {
    let mut chans = channels().lock();
    for (i, slot) in chans.iter_mut().enumerate() {
        if slot.is_none() {
            *slot = Some(Channel::new());
            return Some(ChanId(i as u32));
        }
    }
    None
}

/// Destroy a channel, waking any blocked tasks with an error (they will see
/// an empty/zero message and should check a status channel separately).
pub fn destroy(id: ChanId) {
    let mut chans = channels().lock();
    let idx = id.0 as usize;
    if idx >= MAX_CHANS { return; }
    if let Some(ref mut ch) = chans[idx] {
        // Wake all waiters.
        let senders: Vec<u64> = ch.waiters_send.drain(..).collect();
        let recvers: Vec<u64> = ch.waiters_recv.drain(..).collect();
        drop(chans); // release lock before waking
        for tid in senders.into_iter().chain(recvers) {
            crate::sched::wake(tid);
        }
        channels().lock()[idx] = None;
    }
}

/// Send a message, blocking if the channel is full.
///
/// Returns `false` if the channel ID is invalid.
pub fn send(id: ChanId, msg: Message) -> bool {
    loop {
        let mut chans = channels().lock();
        let idx = id.0 as usize;
        if idx >= MAX_CHANS { return false; }
        let ch = match chans[idx].as_mut() {
            Some(c) => c,
            None    => return false,
        };

        if ch.count < CAP {
            ch.buf[ch.tail] = msg;
            ch.tail = (ch.tail + 1) % CAP;
            ch.count += 1;
            // Wake one waiting receiver.
            let waiter = ch.waiters_recv.first().copied();
            if let Some(_tid) = waiter { ch.waiters_recv.remove(0); }
            drop(chans);
            if let Some(tid) = waiter { crate::sched::wake(tid); }
            return true;
        }

        // Queue full — register ourselves and block.
        let my_id = crate::sched::current_id();
        ch.waiters_send.push(my_id);
        drop(chans);
        crate::sched::block_current();
        // Retry after being woken.
    }
}

/// Receive a message, blocking if the channel is empty.
///
/// Returns `None` if the channel ID is invalid.
pub fn recv(id: ChanId) -> Option<Message> {
    loop {
        let mut chans = channels().lock();
        let idx = id.0 as usize;
        if idx >= MAX_CHANS { return None; }
        let ch = match chans[idx].as_mut() {
            Some(c) => c,
            None    => return None,
        };

        if ch.count > 0 {
            let msg = ch.buf[ch.head];
            ch.head = (ch.head + 1) % CAP;
            ch.count -= 1;
            // Wake one waiting sender.
            let waiter = ch.waiters_send.first().copied();
            if let Some(_tid) = waiter { ch.waiters_send.remove(0); }
            drop(chans);
            if let Some(tid) = waiter { crate::sched::wake(tid); }
            return Some(msg);
        }

        // Queue empty — block until a sender arrives.
        let my_id = crate::sched::current_id();
        ch.waiters_recv.push(my_id);
        drop(chans);
        crate::sched::block_current();
        // Retry.
    }
}

/// Try to receive without blocking. Returns `None` immediately if empty.
pub fn try_recv(id: ChanId) -> Option<Message> {
    let mut chans = channels().lock();
    let idx = id.0 as usize;
    if idx >= MAX_CHANS { return None; }
    let ch = chans[idx].as_mut()?;
    if ch.count == 0 { return None; }
    let msg = ch.buf[ch.head];
    ch.head = (ch.head + 1) % CAP;
    ch.count -= 1;
    let waiter = ch.waiters_send.first().copied();
    if let Some(_tid) = waiter { ch.waiters_send.remove(0); }
    drop(chans);
    if let Some(tid) = waiter { crate::sched::wake(tid); }
    Some(msg)
}

/// Non-blocking readiness check: true if the channel has at least one message.
pub fn poll_readable(id: ChanId) -> bool {
    let chans = channels().lock();
    let idx = id.0 as usize;
    if idx >= MAX_CHANS { return false; }
    chans[idx].as_ref().map_or(false, |ch| ch.count > 0)
}
