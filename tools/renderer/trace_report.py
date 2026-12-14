"""Read one Aurora run-*.log.err without starting or modifying the renderer."""
import argparse
import math
import re
from collections import defaultdict
from datetime import datetime
from pathlib import Path
from statistics import median
from typing import NamedTuple

ANSI = re.compile(r"\x1b\[[0-9;]*m")
STAMP = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?Z)\s")
FRAME = re.compile(
    r"\b(\d+\.\d+) fps, (\d+\.\d+) ms/frame \((\d+\.\d+) ms preparing: "
    r"copies [\d.]+ ms [\d.]+ MB; (\d+\.\d+) ms on the GPU;"
)
MEMORY = re.compile(r"DXGI tightest (\d+)/(\d+) MiB used/budget, over (\d+)/(\d+) samples")
PRESENT = re.compile(r"Aurora present CPU ms/frame over (\d+) frames: (.*)")
STREAM = re.compile(r"Aurora streaming over \d+ frames: allocator (None|Some\(\d+\)) MiB, limit (\d+) MiB")
CARD = re.compile(
    r"the card's time by what ran \(JAXE_CARD_TIMES\), per frame over (\d+) frames: "
    r"graphics queue (\d+\.\d+) ms in (\d+) kinds, compute queue (\d+\.\d+) ms in (\d+) kinds, "
    r"(\d+\.\d+) marks not taken"
)
ZONE = re.compile(r"(.+) (\d+\.\d+) \(\d+\.\d+, \d+\.\d+\)")
FG = re.compile(r"XeSS frame generation: status .*?presents=(\d+) .*?with_generated=(\d+)\b")
SYNC = re.compile(r"Aurora sync: merged requests (\d+) duplicate UAVs (\d+)\b")
PACING = re.compile(
    r"times between presents over (\d+) frames: shortest \d+\.\d+ ms, median (\d+\.\d+), "
    r"95th percentile \d+\.\d+, 99th (\d+\.\d+), longest (\d+\.\d+); "
    r"change from one to the next: median \d+\.\d+ ms, 95th percentile (\d+\.\d+), largest \d+\.\d+"
)


class Pacing(NamedTuple):
    end: float
    frames: int
    typical: float
    p99: float
    longest: float
    change95: float


def pacing_summary(windows):
    # Each line summarizes about five seconds of game presents. The raw
    # distribution is unavailable, so never pool or average percentiles.
    ordered = sorted(windows, key=lambda w: w.end)
    worst = max(ordered, key=lambda w: w.longest)
    slow = streak = best = 0
    for index, w in enumerate(ordered):
        # Avoid joining separate slowdowns across a missing report.
        if index and not 0 < w.end - ordered[index - 1].end <= 7.5:
            streak = 0
        if w.typical < 50:
            streak = 0
            continue
        slow += 1
        streak += 1
        if streak > best:
            best, first, last = streak, ordered[index + 1 - streak].end, w.end
    lines = [
        f"Game pacing   {len(ordered)} reports   {sum(w.frames for w in ordered)} intervals",
        f"Medians across reports (ms)   Frame {median(w.typical for w in ordered):.1f}   "
        f"P99 {median(w.p99 for w in ordered):.1f}   Frame-to-frame change P95 {median(w.change95 for w in ordered):.1f}",
        f"Longest single interval {worst.longest:.1f} ms in report ending +{worst.end:.1f}s",
        f"Reports with median >= 50 ms   {slow}/{len(ordered)}",
    ]
    if best >= 2:
        lines.append(f"Longest slow sequence   {best} consecutive reports ending from +{first:.1f}s to +{last:.1f}s")
    return lines


def samples(lines, skip, duration):
    origin = None
    for raw in lines:
        line = ANSI.sub("", raw)
        stamp = STAMP.match(line)
        if not stamp:
            continue
        when = datetime.fromisoformat(stamp[1][:-1])
        if origin is None:
            origin = when
        elapsed = (when - origin).total_seconds()
        # Concurrent log producers need not emit their lines in timestamp order.
        if skip <= elapsed < skip + duration:
            yield elapsed, line


def weighted(entries):
    return sum(frames * ms for frames, ms in entries) / sum(frames for frames, _ in entries)


def report(lines, skip=0, duration=math.inf, top=6):
    host = []
    pacing = []
    memory = []
    streamed = []
    stream_missing = 0
    fg = []
    present = defaultdict(list)
    scenes = []
    sync = []
    queue = defaultdict(list)
    zones = defaultdict(list)
    card_reports = incomplete = 0
    active_seen = False
    for seconds, line in samples(lines, skip, duration):
        if "Aurora XeSS clarity active" in line:
            active_seen = True
        if m := FRAME.search(line):
            host.append((seconds, *map(float, m.groups())))
            if m := MEMORY.search(line):
                used, budget, over, total = map(int, m.groups())
                if budget and total:
                    memory.append((seconds, budget - used, over, total))
        elif m := PACING.search(line):
            if int(m[1]) >= 2:
                pacing.append(Pacing(seconds, int(m[1]), *map(float, m.groups()[1:])))
        elif m := FG.search(line):
            fg.append(tuple(map(int, m.groups())))
        elif m := STREAM.search(line):
            if m[1] == "None":
                stream_missing += 1
            else:
                streamed.append((int(m[1][5:-1]), int(m[2])))
        elif m := SYNC.search(line):
            sync.append(tuple(map(int, m.groups())))
        elif m := PRESENT.search(line):
            frames = int(m[1])
            if frames:
                if counts := re.search(r"SDR scenes paired (\d+) copied (\d+)", m[2]):
                    scenes.append((frames, int(counts[1]), int(counts[2])))
                for field, value in re.findall(r"(\w+) (\d+\.\d+)\b", m[2]):
                    if field != "peak":
                        present[field].append((frames, float(value)))
        elif m := CARD.search(line):
            frames = int(m[1])
            if not frames:
                continue
            card_reports += 1
            incomplete += float(m[6]) > 0
            for name, value, count in [("graphics", m[2], m[3]), ("compute", m[4], m[5])]:
                if int(count):
                    queue[name].append((frames, float(value)))
            # Some traces contain a second ranking by pixel program. Never add
            # that ranking, or the queue gap aggregates, to individual zones.
            ranking = line.partition("the longest stretch in ms): ")[2].partition("; the draws of all pipelines")[0]
            for item in ranking.strip().split("; "):
                match = ZONE.fullmatch(item)
                if match and not match[1].startswith("between lists"):
                    zones[match[1]].append((frames, float(match[2])))

    if not host and not card_reports and not present and not pacing and not sync:
        raise ValueError("No matching Aurora timing intervals. Check the .log.err file and time window.")
    out = []
    if host:
        fps, ms, prepare, wait = (median(row[i] for row in host) for i in range(1, 5))
        worst = max(host, key=lambda row: row[2])
        out += [
            f"Host intervals {len(host)}    Median {fps:.1f} FPS   {ms:.1f} ms/frame",
            f"Slowest interval {worst[1]:.1f} FPS   {worst[2]:.1f} ms/frame at +{worst[0]:.1f}s",
            f"Median submission preparation {prepare:.1f} ms   Submission wait {wait:.1f} ms",
        ]
        if memory:
            when, room, _, _ = min(memory, key=lambda row: row[1])
            over, total = (sum(row[i] for row in memory) for i in (2, 3))
            out.append(f"Minimum DXGI headroom {room:+d} MiB at +{when:.1f}s   Over budget {over}/{total} samples")
        else:
            out.append("DXGI headroom unavailable")
    if pacing:
        out.extend(pacing_summary(pacing))
    if streamed:
        used, limit = min(streamed, key=lambda s: s[1] - s[0])
        out.append(f"Tightest streaming allocator sample {used}/{limit} MiB")
    if stream_missing:
        out.append(f"Streaming allocator busy for {stream_missing} reports")
    if fg:
        out.append(f"XeSS presents with generation {sum(g for _, g in fg)}/{sum(p for p, _ in fg)}")
    if present:
        out.append("Present CPU ms/frame   " + "   ".join(f"{k} {weighted(v):.2f}" for k, v in present.items()))
    if scenes:
        frames, paired, copied = map(sum, zip(*scenes))
        out.append(f"SDR scene draws   Paired {paired}   Copied {copied}   Traced presents {frames}")
    if sync:
        merged, duplicates = map(sum, zip(*sync))
        out.append(f"Sync reports {len(sync)}   Merged requests {merged}   Duplicate UAV barriers removed {duplicates}")
    if active_seen:
        out.append("XeSS clarity activation recorded in this window")
    if not card_reports:
        out.append("GPU pass times unavailable. Use Tools > Trace GPU for a diagnostic run.")
        return "\n".join(out)
    out.append(f"GPU reports {card_reports}   Reports with missed marks {incomplete}")
    for name, values in queue.items():
        out.append(f"{name.capitalize()} queue {weighted(values):.2f} ms/frame in {len(values)}/{card_reports} reports")
    out.append("Zones by ms/frame when listed   Reports   Name")
    ranked = sorted(zones, key=lambda name: weighted(zones[name]), reverse=True)
    clarity = [name for name in ranked if "Aurora XeSS clarity" in name or "Aurora XeSS edge detail" in name]
    for name in ranked[:top] + [k for k in clarity if k not in ranked[:top]]:
        values = zones[name]
        out.append(f"{weighted(values):>10.3f}                    {len(values):>4}/{card_reports}    {name}")
    if not clarity:
        out.append("XeSS clarity time unavailable in the reported zones")
    out.append("Queues can overlap. Unlisted zones are missing measurements. Avoid adding their times.")
    return "\n".join(out)


def seconds(value):
    number = float(value)
    if number < 0 or not math.isfinite(number):
        raise argparse.ArgumentTypeError("Use a finite nonnegative number of seconds")
    return number


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--skip", type=seconds, default=0, help="Seconds from the first timestamp")
    parser.add_argument("--duration", type=seconds, default=math.inf, help="Seconds of reports to include")
    args = parser.parse_args()
    try:
        with args.log.open(encoding="utf-8-sig", errors="replace") as stream:
            print(report(stream, args.skip, args.duration))
    except (OSError, ValueError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
