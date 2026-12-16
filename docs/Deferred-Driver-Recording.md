# Scoped deferred D3D12 driver recording

Experimental engine-only candidate. Keep your current executable as fallback.
No native FPS or Radeon gameplay improvement has been measured.

Back up bin/Aurora.exe, replace only that file, and use the normal launcher.
Compare JAXE_DEFER_DRIVER=0 with JAXE_DEFER_DRIVER=1 on the SAME executable and
warmed route. Keep JAXE_HELD_CACHE=1, shader folder, workers, F10 and XeSS fixed.
Leave JAXE_DEFER_STATE unset/0; that scalar prototype is not needed.
Restore the saved executable to undo this candidate. Do not delete shader caches.

The startup log says when driver recording is enabled. Every five seconds it
reports actual completed background batches and recorded draws/dispatches,
excluding inline fallback. Zero work means no meaningful offload; the startup
line alone does not prove work was transferred.

This defers owned D3D12 recording packets, not arbitrary title calls. Pipeline
readiness, title memory, descriptor records, bindings and resource retention are
still observed on the original caller. Common D3D12 setters and direct
Draw/Dispatch/DispatchMesh recording may run on a bounded worker. Captured arrays
are copied immediately; typed COM handles are cloned. No active HostList or raw
title command-list pointer moves to the worker.

Capture is lexical, only around ordinary direct draw/dispatch calls. A native
interface access drains and disables capture for the rest of the outer scope;
nested scopes cannot re-enable it. SDK paths are not capture entry points.
RGP handle acquisition is lazy; active markers force synchronized recording.
Unsupported barriers, query/clear and indirect commands remain immediate.
Scope exit drains before the next title API call.

A shared recorder covers List7/List9 aliases. Clear/reset, retirement and HostList
Drop synchronize before resources or allocator leases are released. Existing
allocator exclusivity remains live until native Close completes. Queue capacity
is 64 batches, eight commands per batch, one in flight per recorder. Pressure or
unavailable worker replays inline. Errors stop recording rather than dropping
commands; error handling is not crash recovery.

Includes held cache and typed D3D12 retention, with unchanged dedup/release points.
Immediate mode also includes typed ownership, so compare 0 vs 1 on this build.
No graphics-quality, streaming-policy, resolution, FG, priority or affinity change.
This is NOT the full Vodka thin-title recorder: CPU binding remains synchronous
to preserve when Orbit observes game memory.

Validation covers production queue logic, WARP typed-resource retention,
background copy output, native escape/nested order, root-constant snapshots,
actual shader/draw output, and engine/diagnostic/profiling compilation. These do
not certify full-game Radeon graphics, pacing or high-speed road streaming.
Test those before promotion. No native FPS gain is claimed.
