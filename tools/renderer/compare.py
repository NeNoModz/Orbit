"""Compare matched PresentMon runs. No telemetry uploads or external dependencies."""
import argparse
import csv
import math
from pathlib import Path
from statistics import median


def metrics(path):
    times = []
    identities = set()
    with path.open(encoding="utf-8-sig", newline="") as stream:
        rows = csv.DictReader(stream)
        for key in ("ProcessID", "SwapChainAddress", "MsBetweenPresents"):
            if key not in (rows.fieldnames or []):
                raise ValueError(f"{path.name} needs the {key} column")
        for row in rows:
            pid, swap = row["ProcessID"], row["SwapChainAddress"]
            if not pid or not swap:
                raise ValueError(f"{path.name} has missing process or swap chain data")
            identities.add((pid, swap))
            text = row["MsBetweenPresents"]
            if not times and text in ("", "NA", "N/A", "0", "0.000"):
                continue
            ms = float(text)
            if not math.isfinite(ms) or ms <= 0:
                raise ValueError(f"{path.name} has invalid timing on row {rows.line_num}")
            times.append(ms)
    if len(identities) != 1:
        raise ValueError(f"{path.name} must contain one process and one swap chain")
    duration = math.fsum(times)
    n = len(times)
    if duration < 59000 or n < 100:
        raise ValueError(f"{path.name} needs a 60 second or longer capture")
    times.sort()
    slow = math.ceil(n / 100)
    return {
        "Duration (s)": duration / 1000,
        "Present FPS": 1000 * n / duration,
        "1% low FPS": 1000 * slow / math.fsum(times[-slow:]),
        "p99 (ms)": times[math.ceil(.99*n)-1],
        "p99.9 (ms)": times[math.ceil(.999*n)-1],
        "Worst (ms)": times[-1],
        ">50 ms/min": sum(t > 50 for t in times)*60000/duration,
        ">100 ms/min": sum(t > 100 for t in times)*60000/duration,
    }


def compare(pairs):
    results = []
    for jaxe, aurora in pairs:
        a, b = metrics(jaxe), metrics(aurora)
        if abs(a["Duration (s)"] - b["Duration (s)"]) > .05 * a["Duration (s)"]:
            raise ValueError("Match the capture durations within 5%")
        results.append((a, b))
    print(f"Median of {len(results)} pair(s). Check settings, route and FG manually.")
    print(f"{'Metric':18} {'Jaxe':>11} {'Aurora':>11} {'Paired delta':>15}")
    for name in results[0][0]:
        left = [a[name] for a, b in results]
        right = [b[name] for a, b in results]
        delta = median(b-a for a, b in zip(left, right))
        print(f"{name:18} {median(left):11.3f} {median(right):11.3f} {delta:+15.3f}")
    if len(results) < 3:
        print("Preliminary only. Repeat at least three matched pairs.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pair", nargs=2, type=Path, action="append", required=True,
                        metavar=("JAXE_CSV", "AURORA_CSV"))
    try:
        compare(parser.parse_args().pair)
    except (OSError, ValueError, TypeError, csv.Error) as err:
        parser.error(str(err))
