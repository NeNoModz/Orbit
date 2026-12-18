[CmdletBinding()]
param([string]$OutDirectory = (Join-Path $PSScriptRoot '..\target\orbit-menu'))
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
# Source revision is immutable; the patch is reviewed alongside the engine.
$revision = 'c594346865102f2a3d2129fb1e003a022dfa3e76'
$OutDirectory = [IO.Path]::GetFullPath($OutDirectory)
New-Item -ItemType Directory -Force $OutDirectory | Out-Null
$source = Join-Path $OutDirectory 'source'
if (Test-Path $source) { throw "Build source already exists: $source. Choose a fresh -OutDirectory." }
git clone --no-checkout https://github.com/ByBogdy/bogdy-menu.git $source
if ($LASTEXITCODE) { throw 'Menu source download failed' }
git -C $source checkout --detach $revision
if ($LASTEXITCODE) { throw 'Pinned menu revision unavailable' }
git -C $source apply --check (Join-Path $root 'mod-menu\orbit-menu.patch')
if ($LASTEXITCODE) { throw 'Orbit menu patch does not match pinned source' }
git -C $source apply (Join-Path $root 'mod-menu\orbit-menu.patch')
if ($LASTEXITCODE) { throw 'Orbit menu patch failed' }
# Release script builds MSVC C++17 and verifies ViceHook against its pinned SHA-256.
Push-Location $source
try {
    & cmd.exe /d /c 'release-bogdy.bat < nul'
    if ($LASTEXITCODE) { throw 'Orbit Menu build failed' }
} finally { Pop-Location }
$zipName = 'BogdyMenu-1.0.0-orbit.1-victory.zip'
$zip = Join-Path $source "dist\$zipName"
if (!(Test-Path $zip)) { throw "Menu ZIP missing: $zip" }
# Only the archive is bundled in engine packages. The launcher installs the plugin when enabled.
$bundle = Join-Path $OutDirectory 'bundle\mods'
New-Item -ItemType Directory -Force $bundle | Out-Null
Copy-Item -LiteralPath $zip, "$zip.sha256" -Destination $bundle
# A separate, ready-to-extract ZIP supports existing Orbit installations.
Copy-Item -LiteralPath $zip -Destination (Join-Path $OutDirectory 'Orbit-Menu-1.0.0-orbit.1.zip')
$sha = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
"$sha  Orbit-Menu-1.0.0-orbit.1.zip" | Set-Content (Join-Path $OutDirectory 'Orbit-Menu-1.0.0-orbit.1.zip.sha256') -Encoding ascii
Write-Output "MENU_BUNDLE=$(Split-Path -Parent $bundle)"
Write-Output "MENU_SHA256=$sha"
