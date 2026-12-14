"""Numerical reference checks for the experimental five-tap XeSS filter.

This models the HLSL arithmetic on synthetic scene colors. The Windows
build separately compiles both DXIL variants and creates both WARP PSOs.
It does not measure RX 7800 XT graphics quality or GPU performance.
"""
import math
import random
from unittest import TestCase


def smoothstep(lo, hi, value):
    t = min(1.0, max(0.0, (value-lo)/(hi-lo)))
    return t*t*(3.0-2.0*t)


def clarify(rgb, nearby, strength=0.65, hdr=False, directional=False, maximum=65504.0):
    y = sum(a*b for a, b in zip(rgb, (0.2126, 0.7152, 0.0722)))
    low, high = min(nearby), max(nearby)
    floor = 0.004 if hdr else 0.035
    contrast = (high-low)/(abs(high)+abs(low)+floor)
    weight = smoothstep(0.018, 0.085, contrast)*(1-0.75*smoothstep(0.48, 0.95, contrast))
    left, right, up, down = nearby
    base = y - sum(nearby)*0.25
    detail = base
    if directional:
        gx, gy = abs(left-right), abs(up-down)
        h = 0.5+0.35*(gx-gy)/(gx+gy+floor)
        edge = y - ((up+down)*0.5*(1-h)+(left+right)*0.5*h)
        allowance = 0.7*abs(base)
        detail = min(base+allowance, max(base-allowance, edge))
    room = max(0.0, high-y if detail > 0 else y-low)
    bound = min(room*0.45, max(y, 0)*(0.16 if hdr else 0.09))
    delta = min(bound, max(-bound, detail*(1.35 if hdr else 1)))
    gain = 1+strength*weight*delta/max(y, floor)
    if not hdr:
        gain = min(gain, 1/max(max(rgb), 0.001))
    else:
        gain = min(gain, max(1.0, maximum/max(max(abs(c) for c in rgb), 0.001)))
    return tuple(c*gain for c in rgb)


class DirectionalClarity(TestCase):
    def test_natural_signed_hdr_denominator_cannot_cancel(self):
        for directional in (False, True):
            for neighbors in [(-0.004, 0, -0.004, 0), (-0.1, 0.096, -0.1, 0.096)]:
                out = clarify((0.1,)*3, neighbors, hdr=True, directional=directional)
                self.assertTrue(all(math.isfinite(c) for c in out))

    def test_hdr_amplification_stays_representable_and_bypass_keeps_peaks(self):
        for maximum, source in [(65504., (65504.,)*3), (64512., (65024.,65024.,64512.)), (1., (1.,)*3)]:
            for directional in (False, True):
                for strength in (0., .35, .65, 1.):
                    out = clarify(source, (maximum*.5,maximum,maximum*.5,maximum),
                                  strength, True, directional, maximum)
                    self.assertTrue(all(math.isfinite(c) for c in out))
                    self.assertTrue(all(o <= max(c, maximum) for c, o in zip(source, out)))
                    if strength == 0.: self.assertEqual(out, source)

    def test_colored_highlights_cannot_overflow_a_channel(self):
        for maximum in (65504., 64512., 1.):
            for rgb in [(maximum, maximum*.3, maximum*.2), (-maximum, maximum, maximum*.5)]:
                for directional in (False, True):
                    out = clarify(rgb, (maximum, 0., 0., 0.), 1., True, directional, maximum)
                    self.assertLessEqual(max(abs(c) for c in out), maximum)

    def test_soft_edge_improves_contrast_in_both_axes(self):
        rgb = (0.45,)*3
        # A dark-side transition with stronger horizontal than vertical change.
        neighborhood = (0.32, 0.63, 0.45, 0.45)
        natural = clarify(rgb, neighborhood)[0]
        edge = clarify(rgb, neighborhood, directional=True)[0]
        self.assertLess(edge, natural)
        self.assertGreater(edge, min(neighborhood))
        self.assertAlmostEqual(edge, clarify(rgb, neighborhood[2:]+neighborhood[:2], directional=True)[0])
        # Rotation and reflection must not privilege an axis.
        self.assertAlmostEqual(edge, clarify(rgb, (0.63, 0.32, 0.45, 0.45), directional=True)[0])
        # Bright side of a soft transition gets a complementary increase.
        bright = (0.63,)*3
        neighbors = (0.45, 0.73, 0.63, 0.63)
        self.assertGreater(clarify(bright, neighbors, directional=True)[0], clarify(bright, neighbors)[0])

    def test_flat_noise_and_hard_edges(self):
        for y in (0.0, 0.01, 0.5, 1.0, 4.0):
            hdr = y > 1.0
            self.assertEqual(clarify((y,)*3, (y,)*4, hdr=hdr, directional=True), (y,)*3)
        for y in (0.0, 1.0):
            self.assertEqual(clarify((y,)*3, (0, 1, y, y), directional=True), (y,)*3)
        self.assertEqual(clarify((0.9,)*3, (0.2,)*4, directional=True), (0.9,)*3)
        self.assertEqual(clarify((0.003,)*3, (0.003, 0.0031, 0.003, 0.003), directional=True), (0.003,)*3)

    def test_cancelling_detail_is_continuous_across_zero(self):
        # Horizontal and vertical curvature cancel in the base filter.
        # Rounding the center either way must not select a full edge correction.
        neighbors = (0.1, 0.9, 0.3, 0.5)
        for offset in (-1e-7, 0, 1e-7):
            center = 0.45+offset
            out = clarify((center,)*3, neighbors, directional=True)
            self.assertLess(abs(out[0]-center), 2e-7)

    def test_random_bounds_and_hue(self):
        rng = random.Random(0x7800)
        for hdr in (False, True):
            for _ in range(32768):
                limit = 8 if hdr else 1
                rgb = tuple(rng.random()*limit for _ in range(3))
                neighbors = tuple(rng.random()*limit for _ in range(4))
                out = clarify(rgb, neighbors, hdr=hdr, directional=True)
                baseline = clarify(rgb, neighbors, hdr=hdr)
                gain = out[0]/rgb[0]
                self.assertTrue(all(math.isfinite(c) and c >= 0 for c in out))
                self.assertLessEqual(gain, 1+0.65*(0.16 if hdr else 0.09)+1e-12)
                self.assertGreaterEqual(gain, 1-0.65*(0.16 if hdr else 0.09)-1e-12)
                for c, o in zip(rgb, out):
                    self.assertAlmostEqual(o, c*gain)
                self.assertGreaterEqual((out[0]-rgb[0])*(baseline[0]-rgb[0]), -1e-12)
                if not hdr:
                    self.assertLessEqual(max(out), 1+1e-12)

    def test_signed_hdr_and_highlights(self):
        for rgb, nearby in [
            ((0.1,)*3, (-0.1, 0.096, -0.1, 0.096)),
            ((-0.01, 0.3, 0.1), (-1.0, 1.0, 0.0, 0.1)),
            ((4.0, 2.0, 1.0), (1.1, 2.5, 2.0, 1.8)),
        ]:
            out = clarify(rgb, nearby, hdr=True, directional=True)
            self.assertTrue(all(math.isfinite(c) for c in out))
        self.assertGreater(clarify((4, 3, 2), (2, 3, 4, 5), hdr=True, directional=True)[0], 1)
