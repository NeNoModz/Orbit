//! Per-slot descriptor record locks. A slot's record writer and maker must
//! acquire the same lock; unrelated slots need not serialize. No GPU ordering
//! or descriptor lifetime is changed here.
use std::ops::{Index, IndexMut};
use std::sync::{LockResult, Mutex, MutexGuard, PoisonError, TryLockError, TryLockResult};

pub(super) struct Records {
    parts: Box<[Mutex<Vec<u64>>]>,
    count: usize,
}

#[derive(Debug)]
pub(super) struct Guard<'a> {
    values: MutexGuard<'a, Vec<u64>>,
    part: usize,
    parts: usize,
    count: usize,
}

impl Records {
    pub(super) fn new(count: usize, parts: usize) -> Self {
        let parts = parts.max(1).min(count.max(1));
        Self {
            parts: (0..parts).map(|_| Mutex::new(vec![0; count.div_ceil(parts)])).collect(),
            count,
        }
    }

    fn guard<'a>(&'a self, index: usize, values: MutexGuard<'a, Vec<u64>>) -> Guard<'a> {
        Guard { values, part: index % self.parts.len(), parts: self.parts.len(), count: self.count }
    }

    pub(super) fn lock(&self, index: usize) -> LockResult<Guard<'_>> {
        match self.parts[index % self.parts.len()].lock() {
            Ok(values) => Ok(self.guard(index, values)),
            Err(error) => Err(PoisonError::new(self.guard(index, error.into_inner()))),
        }
    }

    pub(super) fn try_lock(&self, index: usize) -> TryLockResult<Guard<'_>> {
        match self.parts[index % self.parts.len()].try_lock() {
            Ok(values) => Ok(self.guard(index, values)),
            Err(TryLockError::Poisoned(error)) => Err(TryLockError::Poisoned(
                PoisonError::new(self.guard(index, error.into_inner())))),
            Err(TryLockError::WouldBlock) => Err(TryLockError::WouldBlock),
        }
    }
}

impl Guard<'_> {
    fn at(&self, index: usize) -> Option<usize> {
        (index < self.count && index % self.parts == self.part).then_some(index / self.parts)
    }

    pub(super) fn get(&self, index: usize) -> Option<&u64> {
        self.values.get(self.at(index)?)
    }

    pub(super) fn get_mut(&mut self, index: usize) -> Option<&mut u64> {
        let at = self.at(index)?;
        self.values.get_mut(at)
    }
}

impl Index<usize> for Guard<'_> {
    type Output = u64;
    fn index(&self, index: usize) -> &u64 {
        self.get(index).expect("descriptor record outside locked partition")
    }
}

impl IndexMut<usize> for Guard<'_> {
    fn index_mut(&mut self, index: usize) -> &mut u64 {
        self.get_mut(index).expect("descriptor record outside locked partition")
    }
}

#[cfg(test)]
mod aurora {
    use super::*;
    use std::sync::{Arc, Barrier};

    #[test]
    fn global_indices_and_bounds_match_single_lock_storage() {
        for count in [0, 1, 17, 511, 512, 513, 2049] {
            for parts in [1, 512] {
                let records = Records::new(count, parts);
                for i in 0..count { records.lock(i).unwrap()[i] = i as u64 + 1; }
                for i in 0..count { assert_eq!(records.lock(i).unwrap()[i], i as u64 + 1); }
                assert_eq!(records.lock(count).unwrap().get(count), None);
            }
        }
    }

    #[test]
    fn unrelated_slots_progress_while_same_partition_stays_exclusive() {
        let records = Arc::new(Records::new(1024, 512));
        let held = records.lock(7).unwrap();
        let other = records.clone();
        std::thread::spawn(move || {
            assert!(matches!(other.try_lock(7), Err(TryLockError::WouldBlock)));
            assert!(matches!(other.try_lock(519), Err(TryLockError::WouldBlock)));
            other.lock(8).unwrap()[8] = 42;
        }).join().unwrap();
        assert_eq!(held.get(8), None);
        drop(held);
        assert_eq!(records.lock(8).unwrap()[8], 42);
    }

    #[test]
    fn same_slot_updates_are_not_lost_under_contention() {
        for parts in [1, 512] {
            let records = Arc::new(Records::new(1024, parts));
            let start = Arc::new(Barrier::new(8));
            std::thread::scope(|s| {
                for _ in 0..8 {
                    let records = records.clone(); let start = start.clone();
                    s.spawn(move || {
                        start.wait();
                        for _ in 0..2000 { records.lock(513).unwrap()[513] += 1; }
                    });
                }
            });
            assert_eq!(records.lock(513).unwrap()[513], 16000);
        }
    }

    #[test]
    fn poisoned_partition_recovery_keeps_its_record() {
        let records = Arc::new(Records::new(1024, 512));
        let other = records.clone();
        let _ = std::thread::spawn(move || {
            let mut held = other.lock(11).unwrap(); held[11] = 77; panic!("poison fixture");
        }).join();
        let held = records.lock(11).unwrap_or_else(|e| e.into_inner());
        assert_eq!(held[11], 77);
        assert!(records.try_lock(12).is_ok());
    }
}
