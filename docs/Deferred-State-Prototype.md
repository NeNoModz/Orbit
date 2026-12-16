# Deferred recording — first live correctness stage

Base: retained-resource cache commit 375d401 (base engine 0f48336).
This is a source prototype, disabled unless JAXE_DEFER_STATE=1. No performance
claim and no replacement gameplay executable is supplied at this stage.

Implemented: title-list single-word graphics/compute root constants and root
views are copied by value into a bounded 256-command FIFO. Root-view sizes and
writer diagnostics are still sampled on the original caller thread. Table binds,
heaps, pipelines, array arguments, draws/dispatches, GPU commands and resource
memory reads remain immediate. There are no background workers, raw pointer
handoffs, or new unsafe Send implementations.

Replay uses the existing draw state mutex and original State setters. The actual
production queue implementation owns readiness, FIFO overflow replay and reset
logic, so those paths are exercised by standalone tests. Overflow replays all
predecessors before accepting the next command. No command coalescing occurs.

Drains: host_list before any host-only work; with_state through host_list;
validated with_recording hooks; close through host_list; memory wait cut and
end-at-write before untouched/early-return decisions; queue execute before
submission instrumentation; host lists/parts queries; detach and detach_parts;
tables_done. Reset discards abandoned CPU-only commands before old recording
cleanup. Last release drops only copied scalar commands. Original single-recorder
and no simultaneous reset/submit contracts remain required.

Tests cover FIFO, exact overflow return, copied-value snapshots, abandoned reset,
generation boundaries, actual production readiness/overflow and boundary flush
ordering. They do not execute real D3D12 list splits, RT/XeSS hooks, GPU output or
background concurrency. Source review by Sol/Astra checks those integration sites;
runtime and GPU correctness remain unproven. Windows checks compile the live
engine and diagnostics configuration. Do not use this flag as an FPS recommendation.

Next gates before asynchronous recording: establish an owned state carrier with
compiler-checked thread safety; preserve per-generation lifetime and cancellation;
add completion/error/drain synchronization without holding state locks while
waiting; validate both memory-wait splits and joined writes, duplicate submission,
reset/release, descriptor rewrite and RT/XeSS boundaries; only then expand to
expensive translation with measured streaming-worker limits. Do not copy Vodka's
worker defaults or bypass Orbit's part-by-part queue progress.
