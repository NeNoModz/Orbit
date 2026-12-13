//! Orbit 0.7. Only the background trim worker updates this state.
//! The input is headroom below Orbit's target, already net of the safety margin.
#[derive(Default)]
pub(super) struct Pressure {
    previous: Option<(u64, u64)>,
    low_since: Option<u64>,
    samples: u8,
    cooldown_until: u64,
}

impl Pressure {
    pub(super) fn observe(&mut self, now: u64, (id, room): (u64, Option<u64>), heap: u64) -> bool {
        let previous = self.previous.replace((id, now));
        let stale = previous.is_some_and(|(last, _)| last == id);
        let gap = previous.is_some_and(|(_, t)| now < t || now - t > 3_000);
        let low = room.is_some_and(|bytes| bytes < heap);
        if stale || gap || !low || now < self.cooldown_until {
            self.low_since = None;
            self.samples = 0;
        }
        if stale || !low || now < self.cooldown_until {
            return false;
        }
        self.samples = self.samples.saturating_add(1);
        let start = *self.low_since.get_or_insert(now);
        self.samples >= 3 && now.saturating_sub(start) >= 2_000
    }

    pub(super) fn released(&mut self, now: u64) {
        self.cooldown_until = now.saturating_add(60_000);
        self.samples = 0;
        self.low_since = None;
    }
}

pub(super) fn eligible(pressure: bool, idle_ms: u64, normal_ms: u64) -> bool {
    pressure && (5_000..normal_ms).contains(&idle_ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn low(p: &mut Pressure, now: u64) -> bool {
        p.observe(now, (now, Some(0)), 128)
    }

    #[test]
    fn requires_distinct_samples_and_elapsed_time() {
        let mut p = Pressure::default();
        for t in [0, 1, 2, 1999] { assert!(!low(&mut p, t)); }
        assert!(low(&mut p, 2000));
        assert!(!low(&mut p, 2000));
        assert!(!low(&mut p, 3000));
    }

    #[test]
    fn unknown_recovered_or_interrupted_pressure_resets() {
        for sample in [(2, None), (2, Some(128)), (1, Some(0))] {
            let mut p = Pressure::default();
            assert!(!low(&mut p, 0));
            assert!(!low(&mut p, 1));
            assert!(!p.observe(2000, sample, 128));
            assert!(!low(&mut p, 3000));
            assert!(!low(&mut p, 4000));
            assert!(!low(&mut p, 9000));
        }
    }

    #[test]
    fn cooldown_requires_new_pressure() {
        let mut p = Pressure::default();
        p.released(5000);
        for t in 6..67 { assert!(!low(&mut p, t*1000)); }
        assert!(low(&mut p, 67000));
    }

    #[test]
    fn only_shortens_idle_window_under_pressure() {
        assert!(!eligible(true, 4999, 60000));
        assert!(eligible(true, 5000, 60000));
        assert!(!eligible(false, 59999, 60000));
        assert!(!eligible(true, 60000, 60000));
    }
}
