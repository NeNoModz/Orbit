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
& ./Package-Aurora.ps1 -Engine target/release/jaxe.exe -Shaders target/shader-replace
