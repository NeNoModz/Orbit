// GPL-3.0-or-later. Aurora experimental pacing, 2026-12-13.
use std::time::{Duration, Instant};
use std::sync::OnceLock;

pub(super) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("AURORA_PACING").as_deref() == Ok("1"))
}

// Keep a stable phase for small scheduler errors. Drop missed deadlines
// instead of issuing a burst of catch-up frames after a stall.
pub(super) fn phase(target: Instant, actual: Instant, interval: Duration) -> Instant {
    let tolerance = (interval / 32).min(Duration::from_micros(500));
    if actual.saturating_duration_since(target) <= tolerance { target } else { actual }
}

fn coarse(left: Duration) -> Duration {
    left.saturating_sub(Duration::from_micros(250))
}

pub(super) fn wait_until(target: Instant) {
    let sleep = coarse(target.saturating_duration_since(Instant::now()));
    if !sleep.is_zero() { std::thread::sleep(sleep); }
    while Instant::now() < target { std::hint::spin_loop(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_burst_after_hitch() {
        let target = Instant::now();
        for hz in [30,60,188] {
            let dt = Duration::from_secs(1) / hz;
            for late in [1,2,9] {
                let actual = target + dt * late;
                assert_eq!(phase(target, actual, dt), actual);
            }
            assert_eq!(phase(target,target+Duration::from_micros(80),dt),target);
        }
    }
    #[test]
    fn bounded_tail() {
        for us in [0,1,249,250,251,16667,33333] {
            let left = Duration::from_micros(us);
            assert!(left-coarse(left) <= Duration::from_micros(250));
        }
    }
    #[test]
    fn passes_deadline() {
        let deadline = Instant::now()+Duration::from_millis(2);
        wait_until(deadline);
        assert!(Instant::now() >= deadline);
        wait_until(deadline);
    }
}
