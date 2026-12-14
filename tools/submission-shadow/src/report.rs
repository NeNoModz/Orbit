//! Human-readable shadow plan reports. The runtime diff phase will diff
//! these reports line-by-line, so output stays stable and plain.

use crate::model::{Frame, Queue};
use crate::plan::{Plan, RelaxReason, shadow_plan};
use crate::validate::{Violation, validate};
use std::fmt::Write as _;

/// Full analysis of one recorded frame.
pub struct ShadowReport {
    /// The computed proposal.
    pub plan: Plan,
    /// Every ordering violation the deterministic replay found (must be
    /// empty before any further step).
    pub violations: Vec<Violation>,
}

impl ShadowReport {
    /// Plan and validate a recorded frame.
    pub fn analyze(frame: &Frame) -> Self {
        let plan = shadow_plan(frame);
        let violations = validate(frame, &plan);
        ShadowReport { plan, violations }
    }

    /// Stable plain-text rendering.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let p = &self.plan;
        writeln!(
            out,
            "submissions: graphics {} -> {}, compute {} -> {} ({} saved)",
            p.counts_before[Queue::Graphics as usize],
            p.counts_after[Queue::Graphics as usize],
            p.counts_before[Queue::Compute as usize],
            p.counts_after[Queue::Compute as usize],
            p.saved()
        )
        .expect("write");
        for merge in &p.merges {
            writeln!(
                out,
                "merge {:?}: submissions {:?}",
                merge.queue, merge.members
            )
            .expect("write");
        }
        for relaxed in &p.relaxed {
            let reason = match relaxed.reason {
                RelaxReason::DuplicateWait => "duplicate wait",
                RelaxReason::SupersededFence => "superseded fence",
            };
            writeln!(
                out,
                "relax {:?} submission {}: wait {:?} ({})",
                relaxed.queue, relaxed.at, relaxed.covered_by, reason
            )
            .expect("write");
        }
        if self.violations.is_empty() {
            writeln!(out, "validation: clean").expect("write");
        } else {
            for v in &self.violations {
                writeln!(out, "validation: VIOLATION {v:?}").expect("write");
            }
        }
        out
    }
}
