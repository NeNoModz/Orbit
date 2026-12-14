# Experimental Two: controlled tests and XCL follow-up

Reviewed 2026-12-14. Use normal Play for the initial experiment comparisons.
The separate timing executable adds overhead and is for locating work, not
establishing a gameplay FPS improvement.

## Keep the baseline fixed

Keep the currently selected upscaler, output mode, frame generation, frame
cap, save, route, camera and other experiments fixed. The latest supplied
settings used Series X, 3840x2160 output, FSR 3.1.6 Balanced, XeSS 2x and a
60 FPS cap. Its logged maximum render size was 2224x1248; that is not a
measurement of every dispatch's actual input size.

Keep Pipeline Learning on as requested, and check for `Orbit graphics
preload enabled` in the new run log. Exit normally so its summary/history
can be written. The supplied 08:27 capture has neither that startup line
nor a summary, so it does not establish that learning caused the improvement.
Do not erase existing shader caches.

## Test one change at a time

| Order | Change | Observe | Boundary |
| --- | --- | --- | --- |
| 1 | XCL compile lanes on, restart | Startup/world-load duration, background preparation, the same driving route, image correctness | Expect `Aurora XCL compile lanes enabled`. This schedules large background constructors; it does not rewrite shaders. An already-warm route may show little difference. |
| 2 | Return compile lanes off, restart and repeat | Whether an apparent improvement survives a baseline replay | Keep learning and all other options fixed. Label each run's logs/settings before the next test. |
| 3 | Compact shader encoding on, compile lanes off | First preparation separately from a later warmed run; visual parity and frame times | Uses a separate translation identity. Do not compare its first preparation against a warmed plain run. Smaller DXIL is not proof of faster execution. |
| 4 | Return compact encoding off and repeat baseline | Reproducibility | Retain both cache identities. |
| 5 | XeSS paired output on, with XeSS 2x retained | Output correctness and pass timings against paired output off | Separate from paired-wave shader rewriting. Limited to supported output paths; fallback may keep the original copy. |

Keep Short CPU waits and FSR timing/cadence experiments unchanged during
these tests. Do not combine the new compile and encoding options initially:
encoding size can move a job into another compile-lane bucket.

## Shader translation research

The public XCL material inspected is a snapshot through December 3, not
Austin's unavailable newer private build. These are comparisons of designs
and published review evidence, not measured Aurora performance gains.

| XCL work | Aurora comparison | Follow-up |
| --- | --- | --- |
| #2446: reuse repeated scalar descriptor loads in vertex/pixel stages | Aurora already has block-local LOADS and dominance-based FIXED/REUSE in `emit/bitcode/opt.rs`, with writes invalidating reusable reads. | Compare missed cases against the existing SSA optimizer rather than adding duplicate instruction-based tracking. XCL's review reports a missed SDWA scalar destination, which can make a reused load incorrect. |
| #2368: flatten root-UAV memory-window load branches for compute | This is tied to XCL's root-window representation and valid bindings for every speculative read. | Audit Aurora's actual memory representation before adopting an equivalent. The XCL report excludes graphics after a pixel-stage cold-compilation regression. Compile savings and GPU runtime must be measured separately. |
| #3380: retain scalar spills in partial wave32 graphics waves | Aurora already has `ir::unspill` before SSA and parked scalar inputs in lowering, including wave32 handling. | Review invalidation and partial-wave coverage; existing mechanisms are not automatically equivalent. This is a correctness topic, not a demonstrated FPS gain. |

The 08:27 capture repeatedly names compute `39f0e9aeb156a61c` among the
larger individual intervals, around 2 ms in many reports. It is absent from
the supplied wave64-compute audit, so that audit does not prove its pairing
eligibility. Other observed compute hashes are refused for declared group
memory. Do not expand the runtime paired-lane allowlist from CSV admission
alone. Shader output and execution-time evidence still govern promotion.

The supplied marker CSV has no phase rows. Overall pass timings are useful,
but cannot establish a stopped-versus-driving difference. For the existing
capture helper, hold F7/F8 about one second and look for the console's
`Marked stopped` / `Marked driving` confirmation.

## Primary references

- [XCL scalar reload reuse and review](https://git.gtahub.st/github/xcl-dev--xcl/pulls/2446)
- [XCL compute memory-load flattening](https://git.gtahub.st/github/xcl-dev--xcl/pulls/2368)
- [XCL partial-wave spill handling](https://gf.openbay.app/xcl-dev/xcl/pulls/3380)
- [Aurora compile-lane design](Experimental-Two-XCL.md)
- [Aurora encoding design](Compact-DXIL-Encoding.md)
- [Aurora wave64 audit](Paired-Wave64-Audit.md)
