//! Local reductions only. No state carries over to another command or fence.

/// Two adjacent graphics dependencies on the SAME monotonically increasing
/// compute fence. Attribute ties to the shared resource, as before.
#[inline]
pub(crate) fn graphics_dependency(shared: u64, indirect: Option<u64>) -> (u64, bool) {
    match indirect {
        Some(value) if value > shared => (value, true),
        _ => (shared, false),
    }
}

/// A wait already enqueued on the consumer covers the same producer fence.
/// It can prune the scan, but is not a title wait or GPU completion. Keep
/// covered flights when counting title-unordered pairs and merged requests.
#[inline]
pub(crate) fn pending_floor(
    latest: u64,
    floor: u64,
    waited: u64,
    count_covered: bool,
    completed: impl FnOnce() -> u64,
) -> Option<u64> {
    let floor = if count_covered { floor } else { floor.max(waited) };
    if latest <= floor {
        return None;
    }
    let floor = floor.max(completed());
    (latest > floor).then_some(floor)
}

/// Compare adjacent translated UAV barriers within one legacy call.
/// Some(null) is a global UAV barrier. None breaks the run, including
/// when a transition was handled independently by the enhanced path.
#[inline]
pub(crate) fn duplicate_uav<T: Copy + Eq>(
    previous: &mut Option<T>,
    translated: Option<(u32, u32, T)>,
) -> bool {
    let next = match translated {
        Some((2, 0, resource)) => Some(resource),
        _ => None,
    };
    let duplicate = next.is_some() && next == *previous;
    *previous = next;
    duplicate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aurora_sync_preserves_graphics_dependency() {
        // Model the old sequential calls with an earlier queued wait
        // and a compute fence that may advance between the two queries.
        let mut reduced = 0;
        for waited in 0..=6 {
            for done in 0..=6 {
                for later in done..=6 {
                    for shared in 0..=6 {
                        for indirect in std::iter::once(None).chain((0..=6).map(Some)) {
                            let mut old = waited;
                            let mut count = 0;
                            for (target, progress) in
                                [(shared, done), (indirect.unwrap_or(0), later)]
                            {
                                if target > old.max(progress) {
                                    old = target;
                                    count += 1;
                                }
                            }
                            let (value, reason) = graphics_dependency(shared, indirect);
                            assert_eq!(reason, indirect.is_some_and(|v| v > shared));
                            let new = if value > waited.max(done) {
                                value
                            } else {
                                waited
                            };
                            // At the same instant both queues cover the same
                            // dependencies, even if completion raced a query.
                            assert_eq!(old.max(later), new.max(later));
                            if done == later {
                                let calls = usize::from(new > waited);
                                assert!(calls <= count);
                                reduced += count - calls;
                            }
                        }
                    }
                }
            }
        }
        assert!(reduced > 0);
        assert_eq!(
            graphics_dependency(u64::MAX - 1, Some(1)),
            (u64::MAX - 1, false)
        );
    }

    #[test]
    fn aurora_sync_polls_only_for_uncovered_work() {
        for latest in 0..=8 {
            for floor in 0..=8 {
                for done in (0..=8).chain([u64::MAX]) {
                    for waited in (0..=8).chain([u64::MAX]) {
                        for count_covered in [false, true] {
                            let mut polls = 0;
                            let result = pending_floor(latest, floor, waited, count_covered, || {
                                polls += 1;
                                done
                            });
                            let visible = |v| v > floor && (count_covered || v > waited);
                            assert_eq!(polls, usize::from(visible(latest)));
                            assert_eq!(result.is_some(), visible(latest) && latest > done);
                            for fence in 1..=latest {
                                assert_eq!(
                                    result.is_some_and(|cut| fence > cut),
                                    visible(fence) && fence > done
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn covered_flights_do_not_change_the_required_wait() {
        // A bit marks a shared or unknown flight. A separate dependency
        // (e.g. a setup or send) can still require order with no flights.
        for mask in 0u32..32 {
            for title in 0u64..=5 {
                for waited in 0u64..=5 {
                    for done in 0u64..=5 {
                        let target = |cut: Option<u64>| {
                            (1u64..=5)
                                .rev()
                                .find(|&v| cut.is_some_and(|n| v > n) && mask & (1u32 << (v - 1)) != 0)
                                .unwrap_or(0)
                        };
                        let old = target(Some(title.max(done)));
                        let new = target(pending_floor(5, title, waited, false, || done));
                        for other in 0..=5 {
                            let before = old.max(other);
                            let after = new.max(other);
                            assert_eq!(
                                (before > waited.max(done)).then_some(before),
                                (after > waited && after > done).then_some(after)
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn aurora_sync_only_adjacent_identical_unflagged_uavs() {
        let global = Some((2, 0, 0));
        let a = Some((2, 0, 1));
        let b = Some((2, 0, 2));
        let alias = Some((1, 0, 1));
        let flagged = Some((2, 1, 1));
        let cases = [global, a, b, alias, flagged, None, Some((0, 0, 1))];
        for x in cases {
            for y in cases {
                for z in cases {
                    let mut previous = None;
                    let mut expected = None;
                    for op in [x, y, z] {
                        let repeated = [global, a, b].contains(&op) && op == expected;
                        assert_eq!(duplicate_uav(&mut previous, op), repeated);
                        expected = op;
                    }
                }
            }
        }
    }
}
