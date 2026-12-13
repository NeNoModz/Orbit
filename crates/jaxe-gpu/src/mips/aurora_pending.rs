//! Only byte accounting lives here. The original texture retirement and
//! fence lifetime are independent of these estimates.
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Pending(VecDeque<(u64, u64, u64)>);

impl Pending {
    pub(super) fn add(&mut self, submission: u64, frame: u64, bytes: u64) {
        if let Some((last, at, total)) = self.0.back_mut()
            && (*last, *at) == (submission, frame)
        {
            *total += bytes;
        } else {
            self.0.push_back((submission, frame, bytes));
        }
    }

    pub(super) fn remaining(&mut self, finished: u64, frame: u64, linger: u64) -> u64 {
        let mut total = 0;
        self.0.retain(|&(started, at, bytes)| {
            let pending = finished < started || frame < at + linger;
            if pending {
                total += bytes;
            }
            pending
        });
        total
    }
}

#[test]
fn aurora_retirement_batches_only_identical_deadlines() {
    let mut pending = Pending::default();
    let mut reference = VecDeque::new();
    for frame in 0..512u64 {
        for i in 0..(frame * 37 % 137) {
            let submission = frame * 3 + i / 64;
            let bytes = (i + 1) * 65536;
            pending.add(submission, frame, bytes);
            reference.push_back((submission, frame, bytes));
        }
        let finished = frame.saturating_sub(if frame < 250 { 16 } else { 1 }) * 3;
        reference.retain(|&(started, at, _)| finished < started || frame < at + 3);
        assert_eq!(pending.remaining(finished, frame, 3), reference.iter().map(|r| r.2).sum::<u64>());
        assert!(pending.0.len() <= 51);
    }
    assert_eq!(pending.remaining(2000, 520, 3), 0);
    assert!(pending.0.is_empty());
}
