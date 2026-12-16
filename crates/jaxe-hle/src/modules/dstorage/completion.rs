//! Completion notifications can be omitted when nobody waits. Every wait and
//! notification uses the SAME scheduler mutex. Registration occurs before the
//! Condvar atomically releases it; deregistration follows reacquisition. Thus a
//! completion cannot observe zero between the predicate check and sleeping.
//! Adapted idea: ByBogdy/victory-bogdy v2.4.0 c04aca8 (GPL-3.0), dstorage.rs.
use std::sync::{Condvar, LockResult, MutexGuard};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub(super) struct Completion {
    wake: Condvar,
    waiters: AtomicUsize,
    selective: bool,
}

impl Completion {
    pub(super) fn new(selective: bool) -> Self {
        Self { wake: Condvar::new(), waiters: AtomicUsize::new(0), selective }
    }

    pub(super) fn wait<'a, T>(&self, guard: MutexGuard<'a, T>) -> LockResult<MutexGuard<'a, T>> {
        if self.selective { self.waiters.fetch_add(1, Relaxed); }
        let result = self.wake.wait(guard);
        // Both Ok and PoisonError carry the reacquired guard.
        if self.selective { self.waiters.fetch_sub(1, Relaxed); }
        result
    }

    /// The guard documents/enforces that callers still hold the predicate lock.
    /// It must be the very mutex passed to wait, as required by Condvar itself.
    pub(super) fn notify_all<T>(&self, _guard: &MutexGuard<'_, T>) -> bool {
        if self.selective && self.waiters.load(Relaxed) == 0 { return false; }
        self.wake.notify_all();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    #[test]
    fn completion_skips_only_when_tracking_is_on_and_nobody_waits() {
        let mutex = Mutex::new(false);
        let guard = mutex.lock().unwrap();
        assert!(!Completion::new(true).notify_all(&guard));
        assert!(Completion::new(false).notify_all(&guard));
    }

    #[test]
    fn completion_registration_and_repeated_waits_do_not_miss_progress() {
        for selective in [false, true] {
            let pair = Arc::new((Mutex::new(0usize), Completion::new(selective)));
            let (tx, rx) = mpsc::channel();
            let child = pair.clone();
            let thread = std::thread::spawn(move || {
                let (mutex, done) = &*child;
                let mut guard = mutex.lock().unwrap();
                for target in 1..=128 {
                    // Sends under the predicate mutex. Parent cannot acquire it
                    // until registration and Condvar's atomic unlock occur.
                    tx.send(target).unwrap();
                    while *guard < target { guard = done.wait(guard).unwrap(); }
                }
            });
            for expected in 1..=128 {
                assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap(), expected);
                let (mutex, done) = &*pair;
                let mut guard = mutex.lock().unwrap();
                *guard = expected;
                assert!(done.notify_all(&guard));
            }
            thread.join().unwrap();
            assert_eq!(pair.1.waiters.load(Relaxed), 0);
        }
    }

    #[test]
    fn completion_multiple_waiters_recheck_after_spurious_notification() {
        let pair = Arc::new((Mutex::new(false), Completion::new(true)));
        let (tx, rx) = mpsc::channel();
        let threads: Vec<_> = (0..4).map(|_| {
            let child = pair.clone(); let tx = tx.clone();
            std::thread::spawn(move || {
                let (mutex, done) = &*child;
                let mut guard = mutex.lock().unwrap();
                while !*guard {
                    tx.send(()).unwrap();
                    guard = done.wait(guard).unwrap();
                }
            })
        }).collect();
        for _ in 0..4 { rx.recv_timeout(Duration::from_secs(10)).unwrap(); }
        let (mutex, done) = &*pair;
        let guard = mutex.lock().unwrap();
        assert_eq!(done.waiters.load(Relaxed), 4);
        // Allow all four to wake, recheck false and register again.
        assert!(done.notify_all(&guard));
        drop(guard);
        for _ in 0..4 { rx.recv_timeout(Duration::from_secs(10)).unwrap(); }
        let mut guard = mutex.lock().unwrap();
        assert_eq!(done.waiters.load(Relaxed), 4);
        *guard = true;
        assert!(done.notify_all(&guard));
        drop(guard);
        for thread in threads { thread.join().unwrap(); }
        assert_eq!(done.waiters.load(Relaxed), 0);
    }
}
