//! Deterministic replay validation. Neither the planner nor this checker
//! measures time: each command buffer costs one unit, queues are FIFO, and
//! a wait delays a group until its producer group finished. The point is
//! structural proof that a plan preserves every ordering the recorded
//! execution had, not a performance model.

use crate::model::{Frame, Queue};
use crate::plan::Plan;
use std::collections::{BTreeMap, HashMap};

/// One ordering rule a plan would break.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Violation {
    /// Planned buffer sequence differs from the recorded sequence.
    BufferOrderChanged {
        /// Queue whose buffer order changed.
        queue: Queue,
    },
    /// A consumer group could start before its producer group finished.
    WaitNotHonored {
        /// Consumer queue and submission index.
        consumer: (Queue, u64),
        /// Producer queue and submission index.
        producer: (Queue, u64),
    },
    /// The plan would start this submission's group later than the actual
    /// execution started it: added delay on a recorded edge.
    AddedDelay {
        /// Queue and submission index delayed.
        at: (Queue, u64),
    },
    /// The planned schedule cannot advance: a wait cycle exists that only
    /// the plan introduced (the actual frame replayed fine).
    PlanDeadlocks,
}

/// Group start keyed by submission index; every member shares the group's
/// times. Producer completion is tracked per member in `group_end_of`.
struct Timeline {
    start: [Vec<u64>; 2],
    group_end_of: HashMap<(Queue, u64), u64>,
}

/// Replay the frame with a grouping function (`identity` replays the
/// actual execution). `None` if the schedule deadlocks.
fn replay(frame: &Frame, group_of: impl Fn(Queue, u64) -> u64) -> Option<Timeline> {
    let mut start: [Vec<u64>; 2] = [Vec::new(), Vec::new()];
    let mut group_end_of: HashMap<(Queue, u64), u64> = HashMap::new();
    let mut next = [0u64, 0];
    let mut clock = [0u64, 0];
    let total = frame.queues[0].len() + frame.queues[1].len();
    for _ in 0..total {
        let mut advanced = false;
        if frame
            .queues
            .iter()
            .enumerate()
            .all(|(qi, subs)| next[qi] as usize >= subs.len())
        {
            break; // everything scheduled: done, not deadlocked
        }
        for queue in [Queue::Graphics, Queue::Compute] {
            let qi = queue as usize;
            let index = next[qi];
            if index as usize >= frame.submissions(queue).len() {
                continue; // this queue is done; the other may still move
            }
            let group = group_of(queue, index);
            // Gather the group tail (members are always contiguous).
            let mut members = vec![index];
            let mut scan = index + 1;
            while frame.submissions(queue).get(scan as usize).is_some() {
                if group_of(queue, scan) == group {
                    members.push(scan);
                    scan += 1;
                } else {
                    break;
                }
            }
            let mut ready = clock[qi];
            let mut blocked = false;
            for &member in &members {
                for wait in &frame.submissions(queue)[member as usize].waits {
                    let Some(p) = wait.producer else { continue };
                    if wait.queue == queue {
                        continue; // same-queue order is the queue itself
                    }
                    match group_end_of.get(&(wait.queue, p)).copied() {
                        Some(pe) => ready = ready.max(pe),
                        None => blocked = true, // producer not scheduled yet
                    }
                }
            }
            if blocked {
                continue; // try the other queue first
            }
            let length: u64 = members
                .iter()
                .map(|&m| frame.submissions(queue)[m as usize].buffers.len() as u64)
                .sum();
            let group_end = ready + length;
            for &member in &members {
                group_end_of.insert((queue, member), group_end);
                start[qi].push(ready);
            }
            next[qi] += members.len() as u64;
            clock[qi] = clock[qi].max(group_end);
            advanced = true;
        }
        if !advanced {
            return None; // no queue could move: the wait graph closed a cycle
        }
    }
    Some(Timeline {
        start,
        group_end_of,
    })
}

/// Prove a plan preserves the recorded execution's ordering. Returns every
/// violation found; empty means the plan is a safe candidate for the later
/// live parallel-diff phase (never sufficient alone: see the crate docs).
pub fn validate(frame: &Frame, plan: &Plan) -> Vec<Violation> {
    let mut group_of_map: BTreeMap<(Queue, u64), u64> = BTreeMap::new();
    for merge in &plan.merges {
        for &member in &merge.members {
            group_of_map.insert((merge.queue, member), merge.members[0]);
        }
    }
    let group_of =
        |queue: Queue, index: u64| group_of_map.get(&(queue, index)).copied().unwrap_or(index);
    let mut out = Vec::new();
    let Some(actual) = replay(frame, |_, i| i) else {
        // The recorded execution itself cannot replay: the record is junk,
        // which the report must surface rather than plan around.
        out.push(Violation::PlanDeadlocks);
        return out;
    };
    let Some(planned) = replay(frame, group_of) else {
        out.push(Violation::PlanDeadlocks);
        return out;
    };

    for queue in [Queue::Graphics, Queue::Compute] {
        // Buffer sequence: the plan may only concatenate, never reorder.
        let recorded: Vec<&str> = frame
            .submissions(queue)
            .iter()
            .flat_map(|s| s.buffers.iter().map(|b| b.label.as_str()))
            .collect();
        let mut planned_labels: Vec<&str> = Vec::new();
        let mut seen: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for (index, _) in frame.submissions(queue).iter().enumerate() {
            seen.entry(group_of(queue, index as u64))
                .or_default()
                .push(index as u64);
        }
        for members in seen.values() {
            for &index in members {
                planned_labels.extend(
                    frame.submissions(queue)[index as usize]
                        .buffers
                        .iter()
                        .map(|b| b.label.as_str()),
                );
            }
        }
        if planned_labels != recorded {
            out.push(Violation::BufferOrderChanged { queue });
        }
        for (index, submission) in frame.submissions(queue).iter().enumerate() {
            let index = index as u64;
            if planned.start[queue as usize][index as usize]
                > actual.start[queue as usize][index as usize]
            {
                out.push(Violation::AddedDelay { at: (queue, index) });
            }
            for wait in &submission.waits {
                if let (Some(p), true) = (wait.producer, wait.queue != queue) {
                    let producer_end = planned.group_end_of.get(&(wait.queue, p)).copied();
                    let consumer_start = planned.start[queue as usize][index as usize];
                    if producer_end.is_some_and(|pe| consumer_start < pe) {
                        out.push(Violation::WaitNotHonored {
                            consumer: (queue, index),
                            producer: (wait.queue, p),
                        });
                    }
                }
            }
        }
    }
    out
}
