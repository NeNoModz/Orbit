# One-click driving GPU capture

Additive patch for Experimental Two. Extract into the existing Aurora folder
containing Aurora.cmd, aurora-settings.json, jaxe.ini and bin. Select your
normal settings in Aurora and use Play once first. Close the game.

Double-click GPU-Capture.cmd. It restores your saved Aurora preferences and
launches the separate GPU timing executable with the same profile. Once in
the world, press F7 while stopped, wait at least 20 seconds, then F8 while
driving the affected route for at least 30 seconds. Stop and press F7 again.
Exit normally. Explorer selects a ZIP under captures: upload that ZIP.
These keys only label UTC intervals; they do not control the car or settings.

The ZIP contains only new run/settings logs, a marker CSV and capture metadata.
It does not upload anything automatically. Normal Play remains unchanged.
Use a quiet same-scene comparison and warmed shaders. Keep XeSS/FSR, frame
generation, the cap and experiments matched; no benchmark preset is applied.

The separate bench-feature build enables existing JAXE_CARD_TIMES queue
timestamps. Results are read when flights retire; no per-command GPU wait
is enabled. Capturing has overhead and may reduce FPS. Per-queue intervals
can overlap, include adjacent barriers/copies and reflect contention. Missing
marks are counted; this is not instruction-level RGP analysis or exact isolated
shader execution time. It helps locate costly passes, shader groups and queue
gaps for the driving slowdown. No extra pacing/CPU-profile switch is enabled.
## Native shader hashes in Radeon GPU Profiler

The updated capture patch also includes **RGP-Capture.cmd**. This mode uses the
same saved Play settings, requests `AURORA_RGP_MARKERS=1`, and disables the
separate `JAXE_CARD_TIMES` sampler. Start Radeon Developer Panel and connect
locally **before** running it. Load the save, then use the panel's capture
hotkey (normally Ctrl+Alt+C). Exit normally afterwards.

In RGP, enable grouping by user events. Marker scopes such as
`dispatch [compute 0123456789abcdef]` identify Orbit's native container hash;
graphics scopes name their vertex/mesh and pixel shaders. An indirect scope
can contain several generated host commands: it identifies the title pipeline,
not every internal helper. Runtime shader replacements keep the native source
identity, so the hash does not by itself establish that original code ran.

The capture log reports either `Orbit RGP shader markers active` or
`Orbit RGP shader markers unavailable`. Availability requires the AMD driver
extension on the selected device. A capture must still confirm that scopes are
visible and bracket the intended events. Normal Play compiles this path out;
in the separate bench executable it is off unless the variable is exactly `1`.
No PIX installation, AGS DLL, or preview Agility SDK is added.

RGP `.rgp` files remain in Radeon Developer Panel's output folder. The wrapper's
ZIP contains logs and phase markers, not those RGP files. Send both after the
verification run. This mode adds profiling overhead and is not an FPS benchmark.

Implementation reference: AMD RGP 2.7.1's `samples/AmdDxExt/AmdPix3.h` uses
`AmdExtD3DCreateInterface` from the already-loaded `amdxc64.dll`, the extension
factory, and `IAmdExtD3DDevice1::PushMarker/PopMarker`. Orbit's small C++ bridge
uses those public interface IDs and vtable slots, with per-thread COM ownership
and a retained module reference. It does not load an arbitrary driver DLL.
See [AMD's marker documentation](https://gpuopen.com/manuals/rgp_manual/user_debug_markers/).
