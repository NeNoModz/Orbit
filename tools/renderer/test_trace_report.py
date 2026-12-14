"""Synthetic interval coverage for the offline renderer report."""
from unittest import TestCase

from trace_report import report


def logged(second, message):
    return f"\x1b[2m2026-12-14T00:00:{second:02}.000Z\x1b[0m INFO jaxe_gpu: {message}\n"


def gpu(count, zone, marks=0):
    return (
        f"the card's time by what ran (JAXE_CARD_TIMES), per frame over {count} frames: "
        f"graphics queue 6.25 ms in 23 kinds, compute queue 0.00 ms in 0 kinds, "
        f"{marks:.1f} marks not taken (list full); the heaviest as ms a frame "
        f"(stretches a frame, the longest stretch in ms): between lists 42.000 (1.0, 42.000); "
        f"{zone}; the draws of all pipelines by their last stage's program (the pixel "
        f"program where there is one), the heaviest thirty of 2 as ms a frame: pixel 4.200"
    )


def host(fps, frame, memory="DXGI unavailable"):
    return (
        f"{fps:.1f} fps, {frame:.1f} ms/frame (1.2 ms preparing: copies 0.0 ms 0.2 MB; "
        f"55.2 ms on the GPU; 0.0 ms copying back 0.0 MB), 1754 draws/frame; {memory}"
    )


def pacing(typical, p99, longest, frames=150):
    return (
        f"times between presents over {frames} frames: shortest 16.0 ms, median {typical:.1f}, "
        f"95th percentile {typical:.1f}, 99th {p99:.1f}, longest {longest:.1f}; "
        "change from one to the next: median 0.3 ms, 95th percentile 2.2, largest 123.0"
    )


class AuroraTraceTests(TestCase):
    def test_pacing_separates_single_hitch_from_slow_windows(self):
        slow = pacing(100, 114, 140, 50)
        text = report([
            logged(0, pacing(24, 42, 2600)),   # very long single interval
            logged(10, slow),                  # writes can arrive out of order
            logged(5, pacing(50, 60, 90, 100)),
            logged(20, slow),                  # missing report at 15 seconds
            logged(25, pacing(25, 30, 34)),    # recovery
            logged(30, slow),
        ])
        self.assertIn("6 reports   550 intervals", text)
        self.assertIn("Frame 75.0   P99 87.0   Frame-to-frame change P95 2.2", text)
        self.assertIn("2600.0 ms in report ending +0.0s", text)
        self.assertIn("median >= 50 ms   4/6", text)
        self.assertIn("2 consecutive reports ending from +5.0s to +10.0s", text)

    def test_pacing_respects_window_and_ignores_incomplete_reports(self):
        text = report([
            logged(0, pacing(100, 126, 150)),
            logged(5, pacing(30, 43, 160)),
            logged(7, pacing(121, 124, 160, 0)),
            logged(8, pacing(110, 111, 135)[:-12]),
            logged(10, pacing(100, 126, 160)),
        ], skip=5, duration=5)
        self.assertIn("median >= 50 ms   0/1", text)
        self.assertNotIn("slow sequence", text)
        self.assertNotIn("Game pacing", report([logged(0, host(30, 33.3))]))

    def test_coverage_and_weighting(self):
        text = report([
            logged(0, "Aurora XeSS clarity active"),
            logged(1, gpu(100, "Aurora XeSS clarity 1.000 (1.0, 1.100)")),
            logged(2, gpu(300, "Aurora XeSS clarity 0.200 (1.0, 0.400)", 0.3)),
            logged(3, gpu(200, "lighting (compute queue) 4.000 (1.0, 5.200)")),
        ], top=1)
        self.assertRegex(text, r"0\.400\s+2/3\s+Aurora XeSS clarity")
        self.assertIn("Reports with missed marks 1", text)
        self.assertIn("lighting (compute queue)", text)
        self.assertNotIn("between lists", text)
        self.assertNotIn("pixel", text)
        self.assertNotIn("Compute queue 0", text)

    def test_directional_zone_is_retained(self):
        text = report([
            logged(0, "Aurora XeSS clarity active directional=true"),
            logged(1, gpu(100, "Aurora XeSS edge detail 0.200 (1.0, 0.300)")),
            logged(2, gpu(100, "lighting 4.000 (1.0, 4.000)")),
        ], top=1)
        self.assertRegex(text, r"0\.200\s+1/2\s+Aurora XeSS edge detail")
        self.assertNotIn("clarity time unavailable", text)

    def test_times_and_memory(self):
        text = report([
            logged(0, host(1, 1000)),
            logged(9, host(10, 100, "DXGI tightest 13501/13200 MiB used/budget, over 2/5 samples")),
            logged(5, host(20, 50, "DXGI tightest 13100/13200 MiB used/budget, over 0/5 samples")),
            logged(8, "XeSS frame generation: status over the last 5 s presents=44 tagged=44 "
                      "no_upscaler_inputs=0 with_generated=41 last_result=0"),
            logged(10, host(1, 1000)),
        ], skip=5, duration=5)
        self.assertIn("Median 15.0 FPS", text)
        self.assertIn("-301 MiB at +9.0s", text)
        self.assertIn("2/10 samples", text)
        self.assertIn("generation 41/44", text)
        self.assertIn("GPU pass times unavailable", text)

    def test_busy_allocator_and_present(self):
        text = report([
            logged(1, "Aurora streaming over 22 frames: allocator None MiB, limit 5632 MiB"),
            logged(2, "Aurora streaming over 24 frames: allocator Some(5270) MiB, limit 5632 MiB"),
            logged(3, "Aurora present CPU ms/frame over 1 frames: total 10.00 peak 30.00 XeLL_sleep 2.00"),
            logged(6, "Aurora present CPU ms/frame over 3 frames: total 2.00 peak 5.00 XeLL_sleep 1.00"),
            logged(8, gpu(50, "lighting 3.000 (1.0, 3.000)")),
        ])
        self.assertIn("allocator busy for 1", text)
        self.assertIn("5270/5632 MiB", text)
        self.assertIn("total 4.00", text)
        self.assertIn("XeLL_sleep 1.25", text)
        self.assertNotIn("peak", text)
        self.assertIn("clarity time unavailable", text)

    def test_paired_coverage_excludes_old_and_unmeasured_intervals(self):
        text = report([
            logged(1, "Aurora present CPU ms/frame over 9 frames: total 3.00"),
            logged(2, "Aurora present CPU ms/frame over 10 frames: total 3.00   SDR scenes paired 7 copied 1"),
            logged(3, "Aurora present CPU ms/frame over 12 frames: total 3.00   SDR scenes paired 4 copied 5"),
        ])
        self.assertIn("Paired 11   Copied 6   Traced presents 22", text)

    def test_sync_reports_distinguish_zero_from_missing(self):
        lines = [
            logged(0, host(30, 33.3)),
            logged(5, "Aurora sync: merged requests 0 duplicate UAVs 0"),
            logged(10, "Aurora sync: merged requests 1 duplicate UAVs 7"),
            logged(15, "Aurora sync: merged requests 2 duplicate UAVs 3"),
        ]
        self.assertNotIn("Sync reports", report(lines, duration=5))
        self.assertIn("Sync reports 1   Merged requests 0", report(lines, skip=5, duration=5))
        self.assertIn("Sync reports 2   Merged requests 3   Duplicate UAV barriers removed 10",
                      report(lines, skip=10))

    def test_missing_window(self):
        with self.assertRaises(ValueError):
            report([logged(0, host(30, 33.3))], skip=60)
