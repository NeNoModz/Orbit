//! Dynamic descriptor occupancy under HostHeap's existing mutex. One bit
//! per slot and whole-run scans replace one boolean read per slot.
//! No GPU resource lifetime or queue synchronization is managed here.

pub(crate) struct Slots {
    words: Vec<u64>,
    len: u32,
}

impl Slots {
    pub(crate) fn new(len: u32, reserved: u32) -> Self {
        let mut slots = Self { words: vec![0; (len as usize).div_ceil(64)], len };
        slots.take(0, reserved.min(len));
        slots
    }

    /// Next fit in physical heap order. A free run can cross the search
    /// cursor, but it must never cross the actual end of the heap.
    pub(crate) fn find(&self, cursor: u32, count: u32) -> Option<u32> {
        if count == 0 || count > self.len { return None; }
        let cursor = cursor.min(self.len);
        self.in_range(cursor, self.len, count).or_else(|| {
            // A run beginning before cursor can extend at most count-1
            // slots past it. The suffix was already searched, so scanning
            // farther again cannot find an earlier next-fit candidate.
            let end = cursor.saturating_add(count - 1).min(self.len);
            (cursor != 0).then(|| self.in_range(0, end, count)).flatten()
        })
    }

    fn in_range(&self, mut at: u32, end: u32, count: u32) -> Option<u32> {
        let mut run = 0;
        while at < end {
            let shift = at % 64;
            let width = (64 - shift).min(end - at);
            let bits = self.words[at as usize / 64] >> shift;
            let free = bits.trailing_zeros().min(width);
            if free != 0 {
                if count - run <= free { return Some(at - run); }
                run += free;
                at += free;
            } else {
                at += bits.trailing_ones().min(width);
                run = 0;
            }
        }
        None
    }

    pub(crate) fn take(&mut self, first: u32, count: u32) {
        assert!(first <= self.len && count <= self.len - first);
        let end = first + count;
        let mut at = first;
        while at < end {
            let shift = at % 64;
            let width = (64 - shift).min(end - at);
            let mask = (u64::MAX >> (64 - width)) << shift;
            self.words[at as usize / 64] |= mask;
            at += width;
        }
    }

    /// Clear a range word by word and yield only previously taken slots.
    /// HostHeap holds its mutex while consuming this iterator and dropping
    /// the slots' retained resources, before another taker can reuse them.
    pub(crate) fn release_range(&mut self, first: u32, count: u32) -> impl Iterator<Item = u32> + '_ {
        let start = first.min(self.len);
        let end = first.saturating_add(count).min(self.len);
        let first_word = start as usize / 64;
        let end_word = if start < end { (end as usize).div_ceil(64) } else { first_word };
        self.words[first_word..end_word].iter_mut().enumerate().flat_map(move |(i, word)| {
            let base = (first_word + i) as u32 * 64;
            let low = start.saturating_sub(base).min(64);
            let high = end.saturating_sub(base).min(64);
            let mask = (u64::MAX >> (64 - (high - low))) << low;
            let mut released = *word & mask;
            *word &= !mask;
            std::iter::from_fn(move || {
                if released == 0 { return None; }
                let at = released.trailing_zeros();
                released &= released - 1;
                Some(base + at)
            })
        })
    }

    #[cfg(test)]
    fn release(&mut self, index: u32) -> bool {
        self.release_range(index, 1).next().is_some()
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(taken: &[bool], cursor: u32, count: u32) -> Option<u32> {
        if count == 0 || count as usize > taken.len() { return None; }
        let scan = |lo: usize, hi: usize| {
            let mut run = 0;
            for at in lo..hi {
                run = if taken[at] { 0 } else { run + 1 };
                if run == count { return Some(at as u32 + 1 - count); }
            }
            None
        };
        scan(cursor.min(taken.len() as u32) as usize, taken.len())
            .or_else(|| scan(0, taken.len()))
    }

    #[test]
    fn aurora_descriptor_run_can_cross_search_cursor_but_never_heap_end() {
        let mut slots = Slots::new(16, 1);
        assert_eq!(slots.find(8, 12), Some(1));
        slots.take(5, 6);
        assert_eq!(slots.find(12, 6), None); // free tail and head do not join
        for i in 5..11 { assert!(slots.release(i)); }
        assert_eq!(slots.find(8, 12), Some(1));
        assert!(!slots.release(16));
        assert!(!slots.release(7));
    }

    #[test]
    fn aurora_descriptor_all_small_masks_match_first_fit_policy() {
        for len in 1..=8 {
            for mask in 0..(1u32 << len) {
                let mut slots = Slots::new(len, 0);
                let scalar: Vec<bool> = (0..len).map(|i| mask & (1 << i) != 0).collect();
                for i in 0..len { if scalar[i as usize] { slots.take(i, 1); } }
                for cursor in 0..=len {
                    for n in 0..=len+1 {
                        assert_eq!(slots.find(cursor, n), reference(&scalar, cursor, n));
                    }
                }
            }
        }
    }

    #[test]
    fn aurora_descriptor_words_match_scalar_model_across_allocations_and_retirements() {
        let mut seed = 0x7800abcdu32;
        let mut next = || { seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5; seed };
        for len in [0, 1, 2, 7, 63, 64, 65, 127, 128, 129, 1024] {
            for reserved in [0, 1, 2] {
                let mut slots = Slots::new(len, reserved);
                let mut scalar: Vec<bool> = (0..len).map(|i| i < reserved).collect();
                let mut cursor = 0;
                for _ in 0..8000 {
                    if len > 0 && next() % 3 == 0 {
                        let first = next() % (len + 2);
                        let count = next() % (len + 2);
                        let mut expected = Vec::new();
                        for i in first..first.saturating_add(count).min(len) {
                            if scalar[i as usize] { expected.push(i); }
                            scalar[i as usize] = false;
                        }
                        assert_eq!(slots.release_range(first, count).collect::<Vec<_>>(), expected);
                    } else {
                        let n = next() % (len + 2);
                        let actual = slots.find(cursor, n);
                        assert_eq!(actual, reference(&scalar, cursor, n), "len={len} cursor={cursor} count={n}");
                        if let Some(first) = actual {
                            slots.take(first, n);
                            scalar[first as usize..(first + n) as usize].fill(true);
                            cursor = (first + n) % len;
                        }
                    }
                }
                assert_eq!(slots.words.len() * 8, (len as usize).div_ceil(64) * 8);
            }
        }
    }
}
