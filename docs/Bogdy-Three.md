# Three bounded Bogdy-inspired experiments

Engine-only candidate based on held-cache 375d401 (base 0f48336).
The deferred-driver candidate 9d115e74 is excluded: the operator reported much
worse FPS with its switch both off and on. Restore held-cache while testing.
No native FPS gain or Radeon gameplay correctness is established by the build/tests.
Full deferred title translation is saved for later; it is not implemented here.

## Install and compare

Back up bin/Aurora.exe, replace only that executable and use the normal launcher.
Keep the same shaders/replacements, F10 picture settings, XeSS frame generation,
workers, affinity and priority. Do not delete shader caches. Keep JAXE_HELD_CACHE=1.
Deferred-driver and scalar deferred-state changes are absent from this build.
Remove JAXE_DEFER_DRIVER and JAXE_DEFER_STATE from Extra.
Preserve any other Extra entries in your launcher.

Each experiment defaults OFF and is independent:

| Launcher Extra | Meaning |
| --- | --- |
| JAXE_STRIDE_MIRROR=1 | Skip identical GPU-mapped stride writes using a CPU mirror |
| JAXE_INTEGER_CASTS=1 | Compose exact integer extension/truncation chains |
| JAXE_STORAGE_WAKE_FILTER=1 | Omit storage completion notifications when no thread waits |

Baseline: all three =0. Restart between runs. Enable only one at a time on the
same warmed driving route, then compare the combination if each individual run
looks correct. Check native FPS, hitches, roads and shadows. Save each run log.
Restoring the backed-up executable and previous Extra settings rolls back.

The integer pass changes translation identity and may prepare shaders/pipelines
again. The first run after changing it is not a fair timing comparison. It affects
translated shaders, not fixed replacement DXIL already supplied on disk. Other two
switches do not alter shader translation policy. Do not force numeric optimization
masks from Bogdy: their bit assignments differ from Orbit's.

## Scope and provenance

Reviewed ByBogdy/victory-bogdy v2.4.0, commit
c04aca807b4d06e7c4804273bcea3725d55d1eba (GPL-3.0), from
https://git.gtahub.st/ByBogdy/victory-bogdy. Authorship/notices remain with that
project and its credited upstream authors; Orbit's existing notices remain.

- Descriptor idea: crates/bogdy-gpu/src/renderopt.rs Mirror. This adaptation only
  mirrors stride words under Orbit's existing slot-record lock. The mirror starts
  with the table's zero initialization, writes GPU memory before publishing its
  new cached value and is owned by that mapping. Membership, changed sets, free
  handling, descriptor ABI and locking stay on their original paths.
- Integer rules: crates/bogdy-shader/src/emit/bitcode/opt.rs cast-chain composition.
  No fast floating-point math, widened buffer reads, wave changes, loop rewrites
  or general range inference. zext(sext(x)) retains its intermediate sign bits.
  Tagged heap-index values stay distinct for AMD driver compatibility. The
  independent switch participates in shader_opt and hence the shader cache key.
- Storage idea: crates/bogdy-hle/src/modules/dstorage.rs finished waiter tracking.
  Every completion wait registers under the existing scheduler mutex, then the
  Condvar atomically unlocks it. Unregistration follows reacquisition, including
  poison recovery. Notifications inspect the count while holding that same mutex.
  Both full-queue and close waits use this wrapper. Predicate loops, work wakeups,
  queue/request priority, staging, workers, publication and decode behavior remain.

Not included: Bogdy's full thin-title recorder, queue-release rewrite, scheduling
boosts, streaming budget changes, forced Wave32, picture defaults or RT changes.

## Validation

CI runs the actual stride/completion helpers, integer-cast semantic/regression
cases and existing optimizer suite, held-cache ownership tests, normal/diagnostic/profiling compilation and a release build. Shader tests
exhaust all 8/16-bit input patterns plus 32-bit sign boundaries, preserve the
non-composable sign/zero-extension case and tagged AMD heap-index identities.
These checks do not establish performance, full-game output or Radeon behavior.
