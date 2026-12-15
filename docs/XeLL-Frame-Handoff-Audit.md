# XeLL frame handoff audit

Parent `dd71e6f` is the CPU Present trace on working package `0f48336`.
This branch retains the working renderer and excludes the rejected DirectFeed
iterator, single-stripe path and LAND timing removal.

## Measured finding

Uploaded `run-20261215-150116.log.err` contains 90 CPU Present reports. Selecting
61 gameplay-like reports with FG enabled and more than 2000 draws per frame
produces frame-count-weighted CPU means: total Present path 24.487 ms,
DXGI/proxy call 24.202 ms, XeLL sleep 0.031 ms, tagging 0.025 ms,
submission 0.124 ms. This selection uses workload proxies, not route markers.
It establishes where CPU time passes, not removable SDK overhead or GPU time.
This run's effective frame interval is 16.67 ms versus 1 ms in the prior log;
therefore these are not matched build-performance measurements.

## Integration finding

`xefg::tag` sends SIMULATION_START, SIMULATION_END and RENDERSUBMIT_START
together at the presentation path, after calling XeLL sleep there. Intel's XeLL
1.3 guide places sleep before input and simulation markers around simulation.
Existing Reflex hooks already observe game tick, heap flip, render token post,
submission origin and title Present, but their tracking depends on active NVAPI.
A separate observation is needed on AMD before repurposing these hooks.

References:
- https://github.com/intel/xess/blob/main/doc/xell_developer_guide_english.md
- https://github.com/intel/xess/blob/main/doc/xess_fg_developer_guide_english.md

## Scope

`JAXE_XELL_FRAME_AUDIT=1` records only the existing hook handoffs. It does not
call an SDK, sleep, move a marker, change IDs provided to XeSS, or change any
GPU operation. It remains off by default. The independent state machine tracks
tick IDs through flips, token posting, submission and Present, counting
completed and unfinished simulations, missing history, out-of-order presents,
replaced frames and bounded queue drops. Diagnostic history is capped at 128
ticks and the posted queue at four, matching the current Reflex tracker.

The reported simulation_ms is hook-to-hook wall time for matched completed
ticks; on a configuration with active NVAPI it can include its sleep. Counts
are evidence of this correspondence heuristic, not proof of title data identity
or correct XeLL scheduling. Loading/repeated frames legitimately use fallback
IDs; discarded ticks and overlapping phases require inspection rather than an
assumption of SDK failure. Audit state is never held across original title calls
or SDK calls. All title, NVAPI and XeSS call ordering is retained.

A future correction needs one sleep per unique SDK ID, consistent ID association
through tags and Present, valid lifecycle on loading/skipped/repeated frames,
and no context lock held across a sleep that would block presentation needed
to complete it. Do not simply move the current back-to-back calls to another
thread. Correct latency markers are not a demonstrated native FPS gain.

## Test

The standalone production state machine tests pipelined ticks, duplicate flips,
loading/repeated presents, overtaking/unfinished frames, nonzero token reset,
bounded queues/history and reporting across in-flight frames. Windows repeats
these and existing CPU trace tests, then builds the normal release orbit-live
engine. There are no shader key or replacement changes.

Back up bin/Aurora.exe before replacing it. In launcher Extra add
`JAXE_PRESENT_CPU_TRACE=1;JAXE_XELL_FRAME_AUDIT=1` to existing overrides without
changing graphics, frame cap or pacing. Drive a warmed route and include one
menu/loading transition. Exit normally and share the run log. Remove both
trace overrides and restart afterwards. No RGP capture is needed. Diagnostic
overhead means this is not a performance benchmark or optimized release.

## Language assessment

The observed long interval is inside the external DXGI/XeSS Present call.
Rewriting its Rust caller in C++ does not by itself remove that dependency.
Keep Rust for the scoped fix and consider another language only for a specific
library/compiler limitation or a measured CPU implementation advantage. No
language migration, algorithmic quality reduction or global shader rewrite
is supported by the current measurements.
