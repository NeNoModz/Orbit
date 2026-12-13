use std::time::Duration;

pub(super) fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("AURORA_FSR_CADENCE").as_deref() == Ok("1"))
}

// Predict only the spacing of queued pictures. Keep the SDK's measured delta intact.
// Outside the normal jitter band, require a second sample in the same direction.
// Limiting to the nearer sample also handles a stall followed by a rate change.
pub(super) fn predict(interval: Duration, previous: Duration, measured: Duration, guard: bool) -> Duration {
    let bounded = |d: Duration| d.clamp(Duration::from_millis(4), Duration::from_millis(100));
    let mut step = bounded(measured);
    if guard && (step > interval * 3 / 2 || step < interval * 2 / 3) {
        let prior = bounded(previous);
        step = step.clamp(prior.min(interval), prior.max(interval));
    }
    (interval + step) / 2
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration as D;

    #[test]
    fn aurora_isolated_stall_and_catch_up() {
        for us in [16_667, 33_333] {
            let steady = D::from_micros(us);
            let stall = D::from_millis(250);
            let fast = D::from_millis(5);
            assert_eq!(predict(steady, steady, stall, true), steady);
            assert_eq!(predict(steady, stall, fast, true), steady);
            assert_eq!(predict(steady, fast, steady, true), steady);
            assert_eq!(predict(steady, steady, stall, false), (steady + D::from_millis(100)) / 2);
        }
    }

    #[test]
    fn aurora_sustained_rate_changes() {
        for (from, to) in [(16, 33), (33, 16), (33, 65)] {
            let target = D::from_millis(to);
            let mut interval = D::from_millis(from);
            let mut prior = interval;
            for _ in 0..7 {
                interval = predict(interval, prior, target, true);
                prior = target;
            }
            assert!(interval.abs_diff(target) < D::from_millis(1));
        }
        let ms = D::from_millis;
        assert_eq!(predict(ms(30), ms(30), ms(34), true), ms(32));
    }
}
