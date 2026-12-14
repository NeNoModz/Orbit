//! Aurora shadow submission planning: observation only.
//!
//! Behind `AURORA_SHADOW_PLAN=1` (default off) the host logs the
//! submission graph it actually executes: one line per submission
//! (`SUB`), one line per placed cross-queue wait (`WAIT`), one comment
//! per wait request that was already covered (`#covered`), and a frame
//! marker every [`INTERVAL`] graphics submissions (`END`). The lines are
//! in the record format of `tools/submission-shadow` (`orbit-shadow`), so
//! `grep AURORA_SHADOW run.log | cut -d' ' -f2- | shadow_replay` replays
//! the observed frame against the shadow planner and its deterministic
//! validation. Nothing here changes what is submitted: no driver calls,
//! no waits, no signals. While the flag is off every entry point is one
//! cached atomic check. Any internal inconsistency permanently disables
//! the hook; it never panics and runs no unsafe code.
//!
//! See docs/Shadow-Submission-Planner.md for the design contract and the
//! rollback instructions.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

static ENABLED: OnceLock<bool> = OnceLock::new();
static DISABLED: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Graphics submissions between frame markers.
const INTERVAL: u64 = 300;

/// Read the flag once per process. When off, this is the hook's only
/// cost: one relaxed atomic load per call site (plus the `OnceLock`'s
/// already-initialized fast path after the first call).
#[inline]
fn enabled() -> bool {
    !DISABLED.load(Ordering::Relaxed)
        && *ENABLED.get_or_init(|| {
            std::env::var("AURORA_SHADOW_PLAN").ok().is_some_and(|v| {
                matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true")
            })
        })
}

#[derive(Default)]
struct State {
    /// Wait edges of each queue since its last submission; they attach to
    /// the queue's next submission line.
    pending: [Vec<PendingEdge>; 2],
    /// Submissions observed per queue, checked against fence values so a
    /// missed observation disables the hook instead of lying.
    counts: [u64; 2],
}

/// A wait since the queue's last submission.
enum PendingEdge {
    /// `Host::order` placed a wait for this much of the other engine
    /// queue's fence: `w=cmp:7` in the record.
    Queue { value: u64 },
    /// `Host::behind_fetch` placed a wait on the relay fetch fence (its
    /// signal runs on the graphics queue): `w=gfx@ext` in the record.
    Relay,
}

fn state() -> Option<MutexGuard<'static, Option<State>>> {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(State::default());
    }
    Some(guard)
}

/// Give up: observation is best-effort, never trusted after a gap.
fn stop(reason: &str) {
    DISABLED.store(true, Ordering::Relaxed);
    tracing::warn!(reason, "Aurora shadow planning disabled");
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Format one submission record line (extracted for unit tests).
fn sub_line(queue: usize, lists: u64, pending: &[PendingEdge]) -> String {
    let name = ["gfx", "cmp"][queue];
    let mut line = format!("SUB {name} {lists}");
    let mut waits = String::new();
    let mut relay = false;
    for edge in pending {
        match edge {
            PendingEdge::Queue { value } => {
                let producer = ["gfx", "cmp"][crate::queues::other(queue)];
                if !waits.is_empty() {
                    waits.push(',');
                }
                waits.push_str(&format!("{producer}:{value}"));
            }
            PendingEdge::Relay => relay = true,
        }
    }
    if !waits.is_empty() {
        line.push_str(&format!(" w={waits}"));
    }
    if relay {
        line.push_str(" w=gfx@ext");
    }
    line
}

/// `lists` command buffers went to engine queue `queue` with fence
/// `value` signalled behind them. Called from `Host::send_lists` (final
/// submission, buffer count may be 0 for a signal-only submission) and
/// `Host::send_groups` (each group).
#[inline]
pub(crate) fn sent(queue: usize, lists: u64, value: u64) {
    if !enabled() {
        return;
    }
    let Some(mut guard) = state() else {
        return;
    };
    let Some(state) = guard.as_mut() else {
        return;
    };
    if queue > crate::queues::COMPUTE || state.counts[queue] + 1 != value {
        stop("submission count gap");
        return;
    }
    state.counts[queue] = value;
    let pending = std::mem::take(&mut state.pending[queue]);
    let line = sub_line(queue, lists, &pending);
    tracing::info!("AURORA_SHADOW {line}");
    if queue == crate::queues::GRAPHICS && value % INTERVAL == 0 {
        tracing::info!("AURORA_SHADOW END gfx {value}");
    }
}

/// `Host::order` placed a wait on engine queue `consumer` for `value` of
/// the other engine queue's fence. Attached to the consumer's next
/// submission line.
#[inline]
pub(crate) fn waited(consumer: usize, value: u64) {
    if !enabled() {
        return;
    }
    let Some(mut guard) = state() else {
        return;
    };
    let Some(state) = guard.as_mut() else {
        return;
    };
    if consumer > crate::queues::COMPUTE {
        stop("unknown consumer queue");
        return;
    }
    state.pending[consumer].push(PendingEdge::Queue { value });
}

/// The relay fetch wait of `Host::behind_fetch`: the compute queue waits
/// on a fence signalled on the graphics queue, which is not one of the
/// observed submission counts, so the edge records as external.
#[inline]
pub(crate) fn waited_relay() {
    if !enabled() {
        return;
    }
    let Some(mut guard) = state() else {
        return;
    };
    let Some(state) = guard.as_mut() else {
        return;
    };
    state.pending[crate::queues::COMPUTE].push(PendingEdge::Relay);
}

/// `Host::order` skipped a wait request as already covered (the queue had
/// been told to wait for at least that much, or the producer had already
/// completed it): no wait was placed, so this is a comment, not an edge.
/// It tells the shadow planner how often its superseded-fence rule agrees
/// with the engine's own skip.
#[inline]
pub(crate) fn covered(consumer: usize) {
    if !enabled() {
        return;
    }
    let name = ["gfx", "cmp"][consumer.min(crate::queues::COMPUTE)];
    tracing::info!("AURORA_SHADOW #covered {name}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_line_formats_record_grammar() {
        let pending = [PendingEdge::Queue { value: 7 }, PendingEdge::Relay];
        assert_eq!(
            sub_line(crate::queues::COMPUTE, 3, &pending),
            "SUB cmp 3 w=gfx:7 w=gfx@ext"
        );
        assert_eq!(sub_line(crate::queues::GRAPHICS, 0, &[]), "SUB gfx 0");
    }
}
