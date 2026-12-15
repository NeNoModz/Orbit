//! Physical queue ledger. The adapter maps logical queues onto actual lanes
//! before calling this API. Title fence values and stream indices are not points.

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Graphics,
    Compute,
    Copy,
}

const LANES: [Lane; 3] = [Lane::Graphics, Lane::Compute, Lane::Copy];

/// Only the issuing ledger creates points. Deliberately no ordering across lanes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    epoch: u64,
    lane: Lane,
    value: u64,
}

impl Point {
    pub fn lane(self) -> Lane {
        self.lane
    }
    pub fn value(self) -> u64 {
        self.value
    }
    pub fn epoch(self) -> u64 {
        self.epoch
    }
}

/// One boundary: wait before the dependent work, signal after it. Never move
/// dependencies across another observable boundary to combine signals.
#[derive(Debug, PartialEq, Eq)]
pub struct Boundary {
    pub waits: Vec<Point>,
    pub signal: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineError {
    ForeignEpoch,
    Unissued,
    Exhausted,
    MissingCompletion(Point),
}

#[derive(Default)]
struct Track {
    issued: u64,
    completed: u64,
    // Last wait placed on each producer, not observed GPU completion.
    covered: [u64; 3],
    // Cumulative dependencies at each uncompleted boundary in signal order.
    pending: VecDeque<[u64; 3]>,
}

pub struct Ledger {
    epoch: u64,
    tracks: [Track; 3],
    pub(crate) progress: crate::retirement::Progress,
}

impl Ledger {
    /// The caller assigns a unique epoch per device/session, never recycled
    /// after reset. Keep a single authoritative ledger for that epoch.
    pub fn new(epoch: u64) -> Self {
        Self {
            epoch,
            tracks: Default::default(),
            progress: Default::default(),
        }
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub(crate) fn validate(&self, point: Point) -> Result<(), TimelineError> {
        if point.epoch != self.epoch {
            return Err(TimelineError::ForeignEpoch);
        }
        if point.value == 0 || point.value > self.tracks[point.lane as usize].issued {
            return Err(TimelineError::Unissued);
        }
        Ok(())
    }

    pub fn completed(&self, point: Point) -> bool {
        self.validate(point).is_ok() && self.tracks[point.lane as usize].completed >= point.value
    }

    /// All physical producers at this exact cut, including setup or external
    /// signals issued outside the resource compiler.
    pub(crate) fn latest(&self) -> impl Iterator<Item = Point> + '_ {
        LANES.into_iter().filter_map(|lane| {
            let value = self.tracks[lane as usize].issued;
            (value != 0).then_some(Point {
                epoch: self.epoch,
                lane,
                value,
            })
        })
    }

    /// Commit one simulated signal. All dependencies must already be issued;
    /// unresolved title gates must stay outside this ledger. Validation is atomic.
    pub fn issue(&mut self, lane: Lane, dependencies: &[Point]) -> Result<Boundary, TimelineError> {
        let track = &self.tracks[lane as usize];
        let value = track
            .issued
            .checked_add(1)
            .ok_or(TimelineError::Exhausted)?;
        let mut required = track.covered;
        for &point in dependencies {
            self.validate(point)?;
            if point.lane != lane && !self.completed(point) {
                let slot = &mut required[point.lane as usize];
                *slot = (*slot).max(point.value);
            }
        }
        let mut waits = Vec::new();
        for producer in LANES {
            let i = producer as usize;
            if required[i] > track.covered[i] {
                waits.push(Point {
                    epoch: self.epoch,
                    lane: producer,
                    value: required[i],
                });
            }
        }
        let track = &mut self.tracks[lane as usize];
        track.issued = value;
        track.covered = required;
        track.pending.push_back(required);
        Ok(Boundary {
            waits,
            signal: Point {
                epoch: self.epoch,
                lane,
                value,
            },
        })
    }

    /// Feed actual completion observations, never a queued wait, timeout or
    /// Present return. If polls arrive out of order retry after the missing
    /// producer observation. A later point covers earlier points on its lane only.
    pub fn observe(&mut self, point: Point) -> Result<(), TimelineError> {
        self.validate(point)?;
        let track = &self.tracks[point.lane as usize];
        if point.value <= track.completed {
            return Ok(());
        }
        // Exactly one pending entry exists per issued, uncompleted point.
        let count = (point.value - track.completed) as usize;
        let required = track.pending[count - 1];
        for lane in LANES {
            let value = required[lane as usize];
            if self.tracks[lane as usize].completed < value {
                return Err(TimelineError::MissingCompletion(Point {
                    epoch: self.epoch,
                    lane,
                    value,
                }));
            }
        }
        let track = &mut self.tracks[point.lane as usize];
        track.pending.drain(..count);
        track.completed = point.value;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Lane::*;
    use super::*;

    #[test]
    fn reduce_only_same_producer_and_keep_completed_separate_from_covered() {
        let mut ledger = Ledger::new(1);
        let a = ledger.issue(Graphics, &[]).unwrap().signal;
        let b = ledger.issue(Graphics, &[a]).unwrap();
        assert!(b.waits.is_empty());
        let copy = ledger.issue(Copy, &[]).unwrap().signal;
        let c = ledger.issue(Compute, &[copy, b.signal, a, copy]).unwrap();
        assert_eq!(c.waits, [b.signal, copy]);
        let later = ledger.issue(Compute, &[a, copy]).unwrap();
        assert!(later.waits.is_empty());
        assert_eq!(
            ledger.observe(later.signal),
            Err(TimelineError::MissingCompletion(b.signal))
        );
        ledger.observe(b.signal).unwrap();
        assert!(ledger.completed(a));
        assert!(!ledger.completed(copy));
        assert_eq!(
            ledger.observe(later.signal),
            Err(TimelineError::MissingCompletion(copy))
        );
        assert!(!ledger.completed(c.signal));
        ledger.observe(copy).unwrap();
        ledger.observe(later.signal).unwrap();
        assert!(ledger.completed(c.signal));
        ledger.observe(c.signal).unwrap();
        assert!(ledger.completed(later.signal));
        assert!(
            ledger
                .issue(Graphics, &[copy, c.signal])
                .unwrap()
                .waits
                .is_empty()
        );
    }

    #[test]
    fn interior_mark_does_not_retire_the_trailing_work() {
        let mut ledger = Ledger::new(5);
        let mark = ledger.issue(Graphics, &[]).unwrap().signal;
        let consumer = ledger.issue(Compute, &[mark]).unwrap().signal;
        let tail = ledger.issue(Graphics, &[consumer]).unwrap().signal;
        assert_eq!(
            ledger.observe(tail),
            Err(TimelineError::MissingCompletion(consumer))
        );
        ledger.observe(mark).unwrap();
        ledger.observe(consumer).unwrap();
        assert!(!ledger.completed(tail));
        ledger.observe(tail).unwrap();
        assert!(ledger.completed(tail));
    }

    #[test]
    fn foreign_and_future_dependencies_do_not_commit_a_boundary() {
        let mut ledger = Ledger::new(4);
        let other = Ledger::new(3).issue(Copy, &[]).unwrap().signal;
        let copy = ledger.issue(Copy, &[]).unwrap().signal;
        let future = Point { value: 2, ..copy };
        assert_eq!(
            ledger.issue(Graphics, &[copy, other]),
            Err(TimelineError::ForeignEpoch)
        );
        assert_eq!(ledger.observe(other), Err(TimelineError::ForeignEpoch));
        assert_eq!(
            ledger.issue(Graphics, &[future]),
            Err(TimelineError::Unissued)
        );
        assert_eq!(ledger.observe(future), Err(TimelineError::Unissued));
        let first = ledger.issue(Graphics, &[copy]).unwrap();
        assert_eq!(first.signal.value(), 1);
        assert_eq!(first.waits, [copy]);
        ledger.observe(copy).unwrap();
        assert!(!ledger.completed(other));
    }
}
