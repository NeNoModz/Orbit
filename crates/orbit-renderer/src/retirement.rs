//! Independent completion domains. Tokens are issued by the same ledger as
//! physical queue points. An observation is explicit evidence, never a timeout.

use crate::packet::Packet;
use crate::stream::{Event, Submission};
use crate::timeline::{Ledger, Point, TimelineError};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    epoch: u64,
    value: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CpuLanding(Stamp);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenerationFence(Stamp);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayFrame(Stamp);

/// List every applicable hold on an object. No requirements means immediately
/// eligible. Recorded-but-unsubmitted and SDK borrowers must keep their own
/// leases until transferred to a ticket or explicitly released.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RetireAfter {
    pub queues: Vec<Point>,
    pub cpu: Option<CpuLanding>,
    pub generation: Option<GenerationFence>,
    pub display: Option<DisplayFrame>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressError {
    Timeline(TimelineError),
    OutOfOrder,
    MissingProducer,
    GpuPending(Point),
}

#[derive(Default)]
struct Counter {
    issued: u64,
    observed: u64,
}

impl Counter {
    fn next(&self) -> Result<u64, ProgressError> {
        self.issued
            .checked_add(1)
            .ok_or(ProgressError::Timeline(TimelineError::Exhausted))
    }

    fn issue(&mut self, epoch: u64) -> Result<Stamp, ProgressError> {
        self.issued = self.next()?;
        Ok(Stamp {
            epoch,
            value: self.issued,
        })
    }

    fn validate(&self, epoch: u64, stamp: Stamp) -> Result<(), ProgressError> {
        if stamp.epoch != epoch {
            return Err(ProgressError::Timeline(TimelineError::ForeignEpoch));
        }
        if stamp.value == 0 || stamp.value > self.issued {
            return Err(ProgressError::Timeline(TimelineError::Unissued));
        }
        Ok(())
    }

    fn passed(&self, epoch: u64, stamp: Stamp) -> bool {
        stamp.epoch == epoch && stamp.value != 0 && stamp.value <= self.observed
    }
}

#[derive(Default)]
pub(crate) struct Progress {
    cpu: Counter,
    landing_requirements: VecDeque<Vec<Point>>,
    generation: Counter,
    display: Counter,
}

impl Ledger {
    /// Register every accepted submission in sequence, including those with
    /// no CPU copyback. Supply all its final producer points, not interior
    /// marks. A purely CPU/control submission may have no GPU prerequisites.
    pub fn register_landing(
        &mut self,
        submission: &Submission,
        producers: &[Point],
    ) -> Result<CpuLanding, ProgressError> {
        if self.progress.cpu.next()? != submission.sequence() {
            return Err(ProgressError::OutOfOrder);
        }
        if producers.is_empty()
            && submission
                .events()
                .iter()
                .any(|event| matches!(event, Event::Packet(Packet::Work(_))))
        {
            return Err(ProgressError::MissingProducer);
        }
        for &point in producers {
            self.validate(point).map_err(ProgressError::Timeline)?;
        }
        let ticket = CpuLanding(self.progress.cpu.issue(self.epoch())?);
        self.progress
            .landing_requirements
            .push_back(producers.to_vec());
        Ok(ticket)
    }

    /// The adapter must check this before touching readback memory. A true
    /// result grants access to perform landing, not permission to retire.
    pub fn can_land(&self, ticket: CpuLanding) -> Result<(), ProgressError> {
        let cpu = &self.progress.cpu;
        cpu.validate(self.epoch(), ticket.0)?;
        if cpu.observed.checked_add(1) != Some(ticket.0.value) {
            return Err(ProgressError::OutOfOrder);
        }
        for &point in &self.progress.landing_requirements[0] {
            if !self.completed(point) {
                return Err(ProgressError::GpuPending(point));
            }
        }
        Ok(())
    }

    /// Publish only after the CPU has actually applied the writes.
    pub fn landed(&mut self, ticket: CpuLanding) -> Result<(), ProgressError> {
        self.can_land(ticket)?;
        self.progress.landing_requirements.pop_front();
        self.progress.cpu.observed = ticket.0.value;
        Ok(())
    }

    pub fn issue_generation(&mut self) -> Result<GenerationFence, ProgressError> {
        self.progress
            .generation
            .issue(self.epoch())
            .map(GenerationFence)
    }

    /// A dedicated monotonic FG fence, not a graphics-queue watermark.
    pub fn observe_generation(&mut self, fence: GenerationFence) -> Result<(), ProgressError> {
        self.progress.generation.validate(self.epoch(), fence.0)?;
        let observed = &mut self.progress.generation.observed;
        *observed = (*observed).max(fence.0.value);
        Ok(())
    }

    /// Allocate only for committed display obligations, not predicted shows.
    pub fn issue_display(&mut self) -> Result<DisplayFrame, ProgressError> {
        self.progress.display.issue(self.epoch()).map(DisplayFrame)
    }

    /// Require actual contiguous display evidence. A later shown frame is not
    /// proof of a missing frame. Cancellation is not a display observation.
    pub fn displayed(&mut self, frame: DisplayFrame) -> Result<(), ProgressError> {
        let epoch = self.epoch();
        let display = &mut self.progress.display;
        display.validate(epoch, frame.0)?;
        if display.observed.checked_add(1) != Some(frame.0.value) {
            return Err(ProgressError::OutOfOrder);
        }
        display.observed = frame.0.value;
        Ok(())
    }

    pub fn ready(&self, needs: &RetireAfter) -> bool {
        let epoch = self.epoch();
        needs.queues.iter().all(|&p| self.completed(p))
            && needs
                .cpu
                .is_none_or(|p| self.progress.cpu.passed(epoch, p.0))
            && needs
                .generation
                .is_none_or(|p| self.progress.generation.passed(epoch, p.0))
            && needs
                .display
                .is_none_or(|p| self.progress.display.passed(epoch, p.0))
    }
}
