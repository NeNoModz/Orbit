# Aurora output experiment

This is an isolated first stage of renderer work. The Windows package uses
the existing renderer. The probe replaces the final RGB and alpha export
inside the existing full-screen shader for comparison. It leaves the game
inputs, color grading, other shader code and runtime untouched.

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
texture reads. Counts do not measure GPU cost. Keep these files outside
the runtime shader directory until the downstream alpha and color-space
assumptions have been verified with frame captures.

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
