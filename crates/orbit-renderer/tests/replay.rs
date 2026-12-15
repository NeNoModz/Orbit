//! Synthetic adapter trace. Only the public recording and submit APIs are used.
#![forbid(unsafe_code)]

use orbit_renderer::packet::{
    Binding, Bindings, Cut, FenceValue, LogicalQueue, Packet, Phase, RecordedUse, Work,
};
use orbit_renderer::stream::{Event, Execution, Item, Stream, StreamError, Submission};
use orbit_renderer::{Access, Queue, ResourceId, Use};

const SLOT: Binding = Binding(8);
const COMPUTE: LogicalQueue = LogicalQueue {
    class: Queue::Compute,
    index: 3,
};

fn work<T>(phase: Phase, payload: u64, usage: T) -> Packet<T> {
    Packet::Work(Work {
        payload,
        phase,
        uses: vec![usage],
        opaque: false,
    })
}

fn replay() -> Vec<Submission> {
    let mut stream = Stream::default();
    let old = ResourceId {
        index: 5,
        generation: 1,
    };
    let new = ResourceId {
        generation: 2,
        ..old
    };
    let mut bindings = Bindings::from([(SLOT, old)]);
    let late = RecordedUse::Late {
        binding: SLOT,
        access: Access::Write,
        subresources: (0, 0),
    };
    let fixed = RecordedUse::Fixed(Use::read(old));
    let fence = FenceValue {
        fence: 21,
        value: 3,
    };

    // Close in the opposite order from execution. Preserve even an empty part.
    let b = stream
        .record(9, vec![vec![], vec![work(Phase::Body, 5, fixed)]])
        .unwrap();
    let a = stream
        .record(
            7,
            vec![
                vec![
                    work(Phase::Prelude, 1, fixed),
                    work(Phase::Body, 2, late),
                    Packet::Cut(Cut::BottomMark(31)),
                ],
                vec![
                    Packet::Cut(Cut::MemoryWait(41)),
                    work(Phase::Body, 3, late),
                    work(Phase::Copyback, 4, fixed),
                ],
            ],
        )
        .unwrap();
    let items = [
        Item::Standalone(work(Phase::Setup, 0, fixed)),
        Item::Execute(a),
        Item::Standalone(Packet::Cut(Cut::Signal(fence))),
        Item::Execute(b),
        Item::Execute(a),
    ];
    let first = stream.submit(COMPUTE, &items, &bindings).unwrap();
    bindings.insert(SLOT, new);
    let second = stream.submit(COMPUTE, &items, &bindings).unwrap();
    stream.reset(a).unwrap();
    assert_eq!(
        stream.submit(COMPUTE, &items, &bindings),
        Err(StreamError::InvalidList(a))
    );
    let replacement = stream
        .record(a.id, vec![vec![Packet::Cut(Cut::External(81))]])
        .unwrap();
    assert_ne!(a, replacement);
    let graphics = LogicalQueue {
        class: Queue::Graphics,
        index: 0,
    };
    let third = stream
        .submit(
            graphics,
            &[
                Item::Standalone(Packet::Cut(Cut::Wait(fence))),
                Item::Execute(replacement),
                Item::Standalone(Packet::Cut(Cut::CpuObserve(51))),
                Item::Standalone(Packet::Cut(Cut::Present(61))),
            ],
            &bindings,
        )
        .unwrap();

    // Compare the complete ordered transcript after rebinding, reset and ID reuse.
    use Event::{BeginList, BeginPart, EndList, EndPart, Packet as Emit};
    for (submission, resource, sequence) in [(&first, old, 1), (&second, new, 2)] {
        assert_eq!(submission.sequence(), sequence);
        assert_eq!(submission.queue(), COMPUTE);
        let a0 = Execution {
            list: a,
            ordinal: 0,
        };
        let b1 = Execution {
            list: b,
            ordinal: 1,
        };
        let a2 = Execution {
            list: a,
            ordinal: 2,
        };
        let write = Use::write(resource);
        let read = Use::read(old);
        let expected_a = [
            BeginPart(0),
            Emit(work(Phase::Prelude, 1, read)),
            Emit(work(Phase::Body, 2, write)),
            Emit(Packet::Cut(Cut::BottomMark(31))),
            EndPart(0),
            BeginPart(1),
            Emit(Packet::Cut(Cut::MemoryWait(41))),
            Emit(work(Phase::Body, 3, write)),
            Emit(work(Phase::Copyback, 4, read)),
            EndPart(1),
        ];
        let mut expected = vec![Emit(work(Phase::Setup, 0, read)), BeginList(a0)];
        expected.extend_from_slice(&expected_a);
        expected.extend([
            EndList(a0),
            Emit(Packet::Cut(Cut::Signal(fence))),
            BeginList(b1),
            BeginPart(0),
            EndPart(0),
            BeginPart(1),
            Emit(work(Phase::Body, 5, read)),
            EndPart(1),
            EndList(b1),
            BeginList(a2),
        ]);
        expected.extend(expected_a);
        expected.push(EndList(a2));
        assert_eq!(submission.events(), expected);
    }
    let last = Execution {
        list: replacement,
        ordinal: 0,
    };
    assert_eq!(third.sequence(), 3);
    assert_eq!(third.queue(), graphics);
    assert_eq!(
        third.events(),
        &[
            Emit(Packet::Cut(Cut::Wait(fence))),
            BeginList(last),
            BeginPart(0),
            Emit(Packet::Cut(Cut::External(81))),
            EndPart(0),
            EndList(last),
            Emit(Packet::Cut(Cut::CpuObserve(51))),
            Emit(Packet::Cut(Cut::Present(61))),
        ]
    );
    vec![first, second, third]
}

#[test]
fn replay_is_deterministic_across_sessions() {
    assert_eq!(replay(), replay());
}

#[test]
fn queue_only_submissions_preserve_duplicate_cuts_and_distinct_logical_lanes() {
    let mut stream = Stream::default();
    let point = FenceValue { fence: 4, value: 0 };
    let items = [
        Item::Standalone(Packet::Cut(Cut::Wait(point))),
        Item::Standalone(Packet::Cut(Cut::Wait(point))),
    ];
    for index in 0..4 {
        let queue = LogicalQueue { index, ..COMPUTE };
        let result = stream.submit(queue, &items, &Bindings::new()).unwrap();
        assert_eq!(result.sequence(), u64::from(index) + 1);
        assert_eq!(result.queue(), queue);
        assert_eq!(
            result.events(),
            &[
                Event::Packet(Packet::Cut(Cut::Wait(point))),
                Event::Packet(Packet::Cut(Cut::Wait(point))),
            ]
        );
    }
}
