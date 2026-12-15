# Aurora launcher ownership

Goal: Aurora is the program that launches the game, not a front end for jaxe's launcher script.

## Today

- `aurora/Aurora.ps1` is the window. Play saves settings, sets the environment variables and starts `jaxe.ps1 -NoGui`.
- `release/jaxe.ps1` (9,252 lines) is the real launcher. `aurora/Write-PlayLauncher.ps1` cuts the window, benchmark and tune code out of it to produce the shipped Play runtime.
- The package pins SHA256 hashes of `Aurora.ps1`, `GamePath.ps1` and `jaxe.ps1` in `Aurora.cmd`.

## Language decision

PowerShell 5.1 plus WPF is the current stack. A native Rust launcher is the better long-term home: no dependency on Windows PowerShell, testable on any machine, one signed executable, and the settings-to-environment mapping becomes a typed table that can be differential-tested. It gains nothing for FPS, so it follows the renderer and must prove it launches identically. The window can stay PowerShell until the Play path is ported.

## Stages

1. Identity (this slice): the Play runtime drops the jaxe crash relay address and its override variable, the jaxe user agent and the jaxe dialog title. Package test fails if any return. No behavior change in launching.
2. Specification: inventory what the Play path does (title detection, settings and `jaxe.ini`, `Get-Launch` environment and arguments, shader cache, optional mod and runtime downloads, logs) as a test table.
3. `orbit-launch` Rust crate: settings in, launch plan (environment and arguments) out. Differential-tested against the PowerShell plan for every profile and switch.
4. Native Aurora executable runs the plan and starts the game. `jaxe.ps1` stays as fallback until a real run matches.
5. Window: keep WPF until stages 3 and 4 hold, then decide on a native window.

## Known jaxe services still in the Play path

Start-Game fetches the DirectX Agility SDK, XeSS runtime and optional extras (VISE mod menu, sixm multiplayer, Kerosene, OptiScaler, ultrawide, radio) from third-party hosts when the matching setting is on. Stage 2 lists each one with its setting so the owner can keep, mirror or remove it.
