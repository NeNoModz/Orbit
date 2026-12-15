use orbit_order_diff::{Difference, compare};
use orbit_renderer::copy_batch::{Domain::*, Entry, join, selected};
use orbit_renderer::packet::{Cut, FenceValue};
use std::fmt::Write;

const FENCE: FenceValue = FenceValue {
    fence: 7,
    value: 13,
};
const CUTS: [Entry; 10] = [
    Entry::Cut(Cut::BottomMark(1)),
    Entry::Cut(Cut::Wait(FENCE)),
    Entry::Cut(Cut::Signal(FENCE)),
    Entry::Cut(Cut::MemoryWait(2)),
    Entry::Cut(Cut::CpuObserve(3)),
    Entry::Cut(Cut::External(4)),
    Entry::Cut(Cut::Present(5)),
    Entry::Readback,
    Entry::Label,
    Entry::Unknown,
];

fn upload(heap: bool, submission: u64, queue: usize, lists: usize) -> Entry {
    Entry::Upload {
        submission,
        queue,
        lists,
        domain: if heap { FedHeap } else { UploadedObjects },
    }
}

#[test]
fn only_the_exact_opt_in_allows_batching() {
    for orbit in [false, true] {
        for timing in [false, true] {
            for flag in [
                None,
                Some("0"),
                Some("1"),
                Some("true"),
                Some(" 1"),
                Some("2"),
            ] {
                assert_eq!(
                    selected(orbit, flag, timing),
                    orbit && !timing && flag == Some("1")
                );
            }
        }
    }
}

// Each upload represents one baseline Execute, with its own ordered list
// identities. Compare flattened calls, not simply the original input.
#[derive(Default)]
struct Replay {
    text: String,
    calls: usize,
    sync: usize,
    lists: usize,
}

fn replay(entries: &[Entry], batch: bool) -> Replay {
    let mut out = Replay::default();
    out.text.push_str("orbit-order-v1\nsubmit 1 Copy 0\n");
    let mut at = 0;
    while at < entries.len() {
        let pair = batch && entries.get(at..at + 2).is_some_and(join);
        let end = at + if pair { 2 } else { 1 };
        let packet = &entries[at..end];
        if matches!(packet[0], Entry::Upload { .. }) {
            out.calls += 1;
            for (offset, entry) in packet.iter().enumerate() {
                let Entry::Upload { lists, .. } = entry else {
                    panic!("cut moved into a call")
                };
                for part in 0..*lists {
                    let id = (at + offset + 1) * 100 + part;
                    writeln!(
                        out.text,
                        "list {id} 1 {}\npart 0\nwork Upload {id} 1\nend-part\nend-list",
                        out.lists
                    )
                    .unwrap();
                    out.lists += 1;
                }
            }
        } else {
            let text = match packet[0] {
                Entry::Cut(Cut::BottomMark(_)) => "mark 1",
                Entry::Cut(Cut::Wait(_)) => "wait 7 13",
                Entry::Cut(Cut::Signal(_)) => "signal 7 13",
                Entry::Cut(Cut::MemoryWait(_)) => "memory-wait 2",
                Entry::Cut(Cut::CpuObserve(_)) => "observe 3",
                Entry::Cut(Cut::External(_)) => "external 4",
                Entry::Cut(Cut::Present(_)) => "present 5",
                Entry::Readback => "work Copyback 6 1",
                Entry::Label => "external 7",
                Entry::Unknown => "external 8",
                _ => unreachable!(),
            };
            if text != "work Copyback 6 1" {
                out.sync += 1;
            }
            writeln!(out.text, "{text}").unwrap();
        }
        at = end;
    }
    out.text.push_str("end-submit\nfinish 1\n");
    out
}

fn check(entries: &[Entry]) -> (Replay, Replay) {
    let a = replay(entries, false);
    let b = replay(entries, true);
    assert_eq!(a.sync, b.sync);
    assert_eq!(a.lists, b.lists);
    let readbacks = entries.iter().filter(|&&e| e == Entry::Readback).count();
    assert_eq!(compare(&a.text, &b.text), Ok(a.sync + a.lists + readbacks));
    assert!(b.calls <= a.calls);
    (a, b)
}

#[test]
fn reject_every_interposed_cut_and_ambiguous_pair() {
    let a = upload(false, 1, 1, 1);
    let b = upload(true, 1, 1, 2);
    assert!(join(&[a, b]));
    for cut in CUTS {
        assert!(!join(&[a, cut, b]));
        assert_eq!(check(&[a, cut, b]).1.calls, 2);
        assert_eq!(check(&[cut, a, b, cut]).1.calls, 1);
        assert_eq!(check(&[a, b, cut, a, b]).1.calls, 2);
    }
    for other in [
        a,
        upload(true, 2, 1, 2),
        upload(true, 1, 2, 2),
        upload(true, 1, 1, 16),
        upload(true, 1, 1, 0),
        upload(true, 1, 1, usize::MAX),
    ] {
        assert!(!join(&[a, other]));
    }
    assert!(!join(&[b, a]));
    assert!(!join(&[]));
    assert!(!join(&[a]));
    for (submission, queue) in [(0, 1), (1, 0)] {
        assert!(!join(&[
            upload(false, submission, queue, 1),
            upload(true, submission, queue, 1)
        ]));
    }
    let (reference, candidate) = check(&[a, b, Entry::Cut(Cut::Wait(FENCE))]);
    assert!(matches!(
        compare(&reference.text, &candidate.text.replace("wait 7 13\n", "")),
        Err(Difference::Mismatch { .. })
    ));
}

#[test]
fn randomized_adjacency_replay() {
    let mut seed = 0xb664_1870_u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize
    };
    let (mut calls, mut batched, mut lists, mut sync) = (0, 0, 0, 0);
    for _ in 0..1024 {
        let mut ledger = Vec::new();
        for _ in 0..1 + next() % 48 {
            match next() % 5 {
                0 | 1 => ledger.push(CUTS[next() % CUTS.len()]),
                k => ledger.push(upload(k == 2, 1, 1, 1 + next() % 10)),
            }
        }
        let (a, b) = check(&ledger);
        calls += a.calls;
        batched += b.calls;
        lists += a.lists;
        sync += a.sync;
    }
    assert!(batched < calls);
    println!(
        "1024 synthetic ledgers: {lists} lists, {sync} cuts, {calls} baseline calls, {batched} grouped calls; no hardware timing"
    );
}
