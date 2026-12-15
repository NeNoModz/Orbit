# Yotikz comparison and the first backend experiment

Reviewed December 14, 2026 against [Yotikz commit
4ae9808](https://github.com/Kosko4578/yotikz/tree/4ae980840a8bf5d2ec6006253411f01419039e92).
This is a source comparison, not a matched hardware benchmark. The reviewed
version already contains AMD compatibility paths. The screenshot's NVIDIA
label and reported FPS do not establish an AMD limitation or an Orbit speedup.

## Decisions

| Area | Source finding | Orbit finding | Decision |
| --- | --- | --- | --- |
| Descriptor records | `descriptor/host.rs` partitions record locks into 512 buckets | Changed slots still share one record lock; unchanged slots already bypass it through atomics | Implement opt-in partitioning for all host descriptor heaps; measure on hardware |
| Raw scalar buffer reads | `emit/lower.rs::raw_dwords` groups up to four adjacent words into a DXIL raw load | `smem` emits individual raw reads, including per-word wrapping and saturating view-shift handling; constant-buffer rows are already reused | Investigate wider reads, but require an address/bounds proof and output tests before enabling |
| Copy worker | `host.rs` sends copies, tile waits, and fence signals through one worker; non-NVIDIA default waits for the worker to submit its signal | Copies already use overlap-aware runs, grouped submissions, pooled lists, batched signals, and skipped satisfied waits | Keep separate; moving work requires a resource-lifetime and dependency design, not just a channel |
| Streaming workers | `dstorage.rs` defaults to half the logical processors (minimum four) and lowers worker priority | The engine defaults to logical processor count, but Aurora already sets eight workers on CPUs with at least 12 logical processors | On the 7800X3D Aurora already uses half its 16 threads; do not claim this as a new optimization |
| Decompression | Adds whole-buffer libdeflate with zlib-rs fallback | Orbit uses reusable per-thread zlib-rs state, accepts short streams and valid empty output | Benchmark real chunks first; preserve malformed/short/empty-stream behavior if changing implementation |
| Fast math | Optional relaxed floating-point transformations; README acknowledges possible specks at maximum setting | Exact floating-point behavior is part of this optimization target | Exclude from this batch |
| Wave size | AMD compatibility chooses a 32-lane target | Orbit has native 64-lane and existing fallback/paired paths; selected expensive shaders differ | No global wave override; compare identified shaders individually |
| RT and view heap | AMD fixes include filtering nonfinite ray inputs and limiting the view heap | Orbit already limits the heap to one million slots; RT behavior needs separate correctness review | Do not remove RT or scene features to report a performance gain |

Relevant pinned sources:

- [Descriptor record locking](https://github.com/Kosko4578/yotikz/blob/4ae980840a8bf5d2ec6006253411f01419039e92/crates/yotikz-gpu/src/descriptor/host.rs)
- [Shader lowering](https://github.com/Kosko4578/yotikz/blob/4ae980840a8bf5d2ec6006253411f01419039e92/crates/yotikz-shader/src/emit/lower.rs)
- [Copy queue](https://github.com/Kosko4578/yotikz/blob/4ae980840a8bf5d2ec6006253411f01419039e92/crates/yotikz-gpu/src/host.rs)
- [DirectStorage](https://github.com/Kosko4578/yotikz/blob/4ae980840a8bf5d2ec6006253411f01419039e92/crates/yotikz-hle/src/modules/dstorage.rs)

## Descriptor experiment

`AURORA_DESCRIPTOR_SHARDS=1` selects up to 512 record-lock partitions. Absent
or `0` retains one partition. The choice is read once per process and logged.
Each writer and maker of a slot takes the same partition. Reclaim rechecks the
record under that partition; kept resources, texture bookkeeping and atomic
fast-path publication retain their existing ordering. No operation locks two
record partitions. This changes CPU serialization, not queue synchronization,
shader code, cache keys, output resolution, effects, or frame generation.

The standalone lock tests check global-index mapping and bounds, unrelated
slot progress, same-slot contention with no lost writes, and poisoned-lock
recovery. Windows builds must also check both normal and diagnostics paths.
They cannot prove a game speedup or GPU rendering equivalence.

The Windows package includes two launchers:

1. Close the game and Aurora. Run `Descriptor-Baseline.cmd`, then use Play.
2. Close both. Run `Descriptor-Candidate.cmd`, then use Play with the same settings.
3. Alternate baseline/candidate at least three times after caches are warm.
   Repeat the same driving route and stationary camera. Record native/rendered
   FPS separately from generated/display FPS, plus long frame spikes and errors.
4. The run log must say `Orbit descriptor record partitions: 1` for baseline
   and `512` for candidate (small heaps may use fewer actual partitions).

Each launcher confines the environment setting to its own process tree. Close
the candidate Aurora before opening baseline. Ordinary Aurora retains the
baseline unless the environment variable was separately set. No manual cache
clear or shader recompile is required for this experiment.

Prioritize repeatable native FPS gains. A small consistency tradeoff can be
compared explicitly; recurring stalls, corruption, missing effects, crashes,
or worse native FPS reject the candidate. No FPS improvement is established
until these hardware comparisons are available.

## Wider shader reads: proof still needed

For example, with base offset `0xfffffffc`, individual 32-bit word addresses
are `0xfffffffc`, then `0`. One wider raw load starts at the first address;
its later components must not be assumed to reproduce the separately wrapped
address. Orbit also applies `shifted` per word, selecting the unsigned maximum
of the original and biased offset so a positive view shift cannot wrap onto
preceding bytes. Grouping only the first shifted address needs a proof for
every component. This is a reason to constrain the transformation, not proof
that every Yotikz wide read is wrong.

A suitable next shader experiment proves that each group stays contiguous
without arithmetic overflow and preserves per-component out-of-bounds results,
alignment, bindings, lane masks, and load ordering. Unknown address cases keep
the current scalar path. Tests need boundary offsets, view shifts, truncated
views and mixed raw/constant heap slots, followed by DXIL validation and real
output comparisons. Batch translation can then report how many shaders actually
changed; compiling successfully or reducing load count does not prove higher FPS.

## Streaming worker configuration

`release/jaxe.ps1::Get-Launch` already sets `JAXE_DSTORAGE_WORKERS=8` when
`$hw.Threads -ge 12`. This is the effective Aurora baseline on a 7800X3D,
not the engine's default of 16. The user's four uploaded settings snapshots
also confirm `JAXE_DSTORAGE_WORKERS=8`. The launcher clears inherited `JAXE_*`
variables before applying its configuration, so setting that variable in a
parent shell alone does not override the Play configuration. Read the saved
`logs/settings-*.txt` environment for the value actually passed to the game.
No worker-count code is changed by the descriptor experiment. Lower worker
priority and a different decompressor remain separate candidates to measure.

## Copy-worker dependency requirements

Orbit currently publishes `copy_sent` only after the copy queue receives its
signal. Host queues wait on that published value. Copy lists and their upload
and destination resources remain alive through the owning submission. Tile
mappings precede copies, and writes from either host queue precede subsequent
uploads where required (`copies_behind_tiles`, `copies_behind_queues`).

An asynchronous worker must preserve all four relationships, including
shutdown, worker failure and allocator retirement. It must not acquire a lock
held by a submitting thread waiting for its progress. Yotikz's non-NVIDIA path
spins with `yield_now` until the signal has been submitted; this is a scheduling
tradeoff to measure, not free parallel work. No copy-queue ordering is removed
in the descriptor experiment.
