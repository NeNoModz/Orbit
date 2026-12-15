# C++ descriptor prototype results

Measured on 2026-12-13 (America/Phoenix). Keep this component in Rust.
The tested C++ partial port does not show a useful advantage on the target
Windows platform. This experiment supplies no game-FPS, frame-pacing or image
quality result.

## Tested source and validation

- Baseline renderer commit: `4df7d345e57f5bbac066f5ee9134b61dac40ee15`.
- Tested prototype code: [`90a2052`](https://github.com/NeNoModz/Orbit/commit/90a2052dbfa689f4e81658515cbaa2c7a6a16e4e).
- [CI run 49220712376](https://github.com/NeNoModz/Orbit/actions/runs/49220712376):
  both Windows 2022 and Ubuntu 24.04 succeeded, with C++ compiler warnings
  treated as errors.
- Each of three fresh processes on each platform passed 242,494
  scalar/cross-implementation correctness cases, then verified checksums for
  every benchmark trial. Each platform also passed the separate 200,000-operation
  C++ scalar oracle and invalid-request checks.
- Linux passed ASan/UBSan. Leak detection was excluded. Windows did not run
  sanitizers.

The latest report commit adds documentation and captured measurements only.
The executable source tested by CI is the code commit linked above. Production
renderer source is identical to the baseline. There is no C++ integration into
the renderer or launcher.

Full metadata, checks, all 90 per-process measurement rows per platform and
summary ranges are retained in [windows-ci.json](results/windows-ci.json) and
[linux-ci.json](results/linux-ci.json). These copies were reconstructed from
the completed job logs. Original `results.json` and `run-N.txt` files are in
the linked CI artifacts, with 30-day retention:

- [Linux artifact](https://github.com/NeNoModz/Orbit/actions/runs/49220712376/artifacts/16720133398) — `sha256:857481bb05d98d01b3dfb5ea5ebbee5a424b6e7542ea7636b209d2e57f039825`
- [Windows artifact](https://github.com/NeNoModz/Orbit/actions/runs/49220712376/artifacts/16719614835) — `sha256:aeb5d9a76861c7cd4e7b19f2d3b6cdac9fdb1a81f814d5aabf7d3deee8fff01c`

Windows checkout used CRLF line endings and Windows path separators; its
recorded byte hashes therefore differ from Linux hashes for the same Git
source. Both checkouts were clean and identify the same code commit.

## Windows / MSVC

Rust 1.98.1, LLVM 22.1.8, MSVC 19.44.35230, x64 Windows Server 2022,
four logical CPUs. The runner reported CPU identifier
`AMD64 Family 25 Model 17 Stepping 1, AuthenticAMD`.

All times below are nanoseconds per query or complete bookkeeping cycle.
Each value is the median of three process medians; each process median uses
11 measured trials after one discarded warmup. A positive delta means C++
took longer than the production Rust path.

| Find fixture | Rust inline ns | Rust noinline ns | C++ FFI ns | C++ time delta |
| --- | ---: | ---: | ---: | ---: |
| empty | 13.968 | 15.668 | 17.224 | +23.3% |
| occupied | 15160.156 | 15165.234 | 15057.812 | -0.7% |
| fragmented | 69857.812 | 69900.781 | 79138.281 | +13.3% |
| nearly_full | 9135.938 | 9135.547 | 9073.828 | -0.7% |
| cursor_split | 12357.812 | 12368.359 | 14044.531 | +13.6% |
| mixed | 10819.141 | 10830.469 | 12296.094 | +13.7% |

| Cycle slot count | Rust iterator ns | Rust buffered ns | C++ indices ns | C++ time delta |
| --- | ---: | ---: | ---: | ---: |
| 1 | 9.155 | 11.060 | 15.381 | +68.0% |
| 16 | 21.167 | 27.075 | 28.735 | +35.8% |
| 64 | 61.475 | 74.072 | 81.421 | +32.4% |
| 256 | 232.397 | 276.562 | 304.932 | +31.2% |

The C++ path takes 31–68% longer in these four cycle fixtures. Some search
results differ by less than one percent, while the empty, fragmented, mixed
and cursor-split cases favor the Rust production path on this runner.
The tiny search differences do not justify integration.

The matching Rust buffer control matters: materializing release indices has
a cost even without crossing into C++. The production Rust iterator avoids
that buffer. On this Windows runner C++ also loses to the buffered Rust
control in all four cycle sizes.

## Linux / GCC

Rust 1.98.1, LLVM 22.1.8, GCC 13.3.0, Ubuntu 24.04, Intel Xeon 6975P-C,
four logical CPUs. This platform uses a different CPU and operating system
from Windows; these tables do not isolate the compiler as the only variable.

| Find fixture | Rust inline ns | Rust noinline ns | C++ FFI ns | C++ time delta |
| --- | ---: | ---: | ---: | ---: |
| empty | 10.810 | 11.290 | 8.248 | -23.7% |
| occupied | 12818.672 | 12836.051 | 13668.754 | +6.6% |
| fragmented | 117507.711 | 63397.961 | 62045.180 | -47.2% |
| nearly_full | 7735.410 | 7716.887 | 8256.457 | +6.7% |
| cursor_split | 10937.105 | 10922.461 | 5174.449 | -52.7% |
| mixed | 16649.234 | 9798.602 | 8572.117 | -48.5% |

| Cycle slot count | Rust iterator ns | Rust buffered ns | C++ indices ns | C++ time delta |
| --- | ---: | ---: | ---: | ---: |
| 1 | 6.734 | 7.575 | 11.735 | +74.3% |
| 16 | 13.311 | 18.950 | 21.543 | +61.8% |
| 64 | 45.603 | 66.304 | 52.550 | +15.2% |
| 256 | 161.595 | 228.314 | 186.373 | +15.3% |

GCC wins several standalone searches, most strongly in the extreme cursor
case. The Rust noinline control also substantially improves fragmented and
mixed searches relative to the normally optimized Rust version on this
runner. That sensitivity is a reason to inspect code generation, layout and
inlining before attributing the result to language choice. C++ remains slower
than the production iterator in every cycle fixture.

An [earlier run](https://github.com/NeNoModz/Orbit/actions/runs/49220393675)
of the same timed algorithms used different hosted CPUs. Windows C++ cycles
took 6–73% longer there. The later source cleanup corrected a scalar-oracle
type warning, clarified header comments and enabled MSVC warnings-as-errors;
it did not change either timed algorithm. The variation reinforces the need
for target-machine profiling rather than a universal language conclusion.

## Decision and next evidence

Retain Rust for descriptor occupancy. Keep the C++ code isolated as a
reproducible prototype. The measured Windows partial port adds call and output
handling costs without a demonstrated benefit. At the tested heap size both
implementations use a 16 KiB bitset; the prototype C++ wrapper additionally
preallocates 512 KiB for release indices, as does the Rust buffered control.
The production Rust iterator needs no such output buffer.

This is a standalone generic-target probe with separate compilation and no
cross-language LTO. It does not reproduce the complete renderer build or
real descriptor traffic. It excludes mutex contention and retained-resource
destruction, which can dominate actual allocation/release cost. See the
[methodology](README.md) for fixtures, timing order, interfaces and commands.

A future integration candidate should first appear as a meaningful cost in
representative Windows game profiles, then improve whole-frame CPU time and
frame-time tails on target hardware while passing graphics compatibility and
image-quality checks. The present result supports continuing renderer
optimization in Rust. It establishes no FPS increase and gives no reason to
risk FSR, XeSS, frame generation or presentation behavior for this port.
