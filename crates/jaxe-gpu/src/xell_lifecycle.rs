//! Candidate XeLL lifecycle model, also used as an observational SDK shadow.
//! This module performs no SDK calls and never controls the runtime renderer.
//! Methods return proposed actions; the caller must acknowledge a successful sleep.
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Ticket {
    pub native: u64,
    pub sdk: u32,
    epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    DuplicateNative,
    Full,
    Exhausted,
    Stale,
    WrongPhase,
    SleepFailed,
    BackwardPresent,
    PresentBusy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Sleep(u32),
    SimulationStart(u32),
    SimulationEnd(u32),
    SubmitStart(u32),
    SubmitEnd(u32),
    // The same ID must be passed to every resource/constant tag and SetPresentId.
    Tag(u32),
    InputsUnused(u32),
    PresentStart(u32),
    PresentEnd(u32),
}

struct Frame {
    ticket: Ticket,
    slept: bool,
    sleep_failed: bool,
    simulation_ended: bool,
    submit_started: bool,
    submit_ended: bool,
    tagged: bool,
    inputs_unused: bool,
    presenting: bool,
}

pub(crate) struct Lifecycle {
    epoch: u64,
    next: Option<u32>,
    last_present: Option<u32>,
    presenting: Option<Ticket>,
    pending: BTreeMap<u64, Frame>,
}

impl Default for Lifecycle {
    fn default() -> Self {
        Self { epoch: 0, next: Some(1), last_present: None, presenting: None, pending: BTreeMap::new() }
    }
}

impl Lifecycle {
    const LIMIT: usize = 64;

    /// Attach the observer to an existing SDK sequence, including initial ID zero.
    pub(crate) fn starting_at(sdk: u32) -> Self {
        Self { next: Some(sdk), ..Self::default() }
    }

    /// Reserve one SDK ID and propose exactly one sleep for this native frame.
    pub(crate) fn begin(&mut self, native: u64) -> Result<(Ticket, Action), Error> {
        if self.pending.contains_key(&native) { return Err(Error::DuplicateNative); }
        if self.pending.len() >= Self::LIMIT { return Err(Error::Full); }
        let sdk = self.next.ok_or(Error::Exhausted)?;
        self.next = sdk.checked_add(1);
        let ticket = Ticket { native, sdk, epoch: self.epoch };
        self.pending.insert(native, Frame {
            ticket, slept: false, sleep_failed: false, simulation_ended: false,
            submit_started: false, submit_ended: false, tagged: false, inputs_unused: false, presenting: false,
        });
        Ok((ticket, Action::Sleep(sdk)))
    }

    fn frame(&mut self, ticket: Ticket) -> Result<&mut Frame, Error> {
        if ticket.epoch != self.epoch { return Err(Error::Stale); }
        self.pending.get_mut(&ticket.native)
            .filter(|f| f.ticket == ticket).ok_or(Error::Stale)
    }

    /// No marker may be proposed before the SDK sleep has returned successfully.
    pub(crate) fn slept(&mut self, ticket: Ticket, success: bool) -> Result<Action, Error> {
        let f = self.frame(ticket)?;
        if f.slept || f.sleep_failed { return Err(Error::WrongPhase); }
        if !success {
            f.sleep_failed = true;
            return Err(Error::SleepFailed);
        }
        f.slept = true;
        Ok(Action::SimulationStart(ticket.sdk))
    }

    pub(crate) fn simulation_end(&mut self, ticket: Ticket) -> Result<Action, Error> {
        let f = self.frame(ticket)?;
        if !f.slept || f.simulation_ended || f.presenting { return Err(Error::WrongPhase); }
        f.simulation_ended = true;
        Ok(Action::SimulationEnd(ticket.sdk))
    }

    // Submission can overlap simulation, as allowed by the SDK's phase contract.
    pub(crate) fn submit_start(&mut self, ticket: Ticket) -> Result<Action, Error> {
        let f = self.frame(ticket)?;
        if !f.slept || f.submit_started || f.presenting { return Err(Error::WrongPhase); }
        f.submit_started = true;
        Ok(Action::SubmitStart(ticket.sdk))
    }

    /// Admit one batch of resource and constant tags for the reserved SDK ID.
    pub(crate) fn tag(&mut self, ticket: Ticket) -> Result<Action, Error> {
        let f = self.frame(ticket)?;
        if !f.slept || !f.submit_started || f.tagged || f.inputs_unused || f.presenting { return Err(Error::WrongPhase); }
        f.tagged = true;
        Ok(Action::Tag(ticket.sdk))
    }

    /// An explicit non-generated frame has no resource tags, but still presents.
    pub(crate) fn without_inputs(&mut self, ticket: Ticket) -> Result<Action, Error> {
        let f = self.frame(ticket)?;
        if !f.slept || !f.submit_started || f.tagged || f.inputs_unused || f.presenting { return Err(Error::WrongPhase); }
        f.inputs_unused = true;
        Ok(Action::InputsUnused(ticket.sdk))
    }

    pub(crate) fn submit_end(&mut self, ticket: Ticket) -> Result<Action, Error> {
        let f = self.frame(ticket)?;
        if !f.submit_started || f.submit_ended || !(f.tagged || f.inputs_unused) || f.presenting { return Err(Error::WrongPhase); }
        f.submit_ended = true;
        Ok(Action::SubmitEnd(ticket.sdk))
    }

    /// Rejects a missing phase or a present that would move the SDK ID backward.
    pub(crate) fn present_start(&mut self, ticket: Ticket) -> Result<Action, Error> {
        self.frame(ticket)?;
        if self.presenting.is_some() { return Err(Error::PresentBusy); }
        if self.last_present.is_some_and(|last| ticket.sdk <= last) { return Err(Error::BackwardPresent); }
        let f = self.frame(ticket)?;
        if !f.slept || !f.simulation_ended || !f.submit_ended || !(f.tagged || f.inputs_unused) || f.presenting {
            return Err(Error::WrongPhase);
        }
        f.presenting = true;
        self.presenting = Some(ticket);
        self.last_present = Some(ticket.sdk);
        Ok(Action::PresentStart(ticket.sdk))
    }

    pub(crate) fn present_end(&mut self, ticket: Ticket) -> Result<Action, Error> {
        self.frame(ticket)?;
        if self.presenting != Some(ticket) { return Err(Error::WrongPhase); }
        self.presenting = None;
        self.pending.remove(&ticket.native);
        Ok(Action::PresentEnd(ticket.sdk))
    }

    /// Only the adapter can decide how to retire an abandoned SDK frame.
    /// This model never fabricates missing markers or reassigns a tagged ID.
    pub(crate) fn abandon(&mut self, ticket: Ticket) -> Result<(), Error> {
        let f = self.frame(ticket)?;
        if f.presenting { return Err(Error::PresentBusy); }
        self.pending.remove(&ticket.native);
        Ok(())
    }

    /// Invalidates all callbacks after a transition. Does not reset the ID allocator.
    /// The adapter must finish an in-progress Present before invalidating.
    pub(crate) fn invalidate(&mut self) -> Result<(), Error> {
        if self.presenting.is_some() { return Err(Error::PresentBusy); }
        self.epoch = self.epoch.checked_add(1).ok_or(Error::Exhausted)?;
        self.pending.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(l: &mut Lifecycle, native: u64) -> Ticket {
        let (t, action) = l.begin(native).unwrap();
        assert_eq!(action, Action::Sleep(t.sdk));
        assert_eq!(l.slept(t, true), Ok(Action::SimulationStart(t.sdk)));
        assert_eq!(l.submit_start(t), Ok(Action::SubmitStart(t.sdk)));
        assert_eq!(l.simulation_end(t), Ok(Action::SimulationEnd(t.sdk)));
        assert_eq!(l.tag(t), Ok(Action::Tag(t.sdk)));
        assert_eq!(l.submit_end(t), Ok(Action::SubmitEnd(t.sdk)));
        t
    }

    #[test]
    fn sdk_zero_and_non_generated_frame_are_explicit() {
        let mut l = Lifecycle::starting_at(0);
        let (t, _) = l.begin(123).unwrap(); assert_eq!(t.sdk, 0);
        l.slept(t, true).unwrap(); l.simulation_end(t).unwrap(); l.submit_start(t).unwrap();
        l.without_inputs(t).unwrap();
        assert_eq!(l.tag(t), Err(Error::WrongPhase));
        l.submit_end(t).unwrap(); l.present_start(t).unwrap(); l.present_end(t).unwrap();
        assert_eq!(l.begin(124).unwrap().0.sdk, 1);
    }

    #[test]
    fn complete_frame_keeps_one_id_through_tags_and_present() {
        let mut l = Lifecycle::default(); let t = ready(&mut l, 71);
        assert_eq!(l.present_start(t), Ok(Action::PresentStart(t.sdk)));
        assert_eq!(l.present_end(t), Ok(Action::PresentEnd(t.sdk)));
        assert!(l.pending.is_empty());
        assert_eq!(l.tag(t), Err(Error::Stale));
    }

    #[test]
    fn no_marker_before_sleep_or_after_failed_sleep() {
        let mut l = Lifecycle::default(); let (t, _) = l.begin(1).unwrap();
        assert_eq!(l.simulation_end(t), Err(Error::WrongPhase));
        assert_eq!(l.submit_start(t), Err(Error::WrongPhase));
        assert_eq!(l.tag(t), Err(Error::WrongPhase));
        assert_eq!(l.slept(t, false), Err(Error::SleepFailed));
        assert_eq!(l.slept(t, true), Err(Error::WrongPhase));
        assert_eq!(l.begin(1), Err(Error::DuplicateNative));
    }

    #[test]
    fn one_sleep_and_one_tag_batch_per_frame() {
        let mut l = Lifecycle::default(); let t = ready(&mut l, 1);
        assert_eq!(l.slept(t, true), Err(Error::WrongPhase));
        assert_eq!(l.tag(t), Err(Error::WrongPhase));
        assert_eq!(l.simulation_end(t), Err(Error::WrongPhase));
    }

    #[test]
    fn present_requires_finished_simulation_and_tagging() {
        let mut l = Lifecycle::default(); let (t, _) = l.begin(1).unwrap();
        l.slept(t, true).unwrap(); l.submit_start(t).unwrap();
        assert_eq!(l.present_start(t), Err(Error::WrongPhase));
        l.tag(t).unwrap();
        assert_eq!(l.present_start(t), Err(Error::WrongPhase));
        l.simulation_end(t).unwrap();
        assert_eq!(l.present_start(t), Err(Error::WrongPhase));
        l.submit_end(t).unwrap(); l.present_start(t).unwrap(); l.present_end(t).unwrap();
    }

    #[test]
    fn delayed_old_frame_cannot_present_after_a_newer_one() {
        let mut l = Lifecycle::default(); let a = ready(&mut l, 1); let b = ready(&mut l, 2);
        l.present_start(b).unwrap(); l.present_end(b).unwrap();
        assert_eq!(l.present_start(a), Err(Error::BackwardPresent));
        l.abandon(a).unwrap();
        let c = ready(&mut l, 3); assert!(c.sdk > b.sdk);
        l.present_start(c).unwrap(); l.present_end(c).unwrap();
    }

    #[test]
    fn transition_invalidates_callbacks_without_reusing_sdk_ids() {
        let mut l = Lifecycle::default(); let old = ready(&mut l, 4);
        l.invalidate().unwrap(); let new = ready(&mut l, 4);
        assert!(new.sdk > old.sdk);
        assert_eq!(l.simulation_end(old), Err(Error::Stale));
        assert_eq!(l.present_end(old), Err(Error::Stale));
        l.present_start(new).unwrap(); l.present_end(new).unwrap();
    }

    #[test]
    fn in_progress_present_cannot_be_reset_or_abandoned() {
        let mut l = Lifecycle::default(); let a = ready(&mut l, 1); let b = ready(&mut l, 2);
        l.present_start(a).unwrap();
        assert_eq!(l.present_start(b), Err(Error::PresentBusy));
        assert_eq!(l.invalidate(), Err(Error::PresentBusy));
        assert_eq!(l.abandon(a), Err(Error::PresentBusy));
        l.present_end(a).unwrap(); l.present_start(b).unwrap(); l.present_end(b).unwrap();
    }

    #[test]
    fn pending_frames_are_bounded_and_skips_leave_id_gaps() {
        let mut l = Lifecycle::default(); let mut tickets = Vec::new();
        for n in 0..Lifecycle::LIMIT { tickets.push(l.begin(n as u64).unwrap().0); }
        assert_eq!(l.begin(1000), Err(Error::Full));
        let old = tickets[0]; l.abandon(old).unwrap();
        let (new, _) = l.begin(1000).unwrap(); assert!(new.sdk > old.sdk);
    }

    #[test]
    fn counter_exhaustion_never_wraps_or_reuses_zero() {
        let mut l = Lifecycle { next: Some(u32::MAX), ..Lifecycle::default() };
        let t = ready(&mut l, 1); assert_eq!(t.sdk, u32::MAX);
        l.present_start(t).unwrap(); l.present_end(t).unwrap();
        l.invalidate().unwrap(); assert_eq!(l.begin(2), Err(Error::Exhausted));
    }

    #[test]
    fn all_permutations_of_four_completed_frames_never_admit_backward_ids() {
        fn permute(values: &mut [usize], at: usize, check: &mut impl FnMut(&[usize])) {
            if at == values.len() { check(values); return; }
            for n in at..values.len() { values.swap(at, n); permute(values, at + 1, check); values.swap(at, n); }
        }
        let mut cases = 0;
        permute(&mut [0, 1, 2, 3], 0, &mut |order| {
            let mut l = Lifecycle::default(); let tickets: Vec<_> = (0..4).map(|n| ready(&mut l, n)).collect();
            let mut previous = 0;
            for &i in order {
                let t = tickets[i];
                if t.sdk > previous {
                    l.present_start(t).unwrap(); l.present_end(t).unwrap(); previous = t.sdk;
                } else { assert_eq!(l.present_start(t), Err(Error::BackwardPresent)); l.abandon(t).unwrap(); }
            }
            cases += 1;
        });
        assert_eq!(cases, 24);
    }
}
