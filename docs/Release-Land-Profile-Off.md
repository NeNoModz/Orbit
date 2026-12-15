# Release LAND profiling overhead experiment

Based on single-stripe engine `1542933`, retaining its direct-feed iterator and
single-stripe changes. Compare against that engine to isolate this change;
comparison against the original `0f48336` package combines three changes.

Seven LAND timer starts, elapsed-time samples and atomic counter updates in
`list.rs` are now compiled only with `bench` or `diagnostics`. Their only reader
in `host.rs` already runs only with those features. Normal builds return zeros
from the reader to satisfy the existing compile-time conditional call site.

Resource releases, uploads dropping, worker joins, lock scopes, descriptor
releases and queue ordering retain their original sequence. No rendering,
shader keys, XeSS FG, pacing or scheduling settings change. Other profiling
counters already compile away normally and are left alone.

Sol and Astra independently reviewed the scoped diff without blockers. The
Windows workflow builds the normal release orbit-live engine, repeats the
range/stripe tests and checks both retained profiling configurations. It ships
only the normal engine, checksum and provenance; symbols are separate.

Back up bin/Aurora.exe before replacing it. Compare warmed matched routes with
identical settings and caches, alternating baseline and candidate. Use native
frame counts rather than generated-inclusive FPS; assess frame-time tails too.
Existing worker timing totals overlap and cannot be added as frame cost.
No hardware FPS improvement has been established.
