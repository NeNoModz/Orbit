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

## Experimental live compatibility policy

Stock builds do not include this bridge. A Windows developer build can opt in
with `cargo build --locked -p aurora --features orbit-live` and the exact
process environment value `ORBIT_RENDERER=orbit` before starting that binary
directly. For the release test package use Experiments > Orbit renderer
(experimental). The launcher saves this setting, defaults to off, and forces
jaxe on benchmark routes. Switch it off (or unset the variable for direct
launches) and restart to roll back. Unknown values and missing selections use
jaxe. The environment is read once; do not toggle it within a running session.

**Playtest note, 4859174:** One user reported equal or better image quality and
frame rate, intact smoothness, much shorter cold compilation and no observed
issues with Orbit enabled. This is an unmeasured anecdote pending logs and
matched captures, not a parity result. It predates the queue change below.

Opt-in queues use a FIFO ring for work held behind memory or fence waits.
Removing the front no longer shifts every remaining record. The readiness
checks, next-run producer stamps, per-queue locks, submission calls and
forced release at Present are unchanged. Compare mixed waits, repeated
executions, signals, frame tails and release times on hardware before promotion.

The first live decision is the windowed flip policy: three buffers and
capability-checked tearing respecting the existing no-tearing override. Implicit
dimensions stay with the legacy decision. The optical and native frame paths
still share the existing host, not a second device or shadow submission.
Orbit's synthetic D3D12 adapter is not linked to the title. CI builds both
executables but does not launch a title or establish hardware parity.

The live shader adapter retains the jaxe translator, cache identity, replacement
rules and host binding metadata. In an opted-in session, write classification
shares one native decode per visited program across the existing buffer,
address and image predicates. The first decode failure or missing program
set conservatively reports all writes. The shader output is not rewritten
by this optimization. Differential instruction tests do not establish
actual first-use timings or whole-title coverage.

The opt-in overlay path keeps upload references inline for the settings,
performance and progress panels. It changes neither rasterization nor command
order. Both the ordinary/Intel proxy path and the paced FSR/NGX path continue
to use their original retirement records and screenshot ordering. The
remaining outer retirement allocation is not removed. No new work is added
to the hidden-panel path.

XeSS and FSR upscaling latch the same opt-in at context creation. Their
temporary transition planner visits the original slots in order, performs
the same potentially allocating host lookups, preserves each provider's
state translation and returns the same ordered enter/restore pairs. FSR
can use a seven-bit change mask instead of repeated scans. SDK dispatch,
clarity, masks, alias handling, temporal capture and context/view lifetimes
remain the existing implementation. No new frame-generation scheduler.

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
5. Neutral descriptor tables and pipeline leases: synthetic graphics binding and
   shader translation through the external adapter, not live title conversion.
6. Offline order and cut comparison only. The live shadow hook stays cancelled.
7. Presentation and overlays: port F10 settings and the F9 performance panel with
   ordinary presentation first, then test XeFG and paced FSR/DLSS frame generation
   separately. One pacer per session.
8. Own full title execution: command-list and descriptor leases, physical queues, upload and
   readback scheduling, barrier emission, swap chain, frame slots, pacing and
   retirement.
9. Cutover at a drained resize/reset boundary, with a legacy fallback and matched trace,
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

## Descriptor and pipeline boundary

`binding::Heap` snapshots a validated, ordered layout at the adapter-selected
observation point. It keeps nulls distinct from missing entries, preserves slot
order across descriptor copies, and separates logical resource generations from
backing versions. Resource views supply `packet::Bindings`; nulls and samplers
do not invent resources. Metadata ownership alone does not pin GPU memory.

`pipeline::PipelineCache` keys by exact translated stage bytes, binding layout
and versioned fixed state. The adapter compiles the synthetic HLSL and owns the
native root signature, PSO and heap. The WARP tests compare root SRV and
shader-visible descriptor-table paths against the same trace and pixel; each
creates its PSO cold, requires an exact cache hit and retains the returned lease
after the test cache is gone. This is a device-local in-memory reference cache,
not a persistent driver cache or a production compilation scheduler.

Title shader conversion, descriptor ABI decoding, unknown heap tracking, native
dynamic page reuse, preload and first-use timing require separate validation.
Do not activate this test adapter for gameplay or infer faster draws from a cache hit.

## Presentation and overlay port (required before cutover)

The synthetic SDR test now uses four independent RGBA8 samples (scene, interface,
settings and performance). A WARP shader writes one row of four checkpoint pixels:
scene, diagnostic capture before panels, settings, and final screenshot. Compare all
bytes with the CPU model for panels off, F10 alone, both and F9 alone. The standalone
state contract covers F9 mode changes, HUD item selection and F10 input suppression
until all controls are released. It does not poll input or implement either live panel.
No HWND, swap chain, actual Present, pacing, HDR or game pixels are exercised here.

A separate Windows test opts into actual DXGI with
`cargo test --locked -p orbit-d3d12 --features present-probe --lib hidden_flip_sdr -- --test-threads=1 --nocapture`.
It creates a private hidden window and three-buffer SDR flip-discard chain,
checks the four checkpoints again using a new readback buffer on graphics,
then calls Present at interval zero. It tries tearing disabled and permission
subject to a positive support query. The test logs the returned status;
occlusion is allowed, not evidence of delivery. The readback and teardown
waits are smoke-test synchronization, not a proposed frame loop. Neither
this probe nor the standalone route example invokes a game or vendor SDK.
The Windows suite serializes WARP device lifetimes, runs single-threaded
first, then stresses concurrent callers across fresh processes.

Keep F10 settings input, focus, keyboard/controller navigation, rebinding, live
changes, restart/reset actions and persistence in an outer adapter. Use
`crates/jaxe-hle/src/settings/menu.rs` as the behavioral reference. Export a
neutral menu snapshot and settings actions, not title or overlay objects. Route
the HUD tab and F9 shortcut to the same state, including per-item visibility and
the compact, full, FPS-only and hidden cycle. Preserve performance counters,
log markers and settings round trips. Compare to `crates/jaxe-gpu/src/overlay.rs`
and `crates/jaxe-gpu/src/overlay/perf.rs`.

Composite pinned panel snapshots after the title interface, before user screenshots
and outside temporal reconstruction. Keep diagnostic capture ordering distinct.
Test toggling both panels during play, settings edits and save/reload, focus return,
resize and display changes. Compare panel layout, legibility, HDR white level,
screenshots, generated/kept frame stability and pacing with both panels hidden,
separately open and together. Missing controls or extra input consumption block
promotion even if the game image and timing otherwise match.

## Rules carried over

Keep queue FIFO, signal order and unknown-heap conservatism. Never infer the graph from the
final image or the title Present alone. Preserve the pacing and Reflex/Anti-Lag behavior.
No unconditional sleeps, no batched Presents, no duplicate SDK histories.

## Opt-in flight range storage trial

On top of the held FIFO (ac35c02), Orbit reuses the existing sorted
vectors for in-flight write and owner-specific range joins when capacity
is at most 4,096 entries. Larger scratch and the default renderer use the
original output allocation. This does not remove waits, merge queue work,
share new resources or change how the host detects aliases.

From the repository root, run
`cargo test --manifest-path tools/orbit-order-diff/Cargo.toml --locked --release --offline -- --nocapture`.
The offline test compares the actual folds against the baseline over 4,096
synthetic snapshots. A generated replay derives waits from the resulting
ranges (9 submits, 74 lists, 25 sync records) and must reject a deleted wait.
These counts describe test input, not a captured title run. Compare with
Orbit enabled on ac35c02 at matched settings, warmed caches and the same
scene. Require pixel-identical output and no native FPS or pacing regression;
neither speed nor visual parity is established by this replay.

## Experimental copy queue batching

This child of b664187 changes only one upload window. The switch is read
once per process. In Command Prompt, from the extracted package:

    set "ORBIT_COPY_BATCH=1"
    Aurora.cmd

Also enable the Orbit renderer in Experiments and start Play. A first-use
line `Orbit copy batch: adjacent object and fed heap uploads` in the engine
log means an eligible pair was submitted. Without that line don't assume
the route was exercised. To disable it, quit, run
`set "ORBIT_COPY_BATCH=0"` in the launching prompt and restart. An unset
variable, the standard renderer, diagnostics or GPU timing also disable it.

The title queue remains unchanged. All graphics/compute send_groups
boundaries carry signals and cannot be combined. Inside one locked
submission the only candidate is adjacent buffer-object uploads (up to
eight inputs, no readbacks or taken buffers) then the fed heap. Uploaded
objects use committed buffers or copyheaps. The fed heap has a separate
dedicated allocation. Both read staging bytes held for the submission.
The first packet's copy queue wait precedes recording and the next packet
emits no wait. The ledger can join two nonempty packets of up to sixteen
lists total on that same queue and submission into one ExecuteCommandLists
call. Otherwise it retains the separate calls. List ordering, upload
regions, copy-run splits, lease retirement fence and behind_copies remain
unchanged. Never extend the window over another operation, including a
mark, memory predicate, external wait, label, readback or signal.

The offline order test above also covers 1,024 generated ledgers and
boundary-adjacent negatives. It compares flattened list and cut identities,
not D3D12 execution or hardware times. Compare on vs off with Orbit enabled
in both, fixed camera, game state and warmed caches. Require matching pixels,
all features, native FPS and pacing before any promotion. No measured
speedup is claimed; larger batches may delay the first copy.

## Acceptance gates (required for every milestone that changes output or execution)

1. Features: all core features stay available: XeSS upscale (including clarity), FSR upscale,
   frame generation (XeFG, FSR FG, DLSS/NGX FG), interface composition, HDR, overlays
   including the F10 settings menu and F9 performance panel, and screenshots.
2. Image quality: same or better than the current jaxe-based path at matched settings.
   Pixel-identical where the work is unchanged; any difference must be shown to be an
   improvement, never a regression.
3. Performance: same or higher native FPS than the current path, with equal or better pacing
   and tails (p95/p99, frame-to-frame change). A faster average with worse stutter fails.
   Generated frames are never counted as a gain.

Measurement: see `docs/CPU-Batch-AB.md` and the validation plan. A milestone that cannot show
parity first is not promoted.
