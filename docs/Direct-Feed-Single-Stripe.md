# Direct-Feed single-stripe engine experiment

Based on `experiment/direct-feed-engine` at `2afe839`, whose engine source
matches the installed package revision `0f48336` plus the allocation-free range
iterator. This candidate changes only Direct-Feed stripe-lock bookkeeping.
It is not a default promotion and does not modify the launcher or shader keys.

A nonempty span inside one physical 64 KiB stripe takes the same hashed mutex,
performs the existing write, fences the stores and releases that mutex. The
comparison uses physical stripe numbers before modulo; equal hashed endpoints
can otherwise hide a span crossing all 256 locks. Multi-stripe writes retain
the existing bitset, ascending lock order and guard-vector path. The outer
`CARDS_OWN` read guard, clipping, ownership gaps and diagnostic counters stay in
`heapfeed.rs` unchanged. Existing fence and lock helpers are moved into a
standalone production module so tests exercise the actual code.

Tests cover half-open boundaries, stripe-table wraparound and modulo collisions,
held locks inside the callback, exact byte changes, overlapping writer
serialization, and recovery after poisoning. Tests use a shared test-only mutex
and clear poison to avoid inter-test interference. Existing range-parity tests
remain unchanged. Both test suites pass locally on optimized Linux x86-64.

An optimized Linux wrapper using the production module shows the candidate's
one-stripe store and `sfence` before unlock, without traversing its fallback's
allocator call; the same wrapper with the original implementation traverses an
allocator call. This is bounded compiler evidence, not final Windows engine
assembly analysis or an FPS measurement.

The Windows workflow repeats both production-module test suites and builds the
same release `orbit-live` engine configuration as the baseline. It packages only
`Aurora.exe`, its checksum and provenance/instructions; symbols are separate.
Back up `bin/Aurora.exe` and compare against the iterator-only engine. Keep
XeSS frame generation, pacing, scene, route and graphics settings fixed.

The runtime log must confirm a successfully mapped GPU upload heap: `written
straight from title memory` and `nothing queued, nothing copied`. The request
flag alone is insufficient. Without activation this candidate cannot improve
that path. Single-stripe hit frequency and hardware native FPS/frame pacing
remain unmeasured. No performance improvement is established by these tests.
