# Orbit renderer engineering plan

## Experimental Two status

The `experimental-two` branch starts at R1.0 Candidate 1. Its first XCL-
inspired integration adds opt-in large background construction lanes with
nonblocking worker deferral and request promotion. The original
`experiment/custom-renderer` branch remains the comparison base. See
[the focused review](docs/Experimental-Two-XCL.md) for implemented behavior,
limitations and hardware comparisons still needed.

## R1.0 Candidate 1 status

The candidate builds on R9. Aurora's completion-stamped resource queue is
now a separate, tested backend component; it extracts completed entries
in place, batches descriptor-resource retirement and bounds idle queue
storage. Descriptor wrap searches preserve placement while scanning less
of an already-searched suffix. See [the backend review](docs/R1.0-Backend.md).
Frame pacing and FSR/XeSS/generation behavior are unchanged. The backend
remains Jaxe-derived; hardware comparison and public-release acceptance
remain pending.

The target is 2560×1440 input reconstructed to 3840×2160 on an RX 7800 XT
with a Ryzen 7 7800X3D and 32 GB DDR5. This review covers source, not game results.
The first implementation is [cba722a](https://github.com/NeNoModz/Orbit/commit/cba722a).

## 1. D3D12 backend and pipeline ownership

The compute, graphics and stream creation paths in
[host.rs](crates/jaxe-gpu/src/pipeline/host.rs) use a borrowed slice in
D3D12_CACHED_PIPELINE_STATE. The descriptor points into that slice during
the synchronous device call. The call returns a pipeline object or a failure.
No asynchronous job in those callbacks takes ownership of the slice.

In 0.4 the shared writer queue already held Arc bytes. Disk reads validated a
32-byte header and copied the rest of the file into a new Arc. This made both
inputs share the same type and ownership model. It also made the file and a
second copy of its contents live together momentarily.

In 0.5 the queue retains Arc ownership. The disk path retains the original
vector and lends the portion after the header until creation returns. This
removes one allocation and one payload copy per valid disk read. The tag,
length, BLAKE3 check, driver rejection fallback and on-disk format are unchanged.
An asynchronous creation API would require keeping the owner alive until completion.
This change does not reduce shader compilation work or the size of GPU allocations.

### Reproduce the CPU experiment

From tools/cache-probe run `cargo test --locked --release`, then
`cargo run --locked --release`. Each side validates an in-memory batch of
16 MiB. One side also copies into Arc as a control. The order alternates.
One warmup precedes 21 measured batches. Each result is the median batch
duration divided by entry count. These numbers are from three Linux runs.

| Entry | With copy, µs | Borrowed, µs |
|---|---|---|
| 4 KiB | 2.37–2.52 | 2.11–2.33 |
| 64 KiB | 20.21–22.27 | 19.54–22.31 |
| 1 MiB | 372–389 | 311–350 |

No disk, driver, game, GPU or presentation time was measured. The observed
difference at 64 KiB was inconsistent. A 1 MiB entry is a test input, not
a claim about typical entries. Use a warm-cache gameplay comparison before
attributing any difference in stutters to this change.

## 2. Shader cache and pipeline scheduling

[Pipeline scheduling](crates/jaxe-gpu/src/pipeline/make.rs) already limits
eligible recurring draws to a shared 8 ms wait per frame in Smooth mode.
At 30 FPS that is 24% of the frame budget. A draw can be omitted while its
pipeline finishes, which can cause pop-in. This is not a cap on all driver
work. Keep the full wait for persistent one-time work. The opening list
already learns successful compute loads that waited at least 50 ms.

R9's optional Pipeline learning now records blocking graphics waits as well
as budget misses and prioritizes up to 64 observed slow pipelines on the
next launch. Actual requests precede learned work; learned work precedes
background warming. See [the R9 review](docs/R9-Pipeline-Preload.md).
Elapsed request waits include queueing and translation, not only driver
creation. Compare cold and warm passes separately and use hardware captures
to identify remaining stalls. Wait budgets and draw-drop policies are kept
in place. Reject a timing gain if geometry or lighting disappears.

## Comparison sources

* [VODKA](https://github.com/skuza-oss/vodka/tree/ad61e45734ef790fe2de3f16e425eb566e48fc2d/crates/larp-gpu/src)
  validates disk payloads then copies to Arc in pipeline/blobs.rs. It maintains
  a sharded disk index. Measure metadata lookup cost against index startup
  time and memory before considering an index. Its frame.rs uses a 1.5 ms
  spin margin. Orbit's optional 0.25 ms tail needs scheduler measurements.
* [LarpCity](https://github.com/larpcity/larp/tree/49df53ad029bd883b42dc56b4fb510ba6d2f9c4c/crates/larp-gpu/src)
  also copies validated disk payloads into Arc. Its shader_cache.rs separates
  effective settings and source digests from package versions. Orbit hashes
  its package version and shader_cache.rs source. A future change should only
  reuse translations across versions after testing all effective inputs.
* Both sampler.rs implementations use the primary bias in the console
  descriptor path examined. Both fsr.rs adapters pass through title jitter
  and reset fields. Matching field names alone do not establish image parity.

## Remaining milestones

| Area | Next controlled experiment | Reject if |
|---|---|---|
| RDNA 3 | Compare shader wave selection and driver creation time with default settings, keeping shader caches distinct | Incorrect shader output or longer GPU frames |
| Temporal reconstruction | Capture matching camera cuts, disocclusions and thin objects with FSR and XeSS at measured input sizes | Trails, shimmering or unstable exposure |
| Frame pacing | Compare default and precision timing at 30 FPS, then separately test generation and VRR | Worse p99, input response or simulation speed |
| VRAM | Correlate cardmem.rs budget headroom and residency priority with texture streaming on a long route | Blurry textures, eviction spikes or memory pressure |
| Filtering | Compare the optional half-mip adjustment on roads, fences, skin and rain | Extra gloss or temporal aliasing |
| Upscaler interface | Check jitter, reset, depth, motion scale and color space at the shared dispatch boundary before refactoring | Incorrect history or missing HUD elements |

Use the [comparison procedure](AURORA.md) for each candidate and record the
exact driver and build. Compare with generation off first. The release target
requires at least equal smoothness and a visual improvement against each
reference. No hardware comparison has passed yet.

## RDNA 3 translation width test • 0.7

Orbit queries the driver's minimum and maximum wave sizes in
[host.rs](crates/jaxe-gpu/src/host.rs). Auto selects the reported maximum.
The translator can still select special handling per shader. The log reports
the translation target, not the hardware occupancy of each instruction.
The cache key includes the wave setting. A first launch after changing width
is a warmup, so keep Auto for regular play until a repeatable win is measured.
Leave descriptor heap limits untouched during this test.

1. Use a dedicated writable copy of 0.7 and exit normally. Save a copy of
   jaxe.ini. With the game closed, set WaveWidth=Auto on its own line in
   jaxe.ini. Replace any existing WaveWidth line. Keep frame generation off.
2. After warmup, capture a repeatable 90-second route using PresentMon.
   Export one process and swap chain with ProcessID, SwapChainAddress and
   positive MsBetweenPresents values. Pair the CSV with logs/run-*.log.err
   and keep the matching settings-*.txt beside that log.
3. Repeat with WaveWidth=32 after warming the new translations. Hold all
   other settings fixed, including experimental options. Avoid F10 changes.
   Restore WaveWidth=Auto after testing. Repeat pairs in reverse order.
4. Download [Compare-Waves.ps1](tools/Compare-Waves.ps1). Example in PowerShell
   from a folder containing the script, logs, settings and captures.

```powershell
.\Compare-Waves.ps1 -LogA .\run-20261213-120000.log.err -CsvA .\auto.csv -LogB .\run-20261213-123000.log.err -CsvB .\wave32.csv | Format-Table
```

The script checks the recorded translation widths, hardware line, saved game
settings, upscaler and capture durations. It cannot verify the CSV/log pairing,
driver version, experimental switches, cache warmth or route. EarlyReleases
counts the entire logged session. All timing statistics refer to the CSV only.
Check image stability on moving foliage and reflections. Discard a faster mode
if it introduces broken lighting, missing details or worse frame-time tails.

## Output shader experiment

[Build and validation instructions](tools/renderer/README.md) cover an
experimental highlight curve in the final pixel shader. It is isolated
from the 0.16 runtime. GPU and image comparisons are pending.

## 0.17 • Output selection and pipeline keys

The launcher selects the final pixel shader once at startup. Original
remains the default. Highlights uses the same draw, root signature and
texture inputs. No extra render target, history surface or dispatch is
introduced. The loader checks shader feature flags, input/output signatures,
pipeline validation data and container digest before switching.

Pipeline creation now borrows the active translated bytecode directly for
the driver descriptor and the disk key. The shader owners stay alive
through synchronous creation. Both mesh and regular graphics paths keep
the empty pixel-stage key component when the pixel shader is absent.
Geometry bytecode remains a separate key component. Validate with the
Aurora cache identity tests and the packaged shader tests in Build-Aurora.ps1.

## Experimental renderer branch • first candidate

Baseline: Aurora 0.24 plus the timing-report changes on main at
`3b8246e0a7802058d1c55eb7fe40aa0275ee71fe`. The experiment is isolated
from main and the stable release. It targets the RX 7800 XT at the same
game settings, input resolution and output resolution as the baseline.

The first candidate reduces CPU allocations while preparing D3D12
submissions and recording depth-twin copies. Command-list storage, their
group indices and fence marks use inline storage for small batches and
can grow for larger batches. The depth-twin copy path streams subresource
indices in their original order. The full-copy fast path is unchanged.
Neither optimization changes fence values, queue dependencies, texture
layouts, resource ownership, image filters or shader contents.

### Acceptance criteria

- Preserve the existing FSR and XeSS upscalers, frame generation, HDR,
  resolution profiles, shader cache, texture streaming, memory headroom,
  ray tracing and input/presentation behavior, where supported by the
  baseline. Check native resolution and each supported reconstruction /
  generation path separately.
- Compare the baseline and candidate at identical settings on warmed caches.
  Repeat at least three matched 90-second runs with reversed order on the
  same route and driver. Record average native FPS, 1% low FPS, p95/p99
  frame times, stalls, GPU zones and memory headroom. Test XeSS 2x and
  FSR frame generation separately from native FPS.
- Require higher repeatable native FPS without worsening frame-time tails
  beyond run-to-run variance. Reject visible pop-in, ghosting, flicker,
  incorrect lighting, missing HUD elements, crashes or memory regressions.
- For the overall custom-renderer goal, also require a repeatable visual
  improvement at matched resolution and performance settings. Compare
  motion, fine detail, reflections, foliage and UI, including camera cuts.
  This first allocation experiment is intended to preserve pixel output;
  it does not yet deliver the visual improvement. Develop quality changes
  separately so their performance and visual effect can be measured.
- Keep experimental builds off main and out of stable releases until
  Windows build/tests and real-hardware comparisons pass.

The Windows experiment workflow runs the existing Aurora build and package
tests, including the new index-order and inline/spill tests. It also checks
the GPU crate with diagnostics enabled. The artifact uses a separate
experiment name and the workflow does not create a release.

### Candidate 2: optional directional scene sharpening

The branch now offers **Edge detail** for XeSS. It uses a separate shader
compiled from the same five-tap source using a compile-time define, leaving
the reference Natural shader on its original path. Both use the same root
signature, dispatch dimensions, buffers and synchronization. The
directional filter weights opposing neighbor pairs by relative gradient
strength, preserving rotational symmetry, existing correction direction,
and the limiter against excursions beyond local extrema. Signed HDR
luminances use a positive contrast denominator. This is spatial only,
with no new temporal input or memory allocation.

The synthetic numerical model checks 65,536 randomized HDR/SDR samples
plus soft edges, rotated edges, flat areas, noise, hard steps and signed
HDR inputs. The build compiles both shaders, validates both software D3D12
pipeline objects and checks launcher isolation. These checks cannot
prove in-game graphics quality, an FPS increase or hardware smoothness.
The new shader is an optional setting with additional arithmetic. Use
the existing Natural preset to isolate candidate 1's CPU improvements.

### Public-release decision

Use the current Jaxe-derived Aurora 0.24 build as the reference and keep
main stable. Public release requires improvement in all of the following
categories on matched gameplay captures:

- Visual quality: visibly clearer or more stable textures, edges,
  thin detail, reflections and foliage without extra halos, shimmering,
  ghosting, missing objects, exposure changes or UI artifacts.
- Rendering speed: repeatably higher native FPS at identical input and
  output resolution, quality presets and cache warmth. Generated FPS
  is recorded separately and cannot substitute for native FPS.
- Smoothness: equal or improved 1% lows, p95/p99 frame times and stutter
  frequency within measurement variability. A faster average with worse
  stutter is a failed candidate.
- Core feature parity: FSR, XeSS, supported frame generation, HDR,
  native rendering, ray tracing, streaming headroom, controller/input,
  presentation and saved settings must continue to work.

Do not publish or merge this candidate until the above criteria are met
and the user approves the release. Record regressions and disable or
revise their underlying change before testing another candidate.

### Candidate 3 shares XeSS clarity neighborhood reads

Edge detail now shares the four neighbor luminances within each 8×8
compute group. A complete group loads 64 RGBA centers and 32 border
samples instead of 320 texture samples. This reduces explicit source
loads by 70% for a complete group. It does not measure physical memory
traffic, because GPU texture caches can already reuse the reference loads.
The group shares 400 bytes of luminance and adds one synchronization
barrier. That barrier and shared-memory traffic may offset the saved loads
on a particular GPU. Hardware timing is required before claiming a gain.
Natural, Subtle and Crisp retain the direct-sampling implementation.

The optimized and direct-sampling test variants use the same corrected
arithmetic and output store. The compiled 4K comparison exposed a
candidate-2 discontinuity where a nearly zero isotropic detail could select
a full directional correction depending on rounding. The correction is
now clamped to a continuous band from 0.3 to 1.7 times the isotropic detail.
This preserves its direction and makes the change vanish as the base detail
approaches zero. A cancelling-edge regression case exercises both signs
of a tiny center change. This numerical fix can change Edge detail pixels
relative to candidate 2, so visual comparisons must include that change. Padding lanes in partial groups load clamped pixels
and reach the barrier before skipping their stores. No group reads an
uninitialized border or corner. No motion history or persistent surface is
added. The shader remains before the interface composite and uses the
existing descriptor leases, upscaler inputs and synchronization.

The Windows workflow compiles Natural, the direct-sampling Edge detail and the
shared-sample variant independently, executes them on WARP and reads back
their full outputs. It compares both reference shaders against a CPU model
and the optimized output against the direct-sampling Edge detail. Cases cover
single pixels, one-pixel rows/columns, exact and partial groups, 67×31,
65×33 and 3840×2160 images, with SDR, HDR, signed scene values, noise,
flat areas, soft steps and checkerboards. Alpha must be preserved exactly.
The float texture fixture does not exercise every production texture format
or prove correctness of the whole game/upscaler integration.

Compare candidate 2 at `c96f6469a56f7b1403ff048c767df5a33528e936`
against this build using Edge detail, identical warmed settings, and the
same native/gameplay measurements. Compare against Aurora 0.24 as well
for the overall release decision. A shader-only reduction in work is
insufficient evidence of higher game FPS or equal smoothness.


## Shader translation and core backend review

The [focused review](docs/Renderer-Translation-Review.md) records the
translation pipeline, graphics backend findings, language choices and CPU
probe results. The experiment changes register-liveness scheduling, dynamic
descriptor occupancy/search and subresource range updates. It preserves
the current DXIL lowering, wave behavior, vendor SDK paths and GPU resource
retirement contracts. The full translator library tests now run in the
Windows build, alongside the descriptor and layout regressions.

The changed IR source no longer uses the old upstream cache exemption.
Expect shader translation warmup for the new build. Capture steady-state
comparisons only after both baseline and candidate caches are warm. These
CPU changes have no demonstrated RX 7800 XT gameplay FPS gain yet.

## R4 • Paired SDR scene output for XeSS frame generation

With `JAXE_XEFG_PAIRED_SCENE=1`, the presenter prepares an optional
two-target pipeline for compatible RGBA8 UNORM XeSS FG swap chains.
On frames that need an SDR scene draw, the shader samples once and
writes the same color to the back buffer and the existing HUD-free
texture. Both get the same letterbox clear. The presenter restores
the texture to its previous resting state before the usual HUD and
overlay passes draw to the back buffer alone.

This removes a full CopyResource and the back buffer's round trip
through COPY_SOURCE on those frames. At 3840×2160 the logical copy
payload is 31.64 MiB. Both surfaces still receive writes. The cost of
the additional render target and actual memory traffic depend on the GPU.
There is no additional history buffer or synchronization point.
Pipeline setup failure falls back to the original draw and copy.
Direct whole-frame copies, HDR and other FG paths stay unchanged.

The Windows test in `crates/jaxe-gpu/src/planes/aurora_pair.rs` uses
D3D12 WARP to compare both readbacks byte for byte with the draw and
copy path, including scaled 4K output, exposure, aspect bars and a HUD.
For hardware validation, check `SDR scenes paired N copied M` in a GPU
trace. These counts exclude paths that never needed the extra SDR copy.
Use normal Play for timed comparisons with identical warmup, FG, camera
route, exposure, detail filter and streaming budget. Record real frame
times and lows separately from generated FPS. Check the HUD and motion
on the actual display before enabling this by default.

## R5 • Command list submission

Each detached command list contributes a contiguous range of host parts.
Record that range once and expand it into the execution order on each
repeat. The lookup holds eight entries inline and grows when needed.
For lists with waits, append parts directly to the appropriate group.
A repeat is valid only when the list introduced no wait and its original
group is still current. Uploads and draw state travel with the last part.
Only temporary references use inline storage for up to 16 host lists.
The queues retain ownership of detached work until the existing fences
retire it. No barrier, wait, queue signal or draw is intentionally removed.

From `tools/renderer/submission-probe`, run `cargo test --locked --release`
and `cargo run --locked --release`. The tests compare all 512 wait masks
for three three-part lists and check repeat order through 256 distinct
lists. The counter compares R4 order construction with the R5 implementation,
including allocation requests made during vector growth. In an isolated
Linux run with Rust 1.98.1 and eight distinct one-part lists, requests fell
from 12 to 2. This excludes actual D3D12 work and ownership of host lists.
Measure CPU preparation and frame pacing on hardware separately.

## R6 • Queue dependencies and legacy barriers

Graphics submissions can have shared and indirect dependencies on one
compute fence. Host::signal advances that fence under the submission lock.
R5 requested each dependency in sequence with no intervening work from the
submission. R6 requests the larger value once. Host::order still checks the
queue's previous wait and hardware completion under the existing lock.
The independent title, setup, relay, CPU event and copy waits are unchanged.
Flight lookup skips its driver poll if the latest published signal is
already covered by the title's ordering floor.

For legacy barriers, translate every input in order. Coalesce only adjacent
unflagged UAV entries referring to the identical host resource, including
two global entries. An alias, flag, transition or omitted translation
resets the comparison. The buffer fallback passes through the same test.
The temporary array stores eight entries inline and spills for larger
calls. No comparison crosses a command or a barrier call boundary.

The aurora_sync tests compare the dependency seen after both R5 requests
with R6 under advancing completion, compare pending floors including the
device removal sentinel, and check triples of translated barrier types.
Trace GPU reports recording counts, including requests that might never
have blocked. Compare hardware frame times in Play with identical R5
settings and check for missing writes in motion before promoting R6.
