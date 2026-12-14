# Aurora output experiment

For batch inspection of compiled shader register/scratch metadata from RGP
captures, see [Batch shader optimization](../../docs/Batch-Shader-Optimization.md).
This is an offline inventory, not a renderer setting or a timing decoder.

Aurora 0.17 includes an optional Highlights variant for the final
full-screen color pass. The Original mode is the default. The offline
probe compiles the same source and flags as the production build.

The bounded path scales all channels by the same factor above a peak of
0.94. It aims to retain differences between highlights that would otherwise
clip. It can dim whites. It cannot recover detail already lost upstream.
The unbounded path bypasses the curve. The existing alpha signal and
dither remain separate. No new history buffers or texture bindings are used.

From the repository root with a C++17 compiler, Python 3 and Microsoft DXC
supporting pixel shader model 6.6, run the following.

```sh
c++ -std=c++17 -O2 tools/renderer/test_output.cpp -o test-output
./test-output
python3 tools/renderer/probe.py --dxc dxc
```

The probe builds both vignette variants under `target/aurora-output-probe`.
It checks the compiled interface and counts selected DXIL calls including
texture reads. Counts do not measure GPU cost. Keep probe binaries outside
the runtime shader directory. Compare both modes on hardware before
recommending Highlights as a default.

## Hardware comparison

1. Record the GPU driver, exact layer build, console profile, RT, upscaler,
   internal and output resolutions, FPS cap, VRR, refresh rate and HDR.
   For native frame rate, disable frame generation on both runs.
2. Warm the shader caches and repeat a 60–90 second route with a fixed
   starting point, time of day, weather and camera. Alternate run order.
   Keep one process and swap chain per PresentMon CSV. Include
   `MsBetweenPresents` and GPU busy time when available.
3. Use Aurora's Compare captures tool. Check FPS, p99, p99.9 and hitch
   counts. Treat differences inside repeat-run variance as inconclusive.
4. Capture matching lossless frames of bright skies, reflective surfaces,
   dark scenes and UI whites. Check a short pan for trails and shimmer.
   Reject any gain accompanied by clipping, visible dimming of UI, worse
   motion stability or worse frame pacing.

## Primary baseline • Jaxe

Use the exact Jaxe release under comparison and record its version. The
upstream archive named in AURORA.md is a source reference only. Aurora
0.16 retains that archive's replacement shader sources. It includes
independent host-side changes and optional sampler overrides.

Run the following with Python 3. Repeat the pair argument for more runs.

```sh
python tools/renderer/compare.py --pair jaxe1.csv aurora1.csv --pair jaxe2.csv aurora2.csv --pair jaxe3.csv aurora3.csv
```

The last column is the median of Aurora minus Jaxe for each pair. Positive
FPS and negative frame-time deltas favor Aurora. Counts use all positive
intervals, including stalls. Measure a clean route after loading. Do not
pool frame-generation runs with native runs. The script checks process
and swap-chain consistency within each capture and comparable durations.
It cannot identify game settings or evaluate the image.

## Aurora renderer timing reports

For an existing run, point Python 3.10 or newer at the engine log. This tool
reads the file locally. It runs separately from the renderer. For GPU timing
zones, record one run with **Tools → Trace GPU**. Profiling can affect FPS.
Use **Play** and a frame capture to judge actual frame pacing.

```sh
python tools/renderer/trace_report.py logs/run-YYYYMMDD-HHMMSS.log.err
python tools/renderer/trace_report.py logs/run-YYYYMMDD-HHMMSS.log.err --skip 180 --duration 60
python -B -m unittest discover -s tools/renderer -p test_trace_report.py
```

The window selects report timestamps from the start of the log, including the
start and excluding the end. An interval can contain frames from before the
window. Match the same route, cap, streaming settings and frame generation
mode when comparing. An activation line may precede a selected window.

* Host FPS and frame duration are medians of interval averages. They exclude
  generated frames. Submission wait measures host waiting. It cannot replace
  GPU timestamps. Interval averages hide brief hitches.
* **Game pacing** reads normal Play logs, including runs with frame generation.
  It uses the game's own presents before generated frames. Each report covers
  about five seconds. The three numbers are medians of the reports' median
  frame time, p99 frame time and p95 absolute change between adjacent frame
  times. Session-wide percentiles require a raw frame capture. Check the
  longest single interval for isolated stalls. The slow sequence counts
  consecutive reports whose median reached 50 ms (about 20 game FPS) or
  worse. Gaps longer than 7.5 seconds break the sequence. The timestamps
  mark report ends. Loading screens and pauses can also trigger these
  indicators, so use the same warmed gameplay window in both runs.
* To test **XeSS paired output**, keep XeSS 2x generation enabled in both
  runs. Use Play to compare pacing. With Trace GPU, the SDR line counts
  paired draws and draws followed by a copy. Direct copies and other modes
  count toward traced presents only. No paired draws means this capture
  cannot show the effect of the new path.
* DXGI headroom uses the tightest sampled budget and usage pair in each
  interval. A positive value cannot rule out a temporary overrun. The
  streaming allocator has a different limit. Missing samples remain unknown.
* Queue times, GPU zones and CPU presentation counters are weighted by
  reported frame count. The engine usually lists only its 40 heaviest zones.
  Each zone's average uses only reports where it appeared. Compare coverage
  before ranking two captures. A missing zone gives no evidence of zero cost.
* **Aurora XeSS clarity** and **Aurora XeSS edge detail** are listed whenever the trace includes them, even if
  other passes were heavier. Its zone runs to the next timestamp. It can
  include barriers or adjacent unmarked work. Separate GPU queues can overlap.
  The generation counter comes from the XeSS SDK and cannot confirm delivery
  to the monitor.


## Compiled XeSS clarity correctness test

From an x64 Visual Studio developer shell with the Windows SDK installed,
run the following from the repository root.

```powershell
powershell.exe -NoProfile -File tools/renderer/Test-Clarity.ps1
```

This compiles three shaders with production optimization flags, runs them
on D3D12 WARP and checks the complete images against a CPU model and each
other. Tests include partial thread groups and full 4K images. Output is
kept in `target/clarity-test`. The debug layer is checked when available.
It measures correctness only. Use the hardware comparison procedure for
driver behavior, real motion, FPS and smoothness.

R8 extends this fixture to the runtime's RGBA16F, R11G11B10F, RGB10A2 and
RGBA8 textures alongside the float32 reference format. Input and CPU-reference
output are quantized to the tested format. CPU/GPU comparison allows format
rounding; the shared/direct directional outputs must also match as encoded
texture bytes. Cases cover signed near-zero HDR, colored peaks at storage
limits, zero-strength identity, alpha preservation and partial groups.
Every format also runs a full 4K random SDR and HDR image. The format-specific
finite-range gain limit is supplied through the same constant layout used by
the runtime. These are software-device correctness checks, not GPU timings.

The Edge detail reference in this test uses the current continuous
correction with direct texture reads. Candidate 2's earlier sign decision
has been corrected after the full-image GPU/CPU comparison exposed a
rounding-sensitive discontinuity. Compare image quality with that build
separately when measuring the shared-sample optimization.
