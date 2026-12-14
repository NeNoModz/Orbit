# Experimental Two: first XCL-inspired integration

Branch: `experimental-two`. Baseline: R1.0 Candidate 1,
`bdc3e18789b3815b0057f20f4de5dd95235b85ce`.

This independently implements a documented XCL scheduling idea inside
Aurora's existing Jaxe-derived backend. It is not a full XCL backend port,
and does not contain Austin Ayers' unavailable December 13 private build.
No game files, shader outputs or proprietary SDK materials are added.

## Design references

The public XCL snapshot frozen December 3 describes separate lanes for
large and giant background driver compiles. Its review discussions also
identify worker starvation when a gated job parks an ordinary worker.
This implementation follows that design lesson with nonblocking deferral.

- [XCL public snapshot and construction controls](https://git.gtahub.st/github/xcl-dev--xcl)
- [XCL worker deferral discussion #3306](https://git.gtahub.st/github/xcl-dev--xcl/pulls/3306)
- [XCL background concurrency discussion #2088](https://gf.openbay.app/xcl-dev/xcl/pulls/2088)

The integration is newly written Rust; it is not a line-for-line copy of
the inaccessible source file or a claim that all XCL policies are present.

## Implemented behavior

Enable **Experiments → XCL compile lanes** and relaunch. The launcher sets
`AURORA_XCL_COMPILE=1`; it sets zero when disabled. Existing saved settings
without the new key leave it off. The branch is separately built in CI.

A worker resolves the same primary stage translations used by the host
constructor, using their existing OnceLocks and disk cache. It estimates
construction size from their summed DXIL bytes: below 256 KiB unrestricted,
256 KiB to below 4 MiB in the large lane, and 4 MiB or greater in the giant
lane. Each restricted lane admits one background constructor at a time.
Generated rectangle/quad helper bytecode is outside this size estimate.

If its lane is busy, a job enters a deferred queue and releases the worker
to process another job. No condition-variable wait occurs on behalf of that
blocked job. Idle workers wait on the existing availability condition, and
lane release wakes them. Queued job accounting is unchanged by deferral.
Requested and learned jobs retain priority; eligible deferred jobs resume
before ordinary never-requested background jobs. Each deferred lane is FIFO.

A real draw/dispatch request promotes a deferred job without counting it
twice. Requests already observed when admission is decided bypass the
background limit, as do title-thread builds. RAII returns a reserved slot
on normal return or unwinding. Deferred jobs do not become failed pipelines,
and no shader work is skipped to satisfy a compile slot.

## Boundaries and tradeoffs

This first pass bounds background *construction*, not only a cold driver
compile: cached pipeline loads also go through the lane. It does not add
XCL's commit-headroom polling, wanted-compile cap, shader splitting, sparse
memory model or exact staged-corpus importer. It cannot preempt running
driver calls, anticipate unseen pipelines or cap memory used by foreground
requests. Shader translation still uses the normal workers before lane
admission. A different policy may be better after measuring actual workloads.

Serializing large background construction may reduce peak driver/compiler
pressure but may also lengthen startup or cold-cache preparation. It is not
evidence of higher gameplay FPS. Compare enabled/disabled at matching cache
warmth and graphics settings, and record startup time, process commit,
native frame-time tails, image correctness and crashes.

Frame/presentation pacing, XeSS/FSR, generation cadence, GPU queue ordering,
resource lifetimes, shader semantics, cache keys, pipeline wait/drop budgets
and worker counts are not changed. F9/F10 and the play-only package remain.

## Validation

Tests cover byte-size boundaries, separate lane capacity, blocked large
jobs alongside small/giant jobs, request promotion and admission races,
queue-count semantics, stale deferred entries and RAII release on unwind.
The existing scheduler tests remain. Launcher verification checks that the
new toggle leaves timing and reconstruction controls unchanged. Windows
CI builds the release and diagnostics configurations, tests the shader/GPU
and streaming paths, and verifies fresh and downloaded packages.

Real GPU/game performance and parity with the private 120 FPS claim remain
unverified. The goal of this branch is controlled integration of individual
XCL techniques, preserving a comparable R1.0 base on the original branch.
