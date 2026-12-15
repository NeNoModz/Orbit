//! Orbit shadow submission planner (groundwork).
//!
//! The engine's live submission path (`Host::send_lists`, `Host::order`,
//! `Host::send_groups` in `crates/jaxe-gpu`) already batches command lists
//! and skips satisfied waits, and `docs/Batch-Shader-Optimization.md`
//! records why some splits must stay (observable bottom-of-pipe
//! milestones). This crate is the safe first step toward further merging:
//! it *observes* a recorded frame's queue submissions, command-buffer
//! groupings and sync edges, computes what a merged/relaxed plan would
//! look like, and reports the difference against what actually executed.
//!
//! Hard rules, so the groundwork can never change what the GPU sees:
//!
//! * The planner never executes. It takes a [`model::Frame`] record and
//!   returns a [`plan::Plan`]; nothing here touches the runtime.
//! * Exactly one tiny, default-off hook in the engine may later *record*
//!   frames into this format (`AURORA_SHADOW_PLAN`, see
//!   `docs/Shadow-Submission-Planner.md`). Recording must not change
//!   submission behavior, only observe it.
//! * No plan may be adopted by the runtime until a live parallel diff
//!   (shadow plan vs actual execution, both running) has been clean for a
//!   review period, and even then only behind the same default-off flag.
//!
//! Everything else — merge legality, wait relaxation, deterministic replay
//! validation — is exercised offline by the tests in this crate.

#[deny(unsafe_op_in_unsafe_fn)]
pub mod model;
pub mod plan;
pub mod report;
pub mod validate;
