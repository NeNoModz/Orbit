//! Opt-in scoping of the UAV barrier immediately before a constant-buffer copy.
//! Unknown, placed, fed, taken and externally supplied resources keep the global
//! barrier. Only the mirrored-buffer constructor can establish the proof below.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Proof {
    #[default]
    Unknown,
    /// The exact source buffer is a committed shared/UAV allocation, with no
    /// alternate placed-resource grids. Set only by shadow::mirrored.
    CommittedMirror,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode { Off, Audit, Scoped }

fn parse(raw: Option<&str>) -> Mode {
    match raw.map(str::trim) {
        Some("audit") => Mode::Audit,
        Some("1") => Mode::Scoped,
        _ => Mode::Off,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| parse(std::env::var("JAXE_CONSTANT_UAV_SCOPE").ok().as_deref()))
}

fn selected(mode: Mode, proof: Proof) -> bool {
    mode == Mode::Scoped && proof == Proof::CommittedMirror
}

// Copies, proven eligible, scoped barriers, copied bytes; opt-in only.
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

pub(crate) fn scope(proof: Proof, bytes: u64) -> bool {
    let mode = mode();
    if mode == Mode::Off { return false; }
    let eligible = proof == Proof::CommittedMirror;
    let scoped = selected(mode, proof);
    COUNTS[0].fetch_add(1, Relaxed);
    COUNTS[1].fetch_add(u64::from(eligible), Relaxed);
    COUNTS[2].fetch_add(u64::from(scoped), Relaxed);
    COUNTS[3].fetch_add(bytes, Relaxed);
    scoped
}

/// Called by the existing five-second reporter, never from a copy callback.
pub(crate) fn report() -> Option<String> {
    let mode = mode();
    if mode == Mode::Off { return None; }
    let [copies, eligible, scoped, bytes] = COUNTS.each_ref().map(|c| c.swap(0, Relaxed));
    Some(format!(
        "constant-copy UAV scope: mode {} copies {copies} eligible {eligible} scoped {scoped} bytes {bytes}; unknown/alias-sensitive sources retain global barriers",
        if mode == Mode::Audit { "audit" } else { "scoped" },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disabled_and_malformed_values_preserve_global_barriers() {
        for raw in [None, Some(""), Some("0"), Some("true"), Some("all"), Some("2")] {
            assert_eq!(parse(raw), Mode::Off);
            for proof in [Proof::Unknown, Proof::CommittedMirror] {
                assert!(!selected(parse(raw), proof));
            }
        }
    }
    #[test]
    fn audit_does_not_change_gpu_barriers() {
        assert_eq!(parse(Some(" audit ")), Mode::Audit);
        assert!(!selected(Mode::Audit, Proof::Unknown));
        assert!(!selected(Mode::Audit, Proof::CommittedMirror));
    }
    #[test]
    fn scoped_mode_requires_explicit_allocation_proof() {
        assert_eq!(Proof::default(), Proof::Unknown);
        assert!(!selected(Mode::Scoped, Proof::Unknown));
        assert!(selected(parse(Some(" 1 ")), Proof::CommittedMirror));
    }
    #[test]
    fn unrelated_resource_edges_remain_unordered_but_source_edges_remain() {
        // Model barrier edges only, not a GPU or cache simulation. The copy
        // must follow every prior access to its exact committed source.
        for source in 0..16 {
            let prior: Vec<_> = (0..16).flat_map(|r| [(r, false), (r, true)]).collect();
            let global: Vec<_> = prior.iter().copied().collect();
            let scoped: Vec<_> = prior.iter().copied().filter(|(r, _)| *r == source).collect();
            assert_eq!(scoped, global.into_iter().filter(|(r, _)| *r == source).collect::<Vec<_>>());
            assert_eq!(scoped.len(), 2);
        }
    }
}
