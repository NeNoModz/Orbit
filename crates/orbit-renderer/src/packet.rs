//! Ordered recording vocabulary. A cut is an event in its own right, never an
//! invented resource use. No handle here is a device object or a host pointer.

use crate::{Access, Queue, ResourceId, Use};
use std::collections::BTreeMap;

/// Distinct logical queues can share a physical lane. Mapping is not recording policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogicalQueue {
    pub class: Queue,
    pub index: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListKey {
    pub id: u64,
    pub generation: u64,
}

/// Opaque adapter key, not an index in the device's shader-visible heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Binding(pub u64);

/// One immutable snapshot for the duration of a submit.
pub type Bindings = BTreeMap<Binding, ResourceId>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordedUse {
    Fixed(Use),
    Late {
        binding: Binding,
        access: Access,
        subresources: (u32, u32),
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Setup,
    Upload,
    Prelude,
    Body,
    Copyback,
}

/// A handle to immutable command data retained by the adapter. The phase is
/// descriptive: sorting by it would move work across observable boundaries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work<U> {
    pub payload: u64,
    pub phase: Phase,
    pub uses: Vec<U>,
    pub opaque: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FenceValue {
    pub fence: u64,
    pub value: u64,
}

/// Title fence values are not physical completion stamps. Memory predicates,
/// marks and foreign calls reference immutable descriptions in the adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Wait(FenceValue),
    Signal(FenceValue),
    MemoryWait(u64),
    BottomMark(u64),
    CpuObserve(u64),
    External(u64),
    Present(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Packet<U> {
    Work(Work<U>),
    Cut(Cut),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolveError {
    Missing(Binding),
    UnjustifiedWork,
}

impl Packet<RecordedUse> {
    /// Freeze late resource identities, not a guess at the underlying memory
    /// allocation. Unknown heap access must remain explicitly opaque.
    pub fn resolve(&self, bindings: &Bindings) -> Result<Packet<Use>, ResolveError> {
        let work = match self {
            Self::Work(work) => work,
            Self::Cut(cut) => return Ok(Packet::Cut(*cut)),
        };
        if work.uses.is_empty() && !work.opaque {
            return Err(ResolveError::UnjustifiedWork);
        }
        let uses = work
            .uses
            .iter()
            .map(|usage| match *usage {
                RecordedUse::Fixed(usage) => Ok(usage),
                RecordedUse::Late {
                    binding,
                    access,
                    subresources,
                } => Ok(Use {
                    resource: *bindings
                        .get(&binding)
                        .ok_or(ResolveError::Missing(binding))?,
                    access,
                    subresources,
                }),
            })
            .collect::<Result<_, ResolveError>>()?;
        Ok(Packet::Work(Work {
            payload: work.payload,
            phase: work.phase,
            uses,
            opaque: work.opaque,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_late_identities_change_and_order_is_preserved() {
        let old = ResourceId {
            index: 9,
            generation: 1,
        };
        let new = ResourceId {
            generation: 2,
            ..old
        };
        let binding = Binding(3);
        let fixed = RecordedUse::Fixed(Use::read(old));
        let packet = Packet::Work(Work {
            payload: 7,
            phase: Phase::Prelude,
            opaque: false,
            uses: vec![
                fixed,
                RecordedUse::Late {
                    binding,
                    access: Access::Write,
                    subresources: (3, 5),
                },
                fixed,
            ],
        });
        assert_eq!(
            packet.resolve(&Bindings::new()),
            Err(ResolveError::Missing(binding))
        );
        let resolved = packet.resolve(&Bindings::from([(binding, new)])).unwrap();
        assert_eq!(
            resolved,
            Packet::Work(Work {
                payload: 7,
                phase: Phase::Prelude,
                opaque: false,
                uses: vec![
                    Use::read(old),
                    Use {
                        resource: new,
                        access: Access::Write,
                        subresources: (3, 5)
                    },
                    Use::read(old)
                ],
            })
        );
    }

    #[test]
    fn cuts_and_opaque_work_need_no_synthetic_uses() {
        let bindings = Bindings::new();
        let cut = Cut::BottomMark(7);
        assert_eq!(Packet::Cut(cut).resolve(&bindings), Ok(Packet::Cut(cut)));
        let work = Work {
            payload: 9,
            phase: Phase::Body,
            uses: vec![],
            opaque: false,
        };
        assert_eq!(
            Packet::Work(work.clone()).resolve(&bindings),
            Err(ResolveError::UnjustifiedWork)
        );
        let packet = Packet::Work(Work {
            opaque: true,
            ..work
        });
        assert!(matches!(
            packet.resolve(&bindings),
            Ok(Packet::Work(Work { opaque: true, .. }))
        ));
    }
}
