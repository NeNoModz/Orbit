# Aurora launcher ownership

Goal: Aurora is the program that launches the game, not a front end for jaxe's launcher script.

## Today

- `aurora/Aurora.ps1` is the window. Play saves settings, sets the environment variables and starts `jaxe.ps1 -NoGui`.
- `release/jaxe.ps1` (9,252 lines) is the real launcher. `aurora/Write-PlayLauncher.ps1` cuts the window, benchmark and tune code out of it to produce the shipped Play runtime.
- The package pins SHA256 hashes of `Aurora.ps1`, `GamePath.ps1` and `jaxe.ps1` in `Aurora.cmd`.

## Language decision

Keep the existing WPF window and select a native Rust library for the plan.
PowerShell alone minimizes short-term drift but keeps process-global inputs
and filesystem effects tangled with policy. A C# rewrite would fit WPF, but
introduces another build and packaging path for a window we do not need to
replace. Rust already builds the engine, lets Windows observations enter as
data, and can run pure tests without a desktop. This is a maintainability
choice, not a startup or FPS claim. The package still needs PowerShell while
the existing window and Play runtime are in use.

## Stages

1. Identity (this slice): the Play runtime drops the jaxe crash relay address and its override variable, the jaxe user agent and the jaxe dialog title. Package test fails if any return. No behavior change in launching.
2. Specification: inventory what the Play path does (title detection, settings and `jaxe.ini`, `Get-Launch` environment and arguments, shader cache, optional mod and runtime downloads, logs) as a test table.
3. `orbit-launch` Rust crate: settings in, launch plan (environment and arguments) out. Differential-tested against the PowerShell plan for every profile and switch.
4. Native Aurora executable runs the plan and starts the game. `jaxe.ps1` stays as fallback until a real run matches.
5. Window: keep WPF until stages 3 and 4 hold, then decide on a native window.

## Play contract and migration gates

[Play inventory](Aurora-Play-Contract.md) separates the shipped WPF profile,
the headless runtime and old GUI-only actions. Do not activate a native
process launcher until matching differential tests, filesystem comparisons
and real-run checks pass. Retain the script as fallback through that gate.

## Running the isolated planner test

From the repository root on Windows, run
`cargo test --locked --release -p orbit-launch -- --nocapture`. The Windows
test generates a temporary Play script, extracts selected statements and
functions by syntax tree and runs them with synthetic settings, displays,
controller detection and runtime setup results. Its separate PowerShell
process resets only its own experiment and game environment. It never calls
Start-Game, downloads a mod, modifies a real profile or launches a title.
Other platforms run the Rust tests but skip this PowerShell comparison.

The comparison covers Save-Profile's managed values, Set-Experiments,
Get-Launch and selected Start-Game outputs: child JAXE_* namespace, ordered
command and quoted ArgumentList tokens, game settings and Opti options.
The planner expects canonical choice labels and post-migration settings.
It does not yet implement hardware discovery, arbitrary legacy INI parsing,
summary/log rendering, cache and save effects, downloads or actual process
creation. File contents, process quoting as observed by a child, real
hardware behavior and a signed launch handoff remain separate gates.
