# From the x64 Visual Studio developer shell, run from any directory.
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$out = Join-Path $root 'target/clarity-test'
New-Item -ItemType Directory -Path $out -Force | Out-Null
$dxc = $env:DXC
if (!$dxc) {
    $kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits/10/bin'
    $dxc = Get-ChildItem -Path $kits -Directory | ForEach-Object {
        Join-Path $_.FullName 'x64/dxc.exe'
    } | Where-Object { Test-Path -LiteralPath $_ } | Sort-Object | Select-Object -Last 1
}
if (!$dxc) { $dxc = (Get-Command dxc -ErrorAction Stop).Source }
$source = Join-Path $root 'shaders/aurora/xess_clarity.hlsl'
foreach ($variant in 'natural','directional-reference','directional-shared') {
    $defines = @()
    if ($variant -ne 'natural') { $defines += @('-D','AURORA_DIRECTIONAL=1') }
    if ($variant -eq 'directional-shared') { $defines += @('-D','AURORA_SHARED_SAMPLES=1') }
    & $dxc -nologo -T cs_6_0 -E main -HV 2021 -O3 -WX -Qstrip_reflect @defines $source -Fo (Join-Path $out "$variant.dxil")
    if ($LASTEXITCODE) { throw "Shader compile failed for $variant" }
}
# No assertion disabling. Test checks throw and return a failing process code.
$exe = Join-Path $out 'test-clarity.exe'
& cl.exe /nologo /EHsc /std:c++17 /O2 /W4 (Join-Path $PSScriptRoot 'test_clarity.cpp') "/Fo$(Join-Path $out 'test_clarity.obj')" "/Fe$exe" /link d3d12.lib dxgi.lib
if ($LASTEXITCODE) { throw 'WARP fixture compilation failed' }
& $exe (Join-Path $out 'natural.dxil') (Join-Path $out 'directional-reference.dxil') (Join-Path $out 'directional-shared.dxil')
if ($LASTEXITCODE) { throw 'Compiled clarity shader comparison failed' }
