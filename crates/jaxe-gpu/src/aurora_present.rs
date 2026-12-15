//! Opt-in CPU wall time for the normal and XeSS swap chain paths.
//! Unlike cardzones, this measures time spent inside calls, including any
//! driver waits. No fences, extra SDK calls or per-frame log messages.
use std::time::{Duration, Instant};

/// CPU wall-time tracing independent of GPU capture instrumentation.
/// Latched once per process; disabled in ordinary Play unless explicitly requested.
pub(crate) fn cpu_trace_enabled() -> bool {
    static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::env::var_os("JAXE_PRESENT_CPU_TRACE").is_some_and(|value| value == "1")
    });
    *ENABLED
}

#[derive(Clone, Copy)]
pub(crate) enum Stage {
    Acquire,
    Sleep,
    Tag,
    Submit,
    Present,
    Markers,
}
const N: usize = Stage::Markers as usize + 1;
type Times = [Duration; N];

pub(crate) struct Trace(Option<(Instant, Times, Option<bool>)>);

impl Trace {
    pub(crate) fn start(enabled: bool) -> Self {
        Self(enabled.then(|| (Instant::now(), [Duration::ZERO; N], None)))
    }

    /// Each span runs exactly once. Spans within this trace cannot overlap.
    #[inline]
    pub(crate) fn measure<T>(&mut self, stage: Stage, call: impl FnOnce() -> T) -> T {
        let Some((_, times, _)) = &mut self.0 else {
            return call();
        };
        let start = Instant::now();
        let result = call();
        times[stage as usize] += start.elapsed();
        result
    }

    /// Only the SDR scene path that needs an extra HUD-less texture.
    pub(crate) fn scene(&mut self, paired: bool) {
        if let Some((_, _, path)) = &mut self.0 {
            *path = Some(paired);
        }
    }

    pub(crate) fn finish(self, window: &mut Window) {
        if let Some((start, times, path)) = self.0 {
            window.record(start.elapsed(), times);
            match path {
                Some(true) => window.paired += 1,
                Some(false) => window.copied += 1,
                None => {}
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct Window {
    frames: u64,
    total: Duration,
    peak: Duration,
    stages: Times,
    paired: u64,
    copied: u64,
}

impl Window {
    fn record(&mut self, elapsed: Duration, stages: Times) {
        self.frames += 1;
        self.total += elapsed;
        self.peak = self.peak.max(elapsed);
        for (sum, span) in self.stages.iter_mut().zip(stages) {
            *sum += span;
        }
    }

    /// One report per interval, with the same denominator for every stage.
    pub(crate) fn take(&mut self) -> Option<String> {
        if self.frames == 0 {
            return None;
        }
        let w = std::mem::take(self);
        let ms = |t: Duration| t.as_secs_f64() * 1000.0;
        let avg = |t| ms(t) / w.frames as f64;
        let other = w.total.saturating_sub(w.stages.iter().sum());
        let [acquire, sleep, tag, submit, present, markers] = w.stages.map(avg);
        Some(format!(
            "Aurora present CPU ms/frame over {} frames: total {:.2} peak {:.2} acquire {acquire:.2} XeLL_sleep {sleep:.2} XeFG_tag {tag:.2} submit {submit:.2} DXGI_or_proxy {present:.2} markers_status {markers:.2} other {:.2}   SDR scenes paired {} copied {}",
            w.frames,
            avg(w.total),
            ms(w.peak),
            avg(other),
            w.paired,
            w.copied
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aurora_pair_counts_only_submitted_trace_frames() {
        let mut window = Window::default();
        for (enabled, path) in [
            (true, Some(true)),
            (true, Some(false)),
            (true, None),
            (false, Some(true)),
        ] {
            let mut trace = Trace::start(enabled);
            if let Some(paired) = path {
                trace.scene(paired);
            }
            trace.finish(&mut window);
        }
        let line = window.take().unwrap();
        assert!(line.contains("over 3 frames"));
        assert!(line.ends_with("SDR scenes paired 1 copied 1"));
        assert!(window.take().is_none());
    }

    #[test]
    fn aurora_play_skips_timing_and_preserves_calls() {
        let mut window = Window::default();
        let mut trace = Trace::start(false);
        assert!(trace.0.is_none());
        let mut calls = 0;
        let result = trace.measure(Stage::Present, || {
            calls += 1;
            -1
        });
        trace.finish(&mut window);
        assert_eq!((calls, result), (1, -1));
        assert!(window.take().is_none());
    }

    #[test]
    fn aurora_trace_splits_one_window_and_resets() {
        let mut window = Window::default();
        let stages = [1, 10, 2, 3, 45, 4].map(Duration::from_millis);
        window.record(Duration::from_millis(70), stages);
        window.record(Duration::from_millis(10), [Duration::ZERO; N]);
        assert_eq!(
            window.take().unwrap(),
            "Aurora present CPU ms/frame over 2 frames: total 40.00 peak 70.00 acquire 0.50 XeLL_sleep 5.00 XeFG_tag 1.00 submit 1.50 DXGI_or_proxy 22.50 markers_status 2.00 other 7.50   SDR scenes paired 0 copied 0"
        );
        assert!(window.take().is_none());
        let mut trace = Trace::start(true);
        for stage in [
            Stage::Acquire,
            Stage::Sleep,
            Stage::Tag,
            Stage::Submit,
            Stage::Present,
            Stage::Markers,
        ] {
            assert_eq!(trace.measure(stage, || 7), 7);
        }
        trace.finish(&mut window);
        assert_eq!(window.frames, 1);
        assert!(window.total >= window.stages.iter().sum());
    }
}
