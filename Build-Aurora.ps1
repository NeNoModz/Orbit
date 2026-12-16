# From an x64 Visual Studio developer shell with Rustup and Windows SDK.
$ErrorActionPreference='Stop'
Set-Location -LiteralPath $PSScriptRoot
Get-Command cargo,cl.exe | Out-Null
Remove-Item Env:AURORA_DETAIL,Env:AURORA_PACING,Env:JAXE_UPSCALER_BIAS -ErrorAction SilentlyContinue
$env:CARGO_TARGET_DIR=Join-Path $PSScriptRoot 'target'
New-Item -ItemType Directory -Force target | Out-Null
rustc --edition=2024 tools/launcher/export-settings.rs -O -o target/export-settings.exe
if($LASTEXITCODE){throw 'F10 catalog exporter failed'}
cmd /d /c 'target\export-settings.exe > target\F10Settings.json'
if($LASTEXITCODE){throw 'F10 catalog export failed'}
& ./tools/launcher/Test-Management.ps1
& ./aurora/Write-PlayLauncher.ps1 -Source release/jaxe.ps1 -Destination target/play-launcher-check.ps1
& .\aurora\Aurora.ps1 -Test
cargo check --locked --release -p aurora
if($LASTEXITCODE){throw 'CLI and offline audit checks failed'}
try {
    foreach($encoding in '0','1') {
        $env:AURORA_DXIL_COMPACT=$encoding
        cargo test --locked --release -p jaxe-shader --lib --features host -- --nocapture
        if($LASTEXITCODE){throw "Shader translator tests failed for compact encoding=$encoding"}
    }
} finally {
    $env:AURORA_DXIL_COMPACT='0'
}
cargo test --locked -p jaxe-shader --lib --release --features host aurora_benchmark_record_encoding -- --ignored --nocapture
if($LASTEXITCODE){throw 'Shader encoding comparison failed'}
cargo test --locked -p jaxe-shader --lib --release --features host aurora_benchmark_cached_dominators -- --ignored --nocapture
if($LASTEXITCODE){throw 'Shader optimizer comparison failed'}
cargo test --locked --release -p jaxe-pipeline --lib aurora
if($LASTEXITCODE){throw "Cache tests failed"}
cargo test --locked --release -p jaxe-gpu --lib aurora
if($LASTEXITCODE){throw 'GPU unit tests failed'}
cargo test --locked --release -p jaxe-gpu --lib pager::tests
if($LASTEXITCODE){throw 'Streaming pool tests failed'}
cargo build --locked -p aurora --release --features orbit-live
if($LASTEXITCODE){throw 'Build failed'}
$env:AURORA_TEST_SHADERS=(Resolve-Path 'target/shader-replace').Path
try {
    cargo test --locked --release -p jaxe-gpu --lib aurora_packaged_output
    if($LASTEXITCODE){throw 'Compiled output shaders failed verification'}
} finally { Remove-Item Env:AURORA_TEST_SHADERS }
& ./Package-Aurora.ps1 -Engine target/release/aurora.exe -Shaders target/shader-replace
