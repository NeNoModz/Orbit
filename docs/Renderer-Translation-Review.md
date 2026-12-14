# Shader translator and graphics backend review

The review baseline is experimental commit
`efd334df3b6896be53b512947a5d7301d47a6afc`. The release goals remain
better graphics and higher native FPS with Jaxe's smoothness and core
capabilities. This is a focused source review with synthetic CPU tests and
Windows build validation. No real game shader corpus or RX 7800 XT capture
was available in this environment.

## Architecture and review coverage

| Area | Current implementation | Review focus |
|---|---|---|
| Shader input | DXBC containers, GFX10 decoding and native resource descriptions | Boundaries, register operands and unsupported-operation handling |
| Intermediate representation | Rust SSA construction and live-register analysis in `ir.rs` | Fixed-point scheduling, loop/back-edge propagation and unreachable blocks |
| Control flow | Lane-mask analysis in `structure.rs`, wave handling and lowering | Preserve divergent control flow and wave32/wave64 behavior |
| Optimizer and output | Conservative folding, reuse, effect classification and direct DXIL bitcode emission | Floating-point semantics, memory effects and output determinism |
| Graphics backend | Rust D3D12 host queues, barriers, descriptor heaps and resources | Descriptor allocation, resource retention and subresource tracking |
| Existing native support | C++ D3D12 Memory Allocator and vendor SDK interfaces | Keep the existing integration contracts |

The review inspected the relevant functions in these areas. It does not
constitute a complete audit of every opcode, driver behavior or queue race.

## Findings and implemented changes

### Register-liveness scheduling

The original analysis revisits every reachable block until no live-in or
live-out set changes. A block's predecessors only need another visit when
that block's live-in set changes. The replacement tracks pending blocks
in a bitset and keeps the original reverse-postorder round order. It skips
clean blocks and can skip 64 clean positions at once.

A first FIFO worklist candidate improved small cases but regressed the
1024-block cyclic fixture. That candidate was discarded. The retained
implementation preserves the round ordering to coalesce back-edge updates.
Straight-line shaders use a one-block solution without scheduling metadata.
Its data-flow equations, register representation and final SSA construction
stay the same. Differential tests compare every live-in and live-out bit
against a frozen full-scan reference over 2048 seeded graphs, including
cycles, duplicate edges and unreachable blocks, plus explicit self-loop and
read-before-write cases.

This improves a CPU translation stage. It does not reduce emitted GPU
instructions or prove higher warmed-cache gameplay FPS.

### Dynamic descriptor allocation

The previous next-fit search splits the heap at its cursor. If a retired
allocation leaves a free run extending across that cursor, neither search
segment may be long enough even though the physical heap has room. For
example, in a 16-slot heap with slot 0 reserved, a cursor at 8 can refuse
a 12-slot request even when slots 1 through 15 are free.

The allocator now stores occupancy in 64-bit words and scans whole free or
occupied runs. The wraparound search considers contiguous physical runs
that cross the cursor. It still prevents allocations from crossing the
physical end of the heap. For 131072 dynamic slots, occupancy storage
falls from 131072 to 16384 bytes. Other heap/resource records are unchanged.

The existing heap mutex, free counter, failure-size hint, per-slot resource
retention, retirement order and fence-controlled release remain in use.
Repeated releases only count slots that were still occupied. Tests compare
all small occupancy masks with a scalar first-fit policy and exercise
264000 seeded allocation/release operations across word boundaries.

This fixes a false-allocation-refusal condition and reduces CPU search work.
Game impact depends on actual heap occupancy and submission patterns.

### Subresource layout tracking

Recording-time range queries already use saturating arithmetic. Submission
updates used ordinary additions before clamping mip, slice and plane
counts. An oversized count such as `u32::MAX` could overflow, making
the recorded and submitted layout disagree. Debug builds could panic.

Submission updates now use saturating range ends and checked shape
multiplication. A pure layout-update helper allows direct regression tests
without a GPU. Tests compare repeated updates against recording-time range
queries for 4096 combinations, including whole-resource indices, overflowing
counts and mip/slice/plane boundaries. A separate case covers the final mip,
slice and plane with oversized counts. This keeps the two tracking paths
consistent. It does not make an invalid API barrier description valid or
establish that the condition occurs in real gameplay.

### Shader cache identity

Changing `ir.rs` invalidates its old upstream-text cache exemption. That
exemption is removed. The translator keys this source by its current text,
so prior shader translations are rebuilt on the next warmup. This avoids
reusing an exemption justified by a different translator revision. The
synthetic differential tests are insufficient to certify the full game's
shader corpus as byte-identical.

## Language and graphics API assessment

| Option | Feasible role | Decision |
|---|---|---|
| Rust | Translator, resource tracking, queues and descriptor allocation | Retain it for these changes. The measured opportunities are in algorithms and data layout. |
| C++ | Direct D3D12 work, existing D3D12MA integration, or an isolated measured kernel behind a C ABI | Technically viable. A full port would introduce ownership and ABI work without an established performance benefit. |
| HLSL | GPU filters and compute kernels compiled by DXC | Continue using it for GPU work such as clarity. It does not implement the CPU container decoder or resource manager. |
| DXC/LLVM tooling | Validation or a future shader-emission backend | DXIL constrains IR and bitcode versions. A general modern LLVM pipeline cannot be assumed to emit compatible DXIL. |
| Vulkan/SPIR-V | A separate graphics backend and shader target | Possible as a separate engineering project. Existing descriptor, barrier and vendor-SDK D3D12 paths would need new implementations and validation. |

A language change by itself supplies no measured FPS gain here. Retain Rust
and D3D12 while profiling the algorithms. Consider an isolated C++ prototype
when a specific measured kernel or library integration provides a concrete
reason. Keep visual changes, translator CPU work and GPU execution timing
separately measurable.

Primary references for this assessment are Microsoft's
[DXIL specification](https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/DXIL.rst),
[DXC project](https://github.com/microsoft/DirectXShaderCompiler),
the Rust documentation on
[C ABI interoperability](https://doc.rust-lang.org/stable/embedded-book/interoperability/rust-with-c.html),
and LLVM's
[floating-point transformation rules](https://llvm.org/docs/LangRef.html#fast-math-flags).
The inspected translator targets DXIL's older bitcode contract. The modern
LLVM reference is background on semantic risk, not a replacement for that
versioned contract.

## CPU probe results

These are three consecutive runs on the same Linux x86-64 cloud machine
with Rust 1.98.1, optimized builds and alternating reference/candidate
measurement order. Ranges show each run's median. They exclude game,
GPU and driver execution. Shared cloud scheduling can affect the numbers.

| Liveness fixture | Full scan, µs | Dirty-block rounds, µs |
|---|---:|---:|
| 1 blocks | 0.082–0.244 | 0.063–0.064 |
| 4 blocks | 0.199–0.202 | 0.173–0.174 |
| 16 blocks | 0.782–0.788 | 0.618–0.621 |
| 128 blocks | 15.741–18.568 | 10.903–12.458 |
| 1024 blocks | 250.166–275.565 | 223.707–256.191 |

The small fixtures improve in these runs. The 1024-block ranges overlap,
and one pair slightly favors the full scan. Treat its performance as
inconclusive under the observed cloud scheduling variability. The single-
block reference also has a large timing outlier. These are measurements
of the analysis stage, not end-to-end shader translation or gameplay.

| Descriptor search fixture | Boolean scan, µs | Bitset scan, µs |
|---|---:|---:|
| Empty | 0.075 | 0.003 |
| Fully occupied | 178.077–196.531 | 10.994–11.542 |
| Fragmented, no 64-slot run | 179.008–192.940 | 85.864–92.733 |
| Nearly full, only 32 free slots | 179.317–189.296 | 10.186–11.679 |
| Run crossing the cursor | 192.652–201.127 | 14.622–16.812 |

A separate allocation/release occupancy cycle for 64 descriptors measured
0.087–0.094 µs for the boolean model and 0.057–0.077 µs for the bitset model.
This excludes heap locking and COM resource lifetime bookkeeping. Batched
bitset release clears words and yields only occupied slots while the heap
mutex remains held.

The last descriptor row changes the outcome from a false refusal to a
valid allocation. Neither table demonstrates a corresponding change in
frame rate or image quality. Real resource-retirement costs and heap
contention require separate gameplay measurements.

## Reproducing the CPU measurements

From the repository root with the pinned Rust toolchain, run the following.

```sh
cargo test --locked -p jaxe-shader --lib
cargo test --locked -p jaxe-shader --lib --release aurora_benchmark_liveness_worklist -- --ignored --nocapture
rustc --edition=2024 -O tools/renderer/descriptor_probe.rs -o descriptor-probe
./descriptor-probe
```

On Linux, pass `--target x86_64-unknown-linux-gnu` to Cargo if the workspace
otherwise chooses a Windows target. The probes alternate the reference and
candidate order, discard a warmup, and report medians. Inputs are synthetic.
Liveness timing includes use/definition analysis, scheduling and result
allocation/destruction. Descriptor search timing excludes locks, descriptor writes, resource
release and GPU/driver work. The separate allocation/release probe covers
occupancy bookkeeping alone.
The cursor-split case deliberately compares different results because it
reproduces the corrected refusal.

The Windows experiment workflow runs the translator's full library tests
with host support, GPU unit tests including descriptor/layout regressions,
compiled clarity comparisons, diagnostics checks, engine compilation and
package verification. Actual game shader translation coverage, driver
acceptance of that corpus, motion quality, FPS, stalls and p95/p99 frame
times remain hardware-validation work before release.
