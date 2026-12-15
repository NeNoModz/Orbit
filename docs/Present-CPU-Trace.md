# Baseline CPU Present trace

Built directly on working package revision `0f48336`. Excludes the rejected
range iterator, single-stripe fast path and LAND instrumentation removal.

Normal Play previously enabled the existing Present wall-time breakdown only
through `cardzones::times`, which requires profiling features. The opt-in
`JAXE_PRESENT_CPU_TRACE=1` now independently enables that existing trace.
The flag is latched once per process. Existing capture behavior is retained.

No rendering calls, their order, synchronization, frame-generation settings or
pacing policy change. The disabled trace skips clock reads. The enabled trace
adds CPU wall-clock measurements, including any waiting inside SDK/driver calls;
these are not GPU execution durations. It reports every five seconds via the
existing log and does not enable GPU timestamp capture.

Back up bin/Aurora.exe and replace only that file. Add
`JAXE_PRESENT_CPU_TRACE=1` in launcher Extra, keep settings unchanged, drive the
same warmed route for 60 seconds without taking an RGP capture, then exit.
Share the matching run log. Remove the override and restart afterwards.
Do not use this diagnostic run as proof of an FPS improvement.

Read acquire, XeLL_sleep, XeFG_tag, submit, DXGI_or_proxy, markers_status and
other against total. The stages are nonoverlapping within each measured Present
call. Submission waits elsewhere can overlap this work across threads and must
not simply be added. Time before entering Present remains outside this trace.
The existing standalone tests check call preservation when disabled and interval
aggregation/reset. Windows builds repeat them and build the normal orbit-live
release engine. No performance improvement is claimed.
