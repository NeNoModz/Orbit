# Descriptor address-wait experiment

Base: 0f48336e027d95849c7761e83a7c84de58e7bbca. Isolated engine-only experiment;
no scoped GPU barriers, changed shaders, SDKs, thread priorities or streaming
changes are included. Normal behavior is retained unless explicitly enabled.

The descriptor record reader validates an unchanged sequence word before and
after reading the record. After its existing 32 spins, the old path sleeps for
1 ms on every failed retry. The new path can block on that stripe's actual
sequence word and be awakened by its last completing writer. If the writer
already finished, the reader retries immediately rather than taking a sleep.

The original writer increment, release fence, release publication, record reads,
acquire fence, consistency test, stripe hash, stripe count and 128-byte alignment
are preserved. The writer notifies only after publishing. Registration precedes
WaitOnAddress's value comparison; a change before sleeping causes the comparison
to fail immediately. Reader counts use sequentially consistent atomics. Every
wake, timeout or error returns to the original consistency loop; a wake is never
permission to accept a record. The OS wait is bounded to 1 ms. Unexpected OS
errors fall back to the original sleep rather than spinning indefinitely.

Unknown Windows driver/GPU behavior is not part of this change: only CPU
waiting is affected. Thread interleaving and frame pacing can still change.
Descriptor data correctness, roads and performance require actual testing.

Official API behavior, including spurious wakes and the required recheck:
https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitonaddress
https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-wakebyaddressall

## A/B with one engine

Keep shader A, the five-worker/async settings, XeSS FG, resolution, caps and the
route fixed. Leave DRAW_FAST off. Use the existing normal launcher.

- `JAXE_DESCRIPTOR_WAIT=audit`: original 1 ms sleeps, with contention counters.
- `JAXE_DESCRIPTOR_WAIT=1`: bounded address waits and writer notifications.
- Unset or 0: original sleeps without contention counters.

The five-second log line reports mode, waits, already-ready retries, wake calls
and accumulated backoff milliseconds across ALL threads. This sum is not lost
frame time or time saved. If contention is absent or rare, no meaningful gain
is expected and repeated FPS testing is not justified. Compare equally warmed
runs, including stationary and high-speed driving. Repeat the control run to
bound noise. There is no claimed native FPS gain before those measurements.

The tests cover the explicit flag/default layout, compare-after-publication
race, actual Windows registered-waiter notification, timeout without accepting
busy data, and concurrent record validation with multiple readers. These are
CPU synchronization tests, not GPU output or game correctness certification.

To test: preserve the original executable, replace only Aurora.exe in a COPY
of the working package's bin folder, then use audit mode first. Leave all other
files untouched. Roll back with the original executable or remove the override.
