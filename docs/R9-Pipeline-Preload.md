# R9 pipeline preloading and stall learning

Baseline: R8 `4c31253ea2c6f9ab140a4deb71f4e44752b30386`.
The target is CPU-side pipeline availability, with the existing rendering,
upscalers, frame generation and presentation timing left in place.

## Observed source gaps

The old optional graphics history learned pipelines whose draws exhausted
the budget and were dropped. The normal watchdog-supported path waits until
a pipeline is available. A long blocking wait on that path did not mark a
pipeline for the next launch. The history also selected mostly by earliest
first use, and learned jobs shared the ordinary background queue.

R9 times only requests that find an unready, non-lasting graphics pipeline
while Pipeline learning is enabled. It remembers the maximum elapsed wait
of at least 2 ms per shared pipeline. This includes queue delay, shader
translation, blob loading and driver creation; it is not GPU execution time
or a measurement of the driver's compile alone. Budget misses still count
even when the frame has no wait budget left. Already-ready draws have no
additional timer, file operation, allocation or lock.

## Next-launch plan

At shutdown, successfully created and actually requested graphics pipelines
are ranked by their largest recorded wait, then number of late runs, current
lateness, first-use frame and key. Used predictions retain their prior cost
when preloading prevented a wait. Unused and failed predictions are not
added to a normal session's next plan. A short session with fewer than 64
used graphics pipelines and no observed misses leaves history intact.

The plan still holds at most 64 keys. No additional unbounded resident PSO
cache is introduced. The existing prediction behavior materializes and keeps
selected pipelines through first use; nonpredicted graphics pipelines retain
the existing blob-only warming and release behavior.

The bounded history is loaded once before initial queueing, closing the race
between the title's first creations and the listed-pipeline loader. Workers
take actual draw/dispatch requests first, learned jobs second, and ordinary
background jobs last. Each lane is FIFO. Promotion does not increment the
job count, duplicate construction, demote a request or restart claimed work.
It cannot preempt a compile already running or anticipate an unseen key.

History uses `orbit-late-v2.txt` beside the existing pipeline lists. Missing
v2 history can migrate the old bounded v1 key list. Reads are size-limited;
malformed, oversized, duplicate or incomplete records are rejected. Writes
use a temporary file and rename. These files are scheduling hints, never
compiled bytecode. Translation identities, blob validation and rejection
fallback are unchanged; do not delete shader caches for this update.

## Controls and scope

Select **Experiments → Pipeline learning**, play a normal session, exit
normally and launch again. The first session gathers evidence; subsequent
sessions can use it. Leave your existing timing and picture options as they
are. The option remains off by default. Disable it and restart to compare
the existing scheduler at the same settings.

The log contains `Orbit graphics preload enabled` and, on a normal save,
`Orbit graphics preload summary`. The summary reports observed late keys,
used predictions, predictions ready on first use and the largest current
graphics wait. Failed creations continue to use the existing failure paths.

R9 does not shorten pipeline wait budgets, increase draw dropping, change
once-only/compute waits, alter worker counts, add polling, or change FSR/XeSS
jitter, histories, frame-generation cadence, presentation waits or frame caps.
F9/F10 and the play-only package remain available as in R7/R8.

## Verification and remaining evidence

Model tests cover large-wait selection, successful prediction reuse, repeat
counts, saturation, deterministic ties, the 64-entry bound, legacy migration,
malformed/truncated files and interrupted publication. Scheduler tests cover
request priority, promotions, title-thread claims and concurrent producers.
The Windows build runs these alongside existing renderer, shader, streaming
and package checks, including the downloaded archive's executable.

Without game captures we cannot identify the largest actual gameplay stall
source, quantify frame-time improvement, certify a driver or prove parity
with Jaxe. Pipeline blocking is a concrete source-level target. Compare
matched routes and settings with cold and warmed runs kept separate. Record
native frame times and lows first, then test each frame generator separately.
Check startup duration and memory as well as hitches and image correctness.
