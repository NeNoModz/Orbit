# Orbit Mod Menu

Essential update for an existing Orbit/Aurora installation. It uses the same complete menu as REZ,
with an Orbit wordmark and cyan/violet theme. Settings > Orbit Mod Menu saves its toggle; F2 opens it,
F11 toggles noclip flight, and Tab pins favourites. Off by default; apply changes by restarting the game.

The Command Center includes car/vehicle spawning, NPC/animal spawning and bodyguards, character changing
and wardrobe, player powers, weapons/loadouts, vehicle workshop, teleport/bookmarks, world/sandbox,
camera/scene studio, advanced model/hash spawning, search and favourites.

`aurora/Build-ModMenu.ps1` checks out Bogdy Menu 1.0.0 at immutable revision
`c594346865102f2a3d2129fb1e003a022dfa3e76`, applies `orbit-menu.patch`, builds MSVC C++17,
and verifies the upstream pinned ViceHook runtime. The source is MIT, based on Kerosene (MIT),
with notices and licences carried in the ZIP. No proprietary game files are included.

`Package-Update.ps1` creates only the updated frontend, menu helper, wrapper generator,
menu runtime/data/licences, updater and checksums. `UPDATE.ps1` checks the payload, backs up replaced
files, generates Aurora.cmd against the already installed runtime scripts, and rolls back copy failures.
It does not replace the engine, shaders, upscalers, game saves or user settings files.

The plugin is activated in `bin/mods` using Orbit's existing native loader. The old VISE/Kerosene
options remain off, preventing the old launcher from downloading another menu. `Mods` is enabled only
when the new switch is on. Off removes launcher-owned binaries, preserving personal files and menu data.
An unowned hook in that folder blocks activation with an actionable error.

The Windows workflow builds and packages the update and checks toggle behavior, ownership,
checksum failure, preservation of menu preferences and unrelated plugins, and preservation of the
existing engine, runtime scripts and user configuration. Its UI smoke test checks Mods On/Off persistence.
Native game actions and flight must still be verified in-game; no renderer changes are needed.
