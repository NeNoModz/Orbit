//! Planner: derives explicit dependencies from recorded order and resource uses.
//!
//! A step depends on an earlier step when they conflict (at least one writes, subresource
//! ranges overlap). Opaque commands depend on everything before them and everything after
//! depends on them. Cross-queue dependencies become explicit waits; same-queue ones rely on
//! queue FIFO order and are recorded but need no wait.

use crate::contract::{Access, Command, Frame, Queue};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub index: usize,
    pub name: String,
    pub queue: Queue,
    /// Earlier steps this step must observe on another queue (explicit waits).
    pub waits: Vec<usize>,
    /// Earlier steps ordered by same-queue FIFO (no wait needed).
    pub fifo_after: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanError {
    /// A command declared no uses and is not opaque; its ordering cannot be justified.
    UnjustifiedCommand { index: usize },
}

fn conflicts(a: &Command, b: &Command) -> bool {
    if a.opaque || b.opaque {
        return true;
    }
    a.uses.iter().any(|x| {
        b.uses
            .iter()
            .any(|y| x.overlaps(y) && (x.access == Access::Write || y.access == Access::Write))
    })
}

pub fn plan(frame: &Frame) -> Result<Plan, PlanError> {
    let mut steps: Vec<Step> = Vec::with_capacity(frame.commands.len());
    for (i, cmd) in frame.commands.iter().enumerate() {
        if cmd.uses.is_empty() && !cmd.opaque {
            return Err(PlanError::UnjustifiedCommand { index: i });
        }
        let mut waits = Vec::new();
        let mut fifo_after = Vec::new();
        for (j, earlier) in frame.commands[..i].iter().enumerate() {
            if !conflicts(earlier, cmd) {
                continue;
            }
            if earlier.queue == cmd.queue {
                fifo_after.push(j);
            } else {
                waits.push(j);
            }
        }
        // Keep only the latest wait per producing queue: later work on a queue already
        // implies earlier work on it through that queue's FIFO order.
        let mut kept: Vec<usize> = Vec::new();
        for q in [Queue::Graphics, Queue::Compute, Queue::Copy] {
            if let Some(&last) = waits.iter().rev().find(|&&j| frame.commands[j].queue == q) {
                kept.push(last);
            }
        }
        kept.sort_unstable();
        steps.push(Step {
            index: i,
            name: cmd.name.clone(),
            queue: cmd.queue,
            waits: kept,
            fifo_after,
        });
    }
    Ok(Plan { steps })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{ResourceId, Use};

    fn res(i: u32) -> ResourceId {
        ResourceId {
            index: i,
            generation: 0,
        }
    }

    fn cmd(name: &str, queue: Queue, uses: Vec<Use>) -> Command {
        Command {
            name: name.into(),
            queue,
            uses,
            opaque: false,
        }
    }

    #[test]
    fn independent_commands_have_no_waits() {
        let f = Frame {
            commands: vec![
                cmd("a", Queue::Graphics, vec![Use::write(res(1))]),
                cmd("b", Queue::Compute, vec![Use::write(res(2))]),
            ],
        };
        let p = plan(&f).unwrap();
        assert!(
            p.steps
                .iter()
                .all(|s| s.waits.is_empty() && s.fifo_after.is_empty())
        );
    }

    #[test]
    fn cross_queue_read_after_write_waits() {
        let f = Frame {
            commands: vec![
                cmd("produce", Queue::Graphics, vec![Use::write(res(1))]),
                cmd("consume", Queue::Compute, vec![Use::read(res(1))]),
            ],
        };
        let p = plan(&f).unwrap();
        assert_eq!(p.steps[1].waits, vec![0]);
    }

    #[test]
    fn same_queue_conflict_uses_fifo_not_wait() {
        let f = Frame {
            commands: vec![
                cmd("w", Queue::Graphics, vec![Use::write(res(1))]),
                cmd("r", Queue::Graphics, vec![Use::read(res(1))]),
            ],
        };
        let p = plan(&f).unwrap();
        assert!(p.steps[1].waits.is_empty());
        assert_eq!(p.steps[1].fifo_after, vec![0]);
    }

    #[test]
    fn stale_generation_does_not_alias() {
        let old = ResourceId {
            index: 1,
            generation: 0,
        };
        let new = ResourceId {
            index: 1,
            generation: 1,
        };
        let f = Frame {
            commands: vec![
                cmd("w", Queue::Graphics, vec![Use::write(old)]),
                cmd("r", Queue::Compute, vec![Use::read(new)]),
            ],
        };
        assert!(plan(&f).unwrap().steps[1].waits.is_empty());
    }

    #[test]
    fn disjoint_subresources_do_not_conflict() {
        let mut a = Use::write(res(1));
        a.subresources = (0, 2);
        let mut b = Use::read(res(1));
        b.subresources = (2, 4);
        let f = Frame {
            commands: vec![
                cmd("w", Queue::Graphics, vec![a]),
                cmd("r", Queue::Compute, vec![b]),
            ],
        };
        assert!(plan(&f).unwrap().steps[1].waits.is_empty());
    }

    #[test]
    fn opaque_work_orders_against_everything() {
        let mut o = cmd("opaque", Queue::Compute, vec![]);
        o.opaque = true;
        let f = Frame {
            commands: vec![cmd("a", Queue::Graphics, vec![Use::write(res(1))]), o],
        };
        assert_eq!(plan(&f).unwrap().steps[1].waits, vec![0]);
    }

    #[test]
    fn only_latest_wait_per_producer_queue_is_kept() {
        let f = Frame {
            commands: vec![
                cmd("g1", Queue::Graphics, vec![Use::write(res(1))]),
                cmd("g2", Queue::Graphics, vec![Use::write(res(1))]),
                cmd("c", Queue::Compute, vec![Use::read(res(1))]),
            ],
        };
        assert_eq!(plan(&f).unwrap().steps[2].waits, vec![1]);
    }

    #[test]
    fn command_without_uses_is_rejected() {
        let f = Frame {
            commands: vec![cmd("x", Queue::Graphics, vec![])],
        };
        assert_eq!(plan(&f), Err(PlanError::UnjustifiedCommand { index: 0 }));
    }
}
