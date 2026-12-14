//! The observed submission record. Pure data: the planner is generic over
//! where a frame record came from (test fixtures today, an opt-in runtime
//! recorder later), so nothing here names engine types.

/// Engine queue: submission lists and waits are per queue.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub enum Queue {
    /// Graphics (direct) queue.
    #[default]
    Graphics,
    /// Asynchronous compute queue.
    Compute,
}

/// A wait placed on `queue` before a submission, for producer work
/// signalled by the same engine queue. `producer` is a submission index
/// inside the same frame (batches are ignored: a submission is the unit of
/// signalling, matching the current engine's signal-after-batch behavior),
/// or `None` for a fence the title signalled outside the observed frame.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Wait {
    /// Engine queue whose work is awaited.
    pub queue: Queue,
    /// Observed producer submission, or `None` for an external fence.
    pub producer: Option<u64>,
    /// True if this wait is known to exist only as a debug/diagnostic
    /// marker and is not required for memory ordering. Only such waits are
    /// candidates for relaxation, and only after explicit review.
    pub debug_only: bool,
}

/// One queue submission: the engine's atomic `ExecuteCommandLists` call.
/// Multiple command buffers (command lists) submitted in one call stay one
/// submission, mirroring the batched-send rule in
/// `docs/Batch-Shader-Optimization.md`.
#[derive(Clone, Debug, Default)]
pub struct Submission {
    /// Command buffers inside this submission, in list order.
    pub buffers: Vec<Buffer>,
    /// Waits the host placed on this queue before this submission.
    pub waits: Vec<Wait>,
}

impl Submission {
    /// Fences of the same queue this submission waits on directly.
    pub fn direct_same_queue_edges(&self, queue: Queue, index: u64) -> Vec<u64> {
        self.waits
            .iter()
            .filter(|w| w.queue == queue)
            .filter_map(|w| w.producer)
            .filter(|&p| p < index)
            .collect()
    }
}

/// One command buffer (a D3D12 command list).
#[derive(Clone, Debug)]
pub struct Buffer {
    /// Stable label for reports (host list kind, zone name, or a hash).
    pub label: String,
    /// Resources this buffer may read. Raw contents are never recorded;
    /// labels describe slots, hashes or pools at the recorder's choice.
    pub reads: Vec<String>,
    /// Resources this buffer may write.
    pub writes: Vec<String>,
    /// True when the buffer's dependencies are not fully known (imported
    /// title state, conservative guesses). Such buffers cannot merge or
    /// move and cut every analysis window they sit inside.
    pub opaque: bool,
}

impl Buffer {
    /// A fully known buffer.
    pub fn known(
        label: impl Into<String>,
        reads: impl IntoIterator<Item = impl Into<String>>,
        writes: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Buffer {
            label: label.into(),
            reads: reads.into_iter().map(Into::into).collect(),
            writes: writes.into_iter().map(Into::into).collect(),
            opaque: false,
        }
    }

    /// A buffer whose resource usage is unknown.
    pub fn opaque(label: impl Into<String>) -> Self {
        Buffer {
            label: label.into(),
            reads: Vec::new(),
            writes: Vec::new(),
            opaque: true,
        }
    }
}

/// Hazards between two buffers of the same queue.
pub fn hazards(a: &Buffer, b: &Buffer) -> Vec<Hazard> {
    let mut out = Vec::new();
    for w in &a.writes {
        if b.reads.iter().any(|r| r == w) {
            out.push(Hazard::WriteRead(w.clone()));
        }
        if b.writes.iter().any(|x| x == w) {
            out.push(Hazard::WriteWrite(w.clone()));
        }
    }
    for r in &a.reads {
        if b.writes.iter().any(|w| w == r) {
            out.push(Hazard::ReadWrite(r.clone()));
        }
    }
    out
}

/// A resource dependency class between an earlier and a later buffer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Hazard {
    /// True dependency: earlier write feeds a later read.
    WriteRead(String),
    /// Anti-dependency: later write must follow the earlier read.
    ReadWrite(String),
    /// Output dependency: both write; order defines the final value.
    WriteWrite(String),
}

/// Everything observed for one frame, per queue, in engine submission
/// order. A frame ends at the presenting swap of the graphics queue.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    /// Monotonic submission counters per queue for the recorded frame.
    pub queues: [Vec<Submission>; 2],
}

impl Frame {
    /// Submissions of one queue.
    pub fn submissions(&self, queue: Queue) -> &[Submission] {
        &self.queues[queue as usize]
    }
}
