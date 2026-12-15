# CPU batch A/B: experimental-two vs orbit/cpu-batch

`orbit/cpu-batch` trims host-side submission work (cross-queue flight scans,
fence completion polls, small allocations on the present path). It changes no
shader bytes, GPU command content, pacing cadence or upscaler/frame-generation
mode, so the whole comparison is about **CPU frame time with identical output**.
This procedure measures that on the target box (Ryzen 7 7800X3D + RX 7800 XT,
CPU-bound reference frame ~19.6 ms). It reuses existing counters only; add no
new instrumentation to a measured build.

## Builds and labels

- **A** = `experimental-two` (`8af21ad`), the matching baseline package.
- **B** = `orbit/cpu-batch` (`a2d4a5b`), built from this worktree with
  `Build-Aurora.ps1` on Windows (or the renderer-experiment workflow dispatched
  on this ref). Do not measure a `diag`/bench build: instrumented configs are
  excluded from Play packages and cost CPU themselves.
- Two separate install folders, equal `aurora-settings.json`/`jaxe.ini`,
  untouched shader caches on both sides (warm), Pipeline Learning on, exit
  normally so its summary is written.
- Record driver, build-info JSON, cap/VRR/HDR/OS background state per run.

## Confirm the CPU-bound premise first

Run side A once with **Tools → Trace GPU** and check the Play log with
`python tools/renderer/cpu_metrics.py logs/<A>.log.err`. CPU-bound means:
`host wait ms (median)` ≈ 0–2 ms while `gpu busy share (queue sum)` ≪ 1
(equivalently GPU idle well above zero). The ~19.6 ms reference frame with
~31% GPU idle qualifies. If the machine is GPU-bound instead, CPU deltas will
not move frame time — stop and note that.

## Run matrix

1. Same route, camera, time of day, weather, 60 FPS cap as the standing
   baseline; frame generation **off** for the native matrix, on (XeSS 2x) for a
   separate FG matrix. Never pool modes.
2. 90 s warmed runs, **3+ matched pairs, alternated and reversed** (A B B A A B).
3. Per run record: (a) PresentMon CSV with a single process/swap chain —
   include `MsInPresentAPI` and GPU busy columns if the PresentMon build offers
   them; (b) the normal Play `run-*.log.err` (has host prepare/wait, present
   CPU, pacing, sync counters); (c) one Trace GPU log per side **only** for
   GPU-busy-share attribution, never for FPS conclusions (profiling overhead).

## Extraction (existing tooling only)

```powershell
python tools\renderer\compare.py --pair A1.csv B1.csv --pair A2.csv B2.csv --pair A3.csv B3.csv
python tools\renderer\cpu_metrics.py run-A1.log.err run-B1.log.err --pair A B   # repeat per pair
python tools\renderer\trace_report.py logs\run-A1.log.err --skip 180 --duration 60   # context window, same for B
```

`compare.py` covers present-side FPS/1% lows/p99/p99.9/hitch rates.
`cpu_metrics.py` (new in this branch, tested by `test_cpu_metrics.py`) covers
host **submission preparation** and **submission wait** medians, weighted
present-CPU fields, game pacing (p50/p99, longest interval, frame-to-frame
change p95), sync merged-request/duplicate-UAV counters, and GPU busy/idle
share for Trace GPU runs. Percentiles come from interval averages — use them
per run, never pooled across runs.

## Pass / fail thresholds

Pre-register the noise floor: run A-side repeat pairs first and take
`NF` = median |A−A| delta per metric. Require effects in ≥ 2 of 3 pairs and
same direction in the third.

| Metric | Pass | Fail |
| --- | --- | --- |
| Host submission preparation (median ms) | B lower by ≥ max(0.1 ms, 3×NF) | Any increase > NF |
| Frame time p50 / Present FPS (native) | Equal or better by > NF | Worse by > NF |
| Frame time p99 / p99.9, longest interval, >50/>100 ms-per-min | No regression > NF | Any regression > NF, or a new ≥50 ms slow sequence |
| Present-CPU weighted total (log) | Equal or better by > NF | Regression > 0.05 ms/frame |
| Host submission wait | No regression > NF | Increase > NF (CPU work may have moved onto the present path, e.g. added fence polling elsewhere) |
| Sync merged requests / duplicate UAVs (same window, FG mode where applicable) | Unchanged (± counting noise) | Drop in merged requests — means ordering behavior changed; audit before any perf claim |
| GPU idle share (Trace GPU runs) | Informative: expect idle to fall as CPU time falls in a CPU-bound scene | If idle unchanged AND preparation unchanged, the change is inert — treat as no-result, not a win |
| Image parity (standard scene battery, pixel-preserving change) | No visible diffs | Any diff — reject outright |
| Stability | 3+ clean pairs, preload line present, normal exits | Any crash/hang — reject outright |

A pass keeps the branch experimental-only until the full matrix (native + FG +
other routes) repeats the result. Record everything in the paired-run ledger
(CSV/log names, build-info, driver, settings hash) so the comparison is
replayable.

## What this A/B cannot show

Trace GPU and bench builds distort CPU cost and are excluded from FPS claims.
CPU-side wins below the noise floor are inconclusive by design. A CPU win at
19.6 ms/frame says nothing about GPU-bound scenes; measure a GPU-bound route
separately and only require no regression there.
