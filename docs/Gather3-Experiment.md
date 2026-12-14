# Gather_Classified_3 descriptor lifetime experiment

`ORBIT_GATHER3_SINK_HANDLES=1` enables an Orbit-owned translation experiment for native shader `915ed81ea580a276` (`Gather_Classified_3`) only. It is off when unset or set to any other value. No launcher option, replacement shader, or change to synchronization, feature choices, or present/pacing behavior is part of this experiment.

On a build with both experiments, leave `ORBIT_GATHER3_SINK_INTEGER` unset for this A/B. For a separate combined test, restart for each of the four flag combinations (neither, handles only, integers only, both). Each combination has its own rule digest for this shader within the build. Do not assume the combined benefit is additive. See [integer live-range experiment](Gather3-Integer-Live-Range-Experiment.md).

## What changes

After normal translation/cleanup, move an existing pair of `createHandleFromBinding` and `annotateHandle` calls to just before the first annotation consumer when both definitions are in one block and all of the annotation's consumers are in a single different block. The binding, index, uniformity (`false` for the non-uniform operand) and resource properties are constant, the raw handle feeds only that annotation, and both calls have the emitter's `ReadNone` attribute. No resource reads, stores, atomics, arithmetic, branches, phis, or barriers move or change. The case excludes heap/dynamic/non-uniform descriptors, phi/edge uses, and results shared across several blocks. The existing calls are moved, not duplicated in the IR; moving them into a loop can still increase dynamic setup, or the driver can undo the scheduling. The opt-in changes the translation-cache rule only for this native hash. A diagnostics build reports `Orbit Gather_Classified_3: moved N fixed handle pairs` when it translates a cold entry.

The intent is to shorten handle lifetime across loop edges without changing the value on any executing lane. The exact title shader container and GPU capture were not available in the development worktree. Matching pairs, final ISA changes, bit-exact GPU readbacks and speedups must therefore be verified on the target hardware, not assumed from the transform or its unit tests. The supplied 19.596 ms RGP frame is CPU bound: report GPU-event savings separately, with no native FPS claim unless a separate run shows the shortened GPU work was on the frame's critical path.

## Windows GPU A/B

1. Use the same experiment-enabled build and driver for both conditions, with the same save, stationary camera/light, then a repeatable driving section. Keep output resolution, HDR, upscaler/sharpening, frame generation, cap, pacing and all other settings unchanged. Ensure no external replacement for `915ed81ea580a276` is installed. Use the corresponding [GPU capture build and RGP workflow](One-Click-GPU-Capture.md) for both conditions. Open Radeon Developer Panel before launching and fully exit the game between conditions; the flag is latched for the process.
2. For A (baseline) and B (experiment), launch from PowerShell in the matching Aurora capture folder. Use separate private dump directories; `JAXE_SHADER_SAVE` writes title containers and is only for the diagnostic runs. Keep these files out of Git. Use separate, equally warmed runs without shader dumping for timing.

   ```powershell
   # A: baseline
   Remove-Item Env:ORBIT_GATHER3_SINK_HANDLES -ErrorAction SilentlyContinue
   $env:JAXE_SHADER_SAVE = Join-Path $PWD 'gather3-dump-A'
   .\RGP-Capture.cmd

   # B: experiment, only after A has exited
   $env:ORBIT_GATHER3_SINK_HANDLES = '1'
   $env:JAXE_SHADER_SAVE = Join-Path $PWD 'gather3-dump-B'
   .\RGP-Capture.cmd

   # Clear overrides after the diagnostic runs
   Remove-Item Env:JAXE_SHADER_SAVE,Env:ORBIT_GATHER3_SINK_HANDLES -ErrorAction SilentlyContinue
   ```

3. Check the two `915ed81ea580a276.*.cdxil` digests match and the corresponding translated `.dxil` digests differ (`Get-FileHash`); the latter is **pre-replacement**, so also verify no replacement was active. Equal DXIL means no effective IR experiment for this shader and is a stop condition. Verify both PSOs create and run. Retain the `.rgp` files and launcher logs. In A, the known baseline candidate is event 1416 / API PSO `8B41DB10DE70364E` / API CS shader `97A2CE3392E766F513589B3284D358A7` (Wave32, 144 VGPR, 100 SGPR, about 1.052 ms). Join B using `915ed81ea580a276`'s matching marker/native association and matching pass position, queue, indirect work, group size, wave count and inputs. Do not assume the RGP event number or PSO/shader hashes survive recompilation. If the marker encloses indirect helpers, check the selected compute PSO and not just the ancestor label.
4. Remove the dump variable and collect at least five interleaved, equally warmed A/B pairs per measured scene. Log per-event RGP work duration, allocated and used VGPR/SGPR, Wave mode, theoretical occupancy/limiter, measured waves in flight, scratch and LDS, overlapping work/barriers, plus native frame time and present pacing from separate normal uninstrumented Play runs. Collect driver ISA/instruction timings if possible to test whether liveness or extra setup explains any change. Refer to [AMD's RGP Events guide](https://gpuopen.com/manuals/rgp_manual/events_windows/) for the selected shader and wavefront views.

## Pass or fail

- **Correctness gate:** matching defined UAV outputs (including the indirect argument/bound records) byte-for-byte for identical captured inputs; validate a matched D3D12 capture/replay and compare resource bytes, not compressed screenshots. Cover stopped/driving, day/night and interiors with no artifacts, device faults or hangs, and no change to XeSS/FSR/frame generation, HDR or pacing. If exact GPU readbacks are unavailable, leave the experiment off and describe a visual-only check as incomplete.
- **Performance gate:** same Wave32 mode and workload with no new scratch/LDS and no repeatable native frame-time or pacing regression. Require median paired event improvement of at least `max(0.05 ms, 5% of baseline, measured A/A repeat noise)` with at least four of five pairs improving in the claimed scene. Report used/allocated registers, theoretical and achieved occupancy, and whether the event is exposed on the native critical path. Claim a register-pressure mechanism only if the ISA/allocated VGPRs or achieved occupancy support it; an occupancy number alone is not a win. Otherwise keep the switch off, including no-op, noisy, slower, unverified-output, or unjoined cases.
