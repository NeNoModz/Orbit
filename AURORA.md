# Aurora 0.3 • Windows 11 source experiment

Modified 2026-12-13 from [Jaxe](https://git.gtahub.st/MrEikka/jaxe) main archive
SHA256 10ba5b2c8dd95f0384d162a5a9305d9e13f6c5c61746b8c7d17a761f59ea25e8.
GPL-3.0-or-later. Retain upstream notices and third-party terms.
Original README describes upstream releases. This source package omits release/optiscaler
and provides no runtime bundle or game. Use a separate, trusted, working Jaxe installation.
No performance or image quality improvement has been verified on a GPU.

## Build on Windows

Install x64 Visual Studio C++ build tools and Windows SDK with DXC supporting shader model 6.6.
Install rustup with the x64 MSVC host. In Developer PowerShell for x64, from this root run
`./Build-Aurora.ps1`. The pinned Rust toolchain and locked dependencies require network access.
The script runs the Aurora GPU unit tests and builds a release overlay. It stops on errors.
Copy the contents of Aurora-overlay-* into a **duplicate** working Jaxe folder of the matching version,
merging bin folders. Keep your original install, caches and saves backed up. The duplicate
may still share saves with the original. Run Jaxe setup once before using Aurora.cmd.
Keep the duplicate on this version during comparisons. Upstream updates can replace the binary.

## Run

Aurora.cmd opens the custom launcher. Apply saves a dated jaxe.ini backup and hands off to
jaxe.ps1 -NoGui. The custom UI exits. Upstream launcher behavior, including any downloads,
settings synchronization and save management, still applies. To restore, close both programs
and copy the backup over jaxe.ini. Check the in-game settings after launching.
The 1080p benchmark uses an independent preset and disables both experiments.

Default baseline is 4K FSR 3.1 Quality (nominal 2560 x 1440), Series X, 30 cap, Smooth compile,
no frame generation. Other detail overrides persist. Verify actual display mode and VRR in Windows.
At fixed 188 Hz a 30 fps cadence is uneven. Try 120 Hz if supported when VRR is unavailable.
A 60 cap needs game-speed verification. Test XeSS and FSR frame generation separately.

## Two independent switches

* Experimental pacing sets AURORA_PACING=1. In crates/jaxe-gpu/src/frame.rs and frame/aurora.rs,
  full frame-origin waits use absolute deadlines. The last 250 microseconds may spin on one CPU
  thread. An oversleep greater than 1/32 interval or 500 microseconds, whichever is less,
  resets the phase. This can trade throughput and power for more even intervals. Short polls
  retain upstream behavior. Shader, I/O and GPU stalls are outside this mechanism.
* Experimental detail sets AURORA_DETAIL=1. In crates/jaxe-gpu/src/sampler.rs selected regular
  anisotropic trilinear samplers can use up to half a mip of negative secondary bias.
  Upstream forced JAXE_UPSCALER_BIAS takes priority. Check texture shimmer, specular gloss
  and VRAM pressure. This option may increase cost. Stock Jaxe ignores both switches.

## How to decide

Compare stock, both off, each switch alone, then both on. Repeat against each reference
using matched game version, save, weather, camera path, driver, resolution and cap.
Separate cold shader-cache runs from warmed runs. Capture at least three 90-second passes
per condition in busy traffic and at night with frame generation disabled.
Use Compare captures with PresentMon CSVs containing MsBetweenPresents for one process
and swap chain per file. Exclude loading and menus consistently. Record loading tests separately.
The tool measures application presents. Confirm displayed intervals and dropped frames separately.
Compare medians and worst runs. Require at least the baseline FPS within repeat variation,
no regression in p99/p99.9 or hitches per minute, and inspect every interval above 50 ms.
Do not count a capped tie as faster. Check input latency and real-time game speed separately.
Compare matched 4K lossless stills and clips blind, especially road markings, foliage,
fences, faces, rainy reflections and HUD edges. Reject a setting if it wins stills but shimmers
in motion. Leave experiments off unless they pass on the target PC.

## 0.3 build options and cache change

On Windows 11 install Visual Studio 2022 Build Tools with Desktop development with C++,
MSVC v143 x64/x86 and a recent Windows 11 SDK, plus Rustup (x64 MSVC).
Extract to a short local path and run Build-Aurora.cmd. The wrapper finds Visual Studio
using vswhere and opens the x64 developer environment. No game is needed to compile.
Alternatively, the included .github/workflows/windows.yml is manually triggered through
Actions on a private repository with these sources at its root. Hosted runner minutes may cost money.
The resulting overlay still requires the matching Jaxe runtime. Keep the build tree separate.

Changes on 2026-12-13 in jaxe-pipeline/src/cache.rs and jaxe-gpu/src/shader_cache.rs
reuse the freshly encoded shader bytes after successful disk publication. The original
cache path API, key and encoding remain compatible. Hits still use file reads. This saves
one reopen and read per successful conversion. It does not avoid compilation on a miss.
