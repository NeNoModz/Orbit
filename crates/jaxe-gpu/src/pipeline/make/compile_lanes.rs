//! XCL-inspired, independently implemented background construction lanes.
//! Scheduling only: shader output, GPU work and frame clocks are unchanged.

pub(super) const LARGE_BYTES: usize = 256 * 1024;
pub(super) const GIANT_BYTES: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lane { Large = 0, Giant = 1 }

pub(super) fn classify(bytes: usize) -> Option<Lane> {
    if bytes >= GIANT_BYTES { Some(Lane::Giant) }
    else if bytes >= LARGE_BYTES { Some(Lane::Large) }
    else { None }
}

pub(super) struct Lanes { active: [bool; 2] }

impl Lanes {
    pub(super) const fn new() -> Self { Self { active: [false; 2] } }
    pub(super) fn available(&self, lane: Lane) -> bool { !self.active[lane as usize] }
    pub(super) fn enter(&mut self, lane: Lane) -> bool {
        if !self.available(lane) { return false; }
        self.active[lane as usize] = true;
        true
    }
    pub(super) fn release(&mut self, lane: Lane) {
        assert!(self.active[lane as usize]);
        self.active[lane as usize] = false;
    }
}

#[cfg(test)]
mod aurora_tests {
    use super::*;

    #[test]
    fn size_boundaries_and_overflow_sized_inputs() {
        assert_eq!(classify(0), None);
        assert_eq!(classify(LARGE_BYTES - 1), None);
        assert_eq!(classify(LARGE_BYTES), Some(Lane::Large));
        assert_eq!(classify(GIANT_BYTES - 1), Some(Lane::Large));
        assert_eq!(classify(GIANT_BYTES), Some(Lane::Giant));
        assert_eq!(classify(usize::MAX), Some(Lane::Giant));
    }

    #[test]
    fn independent_lanes_enforce_one_background_constructor_each() {
        let mut lanes = Lanes::new();
        assert!(lanes.enter(Lane::Large));
        assert!(!lanes.enter(Lane::Large));
        assert!(lanes.enter(Lane::Giant));
        assert!(!lanes.enter(Lane::Giant));
        lanes.release(Lane::Large);
        assert!(lanes.enter(Lane::Large));
        assert!(!lanes.available(Lane::Giant));
        lanes.release(Lane::Large);
        lanes.release(Lane::Giant);
    }
}
