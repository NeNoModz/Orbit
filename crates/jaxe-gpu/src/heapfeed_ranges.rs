//! Ordered CPU-owned spans of a direct-feed write.

pub(crate) fn outside(
    from: usize,
    to: usize,
    skip: &[(usize, usize)],
) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut at = from;
    skip.iter()
        .copied()
        .filter(move |&(a, b)| a < to && b > from)
        .chain(std::iter::once((to, to)))
        .filter_map(move |(a, b)| {
            let gap = (at < a).then_some((at, a));
            at = at.max(b);
            gap
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    // The pre-prototype implementation, kept as an independent oracle.
    fn original(from: usize, to: usize, skip: &[(usize, usize)]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut at = from;
        for &(a, b) in skip.iter().filter(|&&(a, b)| a < to && b > from) {
            if a > at {
                out.push((at, a));
            }
            at = at.max(b);
        }
        if at < to {
            out.push((at, to));
        }
        out
    }

    #[test]
    fn exhaustive_small_domain() {
        for mask in 0u32..256 {
            // Keep adjacent intervals separate to exercise touching boundaries.
            let skip: Vec<_> = (0..8).filter(|&i| mask & (1 << i) != 0).map(|i| (i, i + 1)).collect();
            for from in 0..=9 {
                for to in from..=9 {
                    let actual: Vec<_> = outside(from, to, &skip).collect();
                    assert_eq!(actual, original(from, to, &skip));
                    let bytes: Vec<_> = actual.into_iter().flat_map(|(a, b)| a..b).collect();
                    let expected: Vec<_> = (from..to)
                        .filter(|&i| !skip.iter().any(|&(a, b)| a <= i && i < b))
                        .collect();
                    assert_eq!(bytes, expected);
                }
            }
        }
    }

    #[test]
    fn clips_both_ends_and_handles_max_address() {
        let m = usize::MAX;
        for skip in [&[(0, 3), (6, 8), (9, m)][..], &[(0, m)][..], &[][..]] {
            for (from, to) in [(2, 7), (0, m), (m - 1, m), (m, m)] {
                assert!(outside(from, to, skip).eq(original(from, to, skip)));
            }
        }
    }
}
