#![forbid(unsafe_code)]

use orbit_renderer::Queue;
use orbit_renderer::packet::{Bindings, LogicalQueue, Packet, Phase, Work};
use orbit_renderer::retirement::{ProgressError, RetireAfter};
use orbit_renderer::stream::{Item, Stream};
use orbit_renderer::timeline::Lane::{Compute, Copy, Graphics};
use orbit_renderer::timeline::{Ledger, TimelineError};

const QUEUE: LogicalQueue = LogicalQueue {
    class: Queue::Graphics,
    index: 0,
};

#[test]
fn landing_requires_all_producers_then_an_explicit_cpu_commit() {
    let mut stream = Stream::default();
    let work = Item::Standalone(Packet::Work(Work {
        payload: 1,
        phase: Phase::Copyback,
        opaque: true,
        uses: vec![],
    }));
    let first = stream.submit(QUEUE, &[work], &Bindings::new()).unwrap();
    let second = stream.submit(QUEUE, &[], &Bindings::new()).unwrap();
    let mut ledger = Ledger::new(10);
    let g = ledger.issue(Graphics, &[]).unwrap().signal;
    let c = ledger.issue(Copy, &[]).unwrap().signal;
    let stale = Ledger::new(9).issue(Copy, &[]).unwrap().signal;
    assert_eq!(
        ledger.register_landing(&second, &[]),
        Err(ProgressError::OutOfOrder)
    );
    assert_eq!(
        ledger.register_landing(&first, &[]),
        Err(ProgressError::MissingProducer)
    );
    assert_eq!(
        ledger.register_landing(&first, &[g, stale]),
        Err(ProgressError::Timeline(TimelineError::ForeignEpoch))
    );
    let a = ledger.register_landing(&first, &[g, c]).unwrap();
    let b = ledger.register_landing(&second, &[]).unwrap();
    let needs = RetireAfter {
        cpu: Some(a),
        ..Default::default()
    };
    assert_eq!(ledger.can_land(a), Err(ProgressError::GpuPending(g)));
    ledger.observe(g).unwrap();
    assert_eq!(ledger.landed(a), Err(ProgressError::GpuPending(c)));
    assert_eq!(ledger.landed(b), Err(ProgressError::OutOfOrder));
    ledger.observe(c).unwrap();
    assert_eq!(ledger.can_land(a), Ok(()));
    assert!(!ledger.ready(&needs));
    ledger.landed(a).unwrap();
    assert!(ledger.ready(&needs));
    assert_eq!(ledger.landed(a), Err(ProgressError::OutOfOrder));
    ledger.landed(b).unwrap();
}

#[test]
fn display_cannot_skip_a_frame_and_fg_cannot_substitute_for_it() {
    let mut ledger = Ledger::new(19);
    let a = ledger.issue_display().unwrap();
    let b = ledger.issue_display().unwrap();
    let fg = ledger.issue_generation().unwrap();
    let later = ledger.issue_generation().unwrap();
    let needs = RetireAfter {
        generation: Some(fg),
        display: Some(b),
        ..Default::default()
    };
    ledger.observe_generation(later).unwrap();
    assert_eq!(ledger.displayed(b), Err(ProgressError::OutOfOrder));
    ledger.displayed(a).unwrap();
    assert!(!ledger.ready(&needs));
    ledger.displayed(b).unwrap();
    assert!(ledger.ready(&needs));
}

// Six independent counters: graphics, compute, copy, CPU, generation, display.
// Control-only submissions keep CPU progress independent in the truth table.
fn issue(ledger: &mut Ledger, stream: &mut Stream) -> RetireAfter {
    let submission = stream.submit(QUEUE, &[], &Bindings::new()).unwrap();
    RetireAfter {
        queues: [Graphics, Compute, Copy]
            .map(|lane| ledger.issue(lane, &[]).unwrap().signal)
            .to_vec(),
        cpu: Some(ledger.register_landing(&submission, &[]).unwrap()),
        generation: Some(ledger.issue_generation().unwrap()),
        display: Some(ledger.issue_display().unwrap()),
    }
}

fn advance(ledger: &mut Ledger, ticket: &RetireAfter, domain: usize) {
    match domain {
        0..=2 => ledger.observe(ticket.queues[domain]).unwrap(),
        3 => ledger.landed(ticket.cpu.unwrap()).unwrap(),
        4 => ledger
            .observe_generation(ticket.generation.unwrap())
            .unwrap(),
        5 => ledger.displayed(ticket.display.unwrap()).unwrap(),
        _ => unreachable!(),
    }
}

#[test]
fn all_4096_requirement_and_progress_masks_match_set_inclusion() {
    for completed in 0u32..64 {
        let mut ledger = Ledger::new(1);
        let full = issue(&mut ledger, &mut Stream::default());
        for d in 0..6 {
            if completed & (1 << d) != 0 {
                advance(&mut ledger, &full, d);
            }
        }
        for required in 0u32..64 {
            let needs = RetireAfter {
                queues: full
                    .queues
                    .iter()
                    .enumerate()
                    .filter_map(|(d, p)| (required & (1 << d) != 0).then_some(*p))
                    .collect(),
                cpu: full.cpu.filter(|_| required & 8 != 0),
                generation: full.generation.filter(|_| required & 16 != 0),
                display: full.display.filter(|_| required & 32 != 0),
            };
            assert_eq!(
                ledger.ready(&needs),
                required & !completed == 0,
                "required={required:b} completed={completed:b}"
            );
        }
    }
}

#[test]
fn stale_tokens_never_match_equal_values_in_a_new_epoch() {
    let stale = issue(&mut Ledger::new(4), &mut Stream::default());
    let mut ledger = Ledger::new(5);
    let current = issue(&mut ledger, &mut Stream::default());
    let error = Err(ProgressError::Timeline(TimelineError::ForeignEpoch));
    assert_eq!(ledger.landed(stale.cpu.unwrap()), error);
    assert_eq!(ledger.observe_generation(stale.generation.unwrap()), error);
    assert_eq!(ledger.displayed(stale.display.unwrap()), error);
    for d in 0..6 {
        advance(&mut ledger, &current, d);
    }
    assert!(ledger.ready(&current));
    for d in 0..6 {
        let mut mixed = current.clone();
        match d {
            0..=2 => mixed.queues[d] = stale.queues[d],
            3 => mixed.cpu = stale.cpu,
            4 => mixed.generation = stale.generation,
            _ => mixed.display = stale.display,
        }
        assert!(!ledger.ready(&mixed));
    }
}

#[test]
fn seeded_interleavings_match_six_independent_watermarks() {
    let mut seed = 0x7e63_32c1u32;
    let mut pick = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % limit
    };
    for epoch in 1..=64 {
        let mut ledger = Ledger::new(epoch);
        let mut stream = Stream::default();
        let tickets: Vec<_> = (0..32).map(|_| issue(&mut ledger, &mut stream)).collect();
        let mut observed = [0usize; 6];
        for _ in 0..192 {
            let mut domain = pick(6);
            while observed[domain] == tickets.len() {
                domain = (domain + 1) % 6;
            }
            advance(&mut ledger, &tickets[observed[domain]], domain);
            observed[domain] += 1;
            let index: [usize; 6] = std::array::from_fn(|_| pick(tickets.len()));
            let needs = RetireAfter {
                queues: (0..3).map(|d| tickets[index[d]].queues[d]).collect(),
                cpu: tickets[index[3]].cpu,
                generation: tickets[index[4]].generation,
                display: tickets[index[5]].display,
            };
            assert_eq!(ledger.ready(&needs), (0..6).all(|d| observed[d] > index[d]));
        }
        assert!(tickets.iter().all(|t| ledger.ready(t)));
    }
}
