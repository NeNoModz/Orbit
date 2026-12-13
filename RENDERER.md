# Orbit renderer engineering plan

The target is 2560×1440 input reconstructed to 3840×2160 on an RX 7800 XT
with a Ryzen 7 7800X3D and 32 GB DDR5. This review covers source, not game results.
The first implementation is [cba722a](https://github.com/rejdarichard-coder/Orbit/commit/cba722a).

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

Next, count non-lasting draws that miss their deadline alongside total wait
time and driver creation time. Compare cold and warm passes separately.
Prioritize repeated late pipelines during preload before shortening waits.
Reject a timing gain if geometry or lighting disappears.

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
