# Actual XeLL SDK validation adapter

Branch `experiment/xell-sdk-adapter` adds the previously tested lifecycle model
at the real SDK call sites, behind `JAXE_XELL_SDK_ADAPTER=1`. It is an observer:
no call is retried, skipped, reordered, retagged or scheduled by the adapter.
The original SDK IDs, resource references, return-value branches and pacing
remain in effect. The working baseline remains untouched and the adapter is off
by default. Early tick sleep is not implemented in this branch.

## Why early sleep remains deferred

The independent audit demonstrated clean steady-state associations, but also
18 overtaken and 18 unfinished associations around workload changes. After
sleep or tagging has reached XeLL, removing a ticket from a Rust map does not
remove that SDK frame. Epochs protect our callbacks but are not SDK reset APIs.
Retagging already recorded inputs with a new ID would be unsafe. Holding the
current RUNNING mutex across a moved sleep could also block presentation that
is needed for SDK progress. Intel's documentation requires consistent per-frame
IDs, sleep before markers and completion of input tagging before Present; it
recommends restarting frame generation for general unexpected SDK errors.

This prevents shipping a claimed safe early-sleep fallback based only on the
offline model. The actual SDK adapter is a separate observational integration
stage, not a performance fix. A successful build or clean observer log does
not establish orphan-frame recovery or make early tick sleep safe.

## Runtime observations

The adapter receives the result of calls that have already happened: sleep,
all six markers, the depth/motion/HUD-less resource tags and constants, present
ID, enable/disable and present status. It shadows the sequence in the lifecycle
model and reports SDK errors/warnings, phase violations, mismatched IDs,
missing input tags while generation is enabled, orphaned shadow frames and
observation-only resynchronizations. No per-call logging is added.
The `protocol` report field counts mismatches with our conservative model;
it does not prove SDK contract failure. In particular, Intel permits phase
overlap, while this candidate policy requires simulation completion before
Present. Actual SDK error return codes have a separate `errors` counter.

The model now supports the actual initial ID zero, and explicitly distinguishes
paused/no-input frames from a successfully recorded tag batch. Only observed
successful calls contribute to the tag mask. Partial failures retain their
SDK failure event and still follow the original resource-holding and fallback
code. Model outcomes never control the SDK or renderer. Skipped/out-of-order
shadow IDs are reported, not silently interpreted as SDK recovery.

Reports appear at most once per five seconds under the existing RUNNING lock.
This adds measurement overhead only when enabled; no new cross-thread locking
or context sharing is introduced. The disabled adapter is an empty Option.

## Verification and rollout

Windows runs the production observer/model tests, frame-handoff tests and CPU
Present trace tests, then compiles the ordinary release orbit-live engine.
The SDK adapter tests cover baseline ID zero, paused presents, partial tag
failure, unexpected IDs, missing enabled inputs, failed/duplicate sleeps and
reporting with an in-flight frame. Tests use observed return codes rather than
a real GPU; they cannot validate SDK timing or native FPS.

Astra review and exact diff inspection should verify the same original SDK call
order, code branches and resource holds. This branch is not a default promotion.
No new user capture is required to review the implementation. An optional
engine-only CI artifact includes source provenance and checksum for later use;
there is no request to replace the current executable at this stage.

Primary references:
- https://github.com/intel/xess/blob/main/doc/xell_developer_guide_english.md
- https://github.com/intel/xess/blob/main/doc/xess_fg_developer_guide_english.md
- https://github.com/intel/xess/blob/main/inc/xell/xell.h
