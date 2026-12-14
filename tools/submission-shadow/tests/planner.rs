//! Planner behavior and validation safety nets. Fixtures are synthetic but
//! shaped like the recorded frames in docs/Batch-Shader-Optimization.md
//! (many small same-queue submissions, a few cross-queue sync edges).

use orbit_shadow::model::{Buffer, Frame, Queue, Submission, Wait};
use orbit_shadow::plan::{Merge, RelaxReason, shadow_plan};
use orbit_shadow::validate::{Violation, validate};

fn sub(buffers: &[&str]) -> Submission {
    Submission {
        buffers: buffers
            .iter()
            .map(|b| Buffer::known(*b, [format!("in-{b}")], [format!("out-{b}")]))
            .collect(),
        waits: Vec::new(),
    }
}

fn wait(queue: Queue, producer: u64) -> Wait {
    Wait {
        queue,
        producer: Some(producer),
        debug_only: false,
    }
}

fn frame(graphics: Vec<Submission>, compute: Vec<Submission>) -> Frame {
    let mut frame = Frame::default();
    frame.queues[Queue::Graphics as usize] = graphics;
    frame.queues[Queue::Compute as usize] = compute;
    frame
}

#[test]
fn free_adjacent_submissions_merge() {
    let f = frame(vec![sub(&["a"]), sub(&["b"]), sub(&["c"])], vec![]);
    let plan = shadow_plan(&f);
    assert_eq!(
        plan.merges,
        vec![Merge {
            queue: Queue::Graphics,
            members: vec![0, 1, 2]
        }]
    );
    assert_eq!(plan.counts_after[Queue::Graphics as usize], 1);
    assert!(validate(&f, &plan).is_empty());
}

#[test]
fn consumed_signal_blocks_the_seam() {
    // gfx:0 produces work cmp waits on; merging gfx:0 into a later batch
    // would move its signal past the consumer's recorded position.
    let mut f = frame(vec![sub(&["a"]), sub(&["b"])], vec![sub(&["c"])]);
    f.queues[Queue::Compute as usize][0]
        .waits
        .push(wait(Queue::Graphics, 0));
    let plan = shadow_plan(&f);
    assert!(plan.merges.is_empty());
    assert!(validate(&f, &plan).is_empty());
}

#[test]
fn a_kept_wait_blocks_merging_onto_it() {
    let mut f = frame(vec![sub(&["a"]), sub(&["b"])], vec![sub(&["c"])]);
    f.queues[Queue::Graphics as usize][1]
        .waits
        .push(wait(Queue::Compute, 0));
    let plan = shadow_plan(&f);
    assert!(plan.merges.is_empty());
    assert!(validate(&f, &plan).is_empty());
}

#[test]
fn duplicate_wait_is_relaxed() {
    let mut f = frame(vec![sub(&["a"])], vec![sub(&["c"])]);
    f.queues[Queue::Graphics as usize][0]
        .waits
        .extend([wait(Queue::Compute, 0), wait(Queue::Compute, 0)]);
    let plan = shadow_plan(&f);
    assert_eq!(plan.relaxed.len(), 1);
    assert_eq!(plan.relaxed[0].reason, RelaxReason::DuplicateWait);
    assert!(validate(&f, &plan).is_empty());
}

#[test]
fn superseded_fence_is_relaxed() {
    // gfx waits on cmp:1 (later) at submission 0, then on cmp:0 (earlier)
    // at submission 1: the second wait is implied by the first.
    let mut f = frame(
        vec![sub(&["a"]), sub(&["b"])],
        vec![sub(&["c"]), sub(&["d"])],
    );
    f.queues[Queue::Graphics as usize][0]
        .waits
        .push(wait(Queue::Compute, 1));
    f.queues[Queue::Graphics as usize][1]
        .waits
        .push(wait(Queue::Compute, 0));
    let plan = shadow_plan(&f);
    assert_eq!(plan.relaxed.len(), 1);
    assert_eq!(plan.relaxed[0].reason, RelaxReason::SupersededFence);
    assert_eq!(plan.relaxed[0].at, 1);
    assert!(validate(&f, &plan).is_empty());
}

#[test]
fn opaque_buffers_cut_merge_windows() {
    let mut middle = sub(&["imported"]);
    middle.buffers[0].opaque = true;
    let f = frame(vec![sub(&["a"]), middle, sub(&["c"])], vec![]);
    let plan = shadow_plan(&f);
    assert!(plan.merges.is_empty());
    assert!(validate(&f, &plan).is_empty());
}

#[test]
fn planning_is_deterministic() {
    let mut f = frame(
        vec![sub(&["a"]), sub(&["b"]), sub(&["c"]), sub(&["d"])],
        vec![sub(&["e"]), sub(&["f"]), sub(&["g"])],
    );
    f.queues[Queue::Graphics as usize][3]
        .waits
        .push(wait(Queue::Compute, 2));
    let first = shadow_plan(&f);
    let second = shadow_plan(&f);
    assert_eq!(format!("{first:?}"), format!("{second:?}"));
    assert!(validate(&f, &first).is_empty());
}

#[test]
fn batch_optimization_shaped_frame() {
    // Shape from docs/Batch-Shader-Optimization.md: many small same-queue
    // submissions, a handful of real cross-queue edges. 11 gfx + 8 cmp.
    let graphics: Vec<Submission> = (0..11).map(|i| sub(&[&format!("gfx-{i}")])).collect();
    let compute: Vec<Submission> = (0..8).map(|i| sub(&[&format!("cmp-{i}")])).collect();
    let mut f = frame(graphics, compute);
    // Real edges: gfx waits on cmp uploads; cmp waits on gfx reduction.
    f.queues[Queue::Graphics as usize][6]
        .waits
        .push(wait(Queue::Compute, 5));
    f.queues[Queue::Compute as usize][7]
        .waits
        .push(wait(Queue::Graphics, 4));
    let plan = shadow_plan(&f);
    assert!(validate(&f, &plan).is_empty());
    // Graphics: seam into 4 is legal (consumer cmp:7 waits on gfx:4, and 4
    // is outside [0,4)), so 0..4 merge; the next seam is blocked because
    // the left group 0..4 contains the consumed producer 4; gfx:6 keeps its
    // cross wait but may still merge onto 7..10 => groups {0..4} {5} {6..10}.
    assert_eq!(
        plan.counts_after[Queue::Graphics as usize],
        3,
        "got plan {plan:?}"
    );
    // Compute: 0..5 merge; gfx:6 waits on consumed cmp:5 so the seam into 6
    // is blocked; cmp:7 keeps its cross wait => groups {0..5} {6} {7}.
    assert_eq!(
        plan.counts_after[Queue::Compute as usize],
        3,
        "got plan {plan:?}"
    );
    assert_eq!(plan.saved(), (11 + 8) - 6);
}

#[test]
fn handcrafted_bad_plan_is_caught() {
    // Bypass the planner: merge across a consumed signal and demand the
    // validator say no (the planner would never propose this). The consumer
    // queue is empty, so it starts the moment its producer signals: a moved
    // signal shows up as added delay.
    let mut f = frame(
        vec![
            sub(&["a", "a2", "a3"]),
            sub(&["slow-b", "sb2", "sb3", "sb4", "sb5"]),
        ],
        vec![sub(&["c"])],
    );
    f.queues[Queue::Compute as usize][0]
        .waits
        .push(wait(Queue::Graphics, 0));
    let actual = orbit_shadow::validate::validate(&f, &orbit_shadow::plan::Plan::default());
    assert!(actual.is_empty());
    let bad = orbit_shadow::plan::Plan {
        merges: vec![Merge {
            queue: Queue::Graphics,
            members: vec![0, 1],
        }],
        relaxed: Vec::new(),
        counts_before: [2, 1],
        counts_after: [1, 1],
    };
    let violations = validate(&f, &bad);
    assert!(
        violations.contains(&Violation::AddedDelay {
            at: (Queue::Compute, 0)
        }),
        "expected AddedDelay on the consumer, got {violations:?}"
    );
}

#[test]
fn fuzz_small_frames_always_validate() {
    // xorshift64* over both queues: random waits (some duplicated, some
    // superseded), random opaque buffers. Every plan must replay clean.
    let mut rng = 0x243F6A8885A308D3u64;
    let mut next = move || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    for _ in 0..64 {
        let g_count = 1 + next() % 6;
        let c_count = 1 + next() % 6;
        // Waits reference only producers that precede the consumer in the
        // interleaved global order gfx[i]=2i, cmp[j]=2j+1, so generated
        // frames are always schedulable (real engines cannot submit cycles).
        let mut build = |tag: &str, count: u64, other_count: u64| -> Vec<Submission> {
            (0..count)
                .map(|i| {
                    let mut s = sub(&[&format!("{tag}-{i}")]);
                    if next() % 7 == 0 {
                        s.buffers[0].opaque = true;
                    }
                    let latest = if tag == "g" {
                        i
                    } else {
                        i.min(other_count - 1) + 1
                    };
                    if latest > 0 && next() % 3 == 0 {
                        let other = if tag == "g" {
                            Queue::Compute
                        } else {
                            Queue::Graphics
                        };
                        let producer = next() % latest;
                        if producer < other_count {
                            s.waits.push(wait(other, producer));
                            if next() % 2 == 0 {
                                // duplicate the last wait on purpose
                                s.waits.push(*s.waits.last().expect("just pushed"));
                            }
                        }
                    }
                    s
                })
                .collect()
        };
        let f = frame(build("g", g_count, c_count), build("c", c_count, g_count));
        let plan = shadow_plan(&f);
        let violations = validate(&f, &plan);
        assert!(
            violations.is_empty(),
            "frame {f:?}\nplan {plan:?}\n{violations:?}"
        );
        // Merges only ever concatenate contiguous same-queue submissions.
        for merge in &plan.merges {
            assert!(merge.members.windows(2).all(|w| w[1] == w[0] + 1));
        }
    }
}
