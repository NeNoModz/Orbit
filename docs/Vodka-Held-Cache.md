# Retained resource cache experiment

Base: Orbit 0f48336. Engine-only candidate. Unmerged, native FPS unmeasured.

This adapts the recent-retention cache idea from Vodka's CPU work, not its full
thin/deferred command recorder. Default remains the original eight-slot mapping.
With JAXE_HELD_CACHE=1, each host list has 64 two-way identity sets (128 slots).
A cache miss uses the original deferred mutex and copies_held Arc map. The
identity is published only after the map contains its owning Arc. Clear remains
under that mutex after recording retirement. All shader, resource, queue and
XeSS behavior is otherwise unchanged. Default mode has the same lookup policy
with eight inline entries; wide mode allocates its 128 entries separately.
The enum adds a small layout overhead; this is not byte-identical code.

Keep your known-good executable. Replace only bin/Aurora.exe from this archive.
Use your normal launcher and current shader folder. Compare unset/0 with
JAXE_HELD_CACHE=1 on the same warmed route, keeping all other settings identical.
Startup logs `retained resource cache` with `wide=true` when enabled.
To revert, remove this flag and restore the saved executable. No cache deletion.
Do not stack the full-shadow C shader test into this CPU A/B comparison.

Tests cover zero sentinel, colliding pairs, reset/reuse and ownership-model
membership across collisions and resets. A concurrent Arc ownership test checks first-hold uniqueness and retirement
release. They do not establish GPU correctness,
concurrent reset safety or native FPS. The original no-reset-during-recording
contract remains required; no new concurrency contract is introduced.

Research: pinned Vodka 0f331e0875b1fec4acfb663a098a4d4bd7bc0fdc.
https://github.com/skuza-oss/vodka/blob/0f331e0875b1fec4acfb663a098a4d4bd7bc0fdc/crates/larp-gpu/src/list/thin.rs
https://github.com/skuza-oss/vodka/blob/0f331e0875b1fec4acfb663a098a4d4bd7bc0fdc/crates/larp-gpu/src/heapfeed.rs

Sol confirmed Orbit has no equivalent live whole-list deferred recorder. A port
must adapt list ownership, memory-wait cuts, duplicate submissions, table/RTV
snapshots, thread-local binding metadata, COM retention, and XeSS tracking. It
cannot be copied as one standalone file. Streaming worker pressure needs separate
measurement on the user's 7800X3D.

Astra rejected wider upload-gap coalescing: ownership and staging capacity checks
do not prove that unannounced gap bytes can safely be recopied. No such change is
included. This candidate targets CPU lookup overhead without changing GPU work.
