//! Exact, device-local pipeline identity. The adapter owns translation and
//! native creation. The renderer never interprets shader bytecode or COM data.

use crate::binding::Layout;
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Program {
    Graphics { vertex: Arc<[u8]>, pixel: Arc<[u8]> },
    Compute { compute: Arc<[u8]> },
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PipelineKey {
    pub program: Program,
    pub layout: Layout,
    /// Adapter-defined versioned canonical identity, including all fixed
    /// state, render formats, specialization and root-layout conventions.
    /// Never native struct padding, a pointer or a truncated hash.
    pub state: Arc<[u8]>,
}

/// One cache per device/session. Only completed creations enter it. Calls
/// require exclusive access; no lock is held across a user callback.
pub struct PipelineCache<P>(BTreeMap<PipelineKey, Arc<P>>);

impl<P> Default for PipelineCache<P> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<P> PipelineCache<P> {
    pub fn get_or_create<E>(
        &mut self,
        key: &PipelineKey,
        make: impl FnOnce(&PipelineKey) -> Result<P, E>,
    ) -> Result<Arc<P>, E> {
        if let Some(p) = self.0.get(key) {
            return Ok(p.clone());
        }
        let ready = Arc::new(make(key)?);
        self.0.insert(key.clone(), ready.clone());
        Ok(ready)
    }

    /// Removing cache ownership never releases a recording's independent lease.
    pub fn evict(&mut self, key: &PipelineKey) -> bool {
        self.0.remove(key).is_some()
    }
}
