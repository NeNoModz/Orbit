"""Check partial groups and clamped halos for the shared XeSS clarity path."""

import unittest


def tiles(width, height):
    for gy in range(0, height, 8):
        for gx in range(0, width, 8):
            samples = {}
            for ly in range(8):
                for lx in range(8):
                    x, y = gx + lx, gy + ly
                    cx, cy = min(x, width - 1), min(y, height - 1)
                    samples[lx + 1, ly + 1] = cx, cy
                    if lx == 0:
                        samples[0, ly + 1] = max(x, 1) - 1, cy
                    if lx == 7:
                        samples[9, ly + 1] = min(x + 1, width - 1), cy
                    if ly == 0:
                        samples[lx + 1, 0] = cx, max(y, 1) - 1
                    if ly == 7:
                        samples[lx + 1, 9] = cx, min(y + 1, height - 1)
            for ly in range(min(8, height - gy)):
                for lx in range(min(8, width - gx)):
                    yield gx + lx, gy + ly, (
                        samples[lx, ly + 1], samples[lx + 2, ly + 1],
                        samples[lx + 1, ly], samples[lx + 1, ly + 2],
                    )


class SharedClarityTile(unittest.TestCase):
    def test_all_edge_residues(self):
        for width in range(1, 19):
            for height in range(1, 19):
                for x, y, samples in tiles(width, height):
                    self.assertEqual(samples, (
                        (max(x - 1, 0), y), (min(x + 1, width - 1), y),
                        (x, max(y - 1, 0)), (x, min(y + 1, height - 1)),
                    ))


if __name__ == "__main__":
    unittest.main()
