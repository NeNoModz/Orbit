# Orbit renderer

Goal: an Orbit-owned renderer that replaces the jaxe renderer core, keeping only the
compatibility pieces Orbit still needs behind an adapter. Authority for the boundaries is
`findings` migration table (jaxe stack, ownership boundary, cutover rule); this file tracks
the work.

## Independence rule

`crates/orbit-renderer` must build and replay a synthetic frame with no direct or transitive
`jaxe-*` dependency. Check with `cargo tree -p orbit-renderer`: the only line must be the
crate itself. Adapters (title ABI, HLE, shader translation, vendor SDK bindings) depend on
the neutral contract in this crate, never the other way round. A clean dependency graph is
not evidence of licensing independence. Reused jaxe code stays GPL-3.0-or-later with its
notices.

## Milestones

1. Contract and planner (done here): `Frame`, `Command`, `Use`, `ResourceId` with
   generation, explicit cross-queue waits, FIFO ordering, opaque work, conservative
   subresource overlap. Runs without a GPU.
2. Shadow plan beside the legacy renderer: an adapter converts the live submission stream
   into `Frame` and compares the Orbit plan with what the legacy host did, with no second
   submission. Reuse `tools/submission-shadow` (on `experimental-three`) for the comparison.
3. Orbit presenter through a legacy executor: ordinary presenter first, then XeFG, then
   paced FSR/DLSS frame generation, each separately. One pacer per session.
4. Own execution: command-list and descriptor leases, per-queue timelines, upload and
   readback scheduling, resource-state compiler, swap chain, frame slots, pacing and
   retirement.
5. Cutover at a drained resize/reset boundary, with a legacy fallback and matched trace,
   image and cadence gates (see `docs/CPU-Batch-AB.md` for the measurement procedure).

## Rules carried over

Keep queue FIFO, signal order and unknown-heap conservatism. Never infer the graph from the
final image or the title Present alone. Preserve the pacing and Reflex/Anti-Lag behavior.
No unconditional sleeps, no batched Presents, no duplicate SDK histories.
