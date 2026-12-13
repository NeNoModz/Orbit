# From an x64 Visual Studio developer shell with Rustup and Windows SDK.
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
Get-Command cargo,cl.exe | Out-Null
Remove-Item Env:AURORA_DETAIL,Env:AURORA_PACING,Env:JAXE_UPSCALER_BIAS -ErrorAction SilentlyContinue
$env:CARGO_TARGET_DIR=Join-Path $PSScriptRoot 'target'
& .\aurora\Aurora.ps1 -Test
cargo test --locked -p jaxe-pipeline --lib aurora
if($LASTEXITCODE){throw "Cache tests failed"}
cargo test --locked -p jaxe-gpu --lib aurora
if($LASTEXITCODE){throw 'GPU unit tests failed'}
cargo build --locked -p jaxe --release
if($LASTEXITCODE){throw 'Build failed'}
$out=Join-Path $PSScriptRoot ('Aurora-overlay-'+(Get-Date -Format yyyyMMdd-HHmmss))
New-Item -ItemType Directory -Path $out | Out-Null
$bin=New-Item -ItemType Directory -Path (Join-Path $out 'bin')
Copy-Item target/release/jaxe.exe $bin.FullName
Copy-Item target/shader-replace $bin.FullName -Recurse
Copy-Item aurora/Aurora.cmd,aurora/Aurora.ps1,release/jaxe.ps1,LICENSE,AURORA.md $out
Write-Host "Overlay ready in $out"
