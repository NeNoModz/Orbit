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
2. Ordered packet IR (implemented, synthetic replay only): `packet` and `stream` record
   immutable list parts and resolve them per submission. No renderer hook or device calls.
3. Physical queue ledger and multi-domain retirement (implemented, simulation only).
   The resource-state compiler and automatic dependency derivation are still pending.
4. Shadow plan beside the legacy renderer: an adapter records the live submission stream
   and compares the Orbit plan with what the legacy host did, with no second
   submission. Reuse `tools/submission-shadow` (on `experimental-three`) for the comparison.
5. Orbit presenter through a legacy executor: ordinary presenter first, then XeFG, then
   paced FSR/DLSS frame generation, each separately. One pacer per session.
6. Own execution: command-list and descriptor leases, physical queues, upload and
   readback scheduling, barrier emission, swap chain, frame slots, pacing and
   retirement.
7. Cutover at a drained resize/reset boundary, with a legacy fallback and matched trace,
   image and cadence gates (see `docs/CPU-Batch-AB.md` for the measurement procedure).

## Recording and replay

Use one `Stream` per session across logical queues. Call `record` on close and `reset`
on invalidation. Replacing a list ID creates a new generation. Submit ordered `Item`s
as they arrive, not at Present. Each execution has its own ordinal within that
submission. Standalone packets can appear between lists. Parts, empty boundaries,
preludes, marks, waits and copybacks remain in the supplied order; the IR neither
invents nor merges them.

`RecordedUse::Fixed` captures a use at recording time. `Late` looks up its resource
in an immutable `Bindings` snapshot on every submit. If the binding environment
changes within a batch, supply distinct binding keys or split at that observable
boundary. Invalid list keys, missing bindings and unjustified nonopaque work reject
the entire submission without consuming a sequence number. Previously returned events
remain unchanged. The adapter must retain payloads, backing resources and external
descriptions for their actual lifetimes. An event address (sequence, slice index)
is not a completion stamp. No wait is actually performed by replay.

`cargo test -p orbit-renderer --test replay` checks the public API against a synthetic
transcript, including repeated execution, rebinding, reset, logical queues and ID reuse.
`Frame` and `plan` remain independent test fixtures, not a lossy conversion target for
explicit cuts. Synthetic parity is not evidence of live image, feature or timing parity.

## Physical progress and retirement

Keep one `timeline::Ledger` and one `Stream` per session, with a unique ledger epoch
after any reset. Map logical queues to physical lanes before calling `issue`. Supply
the actual producer points for each boundary. A later signal on the same producer
can cover earlier ones; equal values from different lanes are unrelated. Same-lane
work uses FIFO. Pending title gates are not physical signals and must remain held.
The simulator does not infer resource hazards or interpret title wait predicates.

Use `observe` only for independently observed queue completions. A missing producer
observation blocks the consumer observation until retried. For every submission,
call `register_landing` in order with **all final producer points**, not a bottom
mark before copyback. The adapter is responsible for completeness of this list.
Check `can_land` before reading GPU results, then call `landed` only after CPU
writeback. Queue completion alone does not establish CPU visibility.

`retirement::RetireAfter` requires every listed queue point, CPU landing, dedicated
generation fence and displayed frame. Keep recorded and SDK-owned leases separate.
An absent domain means it is not needed. Display tickets are for committed shows,
not predictions. Require contiguous actual display evidence; a skipped or cancelled
ticket blocks advancement rather than counting as shown. A live executor will need
a separate safe cancellation path. Neither Present return nor timeout proves display.

`cargo test -p orbit-renderer --test retirement` checks every subset of the six
domains against every completion mask, seeded multi-value interleavings, stale
epochs and explicit CPU visibility. These tests validate supplied evidence, not a
device's execution or the completeness of a future adapter's dependency declarations.

## Rules carried over

Keep queue FIFO, signal order and unknown-heap conservatism. Never infer the graph from the
final image or the title Present alone. Preserve the pacing and Reflex/Anti-Lag behavior.
No unconditional sleeps, no batched Presents, no duplicate SDK histories.

## Acceptance gates (required for every milestone that changes output or execution)

1. Features: all core features stay available: XeSS upscale (including clarity), FSR upscale,
   frame generation (XeFG, FSR FG, DLSS/NGX FG), interface composition, HDR, overlay and
   screenshots.
2. Image quality: same or better than the current jaxe-based path at matched settings.
   Pixel-identical where the work is unchanged; any difference must be shown to be an
   improvement, never a regression.
3. Performance: same or higher native FPS than the current path, with equal or better pacing
   and tails (p95/p99, frame-to-frame change). A faster average with worse stutter fails.
   Generated frames are never counted as a gain.

Measurement: see `docs/CPU-Batch-AB.md` and the validation plan. A milestone that cannot show
parity first is not promoted.
