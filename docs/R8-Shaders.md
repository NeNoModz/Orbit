# R8 shader review

R8 starts from R7 commit `e9af61ad0358f9c3feb6eb6105a5c743baeb76e8`.
The work covers optimizer analysis reuse and XeSS clarity correctness.
It is not a complete rewrite or certification of every game shader.

## Translation and cache identity

The bitcode optimizer previously rebuilt the dominator tree before every
value-merging pass and again before AMD-specific branch threading. Merging
changes values and branch conditions but leaves control-flow edges intact.
R8 retains that tree within one optimization invocation until pruning or
threading changes edges. It then rebuilds before the next round. The original
pass order, four-round limit, arithmetic rules, wave restrictions, memory
effect handling and emitted bitcode writer remain in use.

A frozen R7 scheduling control rebuilds before every pass. Differential tests
compare usage flags and emitted bytes across 2,048 seeded module/pass/host
combinations, plus larger graphs up to 385 blocks, constant-branch pruning,
empty modules and explicit AMD edge-rewrite fixtures. The 2,048-case fixture
builds 1,794 trees with reuse versus 4,172 with rebuilding. That is an analysis
count, not a translation-time or FPS speedup.

The ignored release probe alternates candidate/reference order, creates fresh
identical inputs outside the timer, discards one warmup and reports the median
and range of 11 trials. It verifies emitted bytes after every timed batch.
Fixtures cover mixed operations, diamond chains and pruned chains on AMD and
non-AMD paths. Close or overlapping shared-machine timings are inconclusive.

```sh
cargo test --locked -p jaxe-shader --lib
cargo test --locked -p jaxe-shader --lib --release aurora_benchmark_cached_dominators -- --ignored --nocapture
```

On Linux use `--target x86_64-unknown-linux-gnu` if needed. Windows CI uses
the `host` feature and runs the probe alongside its translator tests.
The measurements exclude GPU execution, complete pipeline compilation,
disk-cache access and game frame times.

`emit/bitcode/opt.rs` remains part of the current-text translation cache key.
No upstream-text exemption is added based on synthetic tests. Existing
translations therefore warm again for this source revision. The disk format
and cached-pipeline driver rejection fallback are unchanged. Full game-corpus
byte identity has not been established.

## Clarity changes

Natural previously used `high + low + floor` as its contrast denominator;
finite signed HDR neighbors could cancel it to zero. All presets now use
`abs(high) + abs(low) + floor`, as Edge detail already did. Positive scene
colors retain that denominator's previous value.

A colored HDR highlight can have one channel near its format maximum while
its luminance still permits amplification. R8 bounds amplification by the
destination range. The runtime supplies 65,504 for RGBA16F, 64,512 for the
packed float format's smallest channel, and 1 for normalized formats. A
single RGB gain preserves hue. Its HDR ceiling is never below one, so valid
source peaks in the packed format's wider red/green channels remain intact
when no sharpening change is requested. No tone curve or clamp to SDR white
is applied to linear HDR.

The pass keeps the same SRV/UAV bindings, surfaces, descriptor leases and
retirement rules. Its constants expand to an eight-dword block holding the
format limit and padding. The CPU recorder and compiled-shader test use the
same layout. Alpha passes through unchanged, subject to the texture's own
storage precision. The optional filter remains disabled until selected.

## Compiled-shader validation

`tools/renderer/Test-Clarity.ps1` runs all three actual DXIL variants on WARP.
The fixture tests the four runtime formats plus an RGBA32F reference format:
RGBA16F, R11G11B10F, RGB10A2 and RGBA8. It quantizes source pixels before
upload and quantizes the CPU-model result before comparison. Format rounding
is allowed in CPU/GPU comparisons. Shared/direct directional outputs must
also match as encoded texture bytes; zero-strength outputs must preserve
stored input bytes. Finite output and alpha are checked separately.

Patterns include signed cancellation, dark noise, hard and soft edges,
rounding-sensitive directional cancellation, colored peaks at storage limits,
signed extrema and bypass. Sizes include one-pixel dimensions, partial groups
and full 4K random SDR/HDR images for every format. DirectXMath packed-vector
conversions model storage encoding; the actual upload, shader and readback
run through D3D12. The debug layer is checked when available.

Format references are Microsoft's [packed-vector documentation](https://learn.microsoft.com/en-us/windows/win32/api/directxpackedvector/)
and [packed floating-point layout](https://learn.microsoft.com/en-us/windows/win32/api/directxpackedvector/ns-directxpackedvector-xmfloat3pk).

## Remaining release evidence

WARP and synthetic modules do not establish RX 7800 XT driver acceptance of
the complete game shader corpus, visual preference, temporal stability or
native FPS. Those require matching warmed routes, real scene captures,
camera cuts, disocclusions, thin detail, HDR highlights and frame-time tails.
Compare with generation off first, then validate each generator separately.
Do not treat fewer CPU analysis builds as a measured gameplay improvement.
