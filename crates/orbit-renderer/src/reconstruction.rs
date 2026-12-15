//! Fixed-size state handoff for temporal reconstruction. All bit meanings and
//! native state translation are supplied by the adapter. No history ownership.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inputs {
    ColorDepthMotion,
    WithExposureAndMasks,
}

impl Inputs {
    fn slots(self) -> &'static [usize] {
        match self {
            Self::ColorDepthMotion => &[0, 1, 2, 6],
            Self::WithExposureAndMasks => &[0, 1, 2, 3, 4, 5, 6],
        }
    }
}

/// Changes are ordered by the source contract, not by resource or state.
/// Reverse each pair in the same order after the foreign call, even on
/// failure. The host remains responsible for aliasing and lifetime.
pub struct Temporary {
    pairs: [(usize, u32, u32); 7],
    count: usize,
    changed: u8,
}

impl Temporary {
    /// `lookup` can have side effects: always consult it once for each used
    /// slot, even if its declared state would already satisfy the SDK.
    pub fn plan(
        inputs: Inputs,
        mut lookup: impl FnMut(usize) -> Option<u32>,
        read: (u32, u32),
        write: (u32, u32),
        translate: impl Fn(u32) -> u32,
    ) -> Self {
        let mut plan = Self {
            pairs: [(0, 0, 0); 7],
            count: 0,
            changed: 0,
        };
        for &slot in inputs.slots() {
            let Some(state) = lookup(slot) else { continue };
            let (required, native) = if slot == 6 { write } else { read };
            if state & required == 0 {
                plan.pairs[plan.count] = (slot, translate(state), native);
                plan.count += 1;
                plan.changed |= 1 << slot;
            }
        }
        plan
    }

    pub fn pairs(&self) -> &[(usize, u32, u32)] {
        &self.pairs[..self.count]
    }

    pub fn changed(&self, slot: usize) -> bool {
        slot < 7 && self.changed & (1 << slot) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_presence_and_readiness_mask_matches_ordered_reference() {
        for inputs in [Inputs::ColorDepthMotion, Inputs::WithExposureAndMasks] {
            let slots: &[usize] = match inputs {
                Inputs::ColorDepthMotion => &[0, 1, 2, 6],
                Inputs::WithExposureAndMasks => &[0, 1, 2, 3, 4, 5, 6],
            };
            for present in 0u8..128 {
                for ready in 0u8..128 {
                    let mut visits = Vec::new();
                    let plan = Temporary::plan(
                        inputs,
                        |i| {
                            visits.push(i);
                            let bits = if ready & (1 << i) != 0 { 6 } else { 8 };
                            (present & (1 << i) != 0).then_some(bits | 0x100)
                        },
                        (4, 64),
                        (2, 8),
                        |s| s + 1,
                    );
                    assert_eq!(visits, slots);
                    let expected: Vec<_> = slots
                        .iter()
                        .copied()
                        .filter(|&i| present & !ready & (1 << i) != 0)
                        .map(|i| (i, 0x109, if i == 6 { 8 } else { 64 }))
                        .collect();
                    assert_eq!(plan.pairs(), expected);
                    for i in 0..=8 {
                        assert_eq!(plan.changed(i), expected.iter().any(|e| e.0 == i));
                    }
                }
            }
        }
    }

    #[test]
    fn read_does_not_grant_write_or_vice_versa() {
        let plan = Temporary::plan(
            Inputs::ColorDepthMotion,
            |i| Some(if i == 6 { 4 } else { 2 }),
            (4, 64),
            (2, 8),
            |s| s,
        );
        assert_eq!(
            plan.pairs(),
            [(0, 2, 64), (1, 2, 64), (2, 2, 64), (6, 4, 8)]
        );
    }
}
