//! Aurora-owned backend bookkeeping. These helpers do not schedule frames,
//! change GPU queue dependencies or participate in temporal reconstruction.
mod retirement;

pub(crate) use retirement::RetireQueue;
