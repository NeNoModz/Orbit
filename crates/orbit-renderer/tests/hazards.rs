#![forbid(unsafe_code)]

use Lane::{Compute, Copy, Graphics};
use Layout::{CopyDest, CopySource, ShaderRead, Uav};
use Owner::{Imported, Orbit};
use orbit_renderer::state::{
    Backing, Barrier, CompileError, Compiler, Layout, Op, Owner, Span, States,
};
use orbit_renderer::timeline::{Lane, Ledger, TimelineError};
use orbit_renderer::{Access, ResourceId, Use};

const A: ResourceId = ResourceId {
    index: 4,
    generation: 1,
};
const B: ResourceId = ResourceId {
    index: 4,
    generation: 2,
};
const TWIN: ResourceId = ResourceId {
    index: 9,
    generation: 1,
};

fn fixture() -> (Compiler, Ledger) {
    let ledger = Ledger::new(1);
    let mut states = States::default();
    let memory = Backing {
        allocation: 7,
        start: 0,
        end: 32,
    };
    states.register(A, memory, true, &[ShaderRead; 4]).unwrap();
    states.register(B, memory, false, &[CopyDest; 4]).unwrap();
    states
        .register(
            TWIN,
            Backing {
                allocation: 8,
                ..memory
            },
            true,
            &[CopyDest; 4],
        )
        .unwrap();
    (Compiler::new(states, &ledger), ledger)
}

fn access(resource: ResourceId, range: (u32, u32), access: Access, layout: Layout) -> Op {
    Op::Access {
        usage: Use {
            resource,
            access,
            subresources: range,
        },
        layout,
    }
}

#[test]
fn wait_for_all_readers_before_a_layout_change_but_not_disjoint_mips() {
    let (mut compiler, mut ledger) = fixture();
    let read = access(A, (0, 1), Access::Read, ShaderRead);
    let a = compiler
        .compile(&mut ledger, Graphics, Imported, &[read], &[])
        .unwrap();
    let b = compiler
        .compile(&mut ledger, Compute, Imported, &[read], &[])
        .unwrap();
    assert!(b.boundary.waits.is_empty());
    let separate = access(A, (1, 2), Access::Read, CopySource);
    let other = compiler
        .compile(&mut ledger, Copy, Orbit, &[separate], &[])
        .unwrap();
    assert!(other.boundary.waits.is_empty());
    let twin = Op::TwinCopy {
        source: Span {
            id: A,
            range: (0, 1),
        },
        destination: Span {
            id: TWIN,
            range: (0, 1),
        },
    };
    let c = compiler
        .compile(&mut ledger, Copy, Orbit, &[twin], &[])
        .unwrap();
    assert_eq!(c.boundary.waits, [a.boundary.signal, b.boundary.signal]);
    let read_back = access(TWIN, (0, 1), Access::Read, ShaderRead);
    let d = compiler
        .compile(&mut ledger, Graphics, Orbit, &[read_back], &[])
        .unwrap();
    assert_eq!(d.boundary.waits, [c.boundary.signal]);
    assert_eq!(compiler.states().layout(A, 0), Ok(CopySource));
    assert_eq!(compiler.states().layout(TWIN, 0), Ok(ShaderRead));
}

#[test]
fn opaque_and_alias_fences_cover_external_work_and_future_consumers() {
    let (mut compiler, mut ledger) = fixture();
    let setup = ledger.issue(Copy, &[]).unwrap().signal;
    let read = access(A, (0, 1), Access::Read, ShaderRead);
    let a = compiler
        .compile(&mut ledger, Compute, Orbit, &[read], &[])
        .unwrap();
    let opaque = compiler
        .compile(
            &mut ledger,
            Graphics,
            Imported,
            &[Op::OpaqueRestored(9)],
            &[],
        )
        .unwrap();
    assert_eq!(opaque.boundary.waits, [a.boundary.signal, setup]);
    let b = compiler
        .compile(&mut ledger, Compute, Imported, &[read], &[])
        .unwrap();
    assert_eq!(b.boundary.waits, [opaque.boundary.signal]);
    let handoff = Op::Barrier(Barrier::Alias {
        from: A,
        to: B,
        entry: CopyDest,
    });
    let alias = compiler
        .compile(&mut ledger, Copy, Imported, &[handoff], &[])
        .unwrap();
    assert_eq!(
        alias.boundary.waits,
        [opaque.boundary.signal, b.boundary.signal]
    );
    let use_b = access(B, (3, 4), Access::Write, CopyDest);
    let next = compiler
        .compile(&mut ledger, Graphics, Imported, &[use_b], &[])
        .unwrap();
    assert_eq!(next.boundary.waits, [alias.boundary.signal]);
    assert!(compiler.states().layout(A, 0).is_err());
}

#[test]
fn failed_validation_or_foreign_point_does_not_publish_state_or_advance_signal() {
    let (mut compiler, mut ledger) = fixture();
    let bad = Ledger::new(2).issue(Copy, &[]).unwrap().signal;
    let write = access(A, (0, 1), Access::Write, Uav);
    assert!(matches!(
        compiler.compile(&mut ledger, Graphics, Imported, &[write], &[]),
        Err(CompileError::State(_))
    ));
    assert_eq!(
        compiler.compile(&mut ledger, Graphics, Orbit, &[write], &[bad]),
        Err(CompileError::Timeline(TimelineError::ForeignEpoch))
    );
    assert_eq!(compiler.states().layout(A, 0), Ok(ShaderRead));
    let setup = ledger.issue(Copy, &[]).unwrap().signal;
    let first = compiler
        .compile(&mut ledger, Graphics, Orbit, &[write], &[setup])
        .unwrap();
    assert_eq!(first.boundary.signal.value(), 1);
    assert_eq!(first.boundary.waits, [setup]);
    let second = compiler
        .compile(&mut ledger, Compute, Orbit, &[write], &[])
        .unwrap();
    assert_eq!(
        second.operations,
        [
            Op::Barrier(Barrier::Uav(Span {
                id: A,
                range: (0, 1)
            })),
            write
        ]
    );
    assert_eq!(second.boundary.waits, [first.boundary.signal]);
}

#[test]
fn seeded_ranges_match_scalar_barrier_oracle_and_conflicts_are_reachable() {
    let mut seed = 0xabbadabau32;
    let mut pick = |n: u32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed % n
    };
    for _ in 0..32 {
        let (mut compiler, mut ledger) = fixture();
        let mut layouts = [ShaderRead; 4];
        let mut last = [Access::Read; 4];
        // Independent oracle: all earlier accesses, and transitive reachability
        // reconstructed solely from emitted waits and same-lane FIFO.
        let mut history = Vec::new();
        let mut clocks = [[0u64; 3]; 3];
        let mut events = std::collections::BTreeMap::new();
        for _ in 0..128 {
            let lane = [Graphics, Compute, Copy][pick(3) as usize];
            let (mode, layout) = [
                (Access::Read, ShaderRead),
                (Access::Read, CopySource),
                (Access::Write, CopyDest),
                (Access::Read, Uav),
                (Access::Write, Uav),
            ][pick(5) as usize];
            let start = pick(4);
            let end = start + 1 + pick(4 - start);
            let range = if pick(5) == 0 { (0, 0) } else { (start, end) };
            let op = access(A, range, mode, layout);
            let mut expected = Vec::new();
            let mut touched = 0u8;
            let mut exclusive = 0u8;
            for i in 0..4 {
                if range != (0, 0) && !(start..end).contains(&i) {
                    continue;
                }
                let bit = 1u8 << i;
                touched |= bit;
                let span = Span {
                    id: A,
                    range: (i, i + 1),
                };
                let j = i as usize;
                if layouts[j] != layout {
                    expected.push(Op::Barrier(Barrier::Transition {
                        span,
                        before: layouts[j],
                        after: layout,
                    }));
                    exclusive |= bit;
                } else if layout == Uav && (mode == Access::Write || last[j] == Access::Write) {
                    expected.push(Op::Barrier(Barrier::Uav(span)));
                    exclusive |= bit;
                }
                layouts[j] = layout;
                last[j] = mode;
            }
            if mode == Access::Write {
                exclusive = touched;
            }
            expected.push(op);
            let compiled = compiler
                .compile(&mut ledger, lane, Orbit, &[op], &[])
                .unwrap();
            assert_eq!(compiled.operations, expected);
            for (i, layout) in layouts.iter().enumerate() {
                assert_eq!(compiler.states().layout(A, i as u32), Ok(*layout));
            }
            let clock = &mut clocks[lane as usize];
            for wait in compiled.boundary.waits {
                let prior: &[u64; 3] = &events[&(wait.lane() as usize, wait.value())];
                for i in 0..3 {
                    clock[i] = clock[i].max(prior[i]);
                }
            }
            for &(producer, value, used, wrote) in &history {
                if used & exclusive != 0 || wrote & touched != 0 {
                    assert!(clock[producer] >= value);
                }
            }
            let value = compiled.boundary.signal.value();
            clock[lane as usize] = value;
            events.insert((lane as usize, value), *clock);
            history.push((lane as usize, value, touched, exclusive));
        }
    }
}
