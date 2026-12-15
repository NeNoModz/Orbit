#![forbid(unsafe_code)]

use orbit_renderer::state::{Backing, Barrier, Layout::*, Op, Owner::*, Span, StateError, States};
use orbit_renderer::{Access, ResourceId, Use};

const A: ResourceId = ResourceId {
    index: 1,
    generation: 1,
};
const B: ResourceId = ResourceId {
    index: 1,
    generation: 2,
};
const TWIN: ResourceId = ResourceId {
    index: 2,
    generation: 1,
};
const MEMORY: Backing = Backing {
    allocation: 1,
    start: 0,
    end: 64,
};

fn fixture() -> States {
    let mut states = States::default();
    states
        .register(A, MEMORY, true, &[ShaderRead, CopySource, ShaderRead])
        .unwrap();
    states.register(B, MEMORY, false, &[Common]).unwrap();
    states
        .register(
            TWIN,
            Backing {
                start: 64,
                end: 128,
                ..MEMORY
            },
            true,
            &[CopyDest; 3],
        )
        .unwrap();
    states
}

fn mip(i: u32) -> Span {
    Span {
        id: A,
        range: (i, i + 1),
    }
}

#[test]
fn imported_mismatch_fails_without_repair_and_owned_twin_preserves_order() {
    let states = fixture();
    let copy = Op::TwinCopy {
        source: Span::whole(A),
        destination: Span::whole(TWIN),
    };
    let restore = Op::Barrier(Barrier::Transition {
        span: Span::whole(A),
        before: CopySource,
        after: ShaderRead,
    });
    let opaque = Op::OpaqueRestored(4);
    let input = [copy, opaque, restore];
    assert!(matches!(
        states.preview(Imported, &input),
        Err(StateError::Mismatch { index: 0, .. })
    ));
    let (owned, trace) = states.preview(Orbit, &input).unwrap();
    assert_eq!(
        trace,
        [
            Op::Barrier(Barrier::Transition {
                span: mip(0),
                before: ShaderRead,
                after: CopySource
            }),
            Op::Barrier(Barrier::Transition {
                span: mip(2),
                before: ShaderRead,
                after: CopySource
            }),
            copy,
            opaque,
            restore,
        ]
    );
    let (imported, replay) = states.preview(Imported, &trace).unwrap();
    assert_eq!(trace, replay);
    for i in 0..3 {
        assert_eq!(owned.layout(A, i), Ok(ShaderRead));
        assert_eq!(imported.layout(A, i), Ok(ShaderRead));
        assert_eq!(owned.layout(TWIN, i), Ok(CopyDest));
    }
    assert_eq!(states.layout(A, 1), Ok(CopySource));
    let bad = Op::Barrier(Barrier::Transition {
        span: Span::whole(A),
        before: ShaderRead,
        after: Common,
    });
    assert!(matches!(
        states.preview(Orbit, &[bad]),
        Err(StateError::Mismatch { index: 1, .. })
    ));
    assert_eq!(states.layout(A, 0), Ok(ShaderRead));
    assert!(matches!(
        states.preview(Orbit, &[Op::OpaqueUnknown(9)]),
        Err(StateError::UnknownPostcondition(9))
    ));
}

#[test]
fn no_alias_creation_or_reactivation_without_a_handoff() {
    let mut states = fixture();
    let conflict = ResourceId {
        index: 3,
        generation: 1,
    };
    assert_eq!(
        states.register(conflict, MEMORY, true, &[Common]),
        Err(StateError::OverlappingOwner)
    );
    let write = Op::Access {
        usage: Use::write(B),
        layout: CopyDest,
    };
    assert!(matches!(
        states.preview(Orbit, &[write]),
        Err(StateError::Inactive(B))
    ));
    let alias = Op::Barrier(Barrier::Alias {
        from: A,
        to: B,
        entry: CopyDest,
    });
    let (next, trace) = states.preview(Imported, &[alias, write]).unwrap();
    assert_eq!(trace, [alias, write]);
    assert_eq!(next.layout(A, 0), Err(StateError::Inactive(A)));
    assert_eq!(next.layout(B, 0), Ok(CopyDest));
    assert_eq!(states.layout(A, 0), Ok(ShaderRead));
    let nonoverlap = Op::Barrier(Barrier::Alias {
        from: B,
        to: TWIN,
        entry: Common,
    });
    assert!(matches!(
        next.preview(Orbit, &[nonoverlap]),
        Err(StateError::InvalidAlias)
    ));
}

#[test]
fn uav_ordering_persists_across_passes_and_explicit_barriers_are_not_folded() {
    let write = Op::Access {
        usage: Use {
            resource: A,
            access: Access::Write,
            subresources: (0, 1),
        },
        layout: Uav,
    };
    let read = Op::Access {
        usage: Use {
            resource: A,
            access: Access::Read,
            subresources: (0, 1),
        },
        layout: Uav,
    };
    let (states, _) = fixture().preview(Orbit, &[write]).unwrap();
    assert!(matches!(
        states.preview(Imported, &[read]),
        Err(StateError::MissingUav(_))
    ));
    let uav = Op::Barrier(Barrier::Uav(mip(0)));
    let global = Op::Barrier(Barrier::Global);
    let (_, trace) = states
        .preview(Orbit, &[read, read, write, global, global, write])
        .unwrap();
    assert_eq!(trace, [uav, read, read, uav, write, global, global, write]);
    assert_eq!(states.preview(Imported, &trace).unwrap().1, trace);
}

#[test]
fn unsupported_ranges_access_and_twin_sizes_are_rejected() {
    let s = fixture();
    let bad = Op::Access {
        usage: Use::read(A),
        layout: RenderTarget,
    };
    assert!(matches!(
        s.preview(Orbit, &[bad]),
        Err(StateError::InvalidAccess(_))
    ));
    let invalid = Op::Barrier(Barrier::Uav(mip(3)));
    assert!(matches!(
        s.preview(Imported, &[invalid]),
        Err(StateError::InvalidRange(_))
    ));
    let short = Op::TwinCopy {
        source: mip(0),
        destination: Span::whole(TWIN),
    };
    assert!(matches!(
        s.preview(Orbit, &[short]),
        Err(StateError::InvalidTwin)
    ));
}
