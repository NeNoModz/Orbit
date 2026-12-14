"""Verify the integer range implication used by ORBIT_SORT_SKIP_EMPTY."""

import random
import unittest

UINT_MAX = (1 << 32) - 1
MAX_PROVEN_EMPTY_COUNT = 524287 * 256


def baseline_has_work(group, lane, count):
    thread = ((group << 8) + lane) & UINT_MAX
    chunk = ((count + 255) & UINT_MAX) >> 8
    first = (chunk * thread) & UINT_MAX
    end = min(count, (first + chunk) & UINT_MAX)
    return first < end


class EmptySortGroups(unittest.TestCase):
    def test_accepted_boundary_and_random_ranges(self):
        counts = [0, 1, 255, 256, 257, 511, 512]
        counts += list(range(MAX_PROVEN_EMPTY_COUNT - 257, MAX_PROVEN_EMPTY_COUNT + 1))
        rng = random.Random(0xA1BF269D5B19F025)
        counts += [rng.randrange(MAX_PROVEN_EMPTY_COUNT + 1) for _ in range(64)]
        for group in range(1, 32):
            for count in counts:
                for lane in range(256):
                    self.assertFalse(baseline_has_work(group, lane, count))

    def test_group_zero_and_overflow_cannot_be_blanket_skipped(self):
        self.assertTrue(baseline_has_work(0, 0, 1))
        self.assertTrue(baseline_has_work(32, 1, MAX_PROVEN_EMPTY_COUNT))
        self.assertTrue(baseline_has_work(31, 255, 524353 * 256))


if __name__ == "__main__":
    unittest.main()
