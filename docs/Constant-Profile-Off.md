# Constant-view diagnostic counter experiment

Direct parent: working package `0f48336`. This isolated experiment includes none
of the rejected DirectFeed iterator/stripe/LAND changes and none of the XeLL
experiments. The launcher, graphics, shaders, SDKs and frame pacing are baseline.

## Source finding and change

`draw.rs` performs ten relaxed atomic updates to `CONSTANTS_IN_PLACE` and
`CARD_CONSTANTS` across constant-view handling paths. Both statics are consumed
only in `host.rs` inside `#[cfg(feature = "diagnostics")]`. Normal Play therefore
performs statistics work whose readers are absent. These sites are conditional
paths, not ten guaranteed operations per draw; their hit frequency and CPU cost
are not established by the supplied ordinary logs.

The ten writes and two statics are now diagnostic-only. The inner title-address
alignment check whose sole body is a statistic is also diagnostic-only. The
outer GPU alignment decision remains. The statistics-only closure parameter is
renamed `_which` to avoid a normal-build unused-variable warning.

Refreshes, selection of constant views, scratch allocation, CPU/GPU copies,
resource holds, return values, barriers, the NAMED debug mutex and all execution
order remain unchanged. No shader precision, wave mode, compiler optimization,
queue policy or quality setting changes. Diagnostic builds retain the counters.
Astra independently verified the ten producers and diagnostics-only consumers.

## Verification

The Windows workflow builds the ordinary release orbit-live engine and checks
jaxe-gpu with diagnostics enabled. An additional source audit removes only the
counter statements/configuration attributes, their statistics-only alignment
block and the `_which` spelling change from the candidate, then compares the
remaining draw code exactly with baseline. A runtime speedup cannot be inferred
from that equality or a successful compile.

No FPS gain is established. This is an isolated A/B candidate and not promoted
to main. Removing unused atomic updates can affect timing, so road streaming,
image correctness and native frame-time tails must be assessed on hardware.

## Optional A/B

Back up bin/Aurora.exe and replace only that file. Compare original 0f48336 to
this candidate with identical settings and warmed caches, alternating A/B/A/B
on the same route. Remove trace-only overrides for timing; do not take an RGP
capture during the run. Keep XeSS FG, frame cap, rendering settings, storage
workers and CPU affinity/priority identical. Native HUD FPS and ordinary present
interval logs are the comparison; generated-inclusive output FPS is separate.
Revert the executable immediately for any road-streaming or rendering regression.
The package is only Aurora.exe plus provenance, instructions and SHA256 checksum.

## XeLL research status

Intel's v3.0.2 release notes confirm a XeLL 1.3.2.10 fix for memory leakage when
non-Intel applications stop presenting while continuing XeLL markers. This does
not establish a recovery contract for our particular reassociation of frames.
It also means an unfinished tracked tick must not be described as proof of an
irrecoverable SDK frame. The actually loaded companion XeLL version is not
reported in the supplied logs. No SDK DLL or scheduling change is in this trial.

Primary source: https://github.com/intel/xess/releases/tag/v3.0.2
