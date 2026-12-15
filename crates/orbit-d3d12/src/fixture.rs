//! Cross-platform queue/barrier oracle. No native constants or device calls.

use Lane::{Copy, Graphics};
use Layout::{Common, CopyDest, CopySource, RenderTarget, ShaderRead};
use orbit_renderer::binding::{Descriptor, Heap, Kind, Layout as BindingLayout, Slot, Table};
use orbit_renderer::executor::{Device, Executor};
use orbit_renderer::packet::Binding;
use orbit_renderer::retirement::RetireAfter;
use orbit_renderer::state::{
    Backing, Barrier, Compiled, Compiler, Layout, Op, Owner, Span, States,
};
use orbit_renderer::timeline::{Lane, Ledger, Point};
use orbit_renderer::{ResourceId, Use};

pub const INPUT: ResourceId = ResourceId {
    index: 1,
    generation: 1,
};
pub const OUTPUT: ResourceId = ResourceId {
    index: 2,
    generation: 1,
};
pub const WORD: u32 = 0x1234_abcd;
pub const SOURCE: Binding = Binding(19);
pub fn table(count: u32) -> Table {
    let layout = BindingLayout::new(&[Slot {
        binding: SOURCE,
        kind: Kind::Read,
        register: 0,
        space: 0,
    }])
    .unwrap();
    let mut heap = Heap::default();
    heap.write(
        SOURCE,
        Descriptor::View {
            kind: Kind::Read,
            resource: INPUT,
            backing: u64::from(INPUT.index),
            view: format!("raw-u32/offset=0/count={count}")
                .into_bytes()
                .into(),
        },
    )
    .unwrap();
    heap.snapshot(&layout).unwrap()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    Wait(Lane, Lane, u64),
    Transition(Lane, ResourceId, Layout, Layout),
    Upload,
    Draw,
    Readback,
    Execute(Lane),
    Signal(Lane, u64),
}

pub fn workload(count: u32) -> (Ledger, [Compiled; 3]) {
    let mut ledger = Ledger::new(1);
    let mut states = States::default();
    for id in [INPUT, OUTPUT] {
        states
            .register(
                id,
                Backing {
                    allocation: u64::from(id.index),
                    start: 0,
                    end: 4 * u64::from(count),
                },
                true,
                &[Common],
            )
            .unwrap();
    }
    let mut compiler = Compiler::new(states, &ledger);
    let mut compile = |lane, ops: &[Op]| {
        compiler
            .compile(&mut ledger, lane, Owner::Orbit, ops, &[])
            .unwrap()
    };
    let restore = |id, before| {
        Op::Barrier(Barrier::Transition {
            span: Span { id, range: (0, 1) },
            before,
            after: Common,
        })
    };
    let upload = compile(
        Copy,
        &[
            Op::Access {
                usage: Use::write(INPUT),
                layout: CopyDest,
            },
            restore(INPUT, CopyDest),
        ],
    );
    let draw = compile(
        Graphics,
        &[
            Op::Access {
                usage: Use::read(table(count).bindings()[&SOURCE]),
                layout: ShaderRead,
            },
            Op::Access {
                usage: Use::write(OUTPUT),
                layout: RenderTarget,
            },
            restore(OUTPUT, RenderTarget),
            restore(INPUT, ShaderRead),
        ],
    );
    let readback = compile(
        Copy,
        &[
            Op::Access {
                usage: Use::read(OUTPUT),
                layout: CopySource,
            },
            restore(OUTPUT, CopySource),
        ],
    );
    (ledger, [upload, draw, readback])
}

pub fn replay<D: Device>(
    executor: &mut Executor<D>,
    ledger: &Ledger,
    passes: &[Compiled; 3],
) -> Result<[Point; 3], orbit_renderer::executor::ExecuteError<D::Error>> {
    for pass in passes {
        executor.execute(ledger, pass, RetireAfter::default())?;
    }
    Ok(passes.each_ref().map(|p| p.boundary.signal))
}

#[derive(Default)]
struct Mock {
    calls: Vec<Call>,
    input: Option<u32>,
    target: Option<u32>,
    result: Option<u32>,
}

impl Device for Mock {
    type Recording = Lane;
    type Error = ();
    fn create(&mut self, lane: Lane) -> Result<Lane, ()> {
        Ok(lane)
    }
    fn submit(&mut self, lane: &mut Lane, pass: &Compiled) -> Result<(), ()> {
        for p in &pass.boundary.waits {
            self.calls.push(Call::Wait(*lane, p.lane(), p.value()));
        }
        for op in &pass.operations {
            match *op {
                Op::Barrier(Barrier::Transition {
                    span,
                    before,
                    after,
                }) => {
                    assert_eq!(span.range, (0, 1));
                    self.calls
                        .push(Call::Transition(*lane, span.id, before, after));
                }
                Op::Access {
                    layout: CopyDest, ..
                } => {
                    self.input = Some(WORD);
                    self.calls.push(Call::Upload);
                }
                Op::Access {
                    layout: ShaderRead, ..
                } => assert_eq!(self.input, Some(WORD)),
                Op::Access {
                    layout: RenderTarget,
                    ..
                } => {
                    self.target = self.input.map(|word| word ^ 0xffff);
                    self.calls.push(Call::Draw);
                }
                Op::Access {
                    layout: CopySource, ..
                } => {
                    self.result = self.target;
                    self.calls.push(Call::Readback);
                }
                _ => return Err(()),
            }
        }
        self.calls.push(Call::Execute(*lane));
        self.calls
            .push(Call::Signal(*lane, pass.boundary.signal.value()));
        Ok(())
    }
}

pub fn reference() -> (Vec<Call>, u32) {
    let (mut ledger, passes) = workload(1);
    let mut executor = Executor::new(Mock::default(), &ledger);
    let points = replay(&mut executor, &ledger, &passes).unwrap();
    assert_eq!(executor.collect(&ledger), 0);
    for point in points {
        ledger.observe(point).unwrap();
        assert_eq!(executor.collect(&ledger), 1);
    }
    let mock = executor.device();
    (mock.calls.clone(), mock.result.unwrap())
}

#[test]
fn exact_mock_calls_and_readback() {
    use Call::*;
    let (calls, pixel) = reference();
    assert_eq!(pixel, 0x1234_5432);
    assert_eq!(
        calls,
        [
            Transition(Copy, INPUT, Common, CopyDest),
            Upload,
            Transition(Copy, INPUT, CopyDest, Common),
            Execute(Copy),
            Signal(Copy, 1),
            Wait(Graphics, Copy, 1),
            Transition(Graphics, INPUT, Common, ShaderRead),
            Transition(Graphics, OUTPUT, Common, RenderTarget),
            Draw,
            Transition(Graphics, OUTPUT, RenderTarget, Common),
            Transition(Graphics, INPUT, ShaderRead, Common),
            Execute(Graphics),
            Signal(Graphics, 1),
            Wait(Copy, Graphics, 1),
            Transition(Copy, OUTPUT, Common, CopySource),
            Readback,
            Transition(Copy, OUTPUT, CopySource, Common),
            Execute(Copy),
            Signal(Copy, 2),
        ]
    );
}
