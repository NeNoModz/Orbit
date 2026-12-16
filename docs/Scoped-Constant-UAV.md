# Constant-copy UAV barrier scope experiment

**HOLD: do not enable scoped mode for gameplay.** Allocation provenance alone
does not prove the source copy-state/access contract. Independent review found
that the unchanged baseline does not show an explicit source COPY_SOURCE
transition at this call. Before a scoped-path runtime test, resolve promotion,
decay and unrelated UAV dependencies in the complete barrier model. Audit mode
retains the original GPU barriers; compilation and the policy tests do not
resolve this gap. This branch is not the descriptor address-wait experiment.

Base: `0f48336e027d95849c7761e83a7c84de58e7bbca`. This changes engine barrier
scope, not shader code, graphics settings, XeSS/FG, streaming or command count.
It is isolated from all earlier iterator, stripe, LAND, counter and shader
experiments. The default flag is off.

`HostList::card_constants_at` records a global UAV barrier before every GPU copy
of constants into the list's aligned buffer. The opt-in path makes this one
barrier refer to the exact source resource only when allocation provenance is
explicitly `CommittedMirror`. It preserves every copy, source/destination byte
range, destination transition, card-read record, fence and resource lifetime.
No barrier is removed. There is no claimed reduction in GPU execution time yet.

Microsoft's UAV barrier documentation distinguishes a resource-specific barrier
from a null-resource barrier covering any UAV access:
https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ns-d3d12-d3d12_resource_uav_barrier

## Eligibility argument and limits

- The default provenance in `Shadow::new` is Unknown. No inference is made from
  a title pointer, heap slot, GPU virtual address, or the `owned()` query (which
  deliberately excludes fed and uploaded copies and is insufficient here).
- Only `shadow::mirrored` establishes CommittedMirror after choosing either
  `Host::shared_buffer` or `card_for` -> `Host::uav_buffer`. Both creation paths
  use CreateCommittedResource and ALLOW_UNORDERED_ACCESS.
- This mirror has no `lines` heap and cannot create `on_element` placed-resource
  grids. Its exact resource is used for its descriptor accesses and copies.
- Owned/alias-pool, fed, taken, object, piece and loose-window constructors stay
  Unknown. Their barriers remain global even when the experiment is on.
- The barrier borrows the live source resource exactly like the existing
  transition helper; it neither AddRefs a leaked clone nor releases the pointer.
- Resource-specific ordering preserves dependencies on that source; it stops
  forcing unrelated resources through this particular global ordering point.
  This allocation argument is not proof that the translated title has no missing
  synchronization elsewhere. Driver validation and matched GPU-output tests are
  still required. Retaining one global barrier per copied resource does not
  imply a particular AMD driver implements it more cheaply.

The first test should use audit mode. It retains global barriers and measures
how often this path is eligible. If eligibility is zero or rare, this is not a
useful next performance candidate for that workload; do not ask for repeated
FPS runs of an ineffective path.

## Same-engine A/B

Use the replacement Aurora.exe with the rest of the working package retained.
Keep shader A, five-worker scheduling, resolution, XeSS/FG, caps and the route
unchanged. Leave DRAW_FAST off. Do not clear caches or replace SDK DLLs.

- Original GPU calls, with coverage counters: `JAXE_CONSTANT_UAV_SCOPE=audit`.
- Scoped eligible barriers, same counters: `JAXE_CONSTANT_UAV_SCOPE=1`.
- Original GPU calls without counters: unset the variable or set it to 0.

The existing five-second reporter prints `constant-copy UAV scope`, mode,
copies, eligible, scoped and copied bytes. Audit mode must report scoped 0.
Scoped mode must report scoped equal to eligible over a settled reporting window;
individual atomics can straddle a reporting boundary while recording runs.
Those counts are applications of this copy barrier, not saved milliseconds.

Before any adoption, test matched stationary and driving inputs and compare
output/resource bytes where possible, shadows, road streaming, stability,
GPU validation, per-event work/barrier durations and native frame times. No
thread priority, wait polling, async setting or shader option is changed by
this engine. Remove only this override or restore the previous executable to
roll back. No native FPS or GPU correctness claim is supported by unit tests
or a successful Windows build.
