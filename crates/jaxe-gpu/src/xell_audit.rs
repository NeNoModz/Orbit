//! Opt-in observation of the existing title hooks; never calls XeLL or NVAPI.
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use crate::xell_frames::Frames;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("JAXE_XELL_FRAME_AUDIT").is_some_and(|v| v == "1"))
}

fn observe(call: impl FnOnce(&mut Frames, u64)) {
    if !enabled() { return; }
    static STATE: OnceLock<Mutex<(Instant, Frames)>> = OnceLock::new();
    let mut state = STATE.get_or_init(|| Mutex::new((Instant::now(), Frames::default())))
        .lock().unwrap_or_else(|e| e.into_inner());
    let now = state.0.elapsed().as_micros() as u64;
    call(&mut state.1, now);
}

pub(crate) fn tick_begin() { observe(|f, now| f.tick_begin(now)); }
pub(crate) fn tick_end() { observe(|f, now| f.tick_end(now)); }
pub(crate) fn built() { observe(|f, _| f.built()); }
pub(crate) fn posted(token: u64) { observe(|f, _| f.posted(token)); }
pub(crate) fn submit() { observe(|f, _| f.submit()); }
pub(crate) fn present() { observe(|f, _| f.present()); }
pub(crate) fn line() {
    observe(|f, _| {
        let s = f.take();
        let simulation_ms = s.simulation_us as f64 / 1000.0 / s.complete.max(1) as f64;
        tracing::info!(ticks = s.ticks, tick_ends = s.tick_ends, presents = s.presents,
            ticked = s.ticked, complete = s.complete, unfinished = s.unfinished,
            missing = s.missing, out_of_order = s.out_of_order,
            repeated_ticks = s.repeated_ticks, built_replaced = s.built_replaced,
            posted_dropped = s.posted_dropped, simulation_ms,
            "XeLL frame handoff audit (observation only)");
    });
}
