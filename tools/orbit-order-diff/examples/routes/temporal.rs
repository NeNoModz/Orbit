//! A deliberately closed vocabulary for synthetic temporal captures. These
//! are logical IDs, not native SDK bindings, GPU completion or memory holds.
use super::Input;
use orbit_renderer::packet::{
    Binding, Bindings, Cut, LogicalQueue, Packet, Phase, RecordedUse, Work,
};
use orbit_renderer::stream::{Event, Item, Stream, Submission};
use orbit_renderer::{Access, Queue, ResourceId, Use};

const RESET: u64 = 1;
const PRE_UI: u64 = 2;
const CAPTURE: u64 = 3;

#[derive(Debug, PartialEq, Eq)]
struct Capture {
    frame: u64,
    color: ResourceId,
    depth: ResourceId,
    motion: ResourceId,
    reset: bool,
}

fn extract(submission: &Submission) -> Result<Capture, &'static str> {
    if submission.queue().class != Queue::Graphics {
        return Err("wrong capture queue");
    }
    let mut reset = false;
    let mut capture = None;
    let mut sealed = false;
    let mut presented = false;
    for event in submission.events() {
        let Event::Packet(packet) = event else {
            continue;
        };
        match packet {
            Packet::Cut(Cut::External(RESET)) if capture.is_none() => reset = true,
            Packet::Work(work)
                if capture.is_none()
                    && work.payload == PRE_UI
                    && !work.opaque
                    && work.phase == Phase::Body =>
            {
                let [color, depth, motion] = work.uses.as_slice() else {
                    return Err("incomplete pre-UI capture");
                };
                if work
                    .uses
                    .iter()
                    .any(|u| *u != Use::read(u.resource) || u.resource.generation == 0)
                    || color.resource == depth.resource
                    || depth.resource == motion.resource
                    || color.resource == motion.resource
                {
                    return Err("invalid temporal planes");
                }
                capture = Some(Capture {
                    frame: submission.sequence(),
                    color: color.resource,
                    depth: depth.resource,
                    motion: motion.resource,
                    reset,
                });
            }
            Packet::Cut(Cut::External(CAPTURE)) if capture.is_some() && !sealed => sealed = true,
            Packet::Cut(Cut::Present(id))
                if sealed && !presented && *id == submission.sequence() =>
            {
                presented = true;
            }
            _ => return Err("unrecognized or out-of-order temporal packet"),
        }
    }
    if !presented {
        return Err("missing presentation boundary");
    }
    capture.ok_or("missing capture")
}

const QUEUE: LogicalQueue = LogicalQueue {
    class: Queue::Graphics,
    index: 0,
};

fn planes() -> Packet<RecordedUse> {
    Packet::Work(Work {
        payload: PRE_UI,
        phase: Phase::Body,
        uses: (0..3)
            .map(|slot| RecordedUse::Late {
                binding: Binding(slot),
                access: Access::Read,
                subresources: (0, 0),
            })
            .collect(),
        opaque: false,
    })
}

fn bindings(generation: u32) -> Bindings {
    (0..3)
        .map(|index| (Binding(u64::from(index)), ResourceId { index, generation }))
        .collect()
}

fn cut(cut: Cut) -> Item {
    Item::Standalone(Packet::Cut(cut))
}

fn from_submission(
    mut input: Input,
    submission: &Submission,
    expected: &Bindings,
) -> Result<Input, &'static str> {
    let capture = extract(submission)?;
    if input.submitted != Some(capture.frame) {
        return Err("stale submission");
    }
    for (slot, plane) in [capture.color, capture.depth, capture.motion]
        .into_iter()
        .enumerate()
    {
        if expected.get(&Binding(slot as u64)) != Some(&plane) {
            return Err("wrong temporal plane or generation");
        }
    }
    input.temporal_id = Some(capture.frame);
    input.reset = capture.reset;
    Ok(input)
}

pub(super) fn fixture(mut input: Input) -> Input {
    let mut stream = Stream::default();
    let list = stream
        .record(1, vec![vec![planes(), Packet::Cut(Cut::External(CAPTURE))]])
        .unwrap();
    let submission = stream
        .submit(
            QUEUE,
            &[
                cut(Cut::External(RESET)),
                Item::Execute(list),
                cut(Cut::Present(1)),
            ],
            &bindings(1),
        )
        .unwrap();
    input.submitted = Some(submission.sequence());
    from_submission(input, &submission, &bindings(1)).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Output, Owner, Scale};

    #[test]
    fn recording_is_reused_but_planes_and_reset_belong_to_one_submission() {
        let mut stream = Stream::default();
        let list = stream
            .record(8, vec![vec![planes(), Packet::Cut(Cut::External(CAPTURE))]])
            .unwrap();
        let first = stream
            .submit(
                QUEUE,
                &[
                    cut(Cut::External(RESET)),
                    Item::Execute(list),
                    cut(Cut::Present(1)),
                ],
                &bindings(4),
            )
            .unwrap();
        let second = stream
            .submit(
                QUEUE,
                &[Item::Execute(list), cut(Cut::Present(2))],
                &bindings(5),
            )
            .unwrap();
        let a = extract(&first).unwrap();
        let b = extract(&second).unwrap();
        assert!(a.reset && !b.reset);
        assert_eq!(
            [a.color.generation, a.depth.generation, a.motion.generation],
            [4; 3]
        );
        assert_eq!(
            [b.color.generation, b.depth.generation, b.motion.generation],
            [5; 3]
        );
        let mut stale = crate::fixture(Owner::IntelProxy, Scale::Native, Output::Sdr);
        stale.submitted = Some(1);
        assert!(from_submission(stale, &second, &bindings(5)).is_err());
        stale.submitted = Some(2);
        assert!(from_submission(stale, &second, &bindings(4)).is_err());
        let mut swapped = bindings(5);
        swapped.insert(Binding(1), b.motion);
        swapped.insert(Binding(2), b.depth);
        assert!(from_submission(stale, &second, &swapped).is_err());
        assert!(!from_submission(stale, &second, &bindings(5)).unwrap().reset);
    }

    #[test]
    fn missing_or_ambiguous_temporal_evidence_is_rejected() {
        let read = Item::Standalone(planes());
        let seal = cut(Cut::External(CAPTURE));
        let present = cut(Cut::Present(1));
        for items in [
            vec![read.clone(), present.clone()],
            vec![read.clone(), seal.clone(), cut(Cut::Present(2))],
            vec![
                read.clone(),
                seal.clone(),
                cut(Cut::External(RESET)),
                present.clone(),
            ],
            vec![present.clone(), read.clone(), seal.clone()],
            vec![read.clone(), read.clone(), seal.clone(), present.clone()],
        ] {
            let submission = Stream::default()
                .submit(QUEUE, &items, &bindings(1))
                .unwrap();
            assert!(extract(&submission).is_err());
        }
        let mut duplicated = bindings(1);
        duplicated.insert(Binding(2), duplicated[&Binding(1)]);
        let submission = Stream::default()
            .submit(QUEUE, &[read, seal, present], &duplicated)
            .unwrap();
        assert!(extract(&submission).is_err());
    }
}
