//! Opt-in address waits for descriptor stripe contention. Never accepts record
//! data: callers must rerun their unchanged sequence/record/sequence checks.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode { Off, Audit, Address }
fn parse(raw: Option<&str>) -> Mode {
    match raw.map(str::trim) { Some("audit") => Mode::Audit, Some("1") => Mode::Address, _ => Mode::Off }
}
fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| parse(std::env::var("JAXE_DESCRIPTOR_WAIT").ok().as_deref()))
}

#[repr(align(128))]
pub(crate) struct Stripe {
    pub(crate) word: AtomicU64,
    waiters: AtomicU32,
}
impl Stripe {
    pub(crate) const fn new() -> Self { Self { word: AtomicU64::new(0), waiters: AtomicU32::new(0) } }

    /// The writer already published its unchanged release update. Only a
    /// final writer wakes readers; the queued-reader count is an optimization,
    /// not a predicate. WaitOnAddress compares the word again before sleeping.
    pub(crate) fn published(&self, now: u64, done: u64) {
        self.published_with(mode(), now, done);
    }
    fn published_with(&self, mode: Mode, now: u64, done: u64) {
        if mode == Mode::Address && now.is_multiple_of(done)
            && self.waiters.load(Ordering::SeqCst) != 0
        {
            wake(self);
            COUNTS[2].fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Called only after the original bounded spins have failed. Timeout,
    /// error and spurious wake all return to the original record-read loop.
    pub(crate) fn backoff(&self, done: u64) {
        let mode = mode();
        if mode == Mode::Off {
            std::thread::sleep(std::time::Duration::from_millis(1));
            return;
        }
        let start = Instant::now();
        if mode == Mode::Audit {
            std::thread::sleep(std::time::Duration::from_millis(1));
            COUNTS[0].fetch_add(1, Ordering::Relaxed);
        } else {
            let before = self.word.load(Ordering::Acquire);
            if before.is_multiple_of(done) {
                COUNTS[1].fetch_add(1, Ordering::Relaxed);
            } else {
                self.wait_equal(before, 1);
                COUNTS[0].fetch_add(1, Ordering::Relaxed);
            }
        }
        COUNTS[3].fetch_add(start.elapsed().as_micros() as u64, Ordering::Relaxed);
    }

    fn wait_equal(&self, before: u64, timeout_ms: u32) {
        self.waiters.fetch_add(1, Ordering::SeqCst);
        struct Waiting<'a>(&'a AtomicU32);
        impl Drop for Waiting<'_> {
            fn drop(&mut self) { self.0.fetch_sub(1, Ordering::SeqCst); }
        }
        let _waiting = Waiting(&self.waiters);
        wait(self, before, timeout_ms);
    }
}

#[cfg(windows)]
#[link(name = "synchronization")]
unsafe extern "system" {
    fn WaitOnAddress(address: *const core::ffi::c_void, compare: *const core::ffi::c_void, size: usize, timeout_ms: u32) -> i32;
    fn WakeByAddressAll(address: *const core::ffi::c_void);
}
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" { fn GetLastError() -> u32; }
#[cfg(windows)]
fn wait(stripe: &Stripe, before: u64, timeout_ms: u32) {
    // SAFETY: stable, aligned 8-byte atomic word; the comparison stays on
    // this stack for the call; nobody frees the stripe while borrowed.
    // The OS return does not authorize a record read to succeed.
    let ok = unsafe { WaitOnAddress(stripe.word.as_ptr().cast(), core::ptr::from_ref(&before).cast(), 8, timeout_ms) };
    // ERROR_TIMEOUT is the normal bounded retry. Any unexpected OS failure
    // falls back to the original sleep instead of making an unbounded hot loop.
    if ok == 0 && unsafe { GetLastError() } != 1460 {
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}
#[cfg(windows)]
fn wake(stripe: &Stripe) {
    // SAFETY: the same live word address passed to WaitOnAddress.
    unsafe { WakeByAddressAll(stripe.word.as_ptr().cast()); }
}
#[cfg(not(windows))]
fn wait(_: &Stripe, _: u64, timeout_ms: u32) { std::thread::sleep(std::time::Duration::from_millis(u64::from(timeout_ms))); }
#[cfg(not(windows))]
fn wake(_: &Stripe) {}

// Backoffs, already-ready retries, wake calls, accumulated backoff microseconds.
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
pub(crate) fn report() -> Option<String> {
    let mode = mode();
    if mode == Mode::Off { return None; }
    let [waits, ready, wakes, us] = COUNTS.each_ref().map(|c| c.swap(0, Ordering::Relaxed));
    Some(format!("descriptor address wait: mode {} waits {waits} ready_retries {ready} wake_calls {wakes} backoff_ms {:.3}; record validation unchanged",
        if mode == Mode::Audit { "audit" } else { "address" }, us as f64 / 1000.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    const DONE: u64 = 1 << 16;
    #[test]
    fn explicit_opt_in_and_original_layout() {
        for raw in [None, Some(""), Some("0"), Some("true"), Some("all")] { assert!(parse(raw) == Mode::Off); }
        assert!(parse(Some("1")) == Mode::Address);
        assert!(parse(Some("audit")) == Mode::Audit);
        assert_eq!(std::mem::size_of::<Stripe>(), 128);
        assert_eq!(std::mem::align_of::<Stripe>(), 128);
    }
    #[cfg(windows)]
    #[test]
    fn publication_before_wait_cannot_be_lost() {
        let stripe = Stripe::new();stripe.word.store(1, Ordering::Relaxed);
        let before = stripe.word.load(Ordering::Acquire);
        stripe.word.fetch_add(DONE-1, Ordering::Release);
        stripe.wait_equal(before, 10);
        assert_eq!(stripe.word.load(Ordering::Acquire), DONE);
        assert_eq!(stripe.waiters.load(Ordering::SeqCst), 0);
    }
    #[cfg(windows)]
    #[test]
    fn registered_waiter_wakes_after_release_publication() {
        use std::sync::{Arc, mpsc};use std::time::Duration;
        let stripe = Arc::new(Stripe::new());stripe.word.store(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();let reader = stripe.clone();
        let thread = std::thread::spawn(move || {
            loop {
                let before = reader.word.load(Ordering::Acquire);
                if before.is_multiple_of(DONE) { break; }
                reader.wait_equal(before, 10_000);
            }
            tx.send(()).unwrap();
        });
        let deadline = Instant::now()+Duration::from_secs(2);
        while stripe.waiters.load(Ordering::SeqCst)==0 { assert!(Instant::now()<deadline);std::thread::yield_now(); }
        let before = stripe.word.fetch_add(DONE-1, Ordering::Release);
        stripe.published_with(Mode::Address, before.wrapping_add(DONE-1), DONE);
        rx.recv_timeout(Duration::from_secs(2)).expect("published address should wake without waiting for the ten-second timeout");
        thread.join().unwrap();assert_eq!(stripe.word.load(Ordering::Acquire),DONE);
    }
    #[cfg(windows)]
    #[test]
    fn timeout_is_not_permission_to_accept_busy_data() {
        let stripe = Stripe::new();stripe.word.store(1, Ordering::Relaxed);
        stripe.wait_equal(1, 1);
        assert_eq!(stripe.word.load(Ordering::Acquire),1);
        assert_eq!(stripe.waiters.load(Ordering::SeqCst),0);
    }
    #[cfg(windows)]
    #[test]
    fn concurrent_records_keep_the_original_sequence_protocol() {
        use std::sync::Arc;
        struct Record { stripe: Stripe, words: [AtomicU32; 4] }
        let record=Arc::new(Record {stripe:Stripe::new(),words:std::array::from_fn(|_|AtomicU32::new(0))});
        let mut readers=Vec::new();
        for _ in 0..4 {
            let r=record.clone();readers.push(std::thread::spawn(move || {
                for _ in 0..2000 {
                    loop {
                        let before=r.stripe.word.load(Ordering::Acquire);
                        if before.is_multiple_of(DONE) {
                            let data=r.words.each_ref().map(|w|w.load(Ordering::Relaxed));
                            std::sync::atomic::fence(Ordering::Acquire);
                            if r.stripe.word.load(Ordering::Relaxed)==before { assert!(data.iter().all(|v|*v==data[0]));break; }
                        }
                        let now=r.stripe.word.load(Ordering::Acquire);
                        if !now.is_multiple_of(DONE) {r.stripe.wait_equal(now,1);}
                    }
                }
            }));
        }
        for generation in 1..=2000 {
            record.stripe.word.fetch_add(1,Ordering::Relaxed);
            std::sync::atomic::fence(Ordering::Release);
            for w in &record.words {w.store(generation,Ordering::Relaxed);}
            let before=record.stripe.word.fetch_add(DONE-1,Ordering::Release);
            record.stripe.published_with(Mode::Address,before.wrapping_add(DONE-1),DONE);
        }
        for reader in readers {reader.join().unwrap();}
        assert_eq!(record.stripe.waiters.load(Ordering::SeqCst),0);
    }
}
