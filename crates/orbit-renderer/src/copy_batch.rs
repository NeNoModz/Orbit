//! A bounded two-packet decision, not a general command scheduler.
//! An adapter may certify the two dedicated upload families below only
//! for immutable upload sources and independently allocated destinations.
//! Every other packet, including an unknown alias, breaks adjacency.

use crate::packet::Cut;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Domain {
    UploadedObjects,
    FedHeap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Upload {
        submission: u64,
        queue: usize,
        domain: Domain,
        lists: usize,
    },
    Cut(Cut),
    Readback,
    Label,
    Unknown,
}

/// A pair may replace two Execute calls, not two logical submissions.
/// Require the complete, adjacent ledger slice (including all cuts).
pub fn join(entries: &[Entry]) -> bool {
    use Domain::{FedHeap, UploadedObjects};
    use Entry::Upload;
    matches!(entries,
        [Upload { submission: a, queue: q, domain: UploadedObjects, lists: n },
         Upload { submission: b, queue: r, domain: FedHeap, lists: m }]
        if *a != 0 && a == b && *q != 0 && q == r
            && *n != 0 && *m != 0 && n.saturating_add(*m) <= 16)
}

pub fn selected(orbit: bool, switch: Option<&str>, timing: bool) -> bool {
    orbit && switch == Some("1") && !timing
}
