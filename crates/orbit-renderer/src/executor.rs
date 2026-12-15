//! Single submission owner. Each recording owns its allocator, list and
//! per-submit references. The device must drain or quarantine native resources
//! on shutdown; dropping the executor is never a completion observation.

use crate::retirement::RetireAfter;
use crate::state::Compiled;
use crate::timeline::{Lane, Ledger, TimelineError};

pub trait Device {
    type Recording;
    type Error;

    fn create(&mut self, lane: Lane) -> Result<Self::Recording, Self::Error>;
    /// Called exactly once per lease. Reset only this recording. Never
    /// advance the ledger: completion evidence comes from a separate poll.
    fn submit(
        &mut self,
        recording: &mut Self::Recording,
        pass: &Compiled,
    ) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum ExecuteError<E> {
    Timeline(TimelineError),
    OutOfOrder,
    Stopped,
    Device(E),
}

struct Flight<R> {
    lane: Lane,
    recording: R,
    holds: RetireAfter,
}

/// One executor owns every physical submit in its ledger epoch. Do not mix
/// unrelated queue users or leave gaps in the signal sequence.
pub struct Executor<D: Device> {
    device: D,
    epoch: u64,
    sent: [u64; 3],
    available: [Vec<D::Recording>; 3],
    pending: Vec<Flight<D::Recording>>,
    stopped: bool,
}

impl<D: Device> Executor<D> {
    pub fn new(device: D, ledger: &Ledger) -> Self {
        Self {
            device,
            epoch: ledger.epoch(),
            sent: [0; 3],
            available: Default::default(),
            pending: Vec::new(),
            stopped: false,
        }
    }

    pub fn device(&self) -> &D {
        &self.device
    }
    pub fn pending(&self) -> usize {
        self.pending.len()
    }

    /// Check every outstanding job; one delayed CPU or display ticket must
    /// not prevent independent completed jobs from returning to their pools.
    pub fn collect(&mut self, ledger: &Ledger) -> usize {
        if self.stopped || ledger.epoch() != self.epoch {
            return 0;
        }
        let before = self.pending.len();
        for job in self.pending.extract_if(.., |job| ledger.ready(&job.holds)) {
            self.available[job.lane as usize].push(job.recording);
        }
        before - self.pending.len()
    }

    pub fn execute(
        &mut self,
        ledger: &Ledger,
        pass: &Compiled,
        mut extra: RetireAfter,
    ) -> Result<(), ExecuteError<D::Error>> {
        if self.stopped {
            return Err(ExecuteError::Stopped);
        }
        if self.epoch != ledger.epoch() {
            return Err(ExecuteError::Timeline(TimelineError::ForeignEpoch));
        }
        let point = pass.boundary.signal;
        ledger.validate(point).map_err(ExecuteError::Timeline)?;
        let lane = point.lane();
        let i = lane as usize;
        if self.sent[i].checked_add(1) != Some(point.value()) || ledger.completed(point) {
            return Err(ExecuteError::OutOfOrder);
        }
        for &wait in &pass.boundary.waits {
            ledger.validate(wait).map_err(ExecuteError::Timeline)?;
            if wait.value() > self.sent[wait.lane() as usize] {
                return Err(ExecuteError::OutOfOrder);
            }
        }
        for &hold in &extra.queues {
            ledger.validate(hold).map_err(ExecuteError::Timeline)?;
        }
        extra.queues.push(point);
        let recording = match self.available[i].pop() {
            Some(old) => old,
            None => self.device.create(lane).map_err(ExecuteError::Device)?,
        };
        // Own the recording before the backend can enqueue any GPU work.
        let index = self.pending.len();
        self.pending.push(Flight {
            lane,
            recording,
            holds: extra,
        });
        self.stopped = true;
        self.device
            .submit(&mut self.pending[index].recording, pass)
            .map_err(ExecuteError::Device)?;
        self.sent[i] = point.value();
        self.stopped = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lane::{Copy, Graphics};

    #[derive(Default)]
    struct Probe {
        created: usize,
        log: Vec<(Lane, usize)>,
        fail: bool,
    }

    impl Device for Probe {
        type Recording = (Lane, usize);
        type Error = ();
        fn create(&mut self, lane: Lane) -> Result<Self::Recording, ()> {
            self.created += 1;
            Ok((lane, self.created))
        }
        fn submit(&mut self, lease: &mut Self::Recording, pass: &Compiled) -> Result<(), ()> {
            assert_eq!(lease.0, pass.boundary.signal.lane());
            self.log.push(*lease);
            if self.fail { Err(()) } else { Ok(()) }
        }
    }

    fn pass(ledger: &mut Ledger, lane: Lane) -> Compiled {
        Compiled {
            operations: vec![],
            boundary: ledger.issue(lane, &[]).unwrap(),
        }
    }

    #[test]
    fn reuse_requires_all_holds_and_stays_on_its_original_lane() {
        let mut l = Ledger::new(4);
        let mut ex = Executor::new(Probe::default(), &l);
        let display = l.issue_display().unwrap();
        let first = pass(&mut l, Graphics);
        let second = pass(&mut l, Graphics);
        let copy = pass(&mut l, Copy);
        let third = pass(&mut l, Graphics);
        assert_eq!(
            ex.execute(&l, &second, RetireAfter::default()),
            Err(ExecuteError::OutOfOrder)
        );
        ex.execute(
            &l,
            &first,
            RetireAfter {
                display: Some(display),
                ..Default::default()
            },
        )
        .unwrap();
        ex.execute(&l, &second, RetireAfter::default()).unwrap();
        assert_eq!(ex.collect(&l), 0);
        l.observe(second.boundary.signal).unwrap();
        assert_eq!(ex.collect(&l), 1);
        ex.execute(&l, &copy, RetireAfter::default()).unwrap();
        ex.execute(&l, &third, RetireAfter::default()).unwrap();
        assert_eq!(
            ex.device().log,
            [(Graphics, 1), (Graphics, 2), (Copy, 3), (Graphics, 2)]
        );
        l.displayed(display).unwrap();
        assert_eq!(ex.collect(&l), 1);
        assert_eq!(ex.pending(), 2);
    }

    #[test]
    fn unsent_producer_rejected_and_uncertain_submit_quarantined() {
        let mut l = Ledger::new(1);
        let mut ex = Executor::new(
            Probe {
                fail: true,
                ..Default::default()
            },
            &l,
        );
        let producer = pass(&mut l, Copy);
        let consumer = Compiled {
            operations: vec![],
            boundary: l.issue(Graphics, &[producer.boundary.signal]).unwrap(),
        };
        assert_eq!(
            ex.execute(&l, &consumer, RetireAfter::default()),
            Err(ExecuteError::OutOfOrder)
        );
        assert_eq!(
            ex.execute(&l, &producer, RetireAfter::default()),
            Err(ExecuteError::Device(()))
        );
        l.observe(producer.boundary.signal).unwrap();
        assert_eq!(ex.collect(&l), 0);
        assert_eq!(ex.pending(), 1);
        assert_eq!(
            ex.execute(&l, &consumer, RetireAfter::default()),
            Err(ExecuteError::Stopped)
        );
    }
}
