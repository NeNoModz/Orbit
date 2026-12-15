# Batch shader optimization: capture inventory

The first batch is an offline audit, not a shader rewrite or a new renderer
default. It leaves runtime shader selection, graphics quality, XeSS/FSR frame
generation, frame pacing, and synchronization unchanged.

## Read compiled resource metadata in batches

With Python 3 (standard library only), from the repository root:

```sh
python tools/renderer/rgp_inventory.py stationary.rgp driving.rgp --csv target/rgp-shaders.csv
python -B -m unittest discover -s tools/renderer -p test_rgp_inventory.py
```

The tool reads AMD RDF v3 captures with uncompressed CodeObject v2 chunks.
It extracts ELF64 AMDGPU PAL metadata: pipeline and API shader hashes, stage,
wave size, VGPR/SGPR counts, scratch memory size, LDS size, group dimensions,
and code-object size. Hash order matches RGP's high-word-first display.
Unknown/compressed formats, malformed ranges, and excessive metadata nesting
fail explicitly. All inputs are read-only. It does not decode SQTT or execute
captured code. The CSV is created only after every input has parsed.

Rows are **shader-stage records, not dispatch counts**. Multiple API shaders
can map to one hardware stage, and the same shader can appear in multiple
pipelines. Count unique hashes or pipeline/stage pairs for the question being
asked. A captured code object is not proof its shader ran in the profiled frame.
The raw PAL resource values are not necessarily the driver's allocation-rounded
values shown elsewhere in RGP; in particular, do not equate raw LDS size with
allocated LDS. Code-object size includes ELF metadata and is not GPU cost.

## December 14 baseline observations

User-provided captures, RX 7800 XT / Ryzen 7 7800X3D:

| Capture | State | Shader-stage records | Distinct API shader hashes | Distinct hashes reporting scratch |
| --- | --- | ---: | ---: | ---: |
| `jaxe-20261214-092742304.rgp` | Stationary | 4,965 | 3,987 | 79 |
| `jaxe-20261214-092820171.rgp` | Driving | 5,255 | 4,151 | 79 |

All 3,987 stationary API hashes also occur in the driving capture. Both captures
contain the same set of 79 API hashes reporting scratch memory. This does not
establish how often those shaders ran, nor reproduce the earlier driving loss.

Selected compute shader:

* API shader hash: `0AFC72DB8B7AF7CEB877A362BDD92AA6`.
* Internal pipeline hash: `7CB7F64879D1BFDF545BF2401F063FC3`.
* Metadata: wave32, 256 VGPRs, 104 SGPRs, scratch memory size 3,728,
  raw LDS size 512, thread group `32x1x1`, code object 737,376 bytes.
* RGP shows 128 SGPRs allocated, 1,024 bytes LDS allocated, scratch enabled,
  and a register-limited theoretical occupancy of 5/16 waves per SIMD.
* RGP screenshot work duration: stationary event 5951, 2.254054 ms;
  driving event 1842, 2.199978 ms. These are individual captured dispatches,
  not matched-run averages or exclusive contributions to frame duration.

This shader has the largest raw scratch-memory-size value in these inventories.
That makes it a candidate, not proof it offers the largest frame-time saving.
The capture summaries report 41.748921 ms stationary and 39.251575 ms driving;
profiling overhead and different scene work prevent general FPS conclusions.

## Source identity is still required

RGP's API shader hash and pipeline hash are **not** Orbit's native container
BLAKE3 hash. The inventory does not claim or guess a correspondence. The
captured ELF contains the driver-compiled ISA, not the original console shader
or the emitted DXIL. Source-level optimization of this specific program remains
blocked until its native container / translated DXIL is identified.

The existing offline translator can dump native-labeled DXIL with
`JAXE_EMIT_DUMP` and `translate --list`; a driver/capture-confirmed correspondence
must precede a targeted rewrite. A matching dispatch size or similar timing is
not enough to identify it. No runtime paired-wave allowlist is expanded by
this inventory.

## Promotion gates for a translator change

1. Join measured expensive events to identified shaders. Prioritize measured
   cost and frequency; resource counts alone cannot rank total cost.
2. Limit the transformation to a proven case (for example, redundant exact
   integer operations or shorter lifetimes). Preserve floating-point behavior,
   resource interfaces, memory ordering, bounds, and wave semantics. Do not
   remove waits merely because they are visible, force wave64 globally, skip
   effects, or substitute an arbitrary pipeline while compiling.
3. Batch-translate and validate affected cases plus negative cases. Compare
   bindings and control-flow/wave requirements. Keep the old path available.
4. Compare real shader output and motion on hardware, including temporal
   effects, transparency, lighting, and scene transitions. Compilation success
   does not establish rendering equivalence.
5. Alternate warm-cache baseline/candidate runs with fixed settings, route,
   camera, and scene conditions. Measure GPU duration, rendered FPS, frame-time
   distribution, and lows. Hold XeSS/FSR/FG and pacing settings constant.
6. Promote only repeatable native FPS wins with matching output. Compare any
   modest consistency tradeoff explicitly; recurring stalls or rendering errors
   reject the candidate.
   Smaller code, fewer registers, or faster compilation is not an FPS result.

No GPU optimization or FPS improvement has been established by this audit.

## Submission and barrier review alongside shaders

The proposal to reduce 130 command buffers to 4–8 lists and 24 sync primitives
to fewer than four is not a measured result. The driving frame summary records
130 command buffers but only 19 queue submissions (8 on graphics queue 1).
These are different quantities. `Host::send_lists` already submits arrays of
lists and signals after the batch; `Host::order` skips already-satisfied or
already-requested waits. `Host::send_groups` deliberately splits at observable
bottom-of-pipe memory-write milestones. Removing those boundaries requires a
dependency proof; they are not arbitrary per-pass flushes.

`barriers.rs` already passes grouped enhanced global/texture barriers, and
`HostList` also has batched legacy transition paths. One RGP barrier event does
not establish one single-resource API call or one redundant flush. Batching
adjacent compatible barriers may reduce CPU overhead but does not make their
required memory ordering disappear. A UAV-to-UAV dependency may still need a
UAV barrier. A resource-null UAV barrier is global, not automatically cheaper.

Microsoft's references explain both the benefits of batching and the ordering
differences that must be retained:

* [ExecuteCommandLists](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12commandqueue-executecommandlists)
* [Resource barriers](https://learn.microsoft.com/en-us/windows/win32/direct3d12/using-resource-barriers-to-synchronize-resource-states-in-direct3d-12)

Further submission work should identify an actual avoidable boundary and its
cost before changing it. The captures do not support a promise to double FPS.


## Identified events from the later marked capture

`jaxe-gpu-capture-20261214-114837875.rgp` establishes these distinct targets:

| Event | Native identity | API shader hash | Work duration | Resource metadata |
| --- | --- | --- | ---: | --- |
| 1416, indirect dispatch 193x1x1 | `915ed81ea580a276`, Gather_Classified_3 | `97A2CE3392E766F513589B3284D358A7` | 1.052336 ms | wave32, 144 VGPR, 100 SGPR, no scratch |
| 2198, dispatch 240x68x1 | Unmapped | `02E48D024D0ECC40D5BDF751D2EA9FA1` | 1.478247 ms | wave64, 71 VGPR, 70 SGPR, no scratch |

Neither is the original 2.2 ms spilling shader. A source-level mapping for that
original shader remains outstanding. The identified 1416 shader can be included
in future translation/output comparisons without more screenshots.

See [the Yotikz source review and descriptor experiment](Yotikz-Renderer-Review.md)
for the reviewed cross-cutting candidates. The descriptor experiment is a CPU
backend change across shaders; it does not rewrite those shaders or establish
a GPU-time saving. Native FPS is the primary comparison, with output correctness
and recurring stalls checked alongside it.
