//! Completion-stamped ownership, independent of the graphics API.
//! Callers drop drained objects after releasing their queue lock.

const IDLE_CAPACITY: usize = 4096;

pub(crate) struct RetireQueue<T> {
    entries: Vec<(u64, T)>,
}

impl<T> RetireQueue<T> {
    pub(crate) const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, stamp: u64, object: T) {
        self.entries.push((stamp, object));
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Concurrent producers can sample stamps before obtaining the lock,
    /// so entries need not be sorted. Extract every completed entry while
    /// preserving the order of both the extracted and surviving objects.
    pub(crate) fn take_ready(&mut self, finished: u64) -> impl Iterator<Item = T> + '_ {
        self.entries
            .extract_if(.., move |(stamp, _)| *stamp <= finished)
            .map(|(_, object)| object)
    }

    /// Reuse ordinary queue storage, but do not pin an exceptional burst's
    /// allocation forever after its last object has completed.
    pub(crate) fn trim_idle(&mut self) {
        if self.entries.is_empty() && self.entries.capacity() > IDLE_CAPACITY {
            self.entries = Vec::new();
        }
    }
}

#[cfg(test)]
mod aurora_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn unsorted_stamps_and_repeated_thresholds_match_partition_reference() {
        let mut seed = 0x7800abcdu32;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed
        };
        let mut queue = RetireQueue::new();
        let mut reference = Vec::new();
        for id in 0..20_000 {
            let stamp = u64::from(next() % 1000);
            queue.push(stamp, id);
            reference.push((stamp, id));
            if id % 7 == 0 {
                let finished = u64::from(next() % 1000);
                let (done, keep): (Vec<_>, Vec<_>) =
                    reference.into_iter().partition(|(s, _)| *s <= finished);
                reference = keep;
                assert_eq!(
                    queue.take_ready(finished).collect::<Vec<_>>(),
                    done.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
                );
                assert_eq!(queue.len(), reference.len());
            }
        }
        assert_eq!(
            queue.take_ready(u64::MAX).collect::<Vec<_>>(),
            reference.into_iter().map(|(_, id)| id).collect::<Vec<_>>()
        );
        assert!(queue.is_empty());
    }

    #[test]
    fn no_ready_objects_preserves_storage_and_partial_drains_are_conservative() {
        let mut queue = RetireQueue::new();
        for id in 0..100 {
            queue.push(id, id);
        }
        let pointer = queue.entries.as_ptr();
        let capacity = queue.entries.capacity();
        assert_eq!(queue.take_ready(0).collect::<Vec<_>>(), [0]);
        assert_eq!(queue.entries.as_ptr(), pointer);
        assert_eq!(queue.entries.capacity(), capacity);
        assert_eq!(queue.take_ready(0).count(), 0);
        assert_eq!(queue.take_ready(99).next(), Some(1));
        assert_eq!(queue.len(), 98);
        assert_eq!(
            queue.take_ready(99).collect::<Vec<_>>(),
            (2..100).collect::<Vec<_>>()
        );
    }

    #[test]
    fn objects_are_owned_until_completion_and_can_drop_outside_the_lock() {
        struct Object(usize, Arc<Mutex<Vec<usize>>>);
        impl Drop for Object {
            fn drop(&mut self) {
                self.1.lock().unwrap().push(self.0);
            }
        }
        let dropped = Arc::new(Mutex::new(Vec::new()));
        let queue = Mutex::new(RetireQueue::new());
        {
            let mut q = queue.lock().unwrap();
            q.push(10, Object(1, dropped.clone()));
            q.push(20, Object(2, dropped.clone()));
            assert_eq!(q.take_ready(9).count(), 0);
        }
        let ready: Vec<_> = queue.lock().unwrap().take_ready(10).collect();
        assert!(dropped.lock().unwrap().is_empty());
        assert!(queue.try_lock().is_ok());
        drop(ready);
        assert_eq!(*dropped.lock().unwrap(), [1]);
        assert_eq!(queue.lock().unwrap().len(), 1);
        let ready: Vec<_> = queue.lock().unwrap().take_ready(20).collect();
        drop(ready);
        assert_eq!(*dropped.lock().unwrap(), [1, 2]);
    }

    #[test]
    fn idle_capacity_is_reused_or_released_after_large_bursts() {
        let mut queue = RetireQueue::new();
        for id in 0..16 {
            queue.push(1, id);
        }
        let capacity = queue.entries.capacity();
        assert_eq!(queue.take_ready(1).count(), 16);
        queue.trim_idle();
        assert_eq!(queue.entries.capacity(), capacity);
        for id in 0..IDLE_CAPACITY + 1 {
            queue.push(2, id);
        }
        queue.trim_idle();
        assert_eq!(queue.len(), IDLE_CAPACITY + 1);
        assert_eq!(queue.take_ready(2).count(), IDLE_CAPACITY + 1);
        queue.trim_idle();
        assert_eq!(queue.entries.capacity(), 0);
    }

    #[test]
    fn resource_batches_keep_every_member_until_the_shared_completion_stamp() {
        struct Object(Arc<std::sync::atomic::AtomicUsize>);
        impl Drop for Object {
            fn drop(&mut self) {
                self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }
        let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut queue = RetireQueue::new();
        queue.push(
            42,
            (0..100).map(|_| Object(drops.clone())).collect::<Vec<_>>(),
        );
        assert_eq!(queue.take_ready(41).count(), 0);
        assert_eq!(drops.load(std::sync::atomic::Ordering::Relaxed), 0);
        let ready: Vec<_> = queue.take_ready(42).collect();
        assert_eq!(drops.load(std::sync::atomic::Ordering::Relaxed), 0);
        drop(ready);
        assert_eq!(drops.load(std::sync::atomic::Ordering::Relaxed), 100);
    }
}
