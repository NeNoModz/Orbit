//! Compile exactly one caller-selected boundary, without reordering passes.
//! Explicit dependencies and resource hazards are resolved in the same issue.

use super::{Barrier, Op, Owner, Span, StateError, States};
use crate::timeline::{Boundary, Lane, Ledger, Point, TimelineError};
use crate::{Access, ResourceId, Use};
use std::collections::BTreeMap;

type Key = (ResourceId, u32);

#[derive(Default)]
struct Frontier {
    writer: Option<Point>,
    readers: [Option<Point>; 3],
}

#[derive(Debug, PartialEq, Eq)]
pub enum CompileError {
    State(StateError),
    Timeline(TimelineError),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Compiled {
    pub operations: Vec<Op>,
    pub boundary: Boundary,
}

/// Persistent state for a single ledger epoch. Feed all resource-using passes
/// through this compiler in submission order, including across frame boundaries.
pub struct Compiler {
    epoch: u64,
    states: States,
    frontier: BTreeMap<Key, Frontier>,
    global: Option<Point>,
}

impl Compiler {
    pub fn new(states: States, ledger: &Ledger) -> Self {
        Self {
            epoch: ledger.epoch(),
            states,
            frontier: BTreeMap::new(),
            global: None,
        }
    }

    pub fn states(&self) -> &States {
        &self.states
    }

    /// Nothing is published on a failed preview or failed ledger issue.
    /// The adapter splits at every explicit cut and supplies the exact points
    /// for setup, title or other obligations outside resource-use tracking.
    pub fn compile(
        &mut self,
        ledger: &mut Ledger,
        lane: Lane,
        owner: Owner,
        input: &[Op],
        explicit: &[Point],
    ) -> Result<Compiled, CompileError> {
        if ledger.epoch() != self.epoch {
            return Err(CompileError::Timeline(TimelineError::ForeignEpoch));
        }
        let (next, operations) = self
            .states
            .preview(owner, input)
            .map_err(CompileError::State)?;
        let mut dependencies = explicit.to_vec();
        dependencies.extend(self.global);
        let mut touches = BTreeMap::new();
        let global = operations.iter().any(|op| {
            matches!(
                op,
                Op::OpaqueRestored(_) | Op::Barrier(Barrier::Global | Barrier::Alias { .. })
            )
        });
        if global {
            // Unknown memory and alias handoffs serialize all earlier and
            // later lanes. No attempt to optimize known-disjoint aliases.
            dependencies.extend(ledger.latest());
        } else {
            for &op in &operations {
                for usage in uses(op).into_iter().flatten() {
                    let span = Span {
                        id: usage.resource,
                        range: usage.subresources,
                    };
                    for i in next.indices(span).map_err(CompileError::State)? {
                        let entry = touches.entry((span.id, i as u32)).or_insert(Access::Read);
                        if usage.access == Access::Write {
                            *entry = Access::Write;
                        }
                    }
                }
            }
            for (key, &access) in &touches {
                if let Some(prior) = self.frontier.get(key) {
                    dependencies.extend(prior.writer);
                    if access == Access::Write {
                        dependencies.extend(prior.readers.into_iter().flatten());
                    }
                }
            }
        }
        let boundary = ledger
            .issue(lane, &dependencies)
            .map_err(CompileError::Timeline)?;
        if global {
            self.global = Some(boundary.signal);
            self.frontier.clear();
        }
        for (key, access) in touches {
            let frontier = self.frontier.entry(key).or_default();
            match access {
                Access::Read => frontier.readers[lane as usize] = Some(boundary.signal),
                Access::Write => {
                    frontier.writer = Some(boundary.signal);
                    frontier.readers = [None; 3];
                }
            }
        }
        self.states = next;
        Ok(Compiled {
            operations,
            boundary,
        })
    }
}

/// Transitioning layout is exclusive, even when both operations only read.
fn uses(op: Op) -> [Option<Use>; 2] {
    match op {
        Op::Access { usage, .. } => [Some(usage), None],
        Op::Barrier(Barrier::Transition { span, .. } | Barrier::Uav(span)) => {
            [Some(span.usage(Access::Write)), None]
        }
        Op::TwinCopy {
            source,
            destination,
        } => [
            Some(source.usage(Access::Read)),
            Some(destination.usage(Access::Write)),
        ],
        Op::Barrier(Barrier::Global | Barrier::Alias { .. })
        | Op::OpaqueRestored(_)
        | Op::OpaqueUnknown(_) => [None, None],
    }
}
