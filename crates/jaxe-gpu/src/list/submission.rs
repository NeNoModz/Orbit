//! A list owns consecutive slots in its submission. Replays reference the
//! same slots, so uploads and draw state remain owned by the last part.
use std::ops::Range;

pub(super) type Groups<W, T> = Vec<(Vec<W>, Vec<T>, Vec<usize>)>;

pub(super) type Saved = Option<(usize, Range<usize>)>;

/// Only the final order vector travels with the submitted work. The lookup
/// lives through one detach call, spilling to the heap after eight lists.
#[derive(Default)]
pub(super) struct Order<K> {
    seen: smallvec::SmallVec<[(K, Range<usize>); 8]>,
    pub(super) indices: Vec<usize>,
}

impl<K: Eq> Order<K> {
    pub(super) fn repeat(&mut self, key: K) -> bool {
        if let Some((_, slots)) = self.seen.iter().find(|(k, _)| *k == key) {
            self.indices.extend(slots.clone());
            true
        } else {
            false
        }
    }

    pub(super) fn record(&mut self, key: K, slots: Range<usize>) {
        self.indices.extend(slots.clone());
        self.seen.push((key, slots));
    }
}

/// A change of group means this list crossed a wait, even if the wait
/// was on its very first part. It cannot be replayed in that case.
pub(super) struct Start {
    group: usize,
    offset: usize,
}

impl Start {
    pub(super) fn at<W, T>(groups: &Groups<W, T>) -> Self {
        Self {
            group: groups.len() - 1,
            offset: groups.last().unwrap().1.len(),
        }
    }

    pub(super) fn finish<W, T>(self, groups: &Groups<W, T>) -> Saved {
        (self.group + 1 == groups.len())
            .then(|| (self.group, self.offset..groups[self.group].1.len()))
    }
}

pub(super) fn replay<W, T>(groups: &mut Groups<W, T>, saved: &Saved) -> bool {
    if let Some((entry, slots)) = saved
        && entry + 1 == groups.len()
    {
        groups[*entry].2.extend(slots.clone());
        true
    } else {
        false
    }
}

#[inline]
pub(super) fn push<W, T>(groups: &mut Groups<W, T>, waits: Vec<W>, part: T) {
    if !waits.is_empty() {
        groups.push((waits, Vec::new(), Vec::new()));
    }
    let (_, taken, order) = groups.last_mut().unwrap();
    order.push(taken.len());
    taken.push(part);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aurora_submission_repeats_ranges_across_inline_boundary() {
        for count in [0, 1, 8, 9, 64, 256] {
            let mut order = Order::default();
            let mut expected = Vec::new();
            let mut next = 0;
            let mut reference = Vec::new();
            for key in 0..count {
                assert!(!order.repeat(key));
                let mut parts = Vec::new();
                for _ in 0..=key % 5 {
                    parts.push(next);
                    next += 1;
                }
                order.record(key, parts[0]..next);
                expected.extend_from_slice(&parts);
                reference.push(parts);
            }
            assert_eq!(order.seen.spilled(), count > 8);
            for key in (0..count).rev().chain(0..count) {
                assert!(order.repeat(key));
                expected.extend_from_slice(&reference[key]);
            }
            assert_eq!(order.indices, expected);
        }
    }

    // Independent model of the old per-list index vectors. List ids may
    // repeat within a group and after a later list has introduced waits.
    #[test]
    fn aurora_submission_groups_match_explicit_indices() {
        for mask in 0u32..512 {
            let mut old: Groups<usize, usize> = vec![Default::default()];
            let mut new = old.clone();
            let mut saved = Vec::new();
            let mut reference = Vec::new();
            for id in 0..3 {
                let start = Start::at(&new);
                let mut indices = Vec::new();
                let mut single = true;
                for part in id * 3..id * 3 + 3 {
                    let waits = if mask & (1 << part) != 0 {
                        vec![part, part + 10]
                    } else {
                        vec![]
                    };
                    if !waits.is_empty() {
                        single = false;
                        old.push((waits.clone(), vec![], vec![]));
                    }
                    let (_, taken, order) = old.last_mut().unwrap();
                    indices.push(taken.len());
                    order.push(taken.len());
                    taken.push(part);
                    push(&mut new, waits, part);
                }
                reference.push((single, old.len(), indices));
                saved.push(start.finish(&new));
                for (slot, (single, count, places)) in saved.iter().zip(&reference).rev() {
                    let allowed = *single && *count == old.len();
                    if allowed {
                        old.last_mut().unwrap().2.extend_from_slice(places);
                    }
                    assert_eq!(replay(&mut new, slot), allowed);
                }
                assert_eq!(new, old, "wait mask {mask}, list {id}");
            }
        }
    }
}
