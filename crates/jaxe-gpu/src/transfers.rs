//! Submission-local buffer transfers. Never reorder commands or fill gaps.
use std::sync::Arc;

pub(crate) struct CopyRange<T> {
    pub src: Arc<T>,
    pub from: u64,
    pub dst: Arc<T>,
    pub to: u64,
    pub len: u64,
}

impl<T> CopyRange<T> {
    #[inline]
    pub(crate) fn append(self, pending: &mut Vec<Self>) {
        // Both ranges were validated against their buffers by the caller.
        // Joining only the tail preserves ordering with all previous writes.
        if let Some(last) = pending.last_mut()
            && Arc::ptr_eq(&last.src, &self.src)
            && Arc::ptr_eq(&last.dst, &self.dst)
            && !Arc::ptr_eq(&self.src, &self.dst)
            && last.from.checked_add(last.len) == Some(self.from)
            && last.to.checked_add(last.len) == Some(self.to)
            && let Some(len) = last.len.checked_add(self.len)
        {
            last.len = len;
            return;
        }
        pending.push(self);
    }
}

pub(crate) fn joined(mut ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    ranges.sort_unstable();
    ranges.dedup_by(|next, kept| {
        if next.0 > kept.1 {
            return false;
        }
        kept.1 = kept.1.max(next.1);
        true
    });
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aurora_transfer_boundaries() {
        let buffers = [Arc::new(0), Arc::new(1), Arc::new(2)];
        let mut batch = Vec::new();
        let mut push = |s: usize, d: usize, from, to| {
            CopyRange {
                src: buffers[s].clone(),
                dst: buffers[d].clone(),
                from,
                to,
                len: 4,
            }
            .append(&mut batch);
        };
        push(0, 1, 0, 8);
        push(0, 1, 4, 12);
        push(0, 1, 8, 16);
        push(0, 1, 16, 20); // source gap
        push(0, 1, 20, 26); // destination gap
        push(0, 1, 24, 28); // overlap
        push(2, 1, 28, 32);
        push(2, 0, 32, 36);
        push(0, 0, 0, 16);
        push(0, 0, 4, 20);
        assert_eq!(batch.len(), 8);
        assert_eq!(batch[0].len, 12);
    }

    #[test]
    fn aurora_transfer_replay() {
        let src = Arc::new(0usize);
        let dst = Arc::new(1usize);
        let input: Vec<_> = (0..4096).map(|i| (i * 37) as u8).collect();
        let mut expected = vec![0; 4096];
        let mut actual = expected.clone();
        let mut batch = Vec::new();
        for i in 0..1024 {
            let from = (i * 71) % 3968;
            let to = (i * 239) % 3968;
            for j in (0..128).step_by(8) {
                let (a, b) = (from + j, to + j);
                expected[b..b + 8].copy_from_slice(&input[a..a + 8]);
                CopyRange {
                    src: src.clone(),
                    dst: dst.clone(),
                    from: a as u64,
                    to: b as u64,
                    len: 8,
                }
                .append(&mut batch);
            }
        }
        assert_eq!(batch.len(), 1024);
        for c in batch {
            let (a, b, n) = (c.from as usize, c.to as usize, c.len as usize);
            actual[b..b + n].copy_from_slice(&input[a..a + n]);
        }
        assert_eq!(expected, actual);
    }

    #[test]
    fn aurora_upload_union() {
        for seed in 0..128usize {
            let mut input = Vec::new();
            let mut before = [false; 512];
            for i in 0..seed {
                let a = (i * 137 + seed) % 480;
                let b = a + 1 + (seed * i) % 31;
                input.push((a, b));
                before[a..b].fill(true);
            }
            let merged = joined(input);
            assert!(merged.windows(2).all(|w| w[0].1 < w[1].0));
            let mut after = [false; 512];
            for (a, b) in merged {
                after[a..b].fill(true);
            }
            assert_eq!(before, after);
        }
    }
}
