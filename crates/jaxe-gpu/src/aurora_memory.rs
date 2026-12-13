//! Reuse the existing once-per-second DXGI readings. Keep the worst
//! headroom with its matching budget, even if the budget changes.
#[derive(Default)]
pub(crate) struct Window {
    samples: u32,
    tightest: Option<(u64, u64)>,
    peak_shared: u64,
    over: u32,
}

impl Window {
    pub(crate) fn record(&mut self, groups: Option<[[u64; 4]; 2]>) {
        let Some([[budget, used, ..], [_, shared, ..]]) = groups else { return };
        if budget == 0 {
            return;
        }
        self.samples += 1;
        self.peak_shared = self.peak_shared.max(shared);
        self.over += u32::from(used > budget);
        if self.tightest.is_none_or(|(b, u)| {
            i128::from(b) - i128::from(u) > i128::from(budget) - i128::from(used)
        }) {
            self.tightest = Some((budget, used));
        }
    }
}

impl std::fmt::Display for Window {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some((budget, used)) = self.tightest else {
            return out.write_str("DXGI unavailable");
        };
        write!(out, "DXGI tightest {}/{} MiB used/budget, over {}/{} samples, peak shared {} MiB",
            used >> 20, budget >> 20, self.over, self.samples, self.peak_shared >> 20)
    }
}

#[test]
fn aurora_tracks_moving_budgets_and_resets() {
    let mut w = Window::default();
    w.record(None);
    w.record(Some([[0; 4]; 2]));
    assert_eq!(w.to_string(), "DXGI unavailable");
    for (budget, used, shared) in [(15000u64, 14500u64, 900u64), (13505, 13755, 962), (14000, 14050, 1050)] {
        w.record(Some([[budget << 20, used << 20, 0, 0], [0, shared << 20, 0, 0]]));
    }
    let report = std::mem::take(&mut w);
    assert_eq!(report.to_string(), "DXGI tightest 13755/13505 MiB used/budget, over 2/3 samples, peak shared 1050 MiB");
    assert_eq!(w.to_string(), "DXGI unavailable");
}
