//! The shadow plan. Everything here is computed from an observed
//! [`Frame`](crate::model::Frame) and is *proposed* work only: the planner
//! never executes, and the runtime must never adopt a plan before the
//! parallel diff against actual execution has been clean for a review
//! period. Deterministic: the same frame bytes produce the same plan.

use crate::model::{Frame, Queue, Wait};

/// One relaxed wait: `at` waited on a producer whose completion an earlier
/// wait on the same consumer queue already guarantees.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelaxedWait {
    /// Queue carrying the wait.
    pub queue: Queue,
    /// Submission index whose wait would be dropped.
    pub at: u64,
    /// The wait the planner believes already covers this one.
    pub covered_by: Wait,
    /// Why the shadow planner believes the wait can go.
    pub reason: RelaxReason,
}

/// Legal justifications for dropping a wait. Anything not provably one of
/// these stays on the queue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelaxReason {
    /// The same producer submission is awaited twice in one submission.
    DuplicateWait,
    /// An earlier submission on this queue already waits on the same or a
    /// later submission of the same producer queue, so this wait is implied
    /// by fence monotonicity.
    SupersededFence,
}

/// One proposed merge of adjacent same-queue submissions into a single
/// submission that replays the same command buffers in the same order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Merge {
    /// Queue being compacted.
    pub queue: Queue,
    /// Original submission indices forming the merged submission, in order.
    pub members: Vec<u64>,
}

/// The full shadow plan for one frame.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Proposed merges (never overlapping; members sorted).
    pub merges: Vec<Merge>,
    /// Proposed wait relaxations, in discovery order.
    pub relaxed: Vec<RelaxedWait>,
    /// Submission counts before the plan, per queue.
    pub counts_before: [usize; 2],
    /// Submission counts after the plan, per queue.
    pub counts_after: [usize; 2],
}

impl Plan {
    /// Total submissions removed by merging.
    pub fn saved(&self) -> usize {
        self.counts_before.iter().sum::<usize>() - self.counts_after.iter().sum::<usize>()
    }
}

struct KeptWaits<'a> {
    /// Kept waits per submission, aligned with the frame's queue arrays.
    subs: [Vec<Vec<&'a Wait>>; 2],
}

/// Waits that survive relaxation, plus the relaxation record.
fn relax_waits<'a>(frame: &'a Frame, plan: &mut Plan) -> KeptWaits<'a> {
    let mut kept: [Vec<Vec<&Wait>>; 2] = [Vec::new(), Vec::new()];
    for queue in [Queue::Graphics, Queue::Compute] {
        let mut history: Vec<&Wait> = Vec::new();
        for (index, submission) in frame.submissions(queue).iter().enumerate() {
            let index = index as u64;
            let mut mine: Vec<&Wait> = Vec::new();
            'each: for wait in &submission.waits {
                if let Some(producer) = wait.producer {
                    if mine
                        .iter()
                        .any(|k: &&Wait| k.queue == wait.queue && k.producer == Some(producer))
                    {
                        plan.relaxed.push(RelaxedWait {
                            queue,
                            at: index,
                            covered_by: *wait,
                            reason: RelaxReason::DuplicateWait,
                        });
                        continue 'each;
                    }
                    // A fence's values rise with its queue's submission
                    // order, so an earlier kept wait on the same producer
                    // queue with a same-or-later producer index subsumes
                    // this one. Producer indices, not values: the observed
                    // frame is the only ordering evidence the planner has.
                    if let Some(cover) = history.iter().find(|k| {
                        k.queue == wait.queue && k.producer.is_some_and(|p| p >= producer)
                    }) {
                        plan.relaxed.push(RelaxedWait {
                            queue,
                            at: index,
                            covered_by: **cover,
                            reason: RelaxReason::SupersededFence,
                        });
                        continue 'each;
                    }
                }
                mine.push(wait);
            }
            history.extend(mine.iter().copied());
            kept[queue as usize].push(mine);
        }
    }
    KeptWaits { subs: kept }
}

/// The seam between the group beginning at `left` and the submission at
/// `right` may close only when:
///
/// * neither contains an opaque buffer (unknown usage cuts analysis),
/// * `right` has no kept waits at all (a merged batch executes the left
///   lists under the left waits; a wait that belonged at the seam would
///   silently move to the batch start and delay the left side),
/// * nobody anywhere waits on `right` as producer with the same queue's
///   earlier fence... that is, the left group is not a consumed producer:
///   a signal that another queue waits on must stay attached to the same
///   program point. Merged signaling happens after the merged batch, which
///   would move a consumed signal *later* than the recorded execution.
///   Same-queue hazards never block: FIFO list order is preserved.
///
/// These rules are intentionally narrower than "no conflicts observed", so
/// the shadow phase fails safe against unknown consumers.
fn seam_legal(
    frame: &Frame,
    kept: &KeptWaits,
    queue: Queue,
    left_group_start: u64,
    right: u64,
) -> bool {
    let subs = frame.submissions(queue);
    let buffers = |i: u64| subs[i as usize].buffers.iter();
    let opaque = (left_group_start..=right).any(|i| buffers(i).any(|b| b.opaque));
    if opaque {
        return false;
    }
    if !kept.subs[queue as usize][right as usize].is_empty() {
        return false;
    }
    // Any recorded consumer of a signal from inside the merged region
    // blocks the merge, including consumers whose wait was later marked
    // relaxable: dropping or moving their producer signal must never be
    // proposed on the strength of planner judgment alone.
    let left_consumed = [Queue::Graphics, Queue::Compute]
        .into_iter()
        .any(|consumer_queue| {
            frame.submissions(consumer_queue).iter().any(|s| {
                s.waits.iter().any(|w| {
                    w.queue == queue
                        && w.producer
                            .is_some_and(|p| left_group_start <= p && p < right)
                })
            })
        });
    !left_consumed
}

/// Compute the shadow plan for an observed frame.
pub fn shadow_plan(frame: &Frame) -> Plan {
    let mut plan = Plan::default();
    let kept = relax_waits(frame, &mut plan);
    for queue in [Queue::Graphics, Queue::Compute] {
        let subs = frame.submissions(queue);
        plan.counts_before[queue as usize] = subs.len();
        // Greedy left-to-right grouping over adjacent submissions.
        let mut group_start: Vec<u64> = (0..subs.len() as u64).collect();
        for index in 1..subs.len() as u64 {
            let left = group_start[(index - 1) as usize];
            if seam_legal(frame, &kept, queue, left, index) {
                group_start[index as usize] = left;
            }
        }
        let mut groups: Vec<Vec<u64>> = Vec::new();
        for (index, &start) in group_start.iter().enumerate() {
            if groups
                .last()
                .is_some_and(|g: &Vec<u64>| g.first() == Some(&start))
            {
                groups.last_mut().expect("nonempty").push(index as u64);
            } else {
                groups.push(vec![index as u64]);
            }
        }
        plan.counts_after[queue as usize] = groups.len();
        plan.merges.extend(
            groups
                .into_iter()
                .filter(|g| g.len() > 1)
                .map(|members| Merge { queue, members }),
        );
    }
    plan
}
