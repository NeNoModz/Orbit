# Isolated C++ descriptor prototype

Branch `experiment/cpp-hotpath-prototype` starts at renderer commit
`4df7d345e57f5bbac066f5ee9134b61dac40ee15`. This experiment does not change or
link C++ into the production renderer. Rust still owns the engine and graphics
backend. FSR, XeSS, shader translation, frame generation, presentation and GPU
resource lifetimes are untouched.

The question is whether a small C++ CPU component has a measurable advantage
worth its integration cost. The descriptor occupancy allocator is small enough
to port faithfully and verify independently. This is a compiler and interface
experiment on that component, not a ranking of entire languages or renderers.

## Compared implementations

`main.rs` imports the actual production `Slots` source by path, without copying
or modifying it. `descriptor_slots.cpp` implements the same bitset search,
allocation and release policy in C++20. The C ABI uses Rust-owned, aligned
buffers. C++ performs no allocation, retains no pointers, throws no exceptions
and owns no D3D12 objects. Release writes ascending occupied indices into a
preallocated output buffer. Callers must provide valid nonoverlapping buffers
covering their advertised lengths; logical bounds checks do not validate raw
pointer lifetimes.

| Probe | Implementation | Purpose |
| --- | --- | --- |
| Find | `rust_inline` | Production Rust search with normal optimization |
| Find | `rust_noinline` | Production search behind a non-inlined Rust C ABI function |
| Find | `cpp_ffi` | Separately compiled C++ search through the real C ABI |
| Find/take/release cycle | `rust_inline` | Production iterator consumed directly |
| Cycle | `rust_buffered` | Production iterator materialized into a preallocated buffer |
| Cycle | `cpp_ffi_indices` | C++ buffer output consumed by Rust |

The non-inlined Rust control is not an ABI-only estimate. It still has Rust's
internal representation and checks. The buffered control exposes output
materialization cost; it does not make the two implementations instruction
identical. No cross-language LTO is used. Linux uses GCC, Windows uses MSVC,
and Rust uses the repository's pinned toolchain with LLVM. Generic CPU targets
are used. Exact flags, compiler versions, CPU identity, source SHA-256 hashes,
commit and working-tree state are recorded with each result.

## Correctness and timing

Before timing, both implementations must match an independent scalar model
for every occupancy mask of heaps up to eight slots and for 200,000 seeded
state operations around word boundaries. Timed fixtures are also compared to
the model. Every timed trial compares result checksums across implementations.
The separate C++ oracle covers 200,000 seeded operations, null/short storage,
overflowing requests and insufficient release capacity without mutation.
Linux runs that oracle under AddressSanitizer and UndefinedBehaviorSanitizer.
Leak detection is explicitly disabled for hosts that do not support tracing;
no leak-check result is claimed. Windows runs the same oracle without sanitizers.

Find fixtures use a 131,072-slot heap and 32 varying cursor/count queries:
mostly empty, fully occupied, fragmented, nearly full, mixed and a stress case
where a 131,071-slot request crosses the search cursor. That last case is an
extreme search workload, not a typical descriptor table. Cycle sizes are 1,
16, 64 and 256 slots, with an otherwise empty heap and slot zero reserved.

Each process runs 12 trials, discards the first, rotates implementation order
and reports the median, minimum and maximum of the remaining 11. The runner
starts three fresh processes and summarizes their medians. Inputs, results
and relevant storage use `black_box`; setup and buffer allocation occur outside
the timer. Nanosecond-scale results on shared CI machines remain sensitive to
clock granularity, scheduling, compiler decisions and CPU frequency. Close or
unstable differences should be treated as inconclusive.

These are synthetic CPU measurements. They exclude the host heap mutex, COM
resource retirement, GPU work, frame pacing, game FPS and image quality. An
integration decision requires representative profiling on target hardware.
There is no evidence here for a full renderer rewrite or for an FPS increase.

## Reproduce

Linux requires Python 3, Rustup, a C++20 compiler and `ar`:

```sh
python3 tools/renderer/cpp-probe/run.py --sanitizers
```

Windows requires Python 3, Rustup and an x64 Visual Studio developer command
prompt:

```bat
python tools\renderer\cpp-probe\run.py
```

The runner installs the repository's pinned Rust toolchain with the minimal
profile. `CXX` can select an alternative compatible compiler. `--runs N`
changes the number of fresh processes. Outputs go to
`target/cpp-hotpath-probe/results.json` and `run-N.txt`; they are not linked
into or packaged with Orbit. GitHub Actions uploads both platforms' results
and raw per-process measurements. [RESULTS.md](RESULTS.md) records the measured
outcome and the corresponding code commit and CI run once available.
