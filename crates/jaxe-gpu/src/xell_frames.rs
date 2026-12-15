//! Observational frame handoffs only. No SDK calls, sleeps or resource changes.
use std::collections::{BTreeMap, VecDeque};

#[derive(Clone, Copy)]
struct Frame {
    id: u64,
    ticked: bool,
}

#[derive(Default, Debug)]
pub(crate) struct Stats {
    pub ticks: u64,
    pub tick_ends: u64,
    pub repeated_ticks: u64,
    pub built_replaced: u64,
    pub posted_dropped: u64,
    pub presents: u64,
    pub ticked: u64,
    pub complete: u64,
    pub unfinished: u64,
    pub missing: u64,
    pub out_of_order: u64,
    pub simulation_us: u64,
}

#[derive(Default)]
pub(crate) struct Frames {
    next: u64,
    tick: Option<u64>,
    flipped: Option<u64>,
    built: Option<Frame>,
    posted: VecDeque<Frame>,
    current: Option<Frame>,
    last_present: u64,
    simulations: BTreeMap<u64, (u64, Option<u64>)>,
    stats: Stats,
}

impl Frames {
    fn number(&mut self, ticked: bool) -> Frame {
        self.next = self.next.checked_add(1).expect("audit frame ID exhausted");
        Frame { id: self.next, ticked }
    }

    pub(crate) fn tick_begin(&mut self, now: u64) {
        self.stats.ticks += 1;
        self.stats.repeated_ticks += u64::from(self.tick.is_some());
        let frame = self.number(true);
        self.tick = Some(frame.id);
        self.simulations.insert(frame.id, (now, None));
        // Diagnostic history is bounded even for ticks that never produce a frame.
        while self.simulations.len() > 128 {
            self.simulations.pop_first();
        }
    }

    pub(crate) fn tick_end(&mut self, now: u64) {
        if let Some(id) = self.tick.take() {
            self.stats.tick_ends += 1;
            if let Some((_, end)) = self.simulations.get_mut(&id) {
                *end = Some(now);
            }
        }
    }

    pub(crate) fn built(&mut self) {
        if let Some(id) = self.tick {
            if self.flipped == Some(id) { return; }
            self.flipped = Some(id);
            self.stats.built_replaced += u64::from(self.built.replace(Frame { id, ticked: true }).is_some());
        }
    }

    pub(crate) fn posted(&mut self, token: u64) {
        let built = self.built.take();
        if token != 0 {
            self.stats.built_replaced += u64::from(built.is_some());
            return;
        }
        let frame = built.unwrap_or_else(|| self.number(false));
        self.posted.push_back(frame);
        while self.posted.len() > 4 {
            self.posted.pop_front();
            self.stats.posted_dropped += 1;
        }
    }

    pub(crate) fn submit(&mut self) {
        self.current = Some(self.posted.pop_front().unwrap_or_else(|| self.number(false)));
    }

    pub(crate) fn present(&mut self) {
        let frame = self.current.take().unwrap_or_else(|| self.number(false));
        self.stats.presents += 1;
        self.stats.out_of_order += u64::from(frame.id <= self.last_present);
        self.last_present = frame.id;
        if frame.ticked {
            self.stats.ticked += 1;
            match self.simulations.remove(&frame.id) {
                Some((start, Some(end))) => {
                    self.stats.complete += 1;
                    self.stats.simulation_us += end.saturating_sub(start);
                }
                Some((_, None)) => self.stats.unfinished += 1,
                None => self.stats.missing += 1,
            }
        }
    }

    pub(crate) fn take(&mut self) -> Stats {
        std::mem::take(&mut self.stats)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_tick_handoff_and_duplicate_flip() {
        let mut f = Frames::default();
        f.tick_begin(100); f.built(); f.built(); f.posted(0);
        f.tick_end(350); f.submit(); f.present();
        let s = f.take();
        assert_eq!((s.ticks, s.tick_ends, s.presents, s.ticked, s.complete, s.simulation_us), (1, 1, 1, 1, 1, 250));
        assert_eq!((s.built_replaced, s.out_of_order, s.missing, s.unfinished), (0, 0, 0, 0));
        assert_eq!(f.take().presents, 0);
    }

    #[test]
    fn interleaved_frames_keep_their_own_id() {
        let mut f = Frames::default();
        f.tick_begin(0); f.built(); f.posted(0); f.tick_end(20);
        f.tick_begin(30); f.built(); f.posted(0); f.tick_end(80);
        f.submit(); f.present(); f.submit(); f.present();
        let s = f.take();
        assert_eq!((s.complete, s.simulation_us, s.out_of_order), (2, 70, 0));
    }

    #[test]
    fn loading_and_repeated_presents_get_fallback_ids() {
        let mut f = Frames::default();
        f.posted(0); f.submit(); f.present(); f.present();
        let s = f.take();
        assert_eq!((s.presents, s.ticked, s.out_of_order), (2, 0, 0));
    }

    #[test]
    fn unfinished_simulation_and_late_old_frame_are_reported() {
        let mut f = Frames::default();
        f.tick_begin(0); f.built(); f.posted(0);
        f.present(); // A fallback present overtakes the queued frame.
        f.submit(); f.present(); f.tick_end(100);
        let s = f.take();
        assert_eq!((s.unfinished, s.out_of_order), (1, 1));
    }

    #[test]
    fn reset_token_drops_built_and_queue_is_bounded() {
        let mut f = Frames::default();
        f.tick_begin(0); f.built(); f.posted(1); f.tick_end(1);
        for _ in 0..8 { f.posted(0); }
        assert_eq!(f.posted.len(), 4);
        let s = f.take();
        assert_eq!((s.built_replaced, s.posted_dropped), (1, 4));
    }

    #[test]
    fn reporting_does_not_reset_inflight_handoffs() {
        let mut f = Frames::default();
        f.tick_begin(10); f.built(); f.posted(0); f.tick_end(60);
        assert_eq!(f.take().ticks, 1);
        f.submit(); f.present();
        let s = f.take();
        assert_eq!((s.complete, s.simulation_us, s.ticked), (1, 50, 1));
    }

    #[test]
    fn unmatched_ticks_do_not_grow_history_without_bound() {
        let mut f = Frames::default();
        for i in 0..1000 { f.tick_begin(i); f.tick_end(i + 1); }
        assert_eq!(f.simulations.len(), 128);
    }
}
