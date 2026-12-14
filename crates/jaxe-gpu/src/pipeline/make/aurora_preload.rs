//! Learn observed graphics stalls at shutdown, preload at most 64 PSOs.
//! No disk IO, allocation or additional lock on ready draws.
mod model;

use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use model::{History, LIMIT, MIN_WAIT_US, Plan};

static HISTORY: OnceLock<History> = OnceLock::new();
static FIRST_READY: AtomicUsize = AtomicUsize::new(0);

pub(super) fn first_ready(key: &str) {
    if predicted(key) {
        FIRST_READY.fetch_add(1, Relaxed);
    }
}

pub(super) fn load(dir: Option<&Path>) {
    if std::env::var("AURORA_PRELOAD").as_deref() != Ok("1") {
        return;
    }
    if let Some(dir) = dir {
        let keys = HISTORY.get_or_init(|| model::read(dir));
        tracing::info!(learned = keys.len(), "Orbit graphics preload enabled");
    }
}

pub(super) fn tracking() -> bool {
    HISTORY.get().is_some()
}

pub(super) fn predicted(key: &str) -> bool {
    HISTORY.get().is_some_and(|keys| keys.contains_key(key))
}

pub(super) fn note_wait(p: &super::Pending, elapsed: Duration) {
    let us = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
    if us >= MIN_WAIT_US {
        p.late_wait_us.fetch_max(us, Relaxed);
    }
}

pub(super) fn save(dir: Option<&Path>) {
    let (Some(dir), Some(history)) = (dir, HISTORY.get()) else {
        return;
    };
    let mut plan = Plan::default();
    let mut used = 0usize;
    {
        let Ok(lock) = super::SHARED.try_lock() else {
            tracing::debug!("Orbit preload history unchanged because pipeline table is busy");
            return;
        };
        let Some(shared) = lock.as_ref() else { return };
        for (key, p) in shared {
            let frame = p.asked.load(Relaxed);
            if frame == u64::MAX || !p.made.get().is_some_and(Option::is_some) || p.lasting() {
                continue;
            }
            used += 1;
            plan.observe(
                key,
                frame,
                p.late_wait_us.load(Relaxed),
                p.dropped_once.load(Relaxed),
                history.get(key).copied(),
            );
        }
    }
    tracing::info!(
        used,
        late = plan.late,
        predictions_used = plan.reused,
        ready_on_first_use = FIRST_READY.load(Relaxed),
        longest_wait_us = plan.longest_us,
        next = plan.len(),
        "Orbit graphics preload summary"
    );
    // Avoid wiping history on precompile or a short menu-only run.
    if used < LIMIT && plan.late == 0 {
        return;
    }
    if let Err(error) = model::publish(dir, &plan.entries()) {
        tracing::warn!(%error, "Orbit preload history write failed");
    }
}
