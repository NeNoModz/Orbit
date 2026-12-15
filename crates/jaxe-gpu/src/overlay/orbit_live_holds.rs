//! Upload references travel together in the existing retirement record.
//! No panel pixels, upload memory or descriptors are shared across leases.
use smallvec::SmallVec;

pub(crate) enum Holds<T> {
    Legacy {
        _buffers: Vec<T>,
    },
    Inline {
        _buffers: SmallVec<[T; super::PLACES.len()]>,
    },
}

impl<T> Holds<T> {
    pub(super) fn retain(copies: impl Iterator<Item = T>, enabled: bool) -> Option<Self> {
        if enabled {
            let buffers: SmallVec<[_; super::PLACES.len()]> = copies.collect();
            (!buffers.is_empty()).then_some(Self::Inline { _buffers: buffers })
        } else {
            let buffers: Vec<_> = copies.collect();
            (!buffers.is_empty()).then_some(Self::Legacy { _buffers: buffers })
        }
    }
}

#[test]
fn orbit_live_all_panel_subsets_preserve_order_and_lifetime() {
    use std::sync::Arc;
    for enabled in [false, true] {
        for mask in 0..8 {
            let tokens = super::PLACES.map(Arc::new);
            let visible = |i: usize| mask & (1 << i) != 0;
            let copies = tokens
                .iter()
                .enumerate()
                .filter(|(i, _)| visible(*i))
                .map(|(_, t)| t.clone());
            let holds = Holds::retain(copies, enabled);
            assert_eq!(holds.is_none(), mask == 0);
            let retained = match &holds {
                Some(Holds::Inline { _buffers: buffers }) => {
                    assert!(enabled && !buffers.spilled());
                    buffers.as_slice()
                }
                Some(Holds::Legacy { _buffers: buffers }) => {
                    assert!(!enabled);
                    buffers.as_slice()
                }
                None => &[],
            };
            let expected = (0..3).filter(|i| visible(*i));
            assert!(retained.iter().map(|p| **p as usize).eq(expected));
            for (i, token) in tokens.iter().enumerate() {
                assert_eq!(Arc::strong_count(token), 1 + usize::from(visible(i)));
            }
            drop(holds);
            assert!(tokens.iter().all(|t| Arc::strong_count(t) == 1));
        }
    }
}
