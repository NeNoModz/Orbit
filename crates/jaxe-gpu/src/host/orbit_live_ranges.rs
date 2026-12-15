//! Only the storage for the existing sorted fold changes. The caller owns
//! filtering, sorting, lock lifetime, publication and all wait decisions.

// Don't retain a transient oversized allocation in the process-wide line.
// Beyond this limit the caller uses its original output allocation.
const LIMIT: usize = 4096;

#[inline]
pub(super) fn written(ranges: &mut Vec<(usize, usize)>) -> bool {
    if ranges.capacity() > LIMIT {
        return false;
    }
    // dedup_by passes the later, disposable item first. The preceding item
    // already includes every overlapping or adjacent interval folded into it.
    ranges.dedup_by(|next, previous| {
        if next.0 > previous.1 {
            return false;
        }
        previous.1 = previous.1.max(next.1);
        true
    });
    true
}

#[inline]
pub(super) fn owned(ranges: &mut Vec<(usize, usize, usize)>) -> bool {
    if ranges.capacity() > LIMIT {
        return false;
    }
    ranges.dedup_by(|next, previous| {
        if next.0 != previous.0 || next.1 > previous.2 {
            return false;
        }
        previous.2 = previous.2.max(next.2);
        true
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_live_ranges_reuse_storage_and_keep_owner_boundaries() {
        let mut spans = vec![(1, 9), (2, 6), (8, 12), (12, 13), (17, 20)];
        let mut copies = vec![(0, 1, 9), (0, 2, 6), (0, 8, 12), (1, 1, 9), (1, 9, 13)];
        let before = (spans.as_ptr(), copies.as_ptr());
        assert!(written(&mut spans) && owned(&mut copies));
        assert_eq!(before, (spans.as_ptr(), copies.as_ptr()));
        assert_eq!(spans, [(1, 13), (17, 20)]);
        assert_eq!(copies, [(0, 1, 12), (1, 1, 13)]);
    }

    #[test]
    fn orbit_live_ranges_leave_large_scratch_untouched() {
        let mut spans = Vec::with_capacity(LIMIT + 1);
        let mut copies = Vec::with_capacity(LIMIT + 1);
        spans.extend([(1, 2), (2, 3)]);
        copies.extend([(0, 1, 2), (0, 2, 3)]);
        assert!(!written(&mut spans) && !owned(&mut copies));
        assert_eq!(spans, [(1, 2), (2, 3)]);
        assert_eq!(copies, [(0, 1, 2), (0, 2, 3)]);
    }
}
