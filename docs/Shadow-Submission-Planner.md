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
5. **Exactly one tiny hook later:** recording real frames into this format is planned as a single
   engine hook behind `AURORA_SHADOW_PLAN` (default off), observation-only by contract. That hook is
   deliberately not part of this commit; the crate is generic over record provenance so the hook can
   stay minimal (test fixtures and the `shadow_replay` CLI feed it today).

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

11 tests pass on Rust 1.98.1; clippy clean; rustfmt clean. The crate has zero dependencies and no
`unsafe`.

## What this deliberately does not do

- No engine edits, no Cargo.toml/workspace edits (the crate carries its own `[workspace]`).
- No timing or performance claims: unit-cost replay exists to expose ordering violations, and
  real CPU savings must be measured later with the A/B procedure in `docs/CPU-Batch-AB.md`
  (cpu-batch worktree) once an opt-in plan ever exists.
- No SQTT/RGP integration: planner input is the engine's own submission record, which is the only
  source that knows intended order and wait reasons.
- No adoption path for partial-wave/paired shaders, FSR/XeSS cadence, or presentation: out of scope.
