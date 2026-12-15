# Candidate XeLL lifecycle model

This began as offline foundation work on `95dbd47`. The subsequent
[SDK adapter](XeLL-SDK-Adapter.md) includes the model as an observation-only
shadow at actual call sites. The model never calls an SDK or controls the
renderer. The working 0f48336 renderer remains the reference.

## Evidence from the latest audit

`run-20261215-152810.log.err` contains 33 audit intervals. Across the 19 intervals
ending 22:29:31 through 22:31:03 UTC there are 2324 ticks, tick ends, presents,
tick-associated presents and completed simulations, with zero missing,
unfinished, out-of-order, replaced or dropped associations. CPU Present tracing
in those intervals averages 24.198 ms inside DXGI/proxy and 0.033 ms in XeLL
sleep, weighted by trace frame counts. These are wall times, not GPU timings.

The full log includes 18 out-of-order associations and 18 unfinished ticks,
229 replaced built frames, no missing history or queue overflows. These are
tracker observations during changing workloads; they are not proof of SDK
errors, and the audit did not change the SDK IDs. This prevents using raw tick
numbers as present IDs without transition handling.

## Conservative candidate policy

- One checked u32 SDK ID allocation and one proposed sleep per active native ID.
- A successful sleep acknowledgment precedes every proposed marker or tag.
- Simulation and submission phases can overlap, but each END requires START.
- One tag batch, SubmitEnd and completed simulation before PresentStart.
- Tags, SetPresentId and all markers must use the same ticket SDK ID.
- Present IDs strictly increase; an old tick never gets silently retagged.
- One Present may be in progress; invalidation/abandon cannot interrupt it.
- Epoch changes reject stale callbacks without reusing SDK IDs.
- At most 64 pending tickets; u32 counter exhaustion rejects instead of wrapping.

Intel allows phases to overlap. This model deliberately requires simulation
to finish before candidate Present admission, a stricter eligibility rule.
Rejecting such a sequence does not prove the SDK would reject it. Likewise,
strictly increasing presentation IDs are a conservative candidate policy,
not evidence that an observed native handoff is itself an SDK error. The
model does not establish undocumented SDK recovery behavior.

Tests include all 24 presentation permutations of four prepared frames, skipped
frames, duplicate sleeps, failed sleep, incomplete phases, epoch changes,
backward presentation, bounded pending state and counter exhaustion. These
checks establish the model's proposed action ordering only, not GPU correctness,
SDK acceptance, timing or a native FPS improvement.

## Remaining integration requirements

The model returns actions and has no SDK side effects. A future adapter must
check each SDK result and invalidate on failure; satisfy context lifetime and
concurrency requirements; never hold a frame-map/context mutex across a blocking
sleep that needs presentation progress; preserve resources and queue barriers;
and resolve orphaned/incomplete SDK frames during fallback. `abandon` and epoch
invalidation only change the model and are not SDK recovery operations. Frame
ID allocation alone is not a complete transition fallback implementation.

Intel's guide also discourages competing frame limiters and waits while XeLL
controls scheduling. Our existing frame cap and required GPU/resource waits
must be audited before moving sleep to the game tick. Do not remove correctness
waits or promise the measured 24 ms disappears.

Primary references:
- https://github.com/intel/xess/blob/main/doc/xell_developer_guide_english.md
- https://github.com/intel/xess/blob/main/doc/xess_fg_developer_guide_english.md
- https://github.com/intel/xess/blob/main/inc/xell/xell.h

The workflow runs standalone Rust tests on Windows. No new game capture or
user test is needed for this offline stage.
