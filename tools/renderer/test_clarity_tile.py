"""Check shared-memory tile addressing against direct clamped neighbors.

The Windows test executes the compiled shader. This small integer test
covers partial groups and checks every read location was initialized.
"""
from unittest import TestCase


class ClarityTile(TestCase):
    def test_tile_reads_match_direct_cross_at_every_boundary(self):
        for width, height in [(1, 1), (1, 17), (17, 1), (7, 7), (8, 8),
                              (9, 9), (15, 17), (67, 31), (65, 33)]:
            def sample(x, y):
                return min(x, width-1), min(y, height-1)

            for by in range(0, height, 8):
                for bx in range(0, width, 8):
                    tile = {}
                    for ly in range(8):
                        for lx in range(8):
                            px, py = bx+lx, by+ly
                            tx, ty = lx+1, ly+1
                            tile[tx, ty] = sample(px, py)
                            if lx == 0:
                                tile[0, ty] = sample(max(px, 1)-1, py)
                            if lx == 7:
                                tile[9, ty] = sample(px+1, py)
                            if ly == 0:
                                tile[tx, 0] = sample(px, max(py, 1)-1)
                            if ly == 7:
                                tile[tx, 9] = sample(px, py+1)
                    self.assertEqual(len(tile), 96)
                    for ly in range(min(8, height-by)):
                        for lx in range(min(8, width-bx)):
                            px, py = bx+lx, by+ly
                            tx, ty = lx+1, ly+1
                            self.assertEqual([
                                tile[tx-1, ty], tile[tx+1, ty],
                                tile[tx, ty-1], tile[tx, ty+1],
                            ], [
                                sample(max(px, 1)-1, py), sample(px+1, py),
                                sample(px, max(py, 1)-1), sample(px, py+1),
                            ])
