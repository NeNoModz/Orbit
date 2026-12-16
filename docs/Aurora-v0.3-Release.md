DRAFT — Aurora v0.3.0 is not published. Renderer parity, package validation and hardware testing are still in progress.

The candidate is based on secondary-main cfea00a and includes the full v0.25.0-pre.2 engine/assets. Existing rendering and first-run choices remain the defaults. The rejected deferred-driver experiment is excluded.

Launcher and F10 changes:

- Save backup/restore/import with automatic preservation of current saves.
- Storage measurement, reversible shader-cache reset, side-by-side version installation and SHA-256 validation.
- Hardware information, logged performance summaries, local CSV export and profile import/export.
- Shared F10 catalog generated from engine definitions; persistent category sidebar, mouse navigation and optional Advanced-page visibility.
- Additional startup controls for VSync, AF, sharpening algorithm, population/FOV/draw distance, controller effects and performance-panel size.
- Live VRAM budget/target and kept-mip ceiling readouts.

Optional rendering paths:

- Explicit reduced-quality FPS and title RT presets. Effective quality values are applied at runtime rather than saved as user choices; individual explicit fields and Advanced overrides retain precedence.
- Aim/speed vignette suppression on the exact verified title build, plus heat-haze removal for specifically recognized shader shapes, with distinct cache rules and unchanged replacement precedence.
- Independent FSR HUDless-input control and bounded four-slot capture loans through GPU completion.
- NVIDIA-specific CVV, Ray Reconstruction, neural rendering and partial Frame Warp integrations. Hardware, SDK, model-signature and capability requirements still apply; these are not Radeon equivalents.

Incomplete work includes coordinated dark-edge variants, full Frame Warp FG/scaled/HDR/embedded-HUD paths, live draw-distance switching, richer phone setup, and the remaining compatibility gaps listed in docs-F10-compatibility.md. No full Bogdy parity or native-FPS gain is claimed.

Windows compilation and focused tests have passed on earlier checkpoints. The exact final source must pass full package, launcher-smoke and extraction validation; Radeon gameplay and physical-controller checks remain necessary before treating any optional port as validated.

Installation plan for a validated preview: extract into a new directory, open Aurora.cmd, and retain the old installation and saves. No game files are included. Exact source revision, SHA-256 and third-party notices accompany the package.
