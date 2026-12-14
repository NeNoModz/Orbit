# Investigating the private XCL 120 FPS claim

2026-12-14. This investigation accompanies Experimental Two. It does not
establish a performance result for Aurora or validate the private build.

## What is known

The December 13 announcement from Austin Ayers claims a 120 FPS custom
XCL build distributed through Discord. The announcement available to this
review does not identify a source commit, GPU, CPU, internal/output
resolution, quality profile, frame-generation multiplier or measured
gameplay route. The publicly accessible XCL archive is frozen December 3.
An older public result cannot confirm or refute the newer private build.
The linked Codeberg repository was not retrievable; its API returned 404.

With the same hardware, settings and generation multiplier, a rise from
60 to 120 displayed FPS suggests roughly twice the source-frame throughput.
At different multipliers the relationship changes: 30 source FPS at 2x is
60 displayed FPS; the same source rate at 4x can be 120 displayed FPS.
These are arithmetic examples, not findings about either actual build.

## Technical leads and their limits

| Lead | Public evidence | Relevance to Aurora |
| --- | --- | --- |
| Incorrect cross-half exchanges | XCL #505 attributes a diagnosis to Austin: extending the spin limit exposed individual 37–40 ms calls; retaining all exchanges reduced those calls to about 0.5 ms. Its later RTX 4080 pair improved 2.79 to 3.10 presents/s, with image problems still present. | A real correctness/stall lead, but not evidence of the December 13 120 FPS result. Aurora uses group-barrier exchanges and also has a paired-lane path. Identify its active path before applying an XCL spin-planner fix. |
| Paired-lane coverage | Aurora's `emit/mod.rs` attempts `lane_pairs` in the wave32 fallback only for `Rule::LanePairs`; the current `by_hash/whole.rs` names seven program hashes for that rule. `Shader::pair_lanes` constrains thread-group layout and shared memory. | This is a concrete follow-up: audit eligible expensive programs outside those seven and compare their output and GPU time. Existing support does not establish broad coverage. Do not enable it globally from eligibility or CPU tests alone. |
| Two-pass mesh batching | XCL #3117 initially reported shorter frames, then withdrew the result: the faster runs omitted geometry at a buffer cap; raising the cap removed the measured gain. | Aurora's `draw.rs::dispatch_mesh` records native `DispatchMesh`. Establish equivalent paths and complete output before treating XCL batching as an optimization for this backend. |
| Memory budget and submission/coherency | XCL #3011 and #505 document video-memory pressure, expensive write-watch work and long pipeline waits on specific machines/trees. They also discuss importing paired-lane and native ray-query techniques from other project lines. | Aurora already has paired-lane wave lowering, inline ray-query emission, resource retirement and streaming controls. The useful follow-up is coverage and time spent in its actual paths, not assuming those features are absent. |
| Cache and encoding | XCL #3250 distinguishes smaller serialized shaders from a much smaller driver compile-time difference. | Experimental Two now has an independent, default-off record-encoding experiment with separate cache identities. Its CPU tests do not explain a doubling of gameplay FPS. |

## Next evidence to resolve the claim

Obtain a release manifest/changelog, source revision or benchmark video
from the exact private build when available. Record the native/source and
displayed frame rates separately, generation multiplier, hardware, driver,
quality profile, RT, internal/output resolutions, warm/cold state and route.
Check that geometry, effects and animation are complete, and compare frame
times as well as the counter. Do not infer omitted rendering in the private
build from the unrelated older batching experiment.

Without that build's evidence, inspect Aurora's supported shader paths,
memory pressure and queue waits and prepare focused candidates. Do not
claim that any public XCL change caused the announced 120 FPS.

## Sources

- [Original announcement](https://x.com/AustinAyers/status/2132199981788401824)
- [Public XCL archive, frozen December 3](https://git.gtahub.st/github/xcl-dev--xcl)
- [XCL #505, including the December 2 exchange report](https://git.gtahub.st/github/xcl-dev--xcl/issues/505)
- [XCL #3758, incorrect exchange analysis and GPU reproductions](https://git.gtahub.st/github/xcl-dev--xcl/issues/3758)
- [XCL #3117, batching result and withdrawal](https://git.gtahub.st/github/xcl-dev--xcl/issues/3117)
- [XCL #3011, cross-project mechanisms and bottlenecks](https://gf.openbay.app/xcl-dev/xcl/issues/3011)
- [XCL #3250, encoding-only measurements](https://git.gtahub.st/github/xcl-dev--xcl/pulls/3250)
- Aurora: `emit/mod.rs::lane_pairs`, `emit/lower.rs::exchange_halves`,
  `emit/rayquery.rs`, `jaxe-gpu/src/draw.rs::dispatch_mesh`.
