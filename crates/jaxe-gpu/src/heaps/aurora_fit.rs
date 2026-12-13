//! Preserve fullest-heap, first-fit placement. Skip range trees whose
//! total free bytes cannot fit the request or beat the first winner.
use std::collections::BTreeMap;

pub(super) fn choose<'a>(
    heaps: impl Iterator<Item = (usize, u64, &'a BTreeMap<u64, u64>)>,
    len: u64,
) -> Option<(usize, u64, u64)> {
    let mut best = None;
    let mut limit = u64::MAX;
    for (index, free, ranges) in heaps {
        if free < len || free >= limit {
            continue;
        }
        if let Some((&at, &size)) = ranges.iter().find(|&(_, &size)| size >= len) {
            best = Some((index, at, size));
            if free == len {
                break;
            }
            limit = free;
        }
    }
    best
}

#[test]
fn aurora_matches_full_scan() {
    let mut seed = 811u32;
    for _ in 0..256 {
        let heaps: Vec<BTreeMap<u64, u64>> = (0..20)
            .map(|_| {
                (0..8)
                    .filter_map(|i| {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        let n = u64::from(seed >> 28);
                        (n != 0).then_some((i * 16, n))
                    })
                    .collect()
            })
            .collect();
        for len in 1..=17 {
            let iter = || heaps.iter().enumerate().map(|(i, h)| (i, h.values().sum::<u64>(), h));
            let reference = iter()
                .filter_map(|(i, free, h)| {
                    let (&at, &n) = h.iter().find(|&(_, &n)| n >= len)?;
                    Some((free, (i, at, n)))
                })
                .min_by_key(|e| e.0)
                .map(|e| e.1);
            assert_eq!(choose(iter(), len), reference);
        }
    }
}

#[test]
fn aurora_stops_at_first_exact_fit() {
    let h = BTreeMap::from([(0, 8)]);
    let mut heaps = (0..12).map(|i| (i, 8, &h));
    assert_eq!(choose(&mut heaps, 8), Some((0, 0, 8)));
    assert_eq!(heaps.count(), 11);
}
