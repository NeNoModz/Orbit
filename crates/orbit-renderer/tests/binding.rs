#![forbid(unsafe_code)]
use orbit_renderer::ResourceId;
use orbit_renderer::binding::{BindError, Descriptor, Heap, Kind, Layout, Slot};
use orbit_renderer::packet::Binding;
use orbit_renderer::pipeline::{PipelineCache, PipelineKey, Program};
use std::sync::Arc;

fn slot(i: u32) -> Slot {
    Slot {
        binding: Binding(i.into()),
        register: i,
        kind: Kind::Read,
        space: 0,
    }
}

fn view(generation: u32, backing: u64) -> Descriptor {
    Descriptor::View {
        kind: Kind::Read,
        resource: ResourceId {
            index: 1,
            generation,
        },
        backing,
        view: Arc::from([1, 2]),
    }
}

#[test]
fn overlapping_copy_freezes_sources_and_submitted_tables_survive_slot_reuse() {
    let mut heap = Heap::default();
    let layout = Layout::new(&[slot(2), slot(1), slot(0)]).unwrap();
    let (a, b, c) = (Binding(0), Binding(1), Binding(2));
    heap.write(a, view(1, 4)).unwrap();
    heap.write(b, view(2, 8)).unwrap();
    heap.write(c, Descriptor::Null(Kind::Read)).unwrap();
    let before = heap.snapshot(&layout).unwrap();
    heap.copy(&[(a, b), (b, c)]).unwrap();
    heap.write(a, view(1, 9)).unwrap();
    let after = heap.snapshot(&layout).unwrap();
    assert_eq!(after.descriptors(), [view(2, 8), view(1, 4), view(1, 9)]);
    assert_eq!(
        before.descriptors(),
        [Descriptor::Null(Kind::Read), view(2, 8), view(1, 4)]
    );
    assert!(!before.bindings().contains_key(&c));
    assert_eq!(after.bindings()[&c].generation, 2);
    heap.remove(a);
    assert_eq!(heap.copy(&[(b, c), (a, b)]), Err(BindError::Missing(a)));
    assert_eq!(
        heap.snapshot(&Layout::new(&[slot(2)]).unwrap())
            .unwrap()
            .descriptors(),
        [view(2, 8)]
    );
}

#[test]
fn reject_ambiguous_registers_missing_slots_and_wrong_types() {
    let a = slot(0);
    let b = Slot {
        register: 0,
        ..slot(1)
    };
    assert_eq!(Layout::new(&[a, a]), Err(BindError::Duplicate(a.binding)));
    assert_eq!(
        Layout::new(&[a, b]),
        Err(BindError::RegisterConflict(b.binding))
    );
    let sampler = Slot {
        kind: Kind::Sampler,
        ..b
    };
    let layout = Layout::new(&[a, sampler]).unwrap();
    let mut heap = Heap::default();
    assert_eq!(heap.snapshot(&layout), Err(BindError::Missing(a.binding)));
    heap.write(a.binding, view(1, 1)).unwrap();
    heap.write(b.binding, view(1, 1)).unwrap();
    assert_eq!(heap.snapshot(&layout), Err(BindError::WrongKind(b.binding)));
    heap.write(b.binding, Descriptor::Sampler(Arc::from([3])))
        .unwrap();
    assert_eq!(heap.snapshot(&layout).unwrap().bindings().len(), 1);
}

#[test]
fn exact_pso_identity_failed_creation_retry_and_lease_after_eviction() {
    let mut cache = PipelineCache::default();
    let key = PipelineKey {
        layout: Layout::new(&[slot(0)]).unwrap(),
        state: Arc::from([2]),
        program: Program::Graphics {
            vertex: Arc::from([0]),
            pixel: Arc::from([1]),
        },
    };
    assert_eq!(cache.get_or_create(&key, |_| Err("failed")), Err("failed"));
    let mut count = 0;
    let mut make = |_: &PipelineKey| {
        count += 1;
        Ok::<_, ()>(count)
    };
    let first = cache.get_or_create(&key, &mut make).unwrap();
    let hit = cache.get_or_create(&key, &mut make).unwrap();
    assert!(Arc::ptr_eq(&first, &hit));
    for variant in [
        PipelineKey {
            state: Arc::from([3]),
            ..key.clone()
        },
        PipelineKey {
            layout: Layout::new(&[slot(1)]).unwrap(),
            ..key.clone()
        },
        PipelineKey {
            program: Program::Graphics {
                vertex: Arc::from([1]),
                pixel: Arc::from([0]),
            },
            ..key.clone()
        },
        PipelineKey {
            program: Program::Compute {
                compute: Arc::from([1]),
            },
            ..key.clone()
        },
    ] {
        assert!(!Arc::ptr_eq(
            &first,
            &cache.get_or_create(&variant, &mut make).unwrap()
        ));
    }
    assert!(cache.evict(&key));
    assert_eq!(*cache.get_or_create(&key, &mut make).unwrap(), 6);
    assert_eq!(*first, 1);
}
