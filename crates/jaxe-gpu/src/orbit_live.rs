//! Cold compatibility decisions only. The original host owns every native
//! handle, runtime, submission and fallback. No second device or history.

use orbit_renderer::presentation::WindowFlip;
use std::sync::OnceLock;

fn selected(value: Option<&str>) -> bool {
    value == Some("orbit")
}

pub(crate) fn enabled() -> bool {
    static ACTIVE: OnceLock<bool> = OnceLock::new();
    *ACTIVE.get_or_init(|| {
        let active = selected(std::env::var("ORBIT_RENDERER").ok().as_deref());
        if active {
            tracing::info!(
                "Orbit compatibility policies enabled; jaxe host, SDKs and queues retained"
            );
        }
        active
    })
}

pub(crate) fn window(size: [u32; 2], supported: bool, disabled: bool) -> Option<(u32, bool)> {
    if !enabled() {
        return None;
    }
    let plan = WindowFlip::plan(size, supported, disabled)?;
    Some((plan.buffers, plan.tearing))
}

#[test]
fn orbit_live_requires_exact_opt_in() {
    assert!(selected(Some("orbit")));
    for other in [
        None,
        Some(""),
        Some("jaxe"),
        Some("1"),
        Some("Orbit"),
        Some("orbit "),
    ] {
        assert!(!selected(other));
    }
}
