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
