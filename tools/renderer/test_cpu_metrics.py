import csv
import tempfile
import unittest
from pathlib import Path

import cpu_metrics


def stamp(t):
    return f"2026-12-14T09:{int(t // 60):02d}:{t % 60:05.2f}Z"


def demo_log(path):
    body = []
    for i in range(6):
        t = 2.0 + i * 5.0
        body.append(
            f"{stamp(t)} [info] 51.0 fps, 19.6 ms/frame (4.2 ms preparing: copies 0.4 ms 12.0 MB; "
            f"3.1 ms on the GPU; DXGI tightest 6400/7600 MiB used/budget, over 0/120 samples"
        )
        body.append(
            f"{stamp(t + 0.5)} [info] times between presents over 300 frames: shortest 17.2 ms, "
            f"median 19.5, 95th percentile 22.9, 99th 26.4, longest 41.0; change from one to the "
            f"next: median 1.4 ms, 95th percentile 4.2, largest 12.1"
        )
    body.append(
        f"{stamp(33)} [info] Aurora present CPU ms/frame over 300 frames: total 1.20 peak 2.50 xess 0.30"
    )
    body.append(f"{stamp(34)} [info] Aurora sync: merged requests 12 duplicate UAVs 3")
    body.append(
        f"{stamp(35)} [info] the card's time by what ran (JAXE_CARD_TIMES), per frame over 300 frames: "
        f"graphics queue 11.50 ms in 12 kinds, compute queue 2.10 ms in 4 kinds, 0.0 marks not taken; "
        f"the longest stretch in ms): Game scene 9.000 (8.000, 10.000); the draws of all pipelines"
    )
    Path(path).write_text("\n".join(body) + "\n", encoding="utf-8")


class CpuMetricsTests(unittest.TestCase):
    def test_log_metrics(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "run.log.err"
            demo_log(path)
            row = cpu_metrics.log_metrics(path)
        self.assertEqual(row["kind"], "log")
        self.assertAlmostEqual(row["prepare ms (median)"], 4.2)
        self.assertAlmostEqual(row["host wait ms (median)"], 3.1)
        self.assertAlmostEqual(row["game frame p50 (ms)"], 19.5)
        self.assertAlmostEqual(row["game frame p99 (ms)"], 26.4)
        self.assertAlmostEqual(row["present cpu total (wtd ms)"], 1.2)
        self.assertAlmostEqual(row["present cpu xess (wtd ms)"], 0.3)
        self.assertEqual(row["sync merged requests"], 12)
        self.assertEqual(row["min dxgi headroom (MiB)"], 1200)
        self.assertAlmostEqual(row["gpu busy share (max-queue)"], 11.5 / 19.6, places=4)
        self.assertAlmostEqual(row["gpu busy share (queue sum)"], 13.6 / 19.6, places=4)
        self.assertAlmostEqual(row["gpu idle % (sum bound)"], 100 * (1 - 13.6 / 19.6), places=4)

    def test_csv_metrics(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "cap.csv"
            with path.open("w", newline="") as stream:
                writer = csv.writer(stream)
                writer.writerow(
                    ["ProcessID", "SwapChainAddress", "MsBetweenPresents", "MsInPresentAPI", "MsGPUBusy"]
                )
                writer.writerow(["1234", "0xABCD", "", "", ""])
                for i in range(500):
                    writer.writerow(["1234", "0xABCD", "19.6", "2.5", "14.0"])
            row = cpu_metrics.csv_metrics(path)
        self.assertEqual(row["frames"], 500)
        self.assertAlmostEqual(row["fps"], 1000 / 19.6, places=2)
        self.assertAlmostEqual(row["frame p50 (ms)"], 19.6)
        self.assertAlmostEqual(row["cpu present-api p50 (ms)"], 2.5)
        self.assertAlmostEqual(row["gpu busy p50 (ms)"], 14.0)
        self.assertAlmostEqual(row["gpu idle % p50"], 100 * (1 - 14.0 / 19.6), places=4)

    def test_csv_requires_present_column(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "bad.csv"
            path.write_text("ProcessID,SwapChainAddress\n1,2\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                cpu_metrics.csv_metrics(path)

    def test_log_without_timing_fails(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "empty.log.err"
            path.write_text("2026-12-14T09:00:00Z [info] unrelated line\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                cpu_metrics.log_metrics(path)


if __name__ == "__main__":
    unittest.main()
