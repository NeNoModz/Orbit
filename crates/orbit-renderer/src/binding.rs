//! Neutral indexed descriptors. A logical slot is not a shader register or a
//! native heap offset. The adapter selects when to snapshot a mutable table.

use crate::ResourceId;
use crate::packet::{Binding, Bindings};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Read,
    Write,
    Constant,
    Sampler,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Slot {
    pub binding: Binding,
    pub kind: Kind,
    pub register: u32,
    pub space: u32,
}

/// Ordered layout. Native table positions must not be sorted by binding ID.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Layout(Arc<[Slot]>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindError {
    Duplicate(Binding),
    RegisterConflict(Binding),
    Missing(Binding),
    WrongKind(Binding),
    InvalidView(Binding),
}

impl Layout {
    pub fn new(slots: &[Slot]) -> Result<Self, BindError> {
        let mut bindings = BTreeSet::new();
        let mut registers = BTreeSet::new();
        for slot in slots {
            if !bindings.insert(slot.binding) {
                return Err(BindError::Duplicate(slot.binding));
            }
            if !registers.insert((slot.kind, slot.register, slot.space)) {
                return Err(BindError::RegisterConflict(slot.binding));
            }
        }
        Ok(Self(slots.into()))
    }
    pub fn slots(&self) -> &[Slot] {
        &self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Descriptor {
    /// Undefined or missing slots are never silently coerced into nulls.
    Null(Kind),
    Sampler(Arc<[u8]>),
    View {
        kind: Kind,
        resource: ResourceId,
        /// Version of the physical backing resolved by the adapter.
        backing: u64,
        /// Exact canonical format, dimension, flags and view range bytes.
        view: Arc<[u8]>,
    },
}

impl Descriptor {
    fn kind(&self) -> Kind {
        match self {
            Self::Null(k) => *k,
            Self::Sampler(_) => Kind::Sampler,
            Self::View { kind, .. } => *kind,
        }
    }
}

#[derive(Default)]
pub struct Heap(BTreeMap<Binding, Descriptor>);

impl Heap {
    pub fn write(&mut self, binding: Binding, descriptor: Descriptor) -> Result<(), BindError> {
        match &descriptor {
            Descriptor::View { kind, view, .. } if *kind == Kind::Sampler || view.is_empty() => {
                return Err(BindError::InvalidView(binding));
            }
            Descriptor::Sampler(bytes) if bytes.is_empty() => {
                return Err(BindError::InvalidView(binding));
            }
            _ => {}
        }
        self.0.insert(binding, descriptor);
        Ok(())
    }

    pub fn remove(&mut self, binding: Binding) {
        self.0.remove(&binding);
    }

    /// Read all sources before writing destinations, even for overlapping copies.
    pub fn copy(&mut self, moves: &[(Binding, Binding)]) -> Result<(), BindError> {
        let pending = moves
            .iter()
            .map(|&(from, to)| {
                self.0
                    .get(&from)
                    .cloned()
                    .map(|d| (to, d))
                    .ok_or(BindError::Missing(from))
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.0.extend(pending);
        Ok(())
    }

    pub fn snapshot(&self, layout: &Layout) -> Result<Table, BindError> {
        let mut descriptors = Vec::with_capacity(layout.slots().len());
        for slot in layout.slots() {
            let d = self
                .0
                .get(&slot.binding)
                .ok_or(BindError::Missing(slot.binding))?;
            if d.kind() != slot.kind {
                return Err(BindError::WrongKind(slot.binding));
            }
            descriptors.push(d.clone());
        }
        Ok(Table {
            layout: layout.clone(),
            descriptors: descriptors.into(),
        })
    }
}

/// Metadata snapshot, not a GPU lifetime guarantee. Keep native backing and
/// heap pages on the executor's recording lease until retirement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    layout: Layout,
    descriptors: Arc<[Descriptor]>,
}

impl Table {
    pub fn layout(&self) -> &Layout {
        &self.layout
    }
    pub fn descriptors(&self) -> &[Descriptor] {
        &self.descriptors
    }
    /// Only resource views can resolve a packet's late resource use. Explicit
    /// nulls and samplers do not manufacture dependency identities.
    pub fn bindings(&self) -> Bindings {
        self.layout
            .slots()
            .iter()
            .zip(self.descriptors.iter())
            .filter_map(|(slot, d)| match d {
                Descriptor::View { resource, .. } => Some((slot.binding, *resource)),
                _ => None,
            })
            .collect()
    }
}
