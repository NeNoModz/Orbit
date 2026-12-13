//! Compute only the part of the minute used by visible HUD rows.
use std::collections::VecDeque;

pub(super) fn measure(
    minute: &VecDeque<f32>,
    lows: bool,
    stutter: bool,
) -> (Vec<f32>, Option<(usize, f32)>) {
    if !lows && !stutter {
        return (Vec::new(), None);
    }
    let n = minute.len();
    let mut times: Vec<_> = minute.iter().copied().collect();
    let result = if stutter && n > 0 {
        let median = *times.select_nth_unstable_by(n / 2, f32::total_cmp).1;
        let over = (2.0 * median).max(median + 4.0);
        let count = times.iter().filter(|&&ms| ms > over).count();
        Some((count, count as f32 * 100.0 / n as f32))
    } else {
        None
    };
    // Preserve the old descending summation order for both low metrics.
    if lows && n > 0 {
        let k = (n as f32 * 0.01).ceil() as usize;
        times.select_nth_unstable_by(k - 1, |a, b| b.total_cmp(a));
        times[..k].sort_unstable_by(|a, b| b.total_cmp(a));
    }
    (times, result)
}

#[test]
fn aurora_hud_matches_full_sorts() {
    for n in [100, 101, 999, 1000, 1001, 3600, 11280] {
        for step in [0, 1, 47] {
            let minute: VecDeque<f32> = (0..n).map(|i| {
                if i % 97 == 0 { 120.0 } else { ((i * step) % 71) as f32 + 0.5 }
            }).collect();
            let mut sorted: Vec<_> = minute.iter().copied().collect();
            sorted.sort_by(f32::total_cmp);
            let median = sorted[n / 2];
            let count = minute.iter().filter(|&&ms| ms > (2.0 * median).max(median + 4.0)).count();
            sorted.reverse();
            for (lows, stutter) in [(true, true), (true, false), (false, true), (false, false)] {
                let (v, result) = measure(&minute, lows, stutter);
                assert_eq!(result, stutter.then_some((count, count as f32 * 100.0 / n as f32)));
                if lows {
                    let k = (n as f32 * 0.01).ceil() as usize;
                    assert_eq!(&v[..k], &sorted[..k]);
                } else if !stutter {
                    assert!(v.is_empty());
                }
            }
        }
    }
}
