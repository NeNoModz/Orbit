//! Private storage for the existing held-submission protocol. No lock, fence
//! or readiness logic lives here. Selection is fixed at queue creation.
use std::collections::VecDeque;

pub(super) enum Line<T> {
    Legacy(Vec<T>),
    Ring(VecDeque<T>),
}

impl<T> Line<T> {
    pub(super) fn new(enabled: bool) -> Self {
        if enabled {
            Self::Ring(VecDeque::new())
        } else {
            Self::Legacy(Vec::new())
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        match self {
            Self::Legacy(q) => q.is_empty(),
            Self::Ring(q) => q.is_empty(),
        }
    }

    pub(super) fn first(&self) -> Option<&T> {
        match self {
            Self::Legacy(q) => q.first(),
            Self::Ring(q) => q.front(),
        }
    }

    pub(super) fn extend(&mut self, values: impl Iterator<Item = T>) {
        match self {
            Self::Legacy(q) => q.extend(values),
            Self::Ring(q) => q.extend(values),
        }
    }

    pub(super) fn push(&mut self, value: T) {
        match self {
            Self::Legacy(q) => q.push(value),
            Self::Ring(q) => q.push_back(value),
        }
    }

    /// The caller already matched a nonempty front and holds the queue lock.
    pub(super) fn take_front(&mut self) -> T {
        match self {
            Self::Legacy(q) => q.remove(0),
            Self::Ring(q) => q.pop_front().expect("front inspected under lock"),
        }
    }

    /// Both segments are in FIFO order. Never linearize a wrapped ring just
    /// to report a stall or to propagate a memory wait to the next run.
    pub(super) fn iter(&self) -> impl Iterator<Item = &T> {
        let (head, tail) = match self {
            Self::Legacy(q) => (q.as_slice(), &[][..]),
            Self::Ring(q) => q.as_slices(),
        };
        head.iter().chain(tail)
    }

    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        let (head, tail) = match self {
            Self::Legacy(q) => (q.as_mut_slice(), &mut [][..]),
            Self::Ring(q) => q.as_mut_slices(),
        };
        head.iter_mut().chain(tail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Item {
        Wait(u64),
        Value([u64; 2]),
        Run(u64, [u64; 2]),
        Signal(u64),
    }
    use Item::*;

    fn advance(q: &mut Line<Item>, reached: u64, all: bool) -> Vec<Item> {
        let mut out = Vec::new();
        while let Some(front) = q.first() {
            if !all && matches!(front, Wait(n) if *n > reached) {
                break;
            }
            let item = q.take_front();
            if let Value(after) = item
                && let Some(Run(_, behind)) = q.iter_mut().find(|x| matches!(x, Run(..)))
            {
                for (old, stamp) in behind.iter_mut().zip(after) {
                    *old = (*old).max(stamp);
                }
            }
            out.push(item);
        }
        out
    }

    #[test]
    fn orbit_live_wrap_keeps_first_run_and_both_producer_stamps() {
        let mut q = Line::Ring(VecDeque::with_capacity(8));
        q.extend((0..6).map(Signal));
        q.push(Wait(1));
        q.push(Value([4, 9]));
        assert_eq!(
            advance(&mut q, 0, false),
            (0..6).map(Signal).collect::<Vec<_>>()
        );
        q.extend(
            [
                Value([7, 2]),
                Signal(6),
                Run(3, [0, 0]),
                Wait(8),
                Run(3, [0, 0]),
            ]
            .into_iter(),
        );
        assert!(matches!(&q, Line::Ring(d) if !d.as_slices().1.is_empty()));
        assert_eq!(
            advance(&mut q, 1, false),
            [
                Wait(1),
                Value([4, 9]),
                Value([7, 2]),
                Signal(6),
                Run(3, [7, 9]),
            ]
        );
        assert_eq!(q.first(), Some(&Wait(8)));
        assert_eq!(advance(&mut q, 1, true), [Wait(8), Run(3, [0, 0])]);
        assert!(q.is_empty());
    }

    #[test]
    fn orbit_live_partial_drains_match_legacy_across_growth_and_reuse() {
        let mut legacy = Line::new(false);
        let mut ring = Line::new(true);
        let mut seed = 123_u64;
        for batch in 0..2_000 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let count = seed % 17;
            for q in [&mut legacy, &mut ring] {
                q.push(Wait(batch + (seed >> 56)));
                q.extend((0..count).map(|i| Value([seed >> i, i])));
                q.push(Run(batch % 5, [0, 0]));
                q.push(Signal(batch));
            }
            let all = batch % 41 == 0;
            assert_eq!(
                advance(&mut ring, batch, all),
                advance(&mut legacy, batch, all)
            );
            assert_eq!(ring.first(), legacy.first());
            assert!(ring.iter().eq(legacy.iter()));
        }
        assert_eq!(advance(&mut ring, 0, true), advance(&mut legacy, 0, true));
    }

    #[test]
    fn orbit_live_no_early_drop_or_extra_clone() {
        for enabled in [false, true] {
            let mut q = Line::new(enabled);
            let leases: Vec<_> = (0..100).map(Arc::new).collect();
            q.extend(leases.iter().cloned());
            for lease in &leases {
                assert_eq!(Arc::strong_count(lease), 2);
                let held = q.take_front();
                assert!(Arc::ptr_eq(lease, &held));
                assert_eq!(Arc::strong_count(lease), 2);
                drop(held);
                assert_eq!(Arc::strong_count(lease), 1);
            }
            assert!(q.is_empty());
        }
    }
}
