"""Extract CPU-side frame metrics from one run log or PresentMon CSV.

Companion to trace_report.py/read-only tooling: it reuses trace_report's
line patterns and never touches the renderer. Run from the repository root:

    python tools/renderer/cpu_metrics.py logs/run-A.log.err logs/run-B.log.err
    python tools/renderer/cpu_metrics.py caps/jaxe1.csv caps/cpubatch1.csv --pair A B

A log row reports host submission preparation and wait medians, weighted
present-CPU fields, game pacing, sync counters and, when a Trace GPU
(JAXE_CARD_TIMES) run is present, a GPU busy share range. A CSV row reports
present intervals, optional CPU present-API time (MsInPresentAPI) and GPU
busy/idle when the PresentMon build records them. Two files plus --pair
prints deltas for the shared metrics. Aggregation rules mirror
trace_report: interval averages, never pooled raw percentiles.
"""
import argparse
import csv
import math
import sys
from collections import defaultdict
from pathlib import Path
from statistics import median

import trace_report

PRESENT_FIELDS = ("total", "present", "copies", "xess", "fsr")


def percentile(ordered, ratio):
    return ordered[max(1, math.ceil(ratio * len(ordered))) - 1]


def log_metrics(path):
    prepare, wait, host_ms = [], [], []
    present = defaultdict(list)
    pacing = []
    queues = defaultdict(list)
    card_ms = []
    sync = []
    headroom = []
    with path.open(encoding="utf-8-sig", errors="replace") as stream:
        for raw in stream:
            line = trace_report.ANSI.sub("", raw)
            if m := trace_report.FRAME.search(line):
                host_ms.append(float(m[2]))
                prepare.append(float(m[3]))
                wait.append(float(m[4]))
                if m := trace_report.MEMORY.search(line):
                    used, budget = int(m[1]), int(m[2])
                    if budget:
                        headroom.append(budget - used)
            elif m := trace_report.PACING.search(line):
                if int(m[1]) >= 2:
                    # median frame, p99 frame, longest interval, frame-to-frame change p95
                    pacing.append((float(m[2]), float(m[3]), float(m[4]), float(m[5])))
            elif m := trace_report.PRESENT.search(line):
                frames = int(m[1])
                for field, value in trace_report.re.findall(r"(\w+) (\d+\.\d+)\b", m[2]):
                    if field != "peak":
                        present[field].append((frames, float(value)))
            elif m := trace_report.SYNC.search(line):
                sync.append((int(m[1]), int(m[2])))
            elif m := trace_report.CARD.search(line):
                if not int(m[1]):
                    continue
                gfx, cmp_ = float(m[2]), float(m[4])
                card_ms.append((gfx, cmp_))
                queues["graphics"].append(gfx)
                queues["compute"].append(cmp_)
    if not prepare and not present and not pacing and not card_ms:
        raise ValueError(f"{path.name}: no Aurora timing lines found")
    row = {"kind": "log"}
    if prepare:
        row["frame ms (median)"] = median(host_ms)
        row["prepare ms (median)"] = median(prepare)
        row["host wait ms (median)"] = median(wait)
        row["host wait ms (worst report)"] = max(wait)
    if pacing:
        row["game frame p50 (ms)"] = median(p[0] for p in pacing)
        row["game frame p99 (ms)"] = median(p[1] for p in pacing)
        row["game longest interval (ms)"] = max(p[2] for p in pacing)
        row["frame-to-frame p95 (ms)"] = median(p[3] for p in pacing)
    for field in sorted(present):
        entries = present[field]
        row[f"present cpu {field} (wtd ms)"] = trace_report.weighted(entries)
    if card_ms and prepare:
        frame = median(host_ms)
        low = median(max(gfx, cmp_) for gfx, cmp_ in card_ms) / frame
        high = median(gfx + cmp_ for gfx, cmp_ in card_ms) / frame
        # Queues can overlap; the true busy share lies between these bounds.
        row["gpu busy share (max-queue)"] = low
        row["gpu busy share (queue sum)"] = high
        row["gpu idle % (sum bound)"] = 100 * max(0.0, 1 - high)
    if sync:
        merged, dups = map(sum, zip(*sync))
        row["sync merged requests"] = merged
        row["sync duplicate uavs removed"] = dups
    if headroom:
        row["min dxgi headroom (MiB)"] = min(headroom)
    return row


GPU_BUSY_NAMES = ("msgpubusy", "gpbusy", "gpubusy")


def csv_metrics(path):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        rows = list(csv.DictReader(stream))
    if not rows:
        raise ValueError(f"{path.name}: empty CSV")
    names = {n.lower().replace(" ", "").replace("(", "").replace(")", ""): n for n in rows[0]}
    timing = names.get("msbetweenpresents")
    if not timing:
        raise ValueError(f"{path.name}: needs the MsBetweenPresents column")
    cpu_col = names.get("msinpresentapi")

    def column(key):
        for name in names.values():
            norm = name.lower().replace(" ", "").replace("(", "").replace(")", "")
            if key in norm.replace("ms", "", 1) or key in norm:
                return name
        return None

    gpu_col = next((c for c in (column(n) for n in GPU_BUSY_NAMES) if c), None)
    if gpu_col == timing:
        gpu_col = None

    def values(col, strict_positive=False):
        out = []
        for index, row in enumerate(rows):
            text = (row.get(col) or "").strip()
            if not text or text in ("NA", "N/A"):
                continue
            ms = float(text)
            if not math.isfinite(ms) or ms < 0:
                raise ValueError(f"{path.name}: invalid timing on row {index + 2}")
            if strict_positive and ms == 0 and out:
                raise ValueError(f"{path.name}: invalid timing on row {index + 2}")
            if ms > 0 or out or not strict_positive:
                if strict_positive and ms == 0 and not out:
                    continue  # PresentMon's first interval is not measured
                out.append(ms)
        return out

    presents = values(timing, strict_positive=True)
    if not presents:
        raise ValueError(f"{path.name}: no positive present intervals")
    ordered = sorted(presents)
    row = {"kind": "csv"}
    row["frames"] = len(presents)
    row["duration (s)"] = math.fsum(presents) / 1000
    row["fps"] = 1000 * len(presents) / math.fsum(presents)
    row["frame p50 (ms)"] = percentile(ordered, 0.50)
    row["frame p99 (ms)"] = percentile(ordered, 0.99)
    row["frame p99.9 (ms)"] = percentile(ordered, 0.999)
    if cpu_col:
        cpu = sorted(values(cpu_col))
        if cpu:
            row["cpu present-api p50 (ms)"] = percentile(cpu, 0.50)
            row["cpu present-api p99 (ms)"] = percentile(cpu, 0.99)
    if gpu_col:
        gpu = values(gpu_col)
        if len(gpu) >= len(presents) // 2:
            ordered_gpu = sorted(gpu)
            row["gpu busy p50 (ms)"] = percentile(ordered_gpu, 0.50)
            row["gpu busy p99 (ms)"] = percentile(ordered_gpu, 0.99)
            if len(gpu) == len(presents):
                # Same-length columns pair per frame; otherwise percentiles only.
                idle = sorted(max(0.0, (p - g) / p) for p, g in zip(presents, gpu))
                row["gpu idle % p50"] = 100 * percentile(idle, 0.50)
                row["gpu idle % p95"] = 100 * percentile(idle, 0.95)
            else:
                row["gpu idle % p50"] = 100 * max(
                    0.0, 1 - percentile(ordered_gpu, 0.50) / percentile(ordered, 0.50)
                )
    return row


def metrics(path):
    if path.suffix.lower() == ".csv":
        return csv_metrics(path)
    return log_metrics(path)


def fmt(value):
    if isinstance(value, float):
        return f"{value:.2f}"
    return str(value)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inputs", nargs="+", type=Path)
    parser.add_argument("--pair", nargs=2, metavar=("BASE", "CAND"),
                        help="Print B minus A deltas for the first two inputs")
    args = parser.parse_args()
    try:
        rows = [(p, metrics(p)) for p in args.inputs]
    except (OSError, ValueError, TypeError, csv.Error) as err:
        parser.error(str(err))
    keys = sorted({key for _, row in rows for key in row if key != "kind"})
    width = max(len(k) for k in keys)
    print(f"{'Metric':{width}}  " + "   ".join(f"{p.name:>14}" for p, _ in rows))
    for key in keys:
        cells = [fmt(row[key]) if key in row else "-" for _, row in rows]
        print(f"{key:{width}}  " + "   ".join(f"{c:>14}" for c in cells))
    if args.pair and len(rows) >= 2:
        (pa, a), (pb, b) = rows[0], rows[1]
        print(f"\nDeltas {pb.name} minus {pa.name} (negative frame/prepare favors the candidate):")
        for key in keys:
            if key in a and key in b and isinstance(a[key], (int, float)):
                delta = b[key] - a[key]
                print(f"  {key:{width}}  {delta:+.2f}")


if __name__ == "__main__":
    sys.exit(main())
