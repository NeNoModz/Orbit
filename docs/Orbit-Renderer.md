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
3. Physical queue ledger, multi-domain retirement and hybrid resource-state compiler
   (implemented for normalized device-free fixtures). No native barrier emission.
4. Device executor (synthetic subset): safe lane-specific leases in the core. A separate
   Windows adapter tests an upload, draw and readback against a mock trace.
5. Shadow plan beside the legacy renderer: an adapter records the live submission stream
   and compares the Orbit plan with what the legacy host did, with no second
   submission. Reuse `tools/submission-shadow` (on `experimental-three`) for the comparison.
6. Orbit presenter through a legacy executor: ordinary presenter first, then XeFG, then
   paced FSR/DLSS frame generation, each separately. One pacer per session.
7. Own full title execution: command-list and descriptor leases, physical queues, upload and
   readback scheduling, barrier emission, swap chain, frame slots, pacing and
   retirement.
8. Cutover at a drained resize/reset boundary, with a legacy fallback and matched trace,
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

## Hybrid state compilation

Register known layouts in `state::States` using flattened mip/layer/plane indices
and half-open byte ranges in a physical allocation. Overlapping aliases cannot both
be active. A declared alias handoff switches the active identity and entry layout;
it neither allocates memory nor proves that the contents are initialized.

An adapter must normalize each ordered pass into `state::Op` declarations. Split at
stream cuts, specify exact entry/exit transitions where required, and retain the
original command payloads separately. Use `Owner::Imported` for title work: every
declared transition and access is checked, never silently repaired. For
`Owner::Orbit` the compiler may insert missing transitions and UAV ordering before
accesses. Twin copies require distinct active resources and matching span sizes.
Only a verified restoration contract permits an opaque call. Unsupported states or
unknown postconditions stay on the legacy path.

`States::preview` simulates on a private snapshot. Use one persistent
`state::Compiler` with one ledger, calling `compile` at each selected boundary.
It merges explicit producer obligations with dependencies from prior subresource
writers and readers, including exclusive layout changes between reads. Global,
alias and opaque operations order all lanes conservatively. A rejected pass
publishes neither a new physical signal nor a state change. No new aliasing,
pass reordering, scheduling or command merging is attempted.

`cargo test -p orbit-renderer --test state --test hazards` checks ordered barriers,
postconditions and wait reachability, including seeded ranges. These tests model
semantics, not native queue capabilities, sync masks, device layout encodings or
presentation. A live adapter must validate those and restore imported resources
around owned passes. Full snapshot copying is a reference implementation, not a
measured production hot path. The acceptance gates below still apply.

## Executor smoke test

`executor::Executor` owns a device, one recording pool per physical lane and all
submitted recordings. Each recording carries its own queue point plus any additional
retirement holds. Observation and collection are separate. No collection on a
stopped session, no use of unsent producers and no reset based on frame index.
The caller supplies the compiler's unmodified boundaries in submission order and
must drain the device before teardown. There is no implicit synchronization in Drop.

`cargo test --locked -p orbit-renderer -p orbit-d3d12` exercises the synthetic
mock on all platforms. On Windows it also runs `warp_matches_mock_trace_and_pixel`.
The WARP backend uses a copy queue to upload 0x1234abcd, a direct queue with a
one-pixel R32_UINT render target and a shader that XORs the low 16 bits, then
the copy queue to read back 0x12345432. Compare the ordered API call trace
(waits, single-subresource transitions, work, executes and signals) and the
actual readback word. This is instrumentation at the call site, not a GPU capture.

The narrowly scoped Windows FFI lives only in `orbit-d3d12`. This short-lived test
quarantines a failed session until process exit if completion is uncertain.
No game, swap chain, title workload, frame generation or presenter is involved.
Cross-checking MSVC types does not prove WARP ran; require the Windows test
result. A successful smoke test is not a visual or performance parity result.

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
