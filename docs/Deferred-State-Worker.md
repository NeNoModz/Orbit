# Owned scalar-state worker prototype

Unmerged source prototype based on the synchronous live replay stage, retaining
the held-cache experiment. No native FPS claim and no gameplay package supplied.

JAXE_DEFER_STATE unset/0: immediate setters and original inline state mutex.
JAXE_DEFER_STATE=1: bounded synchronous value-command replay.
JAXE_DEFER_STATE=2: shared owned state carrier; one process-wide bounded worker.
Only copied single-word constants and root-view metadata can run on that worker.
It never invokes a HostList/GPU method or dereferences title memory. The shared
State itself retains its existing descriptor records and resource references;
this is NOT a claim that the complete State has no pointers.

The FIFO holds 256 commands. The next setter flushes a full batch; fewer setters
followed by a synchronous boundary simply replay inline. Thus enabling mode 2
does not prove background work occurred, and this subset may offer no benefit.
The initial handoff log describes an attempted queue handoff and explicitly
includes inline fallback; it is not proof of actual background execution.

At most one batch per list is in flight. Previous completion is observed before
another batch, inline fallback, tail replay or resetting/detaching that state.
No state mutex is held while waiting. A worker drops its guard AND Arc before
completion notification. List Drop joins outstanding work before any StateCell
field can be destroyed, keeping final state retirement on the original owner's
thread. Reset waits, then discards unsubmitted tail values before normal reset.

Queue capacity is 64 batches. A full/disconnected queue runs that job inline;
thread creation failure retains synchronous replay. Jobs catch unwind panics and
report completion errors; consumer failure is fatal rather than silently using
partially replayed state. At FFI boundaries, expect/panic may terminate the
process. This is an error-notification path, not crash recovery or a proof of
concurrent reset safety. Original single-recorder/exclusive reset rules apply.

Production tests: FIFO/overflow/readiness/reset; real worker ordering, Arc
retirement before completion, forced backpressure/disconnection, panic reporting,
Send-but-not-Sync state bounds; combined multi-batch/tail/generation and final
owner-release cases. No actual D3D12 split, duplicate submission, RT/XeSS output or
streaming correctness test is claimed. Both engine configurations must compile
without adding unsafe Send. No new worker priority, affinity or shader changes.

This is a foundation for later expensive command translation. Do not recommend
mode 2 as an FPS setting or promote it to the user's working build yet.
