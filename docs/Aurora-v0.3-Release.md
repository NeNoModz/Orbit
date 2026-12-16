DRAFT — v0.3.0 is not packaged or published. Renderer parity and validation are in progress.

Aurora v0.3.0 packages the complete v0.25.0-pre.2 engine and assets with the updated Aurora launcher and F10 integration, based on secondary-main cfea00a.

- Save backup and restore/import from directories, with automatic preservation of current saves.
- Storage measurement and reversible shader-cache reset.
- Side-by-side version installation with SHA-256 checks, installed-version launch and rollback.
- Hardware information, recent logged performance summaries and local CSV export.
- Shared F10 settings catalog generated from the engine's actual definitions.
- Categorized F10 pages, mouse navigation and additional supported startup settings.
- Launcher profile export/import, existing component/mod tools and phone-streaming setup links.

Existing pre2 renderer, XeSS/FSR behavior and first-run defaults are retained. The rejected deferred-driver experiment is excluded. New renderer ports remain opt-in and are not performance-validated.

This release does not claim full Bogdy renderer parity. Backend-dependent gaps are documented in docs-F10-compatibility.md inside the package. No new native-FPS improvement is claimed. Windows automated validation is required before publication; Radeon gameplay and mouse navigation still need hardware testing, so this is published as a prerelease.

Extract into a new directory and open Aurora.cmd. Preserve your old installation and saves. Do not merge another project's executables, shader caches or provider DLLs into this package. SHA-256 and exact source revision are included.
