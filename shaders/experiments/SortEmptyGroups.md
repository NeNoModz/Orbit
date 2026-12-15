# CS_SortRayTiles: empty-group early-out

Risk: medium. This experiment only changes replacement `a1bf269d5b19f025.compute`. The normal build leaves `ORBIT_SORT_SKIP_EMPTY` undefined. Variant B puts its new vote barrier outside all branches in every group, including group 0. Only groups 1–31 can return after that barrier, and only when the now-immutable shared vote proves every lane's original list range empty. No cross-group ordering is assumed. The fallback still runs all original barriers, plus the new unconditional barrier, and uses the original per-lane loads. The optimized path omits descriptor and constant reads only where none can affect a store. DXC validation does not prove hardware behavior: first run with a correctness fixture or short diagnostic capture and stop immediately on any validation, device-removal, or timeout error.

## A/B and rollback

Build A normally. Copy its entire compiled replacement folder into a fresh B folder (including all sidecars), then from the repo root in the Windows SDK shell compile just this container into the B copy:

```powershell
dxc -nologo -T cs_6_6 -E main -HV 2021 -O3 -Qstrip_reflect -D ORBIT_SORT_SKIP_EMPTY=1 shaders/replace/a1bf269d5b19f025.compute.hlsl -Fo "$B\a1bf269d5b19f025.compute.dxil"
```

Set `JAXE_SHADER_REPLACE` to A or B before launching each fresh process. Confirm the `shader replaced` line for the exact native hash shows the expected path and different DXIL digests, with no refusal and an unchanged binding interface. Verify all other replacement files match. The translator cache holds output before replacement, and the pipeline blob key hashes the actual stage bytecode plus root signature, so B splits only the PSO entries that consume that changed bytecode. Roll back by pointing back to A or removing the folder override if A is the default; no cache deletion is needed.

The copied B folder is not rebuilt by Cargo and can silently serve stale shader bytecode. Recreate it from the current A build and repeat the DXC command after any source, compiler, sidecar, or build change, including this barrier fix. Record `Get-FileHash` for the HLSL and both compiled sort files alongside the captured `shader replaced` lines.

Run `python3 shaders/experiments/test_sort_empty.py` for the uint arithmetic edge cases. On the same scene, camera path and graphics/FG/upscaler settings, capture warmed A/B/A runs. Match by native shader marker and the sort dispatch, not the RGP ordinal. Compare per-dispatch timings and LDS allocation, uninstrumented frametime tails, and any downstream scattering differences. Inspect A/B UAV contents for the empty groups: they must remain untouched. For group 0, use bitwise output comparison on a unique-key fixture and allow only the baseline's already-unspecified ordering of tied keys on other fixtures; require identical key multiplicities and untouched destination channels. Also exercise group offsets and count regimes above the guarded limit in a fixture; do not test pathological counts with unallocated buffers in the game. Reject on output/range drift, validation or TDR errors, pacing regression, or no repeatable gain.
