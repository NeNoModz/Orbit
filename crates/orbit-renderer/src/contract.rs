//! Neutral frame contract. Adapters translate title work into these immutable, ordered
//! packets; the renderer never sees title or jaxe objects.

/// Stable resource identity. The generation changes when the underlying allocation is
/// reused, so a stale reference can never alias a new resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ResourceId {
    pub index: u32,
    pub generation: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Queue {
    Graphics,
    Compute,
    Copy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

/// One resource use by a command. `subresources` is a half-open range; an empty range is
/// treated conservatively as "all subresources".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Use {
    pub resource: ResourceId,
    pub access: Access,
    pub subresources: (u32, u32),
}

impl Use {
    pub fn read(resource: ResourceId) -> Self {
        Self {
            resource,
            access: Access::Read,
            subresources: (0, 0),
        }
    }

    pub fn write(resource: ResourceId) -> Self {
        Self {
            resource,
            access: Access::Write,
            subresources: (0, 0),
        }
    }

    /// Whether two uses touch overlapping subresources of the same resource.
    pub fn overlaps(&self, other: &Use) -> bool {
        if self.resource != other.resource {
            return false;
        }
        let whole = |r: (u32, u32)| r.0 >= r.1;
        if whole(self.subresources) || whole(other.subresources) {
            return true;
        }
        self.subresources.0 < other.subresources.1 && other.subresources.0 < self.subresources.1
    }
}

/// One ordered unit of GPU work (a command list or pass) in recorded order.
#[derive(Clone, Debug)]
pub struct Command {
    pub name: String,
    pub queue: Queue,
    pub uses: Vec<Use>,
    /// Opaque work (unknown heap accesses) is never reordered or merged.
    pub opaque: bool,
}

/// A frame: commands in the order the title submitted them.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub commands: Vec<Command>,
}
