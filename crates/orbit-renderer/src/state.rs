//! Semantic barriers for normalized adapter input, not native API flags.
//! A span numbers flattened subresources (including planes and array layers).
//! Exact layout equality is intentional: unsupported states must stay outside.

use crate::{Access, ResourceId, Use};
use std::collections::BTreeMap;
use std::ops::Range;

mod compiler;
pub use compiler::{CompileError, Compiled, Compiler};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Common,
    Present,
    ShaderRead,
    CopySource,
    CopyDest,
    RenderTarget,
    DepthWrite,
    DepthRead,
    Uav,
    Indirect,
}

impl Layout {
    fn accepts(self, access: Access) -> bool {
        match self {
            Self::Common | Self::Present => false,
            Self::ShaderRead | Self::CopySource | Self::DepthRead | Self::Indirect => {
                access == Access::Read
            }
            Self::CopyDest | Self::RenderTarget | Self::DepthWrite => access == Access::Write,
            Self::Uav => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backing {
    pub allocation: u64,
    pub start: u64,
    pub end: u64,
}

impl Backing {
    fn overlaps(self, other: Self) -> bool {
        self.allocation == other.allocation && self.start < other.end && other.start < self.end
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub id: ResourceId,
    /// Same convention as Use: empty or inverted means all.
    pub range: (u32, u32),
}

impl Span {
    pub fn whole(id: ResourceId) -> Self {
        Self { id, range: (0, 0) }
    }

    fn usage(self, access: Access) -> Use {
        Use {
            resource: self.id,
            subresources: self.range,
            access,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    Transition {
        span: Span,
        before: Layout,
        after: Layout,
    },
    Uav(Span),
    Global,
    /// Explicit adapter-declared ownership change. No transient allocation.
    /// The adapter provides the new owner's known entry layout, not content.
    Alias {
        from: ResourceId,
        to: ResourceId,
        entry: Layout,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Barrier(Barrier),
    Access {
        usage: Use,
        layout: Layout,
    },
    TwinCopy {
        source: Span,
        destination: Span,
    },
    /// An opaque call with a verified contract: all entry layouts restored
    /// and internal visibility resolved on return. Never assume this implicitly.
    OpaqueRestored(u64),
    /// Without a restoration contract there is no safe continuation.
    OpaqueUnknown(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Imported,
    Orbit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateError {
    Duplicate(ResourceId),
    Unknown(ResourceId),
    Inactive(ResourceId),
    InvalidBacking,
    OverlappingOwner,
    InvalidAlias,
    InvalidTwin,
    InvalidRange(Span),
    InvalidAccess(Use),
    Mismatch {
        id: ResourceId,
        index: u32,
        expected: Layout,
        actual: Layout,
    },
    MissingUav(Span),
    UnknownPostcondition(u64),
}

#[derive(Clone)]
struct Cell {
    layout: Layout,
    uav: Option<Access>,
}

#[derive(Clone)]
struct Resource {
    backing: Backing,
    active: bool,
    cells: Vec<Cell>,
}

#[derive(Clone, Default)]
pub struct States {
    resources: BTreeMap<ResourceId, Resource>,
}

impl States {
    /// Initial states are explicit; an inactive alias requires a later handoff.
    pub fn register(
        &mut self,
        id: ResourceId,
        backing: Backing,
        active: bool,
        initial: &[Layout],
    ) -> Result<(), StateError> {
        if self.resources.contains_key(&id) {
            return Err(StateError::Duplicate(id));
        }
        if backing.start >= backing.end {
            return Err(StateError::InvalidBacking);
        }
        if initial.is_empty() || initial.len() > u32::MAX as usize {
            return Err(StateError::InvalidRange(Span::whole(id)));
        }
        if active
            && self
                .resources
                .values()
                .any(|r| r.active && r.backing.overlaps(backing))
        {
            return Err(StateError::OverlappingOwner);
        }
        let cells = initial
            .iter()
            .map(|&layout| Cell { layout, uav: None })
            .collect();
        self.resources.insert(
            id,
            Resource {
                backing,
                active,
                cells,
            },
        );
        Ok(())
    }

    fn active(&self, id: ResourceId) -> Result<&Resource, StateError> {
        let resource = self.resources.get(&id).ok_or(StateError::Unknown(id))?;
        if !resource.active {
            return Err(StateError::Inactive(id));
        }
        Ok(resource)
    }

    pub fn layout(&self, id: ResourceId, index: u32) -> Result<Layout, StateError> {
        self.active(id)?
            .cells
            .get(index as usize)
            .map(|c| c.layout)
            .ok_or(StateError::InvalidRange(Span {
                id,
                range: (index, index.saturating_add(1)),
            }))
    }

    fn indices(&self, span: Span) -> Result<Range<usize>, StateError> {
        let count = self.active(span.id)?.cells.len();
        let (start, end) = span.range;
        if start >= end {
            return Ok(0..count);
        }
        if end as usize > count {
            return Err(StateError::InvalidRange(span));
        }
        Ok(start as usize..end as usize)
    }

    fn barrier(&mut self, barrier: Barrier) -> Result<(), StateError> {
        match barrier {
            Barrier::Transition {
                span,
                before,
                after,
            } => {
                let range = self.indices(span)?;
                let resource = self.resources.get_mut(&span.id).unwrap();
                for i in range {
                    let cell = &mut resource.cells[i];
                    if cell.layout != before {
                        return Err(StateError::Mismatch {
                            id: span.id,
                            index: i as u32,
                            expected: before,
                            actual: cell.layout,
                        });
                    }
                    cell.layout = after;
                    if before != after {
                        cell.uav = None;
                    }
                }
            }
            Barrier::Uav(span) => {
                let range = self.indices(span)?;
                for cell in &mut self.resources.get_mut(&span.id).unwrap().cells[range] {
                    cell.uav = None;
                }
            }
            Barrier::Global => {
                for r in self.resources.values_mut() {
                    for cell in &mut r.cells {
                        cell.uav = None;
                    }
                }
            }
            Barrier::Alias { from, to, entry } => {
                let old = self.active(from)?.backing;
                let next = self.resources.get(&to).ok_or(StateError::Unknown(to))?;
                if next.active || !old.overlaps(next.backing) {
                    return Err(StateError::InvalidAlias);
                }
                if self
                    .resources
                    .iter()
                    .any(|(&id, r)| id != from && r.active && r.backing.overlaps(next.backing))
                {
                    return Err(StateError::OverlappingOwner);
                }
                self.resources.get_mut(&from).unwrap().active = false;
                let resource = self.resources.get_mut(&to).unwrap();
                resource.active = true;
                resource.cells.fill(Cell {
                    layout: entry,
                    uav: None,
                });
            }
        }
        Ok(())
    }

    fn access(
        &mut self,
        owner: Owner,
        usage: Use,
        layout: Layout,
        out: &mut Vec<Op>,
    ) -> Result<(), StateError> {
        if !layout.accepts(usage.access) {
            return Err(StateError::InvalidAccess(usage));
        }
        let id = usage.resource;
        let range = self.indices(Span {
            id,
            range: usage.subresources,
        })?;
        let resource = self.resources.get_mut(&id).unwrap();
        for i in range {
            let index = i as u32;
            let span = Span {
                id,
                range: (index, index + 1),
            };
            let cell = &mut resource.cells[i];
            if cell.layout != layout {
                if owner == Owner::Imported {
                    return Err(StateError::Mismatch {
                        id,
                        index,
                        expected: layout,
                        actual: cell.layout,
                    });
                }
                out.push(Op::Barrier(Barrier::Transition {
                    span,
                    before: cell.layout,
                    after: layout,
                }));
                cell.layout = layout;
            } else if layout == Layout::Uav
                && cell
                    .uav
                    .is_some_and(|prev| prev == Access::Write || usage.access == Access::Write)
            {
                if owner == Owner::Imported {
                    return Err(StateError::MissingUav(span));
                }
                out.push(Op::Barrier(Barrier::Uav(span)));
            }
            cell.uav = (layout == Layout::Uav).then_some(usage.access);
        }
        Ok(())
    }

    /// Pure simulation. Failed validation cannot publish even a partial change.
    /// The input order, including redundant explicit barriers, is authoritative.
    pub fn preview(&self, owner: Owner, input: &[Op]) -> Result<(Self, Vec<Op>), StateError> {
        let mut next = self.clone();
        let mut out = Vec::with_capacity(input.len());
        for &op in input {
            match op {
                Op::Barrier(b) => next.barrier(b)?,
                Op::Access { usage, layout } => next.access(owner, usage, layout, &mut out)?,
                Op::TwinCopy {
                    source,
                    destination,
                } => {
                    if source.id == destination.id
                        || next.indices(source)?.len() != next.indices(destination)?.len()
                    {
                        return Err(StateError::InvalidTwin);
                    }
                    next.access(
                        owner,
                        source.usage(Access::Read),
                        Layout::CopySource,
                        &mut out,
                    )?;
                    next.access(
                        owner,
                        destination.usage(Access::Write),
                        Layout::CopyDest,
                        &mut out,
                    )?;
                }
                Op::OpaqueRestored(_) => {}
                Op::OpaqueUnknown(id) => return Err(StateError::UnknownPostcondition(id)),
            }
            out.push(op);
        }
        Ok((next, out))
    }
}
