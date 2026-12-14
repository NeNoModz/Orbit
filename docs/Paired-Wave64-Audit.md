# Paired-wave64 coverage audit

Experimental Two, 2026-12-14. This follows the encoding build `2cae566`.
It investigates broader eligibility without changing runtime shader
selection, graphics settings, frame pacing or upscaler integration.

## Findings and implemented checks

The existing runtime tries paired lanes for seven named shader hashes in
a wave32 fallback path. It already has a mechanical rewrite with explicit
refusals for unsupported synchronization, shared memory, lane operations
and control flow. Existing support does not imply every program is covered.

An independent integer SIMD oracle now compares one original 64-lane wave
with the rewritten 32-lane wave's 64 logical outputs. There are 280 cases:
sum, signed/unsigned min/max, AND/OR/XOR, prefix sum, varying cross-half lane
reads, first-lane reads, any/all and both ballot words, with uniform/varying operands, boundary and
wrapping integer inputs. Every logical lane must write exactly once. A
direct formula also checks the lane-read reference. This does not prove
floating-point, loop, divergent-region or multi-wave behavior.

Negative checks retain refusals for group memory, barriers and unsupported
lane operations. Audit admission rejects zero/overflowing/oversized groups,
partial waves, non-compute/wave32 programs and declared LDS. Existing
paired/forced-wave32 translation scopes now restore their thread-local
state on unwinding as well as normal return.

Windows tests separately validate original and paired integer compute DXIL
with Microsoft's validator (sum, prefix, lane read and ballot fixtures).
Validation establishes accepted DXIL, not equivalent GPU output or speed.

## Run the offline audit

From an extracted package, in PowerShell:

```powershell
.\bin\jaxe.exe translate --paired-audit pairing.csv --jobs 4 "C:\YourGame"
```

This scans local shader containers, including supported uncompressed archive
entries. It targets the existing translator's wave32 forms for this command
only by default. `JAXE_HOST_MAX_WAVE=64` selects a 64-lane baseline instead;
the only accepted explicit values for an audit are `32` and `64`. Each row's
`baseline_target_lanes` records the target, not a measurement of executed
hardware waves. The target is scoped to each audit worker, so concurrent
device/PSO creation cannot override it. It does not launch the game or
install candidates. The CSV contains
hashes, instruction counts, candidate status/refusal reasons, binding
comparisons and DXIL sizes. It contains no shader bytecode or title binaries.
Programs that fail before IR construction are in the normal console tally,
not candidate rows. Only wave64 compute programs receive candidate rows.

If the Windows SDK's `dxil.dll` is installed, add `--validate`. `JAXE_DXIL`
can name a validator DLL explicitly. Add `--pipelines` to also try PSO
creation on the local adapter; that requires SM 6.6 and does not dispatch
the shader or measure GPU execution. Missing/failed per-worker checks are
recorded explicitly. A row labelled `candidate` means the rewrite accepted
it; examine the separate validation and pipeline columns.

### AMD baseline and resolution checks

Aurora queries the adapter's wave capabilities and normally targets the
widest supported wave. On AMD, check the runtime log's
`host device: shaders translated for waves of this many lanes` before choosing
the audit target. A 32-lane baseline can include cross-half exchanges that
the normal 64-lane path does not need, so it can exaggerate the benefit of
paired lanes for a 64-lane-capable adapter. Pairing may still be worth testing,
but it must beat the normal path, including its fallback/replacement choices.
The offline baseline uses that target's emitter and configured replacements;
it does not replay a captured runtime pipeline or dispatch.

For a runtime log showing 64 lanes, use a temporary PowerShell override:

```powershell
$previousWave = $env:JAXE_HOST_MAX_WAVE
try {
    $env:JAXE_HOST_MAX_WAVE = '64'
    .\bin\jaxe.exe translate --paired-audit pairing-amd64.csv --jobs 4 "C:\YourGame"
} finally {
    $env:JAXE_HOST_MAX_WAVE = $previousWave
}
```

Keep the current console profile, XeSS Balanced and XeSS 2x frame-generation
settings fixed. Record the performance overlay's `RESOLUTION` row
(`render width x height > output width x height`); monitor resolution,
the mode reported to the title and internal rendering size can differ.
Do not infer an exact internal size from "Balanced" or the console profile.
For GPU timing, compare the same captured work and report source frame
times separately from generated/displayed FPS. Validation and PSO creation
by this audit do not execute that work or measure it.

`baseline_replaced` identifies when the normal runtime replacement path
overrode the baseline translation. `bindings_equal` compares candidate
binding metadata with that final baseline. A named fallback can still be
bypassed by an earlier successful runtime form. Instruction and file sizes
are not GPU timings and do not rank frequency or cost in a real frame.

## Runtime promotion

Select actual shaders used on the test route. Require valid DXIL, correct
bindings, GPU output parity and repeated GPU/frame-time improvements at
unchanged settings before expanding the runtime allowlist. Pairing can
increase instructions and register pressure despite removing exchanges.
The test suite and CSV alone do not establish a performance win.
