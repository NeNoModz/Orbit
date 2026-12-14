# Shadow submission planner (experimental-three groundwork)

Branch `experimental-three` adds `tools/submission-shadow/`: an Orbit-owned, zero-dependency crate
(`orbit-shadow`) plus a replay CLI. It is the groundwork for two known-expensive host-side costs:
merging many small same-queue command-buffer submissions and relaxing redundant cross-queue sync.
`docs/Batch-Shader-Optimization.md` already established that neither the 130→4–8 nor the 24→4 numbers
are measured results, and that some splits are deliberate (observable bottom-of-pipe milestones) —
this phase therefore *observes and proposes only*, and cannot change what the GPU executes.

## Safety contract

1. **The planner never executes.** It consumes a `Frame` record (queue, submission, command-buffer
   labels with read/write resource sets, wait edges with producer submission indices, opaque flags)
   and returns a `Plan`: proposed adjacent-same-queue merges plus proposed wait relaxations with
   named legal justifications (`DuplicateWait`, `SupersededFence`). Deterministic for identical input.
2. **Merge legality is narrower than "no conflicts seen":** a seam closes only when neither side has
   opaque buffers, the right side carries no kept waits, and no recorded consumer (any queue) waits on
   a producer inside the merged region — merged signaling happens at batch end and must never move a
   consumed signal later than the recorded execution. Same-queue buffer hazards are handled by FIFO
   program order, which merging preserves exactly.
3. **Validation is structural, not a performance model.** `validate::validate` replays actual and
   planned schedules deterministically (unit buffer costs, FIFO queues, wait gates) and returns
   violations: `BufferOrderChanged`, `WaitNotHonored`, `AddedDelay` (a merged signal would arrive
   later than the recorded consumer's start), `PlanDeadlocks` (the plan itself introduces a wait
   cycle). Any violation rejects the plan; a clean replay is a *candidate gate*, never proof.
4. **No runtime adoption** until a live parallel diff — shadow plan computed per real frame in the
   engine, compared against actual submission behavior, both running — has been clean for a review
   period, and even then only behind the same default-off flag. This phase ships no such wiring.
5. **One tiny hook, observation-only:** the hook now exists as `crates/jaxe-gpu/src/aurora_shadow.rs`
   behind `AURORA_SHADOW_PLAN`, default off. See [The observation hook](#the-observation-hook).

## Crate layout

- `src/model.rs` — `Queue`, `Submission`, `Buffer`, `Wait`, `Hazard`, `Frame`. Pure data; the planner
  never sees raw resource bytes or driver objects, only recorder-chosen labels.
- `src/plan.rs` — `shadow_plan`: wait-relaxation pass, then greedy adjacent merge pass with the seam
  rules above.
- `src/validate.rs` — deterministic replay of actual vs planned plus the violation taxonomy.
- `src/report.rs` — `ShadowReport::render()`: stable plain-text plan + validation output; the future
  live parallel diff compares these lines.
- `src/bin/shadow_replay.rs` — CLI over a tiny text record format (documented in its header), useful
  for hand-built frames and for replaying an exported real frame offline. Exit 1 on violations.
- `tests/planner.rs` — merge/relax/opaqueness/determinism units, a
  `Batch-Shader-Optimization`-shaped 19-submission frame (11 gfx + 8 cmp with two real cross edges →
  3 + 3 groups, 13 submissions saved, replay-clean), a handcrafted bad plan that the validator must
  catch (`AddedDelay` on the consumer — proves the validator is not vacuous), and a 64-seed fuzz run
  over both queues with duplicate/superseded waits and opaque buffers where every plan must validate.

Local check (offline, no network, toolchain pinned by the caller):

```sh
cargo test --locked --offline
```

12 tests pass on Rust 1.98.1; clippy clean; rustfmt clean. The crate has zero dependencies and no
`unsafe`.

## The observation hook

`crates/jaxe-gpu/src/aurora_shadow.rs` records the frame the engine actually submits when the
environment flag `AURORA_SHADOW_PLAN` is exactly `1`, `on` or `true` (read once per process; unset
otherwise). When off, every call site costs one cached relaxed atomic check and nothing else — no
locks, no allocations, no branches, no driver calls. When on, the hook only *observes*: it never
submits, waits, signals or otherwise alters execution, it never panics, and it runs no `unsafe`. Any
internal inconsistency (e.g. a fence value that skips an observed submission count) permanently
disables the hook for the rest of the process and says so once in the log.

Recorded lines go to the existing tracing log, in the `orbit-shadow` CLI grammar so they feed
`shadow_replay` directly:

- `AURORA_SHADOW SUB <gfx|cmp> <lists> [w=<producer>:<value>[,...]] [w=gfx@ext]` — one per submitted
  batch: `Host::send_lists` (each `send_groups` group and the tail) and `Host::send_groups` groups.
- waits placed by `Host::order` attach to the consumer queue's **next** submission as
  `w=<producer>:<value>`; the relay fetch wait of `Host::behind_fetch` records as `w=gfx@ext`
  (its fence is signalled on the graphics queue but is not an observed submission, so the planner
  treats it as an external edge with no producer).
- `AURORA_SHADOW #covered <gfx|cmp>` — a comment for each wait request `Host::order` skipped as
  already covered; it measures how often the planner's `SupersededFence`/`DuplicateWait` rule would
  agree with the engine's own skip. The CLI treats it as a comment.
- `AURORA_SHADOW END gfx <value>` — a frame marker every 300 graphics submissions, grouping only.

Extraction and replay:

```sh
grep AURORA_SHADOW run.log | cut -d' ' -f2- > frame-record.txt
shadow_replay frame-record.txt   # plan + validation report, exit 1 on violations
```

What the record does not cover: the copy queue `Wait`/`signal` pairs (they interlock only through
their own fences, never against the gfx/cmp pair, so the two-queue model loses nothing), command-buffer
labels (resource hazards can only be *proposed* from the mixer side later), and waits satisfied by
already-completed fences are recorded as `#covered` comments, not edges. Signal-only submissions
(`SUB <q> 0`) come from frames where every list was deliberately left out.

Hook wiring by call site (five sites, one line each, in `host.rs`; plus `mod aurora_shadow;` in
`lib.rs`): `order()` covered branch and after a placed `Wait`, `send_lists` tail, each `send_groups`
group, and `behind_fetch` after its `Wait`.

**Plan/validation reports run offline, not in-engine.** Computing the plan inside the process would
have duplicated ~300 lines of planner/validator logic in an environment where `jaxe-gpu` cannot be
compiled, risking unchecked runtime code; the hook instead emits only trivially-formatted record
lines and `shadow_replay` (fully tested, 12 tests) computes the plan and validation report offline.
The observable contract is unchanged: the in-engine parts never alter execution and never panic.

### Rollback

- Unset `AURORA_SHADOW_PLAN`, or set it to anything other than `1`/`on`/`true`, and restart: the hook
  is off at process start.
- During a run, any observation gap disables the hook itself for the rest of the process.
- Code removal: delete `crates/jaxe-gpu/src/aurora_shadow.rs`, its `mod aurora_shadow;` line in
  `lib.rs`, and the five one-line calls in `host.rs`; nothing else references it.

### Compile status in this sandbox

`jaxe-gpu` does not compile here (Windows SDK / dxc unavailable; see the cargo findings). The hook
module `aurora_shadow.rs` is type-checked and unit-tested standalone against stubs for
`crate::queues` and `tracing` (1 test passes: record-grammar formatting); `lib.rs` and the `host.rs`
wiring are **uncompiled** — they are one-line calls to functions whose signatures were checked
against that standalone compile. Windows CI or a builder with the SDK must run the first real
compile.

## What this deliberately does not do

- No Cargo.toml/workspace edits for the tool crate (the crate carries its own `[workspace]`).
- No timing or performance claims: unit-cost replay exists to expose ordering violations, and
  real CPU savings must be measured later with the A/B procedure in `docs/CPU-Batch-AB.md`
  (cpu-batch worktree) once an opt-in plan ever exists.
- No SQTT/RGP integration: planner input is the engine's own submission record, which is the only
  source that knows intended order and wait reasons.
- No adoption path for partial-wave/paired shaders, FSR/XeSS cadence, or presentation: out of scope.
