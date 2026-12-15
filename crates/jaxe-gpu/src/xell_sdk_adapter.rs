//! Opt-in observation adapter at actual SDK call sites. Never retries, suppresses,
//! schedules or changes a call. Shadow-state recovery is not SDK recovery.
#[path = "xell_lifecycle.rs"]
mod lifecycle;
use lifecycle::{Action, Error, Lifecycle, Ticket};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Call {
    Sleep, SimulationStart, SimulationEnd, SubmitStart,
    Depth, Motion, Hudless, Constants,
    SubmitEnd, SetPresentId, PresentStart, PresentEnd, LastStatus, Enable,
}

#[derive(Default)]
struct Counts {
    calls: u64,
    frames: u64,
    sdk_errors: u64,
    sdk_warnings: u64,
    protocol_errors: u64,
    id_mismatches: u64,
    missing_tags: u64,
    orphaned: u64,
    resyncs: u64,
    first_error: Option<(Call, u32, i32)>,
}

pub(crate) struct Adapter {
    model: Option<Lifecycle>,
    ticket: Option<Ticket>,
    simulation_started: bool,
    tag_mask: u8,
    set_present: bool,
    counts: Counts,
    since: Instant,
}

impl Default for Adapter {
    fn default() -> Self {
        Self { model: None, ticket: None, simulation_started: false, tag_mask: 0,
            set_present: false, counts: Counts::default(), since: Instant::now() }
    }
}

impl Adapter {
    pub(crate) fn from_env() -> Option<Self> {
        std::env::var_os("JAXE_XELL_SDK_ADAPTER").is_some_and(|v| v == "1").then(Self::default)
    }

    fn phase(&mut self, call: impl FnOnce(&mut Lifecycle, Ticket) -> Result<Action, Error>) {
        let result = match (&mut self.model, self.ticket) {
            (Some(model), Some(ticket)) => call(model, ticket),
            _ => Err(Error::Stale),
        };
        self.counts.protocol_errors += u64::from(result.is_err());
    }

    fn begin(&mut self, id: u32, code: i32) {
        if let Some(old) = self.ticket.take() {
            self.counts.orphaned += 1;
            if let Some(model) = &mut self.model { let _ = model.abandon(old); }
        }
        self.simulation_started = false;
        self.tag_mask = 0;
        self.set_present = false;
        let model = self.model.get_or_insert_with(|| Lifecycle::starting_at(id));
        let begun = model.begin(u64::from(id));
        let ticket = match begun {
            Ok((ticket, _)) if ticket.sdk == id => ticket,
            _ => {
                // Observation-only resync, explicitly counted; no SDK context reset.
                self.counts.resyncs += 1;
                self.model = Some(Lifecycle::starting_at(id));
                self.model.as_mut().unwrap().begin(u64::from(id)).unwrap().0
            }
        };
        self.ticket = Some(ticket);
        self.phase(|m, t| m.slept(t, code >= 0));
    }

    /// Records the result of an SDK call that has already happened, unchanged.
    pub(crate) fn record(&mut self, id: u32, call: Call, code: i32) {
        self.counts.calls += 1;
        if code < 0 {
            self.counts.sdk_errors += 1;
            self.counts.first_error.get_or_insert((call, id, code));
        } else if code > 0 { self.counts.sdk_warnings += 1; }
        if matches!(call, Call::Sleep) { self.begin(id, code); return; }
        // Enable/status are not phase markers. They may be queried after PresentEnd.
        if matches!(call, Call::Enable | Call::LastStatus) { return; }
        if self.ticket.is_some_and(|t| t.sdk != id) {
            self.counts.id_mismatches += 1;
            return;
        }
        match call {
            Call::SimulationStart => {
                if self.ticket.is_none() || self.simulation_started || code < 0 {
                    self.counts.protocol_errors += 1;
                } else { self.simulation_started = true; }
            }
            Call::SimulationEnd | Call::SubmitStart => {
                if !self.simulation_started { self.counts.protocol_errors += 1; return; }
                if matches!(call, Call::SimulationEnd) { self.phase(|m, t| m.simulation_end(t)); }
                else { self.phase(|m, t| m.submit_start(t)); }
            }
            Call::Depth | Call::Motion | Call::Hudless | Call::Constants => {
                let (bit, prior) = match call {
                    Call::Depth => (1, 0), Call::Motion => (2, 1),
                    Call::Hudless => (4, 3), _ => (8, 7),
                };
                if self.ticket.is_none() || self.tag_mask != prior { self.counts.protocol_errors += 1; }
                if code == 0 { self.tag_mask |= bit; }
            }
            Call::SubmitEnd => self.phase(|m, t| m.submit_end(t)),
            Call::SetPresentId => {
                self.counts.protocol_errors += u64::from(self.ticket.is_none() || self.set_present);
                self.set_present = code >= 0;
            }
            Call::PresentStart => {
                if !self.set_present { self.counts.protocol_errors += 1; }
                self.phase(|m, t| m.present_start(t));
            }
            Call::PresentEnd => {
                self.phase(|m, t| m.present_end(t));
                self.ticket = None;
                self.counts.frames += 1;
            }
            _ => {}
        }
    }

    /// Explicitly distinguishes a paused/no-input present from successful tagging.
    pub(crate) fn close_inputs(&mut self, id: u32, enabled: bool) {
        if self.ticket.is_some_and(|t| t.sdk != id) { self.counts.id_mismatches += 1; return; }
        if self.tag_mask == 15 { self.phase(|m, t| m.tag(t)); }
        else {
            self.counts.missing_tags += u64::from(enabled);
            self.phase(|m, t| m.without_inputs(t));
        }
    }

    pub(crate) fn line(&mut self) -> Option<String> {
        if self.since.elapsed() < Duration::from_secs(5) { return None; }
        self.since = Instant::now();
        let c = std::mem::take(&mut self.counts);
        Some(format!("XeLL actual SDK adapter (observation only): frames {} calls {} errors {} warnings {} protocol {} id_mismatches {} missing_tags {} orphaned {} shadow_resyncs {} first_error {:?}",
            c.frames, c.calls, c.sdk_errors, c.sdk_warnings, c.protocol_errors,
            c.id_mismatches, c.missing_tags, c.orphaned, c.resyncs, c.first_error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pre(a: &mut Adapter, id: u32) {
        for c in [Call::Sleep, Call::SimulationStart, Call::SimulationEnd, Call::SubmitStart] { a.record(id, c, 0); }
    }
    fn post(a: &mut Adapter, id: u32) {
        for c in [Call::SubmitEnd, Call::SetPresentId, Call::PresentStart, Call::PresentEnd, Call::LastStatus] { a.record(id, c, 0); }
    }
    #[test]
    fn actual_zero_based_sequence_and_paused_frames() {
        let mut a = Adapter::default(); pre(&mut a, 0);
        for c in [Call::Depth, Call::Motion, Call::Hudless, Call::Constants] { a.record(0, c, 0); }
        a.close_inputs(0, true); post(&mut a, 0);
        pre(&mut a, 1); a.close_inputs(1, false); post(&mut a, 1);
        assert_eq!((a.counts.frames, a.counts.protocol_errors, a.counts.missing_tags, a.counts.resyncs), (2, 0, 0, 0));
    }
    #[test]
    fn failed_partial_tags_are_not_successful_tagging() {
        let mut a = Adapter::default(); pre(&mut a, 0);
        a.record(0, Call::Depth, 0); a.record(0, Call::Motion, -7);
        a.record(0, Call::Enable, 0); a.close_inputs(0, false); post(&mut a, 0);
        assert_eq!((a.counts.sdk_errors, a.counts.protocol_errors), (1, 0));
        assert!(matches!(a.counts.first_error, Some((Call::Motion, 0, -7))));
    }
    #[test]
    fn mismatched_sdk_id_is_observed_without_retagging() {
        let mut a = Adapter::default(); pre(&mut a, 12);
        a.record(99, Call::Depth, 0);
        assert_eq!(a.counts.id_mismatches, 1);
        assert_eq!(a.ticket.unwrap().sdk, 12);
    }
    #[test]
    fn missing_tags_while_generation_enabled_are_reported() {
        let mut a = Adapter::default(); pre(&mut a, 0); a.close_inputs(0, true); post(&mut a, 0);
        assert_eq!(a.counts.missing_tags, 1);
    }
    #[test]
    fn failed_sleep_and_duplicate_sleep_are_visible() {
        let mut a = Adapter::default(); a.record(0, Call::Sleep, -1);
        a.record(0, Call::SimulationStart, 0); a.record(0, Call::SimulationEnd, 0);
        a.record(0, Call::Sleep, 0);
        assert_eq!(a.counts.sdk_errors, 1);
        assert!(a.counts.protocol_errors > 0 && a.counts.orphaned > 0);
    }
    #[test]
    fn report_reset_keeps_inflight_id() {
        let mut a = Adapter::default(); pre(&mut a, 8);
        a.since = Instant::now() - Duration::from_secs(6);
        assert!(a.line().is_some());
        a.close_inputs(8, false); post(&mut a, 8);
        assert_eq!(a.counts.protocol_errors, 0);
    }
}
