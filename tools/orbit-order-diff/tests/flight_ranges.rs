//! Synthetic, not a title recording. Link the actual pure in-place folds.
#[path = "../../../crates/jaxe-gpu/src/host/orbit_live_ranges.rs"]
mod orbit_live_ranges;

use orbit_order_diff::{Difference, compare};
use std::fmt::Write as _;

type Write = (usize, usize, usize);

#[derive(Default, Debug, PartialEq)]
struct Line {
    written: Vec<(usize, usize)>,
    owners: Vec<Write>,
}

impl Line {
    fn append(&mut self, batch: &[Write], orbit: bool) {
        for &(owner, a, b) in batch {
            if a < b {
                self.written.push((a, b));
                self.owners.push((owner, a, b));
            }
        }
        self.written.sort_unstable();
        self.owners.sort_unstable();
        // Reference folds from ac35c02 host.rs:5995-6025.
        if !orbit || !orbit_live_ranges::written(&mut self.written) {
            let mut out: Vec<(usize, usize)> = Vec::with_capacity(self.written.len());
            for &(a, b) in &self.written {
                match out.last_mut() {
                    Some(last) if a <= last.1 => last.1 = last.1.max(b),
                    _ => out.push((a, b)),
                }
            }
            self.written = out;
        }
        if !orbit || !orbit_live_ranges::owned(&mut self.owners) {
            let mut out: Vec<Write> = Vec::with_capacity(self.owners.len());
            for &(owner, a, b) in &self.owners {
                match out.last_mut() {
                    Some(last) if owner == last.0 && a <= last.2 => last.2 = last.2.max(b),
                    _ => out.push((owner, a, b)),
                }
            }
            self.owners = out;
        }
    }

    fn touches(&self, from: usize, to: usize) -> bool {
        let index = self.written.partition_point(|r| r.1 <= from);
        from < to && self.written.get(index).is_some_and(|r| r.0 < to)
    }

    fn other(&self, copy: usize, from: usize, to: usize) -> bool {
        self.touches(from, to)
            && self
                .owners
                .iter()
                .any(|&(id, a, b)| id != copy && a < to && b > from)
    }
}

#[test]
fn compare_accumulated_and_rebuilt_snapshots() {
    let mut seed = 0xacc0_5eed_u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize
    };
    let (mut a, mut b) = (Line::default(), Line::default());
    for i in 0..4096 {
        if i % 11 == 0 {
            for line in [&mut a, &mut b] {
                line.written.clear();
                line.owners.clear();
            }
        }
        let mut batch = Vec::new();
        for _ in 0..next() % 64 {
            let from = next() % 4096;
            batch.push((next() % 8, from, (from + next() % 100).saturating_sub(10)));
        }
        if i % 5 == 0 {
            batch.extend([
                (0, usize::MAX - 3, usize::MAX),
                (1, 9, 9),
                (3, 6, 1),
                (1, 2, 4),
                (1, 2, 4),
            ]);
        }
        a.append(&batch, false);
        b.append(&batch, true);
        assert_eq!(a, b, "snapshot {i}");
    }
}

fn replay(orbit: bool) -> String {
    let mut text = String::from("orbit-order-v1\n");
    let mut pending = Line::default();
    let mut id = 0;
    for n in 1..=9 {
        let queue = if n % 2 == 0 { "Compute" } else { "Graphics" };
        writeln!(text, "submit {n} {queue} 0").unwrap();
        let owner = 1 + n % 2;
        let base = n * 32;
        // These cuts are derived independently from each side's line.
        if pending.other(owner, base, base + 4) {
            writeln!(text, "wait 1 {}", n - 1).unwrap();
        }
        if pending.touches(base + 4, base + 8) {
            writeln!(text, "memory-wait {n}").unwrap();
        }
        assert!(!pending.touches(base + 8, base + 12));
        let count = if n == 9 { 10 } else { 8 };
        for ordinal in 0..count {
            id += 1;
            writeln!(
                text,
                "list {id} 1 {ordinal}\npart 0\nwork Body {id} 1\nend-part\nend-list"
            )
            .unwrap();
        }
        pending.append(
            &[
                (owner, base + 24, base + 36),
                (owner, base + 36, base + 40),
                (owner, base + 28, base + 33),
                (0, base + 37, base + 39),
            ],
            orbit,
        );
        writeln!(text, "signal 1 {n}\nend-submit").unwrap();
    }
    text.push_str("finish 9\n");
    text
}

#[test]
fn mixed_queue_order_and_sync_replay() {
    let (reference, candidate) = (replay(false), replay(true));
    assert_eq!(compare(&reference, &candidate), Ok(99));
    for trace in [&reference, &candidate] {
        for (tag, count) in [
            ("submit ", 9),
            ("list ", 74),
            ("signal ", 9),
            ("wait ", 8),
            ("memory-wait ", 8),
        ] {
            assert_eq!(trace.lines().filter(|s| s.starts_with(tag)).count(), count);
        }
    }
    let dropped = candidate.replacen("wait 1 1\n", "", 1);
    assert!(matches!(
        compare(&reference, &dropped),
        Err(Difference::Mismatch { .. })
    ));
    println!(
        "Synthetic replay: 9 submits, 74 lists, 25 sync records, 99 ordered events; missing wait rejected"
    );
}
