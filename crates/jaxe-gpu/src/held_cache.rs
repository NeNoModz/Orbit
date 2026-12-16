//! Recent retained-resource identities. Ownership stays in Deferred::copies_held.
//! Publication and clear happen under the same original deferred mutex. A hit
//! is only valid within the original command-list recording lifetime.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub(crate) struct HeldCache {
    slots: Slots,
}
enum Slots {
    Legacy([AtomicUsize; 8]),
    Wide(Box<[AtomicUsize; 128]>),
}
impl HeldCache {
    pub(crate) fn new(wide: bool) -> Self {
        Self { slots: if wide {
            Slots::Wide(Box::new([const { AtomicUsize::new(0) }; 128]))
        } else { Slots::Legacy([const { AtomicUsize::new(0) }; 8]) } }
    }
    fn slots(&self) -> &[AtomicUsize] {
        match &self.slots { Slots::Legacy(s) => s, Slots::Wide(s) => &s[..] }
    }
    fn wide(&self) -> bool { matches!(&self.slots, Slots::Wide(_)) }
    fn index(&self, key: usize) -> usize {
        if self.wide() { ((key >> 6) % 64) * 2 } else { (key >> 6) % 8 }
    }
    pub(crate) fn contains(&self, key: usize) -> bool {
        if key == 0 { return false; }
        let i = self.index(key);
        self.slots()[i].load(Relaxed) == key
            || (self.wide() && self.slots()[i + 1].load(Relaxed) == key)
    }
    /// Caller has already retained key, and holds the deferred mutex.
    pub(crate) fn retained(&self, key: usize) {
        debug_assert_ne!(key, 0);
        let i = self.index(key);
        if self.wide() {
            let previous = self.slots()[i].load(Relaxed);
            self.slots()[i].store(key, Relaxed);
            if previous != key { self.slots()[i + 1].store(previous, Relaxed); }
        } else {
            self.slots()[i].store(key, Relaxed);
        }
    }
    /// Only after recording retirement, under the original deferred mutex.
    pub(crate) fn clear(&self) {
        for slot in self.slots() { slot.store(0, Relaxed); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn zero_is_never_a_hit() {
        for wide in [false, true] { assert!(!HeldCache::new(wide).contains(0)); }
    }
    #[test]
    fn colliding_pair_survives_in_wide_mode() {
        let a = 64; let b = a + 64 * 64;
        let wide = HeldCache::new(true);
        wide.retained(a); wide.retained(b);
        assert!(wide.contains(a) && wide.contains(b));
        let old = HeldCache::new(false);
        old.retained(a); old.retained(b);
        assert!(!old.contains(a) && old.contains(b));
    }
    #[test]
    fn clear_removes_every_identity_and_allows_reuse() {
        for wide in [false, true] {
            let cache = HeldCache::new(wide);
            for key in (64..=16384).step_by(64) { cache.retained(key); }
            cache.clear();
            for key in (64..=16384).step_by(64) { assert!(!cache.contains(key)); }
            cache.retained(64); assert!(cache.contains(64));
        }
    }
    #[test]
    fn hits_always_have_an_owner_across_collisions_and_resets() {
        for wide in [false, true] {
            let cache = HeldCache::new(wide); let mut held = HashSet::new();
            let mut seed = 1729u64;
            for n in 0..20000 {
                if n % 997 == 0 { held.clear(); cache.clear(); }
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                let key = (((seed >> 32) as usize % 256) + 1) * 64;
                if cache.contains(key) { assert!(held.contains(&key)); }
                else { held.insert(key); cache.retained(key); }
            }
        }
    }
}

#[cfg(test)]
mod ownership_tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::collections::HashMap;
    #[test]
    fn concurrent_first_holds_are_unique_and_retirement_releases_arcs() {
        for wide in [false, true] {
            let cache = HeldCache::new(wide);
            let owners = Mutex::new(HashMap::<usize, Arc<usize>>::new());
            let firsts = AtomicUsize::new(0);
            let objects: Vec<_> = (0..128).map(Arc::new).collect();
            std::thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| {
                        for _ in 0..20 {
                            for object in &objects {
                                let key = Arc::as_ptr(object) as usize;
                                if !cache.contains(key) {
                                    let mut held = owners.lock().unwrap();
                                    if let std::collections::hash_map::Entry::Vacant(e) = held.entry(key) {
                                        e.insert(object.clone()); firsts.fetch_add(1, Relaxed);
                                    }
                                    cache.retained(key);
                                }
                            }
                        }
                    });
                }
            });
            assert_eq!(firsts.load(Relaxed), objects.len());
            for object in &objects { assert_eq!(Arc::strong_count(object), 2); }
            let mut held = owners.lock().unwrap();
            held.clear(); cache.clear();
            for object in &objects {
                assert_eq!(Arc::strong_count(object), 1);
                assert!(!cache.contains(Arc::as_ptr(object) as usize));
            }
        }
    }
}
