# Orbit

**Heavily optimized and modified fork of Jaxe. AMD tested, NVIDIA untested.**

Orbit hosts Aurora, an experimental open source Windows x64 launcher and renderer fork of [Jaxe](https://git.gtahub.st/MrEikka/jaxe). It is licensed GPL-3.0-or-later and keeps upstream attribution.

[Download Aurora v0.25 for Windows x64](https://github.com/NeNoModz/Orbit/releases/download/v0.25.0-pre.2/Aurora-v0.25-Windows-x64.zip) | [Release notes](https://github.com/NeNoModz/Orbit/releases/tag/v0.25.0-pre.2)

SHA-256: `7589bda5eceef67ddbb758946e7fa5671b9ab2d536000a9aae9d01a351bc3314`

## Status

This is a pre-release. Testing so far covers one AMD system (Ryzen 7 7800X3D, RX 7800 XT). NVIDIA and Intel GPUs are untested. Performance and image quality are not verified beyond that system, and no gains are promised.

## Features

- Aurora launcher with a settings menu, a consent-gated Components page for optional SDKs and runtimes, and saved preferences.
- Optional Orbit renderer route, with pipeline learning, XCL compile lanes, compact shader encoding, render target scratch reuse, idle VRAM release and render pool sharing.
- XeSS and FSR upscaling, and XeSS and FSR frame generation.
- In-game F9 performance panel and F10 settings menu.

Recommended defaults on first run: Series X, Balanced, XeSS upscaling, XeSS 2x frame generation, and the Orbit renderer options above. Settings you have already saved are kept.

## Install

1. Extract the full ZIP into a new folder.
2. Open `Aurora.cmd`.
3. Install the XeSS runtime from the Components page, or switch to FSR.

No game files are included. See [START.txt](START.txt) before launching.

## Documentation

- [Aurora launcher](docs/Aurora-Launcher.md) and [play contract](docs/Aurora-Play-Contract.md)
- [Orbit renderer](docs/Orbit-Renderer.md) and [renderer review](RENDERER.md)
- [A/B test procedure](docs/CPU-Batch-AB.md) and [experiment test plan](docs/Experiment-Test-Plan.md)
- [Build instructions](AURORA.md) and [upstream notes](UPSTREAM.md)

## Building

The [Windows workflow](https://github.com/NeNoModz/Orbit/actions/workflows/windows.yml) tests and builds the package.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE) and the third-party notices in the source tree.
