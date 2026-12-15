# Aurora Experimental Two • Standalone Windows 11 experiment

Modified 2026-12-14 from [Jaxe](https://git.gtahub.st/MrEikka/jaxe) main archive
SHA256 10ba5b2c8dd95f0384d162a5a9305d9e13f6c5c61746b8c7d17a761f59ea25e8.
GPL-3.0-or-later. Retain upstream notices and third-party terms.
See UPSTREAM.md for the original project. No prior installation required.
Extract the complete package and open Aurora.cmd. Use Browse to select the game directory.
The game and optional mods are excluded. AMD FidelityFX and SDL are bundled with
their terms. Microsoft Agility SDK is required. Intel XeSS is optional.
Components shows local status, offered versions, publisher terms and paths
for manual installation. Play asks before downloading missing runtimes.
Decline Agility to cancel startup. Declining XeSS uses FSR for this run.
No optional archive is enabled automatically. A verified hash is not a
license or a promise of compatibility. Check publisher terms before use.
No performance or image quality improvement has been verified on a GPU.

## Build on Windows

Install x64 Visual Studio C++ build tools and Windows SDK with DXC supporting shader model 6.6.
Install rustup with the x64 MSVC host. In Developer PowerShell for x64, from this root run
`./Build-Aurora.ps1`. The pinned Rust toolchain and locked dependencies require network access.
The script tests and packages the game layer in target/Aurora. Use a clean directory.

## Run

Aurora.cmd opens the custom launcher. Play saves the last configuration to jaxe.ini.bak and hands off to
jaxe.ps1 -NoGui by default. The custom UI exits. Downloads require consent.
For experimental native startup use Aurora.cmd --native. Rust starts Aurora.exe only
after checking the plan against the same PowerShell preparation pass. Otherwise
the script can start it instead. To restore settings, close both programs
and copy the backup over jaxe.ini. Check the in-game settings after launching.
The 1080p benchmark uses an independent preset and disables both experiments.

Default baseline is 4K FSR 3.1 Quality (nominal 2560 x 1440), Series X, 30 cap, Smooth compile,
no frame generation. Other detail overrides persist. Verify actual display mode and VRR in Windows.
At fixed 188 Hz a 30 fps cadence is uneven. Try 120 Hz if supported when VRR is unavailable.
A 60 cap needs game-speed verification. Test XeSS and FSR frame generation separately.

## Two independent switches

* Experimental pacing sets AURORA_PACING=1. In crates/jaxe-gpu/src/frame.rs and frame/aurora.rs,
  full frame-origin waits use absolute deadlines. The last 250 microseconds may spin on one CPU
  thread. An oversleep greater than 1/32 interval or 500 microseconds, whichever is less,
  resets the phase. This can trade throughput and power for more even intervals. Short polls
  retain upstream behavior. Shader, I/O and GPU stalls are outside this mechanism.
* Experimental detail sets AURORA_DETAIL=1. In crates/jaxe-gpu/src/sampler.rs selected regular
  anisotropic trilinear samplers can use up to half a mip of negative secondary bias.
  Upstream forced JAXE_UPSCALER_BIAS takes priority. Check texture shimmer, specular gloss
  and VRAM pressure. This option may increase cost. Stock Jaxe ignores both switches.

## How to decide

Compare stock, both off, each switch alone, then both on. Repeat against each reference
using matched game version, save, weather, camera path, driver, resolution and cap.
Separate cold shader-cache runs from warmed runs. Capture at least three 90-second passes
per condition in busy traffic and at night with frame generation disabled.
Use Compare captures with PresentMon CSVs containing MsBetweenPresents for one process
and swap chain per file. Exclude loading and menus consistently. Record loading tests separately.
The tool measures application presents. Confirm displayed intervals and dropped frames separately.
Compare medians and worst runs. Require at least the baseline FPS within repeat variation,
no regression in p99/p99.9 or hitches per minute, and inspect every interval above 50 ms.
Do not count a capped tie as faster. Check input latency and real-time game speed separately.
Compare matched 4K lossless stills and clips blind, especially road markings, foliage,
fences, faces, rainy reflections and HUD edges. Reject a setting if it wins stills but shimmers
in motion. Leave experiments off unless they pass on the target PC.

## Build options and cache change

On Windows 11 install Visual Studio 2022 Build Tools with Desktop development with C++,
MSVC v143 x64/x86 and a recent Windows 11 SDK, plus Rustup (x64 MSVC).
Extract to a short local path and run Build-Aurora.cmd. The wrapper finds Visual Studio
using vswhere and opens the x64 developer environment. No game is needed to compile.
Alternatively, the included .github/workflows/windows.yml is manually triggered through
Actions on a private repository with these sources at its root. Hosted runner minutes may cost money.
Extract the archive into a dedicated writable folder outside the source tree.

Changes on 2026-12-13 in jaxe-pipeline/src/cache.rs and jaxe-gpu/src/shader_cache.rs
reuse the freshly encoded shader bytes after successful disk publication. The original
cache path API, key and encoding remain compatible. Hits still use file reads. This saves
one reopen and read per successful conversion. It does not avoid compilation on a miss.

## 0.6 • Learned graphics preload

Turn on **Learn late graphics pipelines** before each comparison run. It starts
off. Orbit records up to 64 identifiers in orbit-late-v1.txt under the pipeline
cache at normal exit. It uses existing budget-miss flags and excludes compute
and permanent bake work. On the next launch, normal preload workers keep
predicted graphics objects alive even when their disk cache is warm. Live
draw requests still take priority. Earlier misses outrank previously learned
entries. No extra workers, longer waits, or resolution changes are requested.

In logs/run-* look for "Orbit graphics preload summary". The counts refer to
distinct pipeline objects. A late object missed the shared wait budget at least
once. predictions_used counts previously listed objects used and successfully
built. ready_on_first_use counts predicted objects ready at their first request.
Neither count measures dropped frames. A busy pipeline table or abrupt exit
may leave previous history in place. Disable the option to ignore the history.

For a fair test, warm the cache first, exit normally, then compare the same
90-second route with learning disabled and enabled in alternating order.
Repeat three times each. Hold all other options constant, including frame
generation off. Measure load time and memory too. Reject extra pop-in,
worse frame times or lower FPS. Test experimental texture detail separately.

## 0.7 • Optional idle VRAM release

The background worker reuses existing budget observations. Below 128 MiB of
room under the internal target, three distinct samples spanning at least two
seconds permit release of the spare card buffer heap after five idle seconds.
The usual timeout is 60 seconds. A missing or repeated measurement, recovery
or a sampling gap over three seconds interrupts the streak. Each early release
starts a 60-second cooldown. This affects no active allocations or texture levels.
The option is vendor independent. It defaults off and is excluded from the
fixed 1080p benchmark.

On the same warmed route compare FPS, p99 and the count of frames above 50 ms
with only this option changed. Inspect logs/run-* for "Orbit released an empty
graphics heap". A new allocation shortly after release can cause stutter.
Keep this off if pressure never occurs or if the loaded scene regresses.

## 0.8 • Independent reconstruction and clarity controls

The original Quality mode targets 2560 x 1440 at 4K output. Ultra Quality
uses the existing 0.77 scale, rounded to the engine's 16-pixel grid, for
2960 x 1664. Actual input sizes depend on the title and upscaler. This is
an optional load increase. No new history buffers, jitter overrides, motion
vector adjustments or generation settings are introduced.

FSR output sharpening uses the existing FidelityFX dispatch and defaults to
0.3. Compare 0.4 at original Quality first, then try Ultra Quality at 0.3
separately. Check moving silhouettes, hair, fences and wet road markings
against the same route on 0.7. Reject changes that add trails, halos,
shimmer or frame-time regressions. XeSS uses its existing reconstruction.

## 0.9 • Detail controls and frame generation

AURORA_AF accepts 8 or 16 as a minimum for existing anisotropic samplers
with linear mip filtering and a LOD range. Comparison and reduction filters
keep their original values. Object distance and reflections request the
game's lod_scale and reflection_quality overrides. Actual effects need
in-game verification. All three default to Profile.

An unavailable XeSS runtime now triggers a fresh launch configuration with
FSR for the affected choices, preserving saved preferences and applying
FSR pacing only when generating. FSR explicitly resets both preparation
and generation on the first frame of each new context. No new temporal
filter, queue or per-frame wait was added.

## 0.9.1 • Optional FSR 2x timing

AURORA_FSR_CADENCE=1 limits the influence of an isolated frame interval
above 150% or below two thirds of the current estimate. Two consistent
samples allow the estimate to follow a new frame rate. Only presentation
spacing changes. SDK frame time, motion vectors and image history are
untouched. Compare with the box unchecked on the same route.

## 0.10 • Native frame throughput

Buffer change ranges merge in place. Nearby changes now search disjoint
portions of the short-watch index. Long watches still use the full set of
changes. This reduces CPU work when updates cluster. GPU-bound scenes may
see no FPS change. Uncapped is available for measuring throughput with
frame generation off. The default cap and rendering settings are unchanged.

## 0.11 • Buffer submissions

Consecutive transfers between the same two distinct shadow buffers now
share a copy command when source and destination ranges both continue
exactly. Transfer order, total bytes, barriers and queue waits are unchanged.
Upload ranges merge in place and byte accounting uses one atomic update per
batch. Shader translation, presentation and image settings are unchanged.
Run the native FPS comparison from START.txt with the same warmed route
and check p99 and p99.9 alongside FPS. Synthetic replay tests check byte
equivalence and command count. Gameplay frame times require hardware testing.

## 0.12 • Queue dependency checks

Graphics and compute submissions probe the smaller texture map, stop after
a shared texture write, and skip order-only checks once ordering is known.
A buffer conflict still gets its own check and retained resources are tested
independently. Sorted buffer spans with disjoint bounds skip individual
lookups. The 0.11 decision logic remains in tests for randomized comparisons
in both directions. Queue fences, presentation, shader sources and image
settings are unchanged. Measure with frame generation off as in START.txt.

## 0.13 • Windows launcher

Play, Graphics, Experiments and Tools share a game folder field and a Play
button. Paste a folder and press Enter to validate it, or use Browse.
The launcher saves options to aurora-settings.json on exit. Only Play or
the benchmark applies a profile to jaxe.ini. Tools can reset the options
without removing the game folder. The original illustration is bundled
locally. The launcher exits after handing off to the engine.

## 0.13.1 • Repeat launch fix

The headless backend now skips the legacy window's F10 import when applying
an Aurora profile. Play applies the selected profile and preserves unrelated
settings. Windows packaging tests launch a disposable command recorder twice,
including a second run after editing an existing graphics value.

## 0.14 • In-game overlay

F10 uses Aurora Settings with the launcher palette and a mint focus stripe.
The F9 display uses Aurora worker labels and version, and the pipeline
banner uses the same accent. The current package runs bin/Aurora.exe. Keep
the packaged jaxe.ps1 compatibility script, jaxe.ini and existing data and shader-cache paths.

The complete Windows x64 ZIP includes the launcher, engine, compiled shaders
and overlay. No previous version or separate update is required. For a clean
installation, extract into a new writable folder. If upgrading in place, close
the game and Aurora first. Back up your folder and skip overwriting your
custom bindings.ini. Keep jaxe.ini, data and shader-cache in place.

![Aurora settings, performance overlay and pipeline progress](docs/Aurora-0.14-Preview.png)

Preview rendered with sample data. Actual placement and scale depend on the display.

## 0.15 • Long-session testing

Buffer placement skips heaps that cannot improve the existing first-fit
choice. Over-budget cleanup rechecks the single empty spare per pool
under the pool lock. Release timing and graphics defaults are unchanged.

For an upgrade, close the game and launcher and back up the entire folder.
Extract over the existing installation, skipping bindings.ini if customized.
Keep the game profile and shader cache. To roll back, restore the backup.
For comparisons use the same route, settings, display and warmed shaders.

If performance drops, note the session timer and keep logs/run-*.log.err.
The existing five-second FPS line now includes the sampled local VRAM use
and Windows budget at the smallest headroom, samples above budget, peak
shared usage, tracked pool sizes and cumulative buffer heap counters.
The samples reuse existing roughly one-second readings. Brief spikes may
be missed. Pool counters exclude allocations made outside Aurora.
The GPU milliseconds in this line include waits and are not GPU timestamp
measurements. This build does not establish what caused a prior slowdown.

## 0.16 • Texture tracking and HUD work

Aurora groups retired texture byte counts only when both the submission
and frame match. It keeps the same release rules. F9 computes the median
and slowest one percent from one copy of the frame history. Hidden rows
no longer require a full sort.

Texture filtering now includes 4x, appended to preserve existing saved
choices. It raises eligible 2x anisotropic samplers to 4x. Stronger filters
remain unchanged. Profile remains the default. Compare Profile and 4x on
the same warmed route with other settings fixed. Look for clearer road
markings at a distance and check moving edges for shimmer. Revert to Profile
if frame times rise or detail does not improve. This is an experimental build.

## 0.17 • Aurora output and D3D12 pipeline creation

Graphics → Aurora output offers Original (the 0.16 image) or Highlights
(experimental). The choice is saved on exit and applied on the next Play.
The separate 1080p benchmark always uses Original. F10 does not control it.

Highlights operates only on the bounded color output of the supported
final pass. It rolls off very bright RGB peaks before dithering, preserving
channel ratios and the original alpha signal. It can soften white text or
bright reflections. The other output branch bypasses the curve. Both
vignette modes ship precompiled. Missing or incompatible variants fall
back to Original. Check logs/run-*.log.err for "Aurora output" and the
"shader replaced" line for 7c649c422f6208e4 with an aurora subfolder.
Selection alone does not prove the game used that pass.

Test the same scene first with Original, then Highlights. Keep resolution,
upscaling, sharpening, frame generation and weather fixed. Warm up the
selected mode before a timed drive. Compare bright clouds and reflections,
neutral whites and HUD readability. Revert to Original if the image looks
dimmer or frame pacing regresses. Keep the shader cache. Pipeline keys
include the active bytecode, so a new variant may need a first compilation.
No change to frame generation, synchronization or render resolution.

## 0.18 • 4K Performance

Choose **Quick Settings → Output mode → 4K Performance**. This selects the engine's 0.5 scale with FSR or XeSS. At 4K output, the input is roughly 1080p after alignment. This cuts the internal pixel count by about 43% versus 4K Quality. Full-resolution effects, upscaling and CPU work still cost time. The preset leaves frame generation, the cap, texture detail and reflections alone. Quality remains the default.

For a comparison, warm the shader cache and drive the same route twice per mode with the same upscaler, weather, camera and graphics settings. Disable frame generation and use the same 60 FPS limit on both runs so the usual 30 FPS cap does not hide gains. Compare game FPS, 1% lows and frame-time spikes. Check moving foliage, fences and distant signs. If detail suffers, try Balanced. Restore your usual cap and frame generation after testing.

## 0.19 • Optional compact GPU heaps

In Experiments, enable Compact GPU heaps and restart the game. This halves the size of new card buffer heaps from 128 to 64 MiB so fewer bytes can be stranded in each partially occupied heap. The 32 MiB placement limit, CPU heaps, release checks and graphics settings stay unchanged. The option defaults off and is disabled for the fixed benchmark.

Smaller heaps may increase allocation frequency and CPU cost. Compare the same route twice, with only this switch changed. Look for the GPU buffer heap size in the log (67108864 bytes enabled) and compare the DXGI budget, FPS, 99th percentile frame time and buffer slack. The new tuple lists active card heap count, unused MiB inside live heaps, and MiB in empty heaps. None means the pool was busy. Never treat all slack as releasable. Turn the switch off if frame pacing worsens or memory pressure persists. No hardware gain has been verified.

## 0.20 • Investigating sudden FPS loss

This build is for testing. Keep the release in draft until repeated, warmed runs on the affected hardware confirm sustained frame times and unchanged detail. The previous logs showed a sharp increase in ray-tracing allocations. A temporary Windows budget overrun can coincide with a lasting slowdown. These measurements do not prove a RAM leak.

1. Match the affected run's graphics settings, including frame generation, compact heaps and cap. Enable **Experiments → Reuse RT scratch**. Leave Render pool sharing off. Restart the game. Use Play since the separate benchmark disables experiments.
2. Repeat the same route and any pause or resume sequence before the drop. If practical, run beyond the previous failure point, including a longer drive. Compare actual game FPS, frame-time percentiles, hitches, reflections and moving detail. Disable the option and restart to roll back.
3. If VRAM pressure persists, **Render pool sharing** is a separate fallback for 16 GB and larger cards. It requests the engine's existing alias pool for temporary render resources. It can cause a tint around water and grass at night. Turn it back off and relaunch if that occurs. Custom JAXE_ALIAS_SHARE overrides take priority. Smaller cards may already share by default.

Each command list can reuse a scratch buffer for later batches that fit, behind existing UAV barriers. Batches retain independent offsets within a call. Old buffers stay alive through list retirement. No cross-list reuse, new GPU wait, resolution change or ray-tracing quality reduction is requested.

In logs/run-*.log.err check RT scratch reuse true. Live and peak report MiB of requested scratch buffer capacity retained by command lists. Hits and skipped requests are cumulative and cannot be interpreted as instantaneous VRAM savings. The card heap snapshot reports active heaps, slack in live heaps, empty MiB, occupied buffer and tile allocations, and the highest allocation count in one heap. None indicates a busy pool. These counts exclude other device resources. Budget-crossing reports now include occupancy of sparse buffers. Keep the matching logs and settings after closing the game.

## 0.21 • Trace a slowdown with frame generation enabled

Use **Tools → Trace GPU** for one diagnostic session. Match the affected settings and route. Leave XeSS 2x on throughout if you use it. After a slowdown, allow about 20 seconds for several samples if possible, then exit normally. Keep the matching `logs/run-*.log.err` and settings file. No shader cache reset is needed.

This action requests `JAXE_CARD_TIMES=1` without turning on full debug mode. GPU timestamps and log processing can lower FPS. Use **Play** for normal sessions and performance comparisons. The launcher saves no trace preference. Manual debug flags still apply.

Compare the last healthy and first slow intervals in the same log.

- The card timing report groups GPU timestamps by graphics and compute queue. Work can overlap. The SDK may use queues outside this report.
- **Aurora present CPU** measures wall time inside the normal or XeSS presentation path. It records back buffer acquisition, XeLL sleep, XeFG tagging, submission, the DXGI or proxy Present call, SDK calls immediately around Present and remaining work. Peak is the longest total in that interval. Driver waits can occur in these calls. A long Present alone cannot identify the cause. Do not add these times to GPU times.
- Compare these with the XeSS generated frame count, the CPU join time and the Windows memory budget samples. A successful generation result does not measure its cost.

This build is for diagnosis. Keep it in draft until the affected system sustains the target performance with the same picture settings.

## 0.22 • Series X streaming test

Use **Experiments → Streaming headroom** and launch through **Play**. This optional setting requests a 5,632 MiB streaming pool on Series X, about 10% below the usual 6,236 MiB. It preserves smaller manual limits, the small-card automatic policy and Series S settings. It leaves the console profile, upscaler, frame generation, reflections and frame cap alone. No shader cache reset is needed.

The pool covers streamed textures and geometry. Lowering the ceiling can leave room for a burst of GPU allocations if the game would have filled the pool. Actual VRAM savings depend on demand. The engine can load less detailed assets or replace them more often. Small categories such as the map keep their original budgets. Existing temporary lending during loading and menus still applies.

1. Match the affected route, settings and camera. Leave XeSS 2x on. Keep other experiments as they were. Use a warmed shader cache and drive beyond the prior slowdown point.
2. Check signs, road textures and distant buildings during movement. Turn the switch off and restart if detail drops, textures appear late or frame pacing worsens.
3. Compare against the same route with the switch off. Keep the matching logs after closing. For a persistent slowdown, use **Tools → Trace GPU** with the affected settings and allow another 20 seconds after the drop if possible. Profiling can affect performance.

The settings file shows `--console series-x --stream-budget 5632` for the test on an otherwise standard profile. Look for the actual budget change in `run-*.log.err`. During a budget test or GPU trace, **Aurora streaming** reports allocator usage, pool limit, committed arena memory, rejected requests and cumulative loans. The allocator skips its usage sample if busy. The pool count covers CPU and GPU resources and differs from DXGI memory use. An isolated refusal does not establish a stutter or leak.

Keep this build in draft pending repeatable results on the affected hardware.

## 0.23 • XeSS clarity

Choose **XeSS** as the upscaler. Under **Graphics → XeSS clarity**, start with **Natural** and relaunch with Play. Disable Radeon Image Sharpening and other external sharpeners during the comparison. **Subtle** applies a lighter adjustment. **Crisp** increases it. **Off** is the default and skips the new shader and its texture. The choice is saved in aurora-settings.json. Benchmark runs and FSR fallback skip the filter. FSR sharpening is independent.

The filter runs once after the scene is reconstructed, before the later interface and frame generation steps. It changes luminance contrast in a five-pixel cross, limiting the gain near brightness extremes and avoiding a history buffer. It cannot recover missing texture levels or correct focus effects that have already removed detail. Check dashboard markings, dark fabric, foliage and thin highlights as you move. Lower the setting if fine lines shimmer.

XeSS writes directly to a private, reusable texture. The compute pass reads that texture and writes the game output. At 3840×2160, one 16-bit float RGBA texture uses about 63.3 MiB before alignment. The shader costs GPU time. The device may skip it if the surface is unsupported, creation fails or memory headroom is low at allocation. Look for **Aurora XeSS clarity active** in logs/run-*.log.err to confirm that a dispatch was recorded. Tools → Trace GPU can measure the pass separately. Use normal Play for comparisons.

Compare Off and Natural at the same 4K Quality mode with the same route, camera, XeSS 2x and streaming headroom. Check native FPS and frame-time percentiles in addition to the picture. Keep in draft until verified on the affected hardware.

## 0.24 • Renderer CPU work

The renderer now keeps the usual scene and HUD texture transitions in two inline lists. Longer lists expand as needed. Uploads, readbacks and frame generation use the same code. XeSS frame generation still gets a separate transition to the exact copy-source layout when required. The CPU checks compare the transition order and restore operations, including split subresources.

XeSS and FSR now use bounded inline storage for the resources they move. The clarity filter prepares its fixed input views once and writes only the current output view during play. Each output slot stays with its command list until retirement. If all 32 are occupied, the frame uses the original XeSS output without waiting. There is no change to clarity strength, streaming limits, reconstruction inputs, frame generation settings, timing or cache format.

For a renderer comparison use 0.23 and 0.24 with the same clarity selection and a warmed cache. For the blur comparison use 0.24 with Off and Natural. Check the GPU budget and native frame times on a long route as well as a static close-up. The CPU changes alone are unlikely to lift FPS in a GPU-limited scene.

## Renderer experiment • Edge detail (XeSS)

This candidate is for the experimental branch. Select **Graphics → XeSS
clarity → Edge detail** and restart Play. It uses Natural's 0.65 strength
with a directional weighting of the same four neighboring luminance
samples. It concentrates correction on coherent soft edges while retaining
the existing local-extrema bound, contrast limiter, hue-preserving gain,
and SDR peak limit. It keeps alpha unchanged and does not clamp HDR
highlights. Off, Subtle, Natural and Crisp retain their previous behavior.

The new mode uses the same scratch texture, descriptor lifetime, five
texture loads and one output store. It adds arithmetic and may cost GPU
time. It is disabled in benchmarks and FSR fallback, and leaves XeSS
frame generation and the existing FSR sharpening controls untouched.
Use Trace GPU to compare the **Aurora XeSS edge detail** zone against
**Aurora XeSS clarity** at the same settings. Disable external sharpeners.
Do not use the candidate for public release until it passes the matched
image, FPS, frame-time and compatibility comparisons in RENDERER.md.


The experimental Edge detail implementation also shares its neighboring
samples within each compute group. Its strength stays the same. A correction around nearly cancelling
horizontal/vertical detail is now continuous to avoid amplifying rounding
changes. The shader reads fewer source texels and uses a small amount of
shared GPU memory plus a group barrier. Actual GPU cost remains hardware
dependent. Natural retains the previous direct-sampling path for comparisons.


The experimental translator/backend review build also updates register
liveness analysis and descriptor allocation, including a fix for a free
range missed at the search cursor. Subresource layout counts are clamped
without overflow. Shader translations will warm again because the IR
source changes its cache identity. Preserve your existing cache and let
the new build finish warming before measuring a repeatable route.

## R4 • XeSS paired output

With **XeSS 2x** frame generation selected, turn on **Experiments →
XeSS paired output** and restart the game. This optional setting starts
off. It lets Aurora draw the SDR picture and the copy XeSS needs without
the HUD in one pass. Keep your existing image and streaming settings.

Look for `Aurora paired scene active` in the latest `logs/run-*.log.err`.
Some scenes already go straight to the back buffer and skip this work.
If the marker is absent, leave your picture settings alone. For detailed
counts, use **Tools → Trace GPU** once and search for `SDR scenes paired`.
Use **Play** with tracing off to compare speed on the same warmed route
with the switch off and on. If pacing or the picture gets worse, turn the
switch off and restart. No shader cache deletion is needed.

## R5 • Command processing

R5 changes how Aurora assembles command lists on the CPU. It applies
automatically. Keep the same R4 settings, including the paired output
switch, when comparing builds. Use normal Play on the same warmed route
and compare frame times and lows. This change has no measured gameplay
FPS result yet.

## R6 • Queue synchronization

R6 automatically combines two graphics dependencies when both refer to
the same compute fence. It also skips consecutive duplicate UAV barriers
within a single call. Keep all settings identical to R5 when comparing
the two builds. Use normal Play for comparisons and check camera motion,
reflections, water and HUD edges. If you see corruption or hangs, switch
back to R5 and save the R6 logs.

For coverage, use Tools → Trace GPU and look for `Aurora sync` in the
latest `logs/run-*.log.err`. The counts show combined requests and
removed barriers. A request may already have been satisfied by the GPU.
Profiling can affect frame times.

## R7 • Play package

R7 keeps the R6 renderer, FSR/XeSS, frame generation, HDR, F9 performance
display and F10 settings. The launcher contains Play and settings; its GPU
trace, benchmark and capture-comparison actions are removed. The packaged
runtime excludes the legacy launcher window and benchmark/tuning commands.
Saved profiling switches are ignored on the Aurora Play route. Ordinary
logs, warnings, crash diagnostics, resource lifetime checks and synchronization
remain in place.

Detailed submission-stage timing, recording CPU-profile counters and optional
GPU zone timestamps are disabled in the ordinary release executable. Developer
diagnostic/benchmark builds retain them. The full F9 panel reports firmware
memory information without running the old 64 MB RAM latency benchmark.
Hide F9 to stop its frame-history and CPU sampling. FPS-only mode skips the
minute-long lows/stutter history and thread sampler. A system query already
in progress when hiding can finish; the worker performs no further samples
while hidden. The F10 HUD options remain available.

Package verification runs the shipped executable's `build-info` command and
rejects diagnostics, bench or Tracy builds. It parses the actual packaged
launcher, checks that benchmark commands are absent, and exercises Play
with a stand-in engine. Build and package checks do not establish a gameplay
FPS gain or hardware smoothness result. Compare R7 with R6 using the same
warmed route and graphics settings, with the F9 display hidden on both runs.

## R8 • Shader correctness and translation work

R8 reuses the optimizer's dominance analysis while control-flow edges stay
unchanged. Branch pruning and AMD-specific edge rewrites invalidate that
analysis. Differential tests compare emitted bitcode with R7's rebuilding
schedule, including loops, pruned branches and AMD/non-AMD paths. The CPU
probe reports synthetic optimizer time; it does not measure gameplay FPS.

XeSS clarity now keeps its contrast denominator positive for signed HDR
in every preset. HDR amplification is bounded by the destination's finite
channel range, with one gain for RGB and unchanged alpha. Original valid
packed-format peaks are preserved at zero strength. The change introduces
no history textures or new texture bindings. The original SDK upscaling,
frame-generation inputs, FSR path and R7's F9/F10 behavior are retained.

Compiled-shader tests cover every supported clarity format, format rounding,
colored and signed HDR extrema, zero-strength identity, alpha, partial
groups and full 4K images. See [the shader review](docs/R8-Shaders.md).

The translator source revision changes its cache key. Expect shader warmup
on the first launch; do not delete caches manually. Compare warmed runs with
the same settings. Real game shader-corpus coverage, hardware driver behavior,
motion quality and a performance advantage over Jaxe remain unverified.

## R9 • Pipeline preloading and stall learning

**Experiments → Pipeline learning** now remembers long blocking graphics
pipeline waits as well as budget misses. After a normal exit, up to 64
pipelines are selected using measured wait cost and repeat occurrences.
On the next launch, learned jobs run ahead of background warming; actual
draw/dispatch requests still come first. The option remains off by default.

Keep your existing FSR/XeSS, generation and pacing settings. This update
changes preparation of pipeline objects, not presentation timing or wait
budgets. Ready draws do not acquire an extra timer or lock. Existing shader
caches remain valid. See [the focused review](docs/R9-Pipeline-Preload.md)
for limits, tests and the comparison procedure. Hardware frame-time gains
and the largest gameplay stall source are not established yet.

## R1.0 Candidate 1 • Backend housekeeping

This candidate builds on R9's pipeline learning. Aurora's backend now owns
a separately tested completion-stamped retirement queue. Sweeps reuse the
pending storage and remove completed objects in place; small completed
batches use inline storage. Descriptor releases retire collected resources
as a batch, and wraparound descriptor searches avoid rescanning more of the
suffix than a crossing allocation could need.

These changes retain completion thresholds, descriptor placement, queue
dependencies and resource ownership rules. Frame pacing, frame-generation
cadence, FSR/XeSS inputs and rendering settings are unchanged. Shader caches
remain valid. See [the backend review](docs/R1.0-Backend.md) for scope and
verification. This remains a Jaxe-derived backend and an experimental
candidate; hardware tests and release acceptance remain outstanding.

## Experimental Two • XCL-style compile lanes

This branch starts from R1.0 Candidate 1 and independently adapts XCL's
documented large-pipeline scheduling concept. It retains the Jaxe-derived
backend. Select **Experiments → XCL compile lanes** and restart to test it.
The option starts off. Pipeline learning is a separate existing switch.

Large background pipeline construction uses one lane at 256 KiB of main
translated stage bytecode and another at 4 MiB. Busy jobs are deferred so
workers can take small jobs or actual requests. Requested pipelines bypass
the background limit. This is a construction-size estimate, including
cached loads; it is not a strict process-memory cap. Pacing, frame generation,
FSR/XeSS inputs and wait budgets are unchanged. Compare on/off at identical
settings and cache warmth. See [the focused review](docs/Experimental-Two-XCL.md).
