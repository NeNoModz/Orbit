param([Parameter(Mandatory)][string]$Engine,[Parameter(Mandatory)][string]$Shaders)
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12
$out=Join-Path $PSScriptRoot 'target/Aurora'
$bin=Join-Path $out bin
$fsr=Join-Path $bin fsr
$notice=Join-Path $out licenses
if(Test-Path $out){throw 'Move the previous target/Aurora package before rebuilding.'}
New-Item -Type Directory -Path $fsr,$notice -Force | Out-Null
Copy-Item aurora/Descriptor-Baseline.cmd,aurora/Descriptor-Candidate.cmd $out
Copy-Item $Engine "$bin/Aurora.exe"
Copy-Item $Shaders "$bin/shader-replace" -Recurse
Copy-Item aurora/aurora-sky.png,aurora/Aurora.ps1,release/GamePath.ps1,LICENSE,AURORA.md,UPSTREAM.md,bindings.ini,START.txt $out
Copy-Item aurora/Components.ps1,aurora/Library.ps1,aurora/Management.ps1 $out
Copy-Item target/F10Settings.json $out
Copy-Item docs/Aurora-v0.3-F10-Gaps.md "$out/docs-F10-compatibility.md"
& ./aurora/Write-PlayLauncher.ps1 -Source release/jaxe.ps1 -Destination "$out/jaxe.ps1"
New-Item -ItemType Directory -Path "$out/docs" | Out-Null
Copy-Item docs/Aurora-0.14-Preview.png "$out/docs/"
Copy-Item docs/R8-Shaders.md "$out/docs/"
Copy-Item docs/R9-Pipeline-Preload.md "$out/docs/"
Copy-Item docs/R1.0-Backend.md "$out/docs/"
Copy-Item docs/Experimental-Two-XCL.md "$out/docs/"
Copy-Item docs/XCL-Wave-Comparison.md "$out/docs/"
Copy-Item docs/Compact-DXIL-Encoding.md "$out/docs/"
Copy-Item docs/Paired-Wave64-Audit.md "$out/docs/"
Copy-Item docs/Yotikz-Renderer-Review.md "$out/docs/"
& ./aurora/Build-Launcher.ps1 -Folder $out
Copy-Item crates/jaxe-gpu/d3d12ma/LICENSE.txt "$notice/D3D12MA.txt"
Copy-Item crates/jaxe-gpu/d3d12ma/NOTICES.txt "$notice/D3D12MA-NOTICES.txt"
Copy-Item crates/jaxe-gpu/src/nis/LICENSE.txt "$notice/NIS.txt"
function Receive-Verified($url,$dest,$hash){
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $dest -TimeoutSec 300
    if((Get-FileHash -LiteralPath $dest).Hash -ne $hash){throw "Checksum failed for $url"}
}
$base='https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/7539ae8b6568ad29ed78a753404351daf3b5cca7/Kits/FidelityFX'
$hashes=@{
    loader='E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB'
    upscaler='AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE'
    framegeneration='E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6'
}
foreach($name in $hashes.Keys){
    $dll="amd_fidelityfx_${name}_dx12.dll"
    Receive-Verified "$base/signedbin/$dll" "$fsr/$dll" $hashes[$name]
}
Receive-Verified "$base/docs/license.md" "$notice/AMD.md" '32357259B965D6A8001E9E508BA60EDA6034027C5923A7D226FFBAFF813C2BFB'
Receive-Verified 'https://github.com/libsdl-org/SDL/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip' 'target/SDL.zip' '368BED8B24E44AD9EA372990814F2343FCFB9E468ABB7F8F4A3BC146C7304752'
Expand-Archive target/SDL.zip target/SDL -Force
Copy-Item target/SDL/SDL3.dll $bin
Copy-Item target/SDL/LICENSE.txt "$notice/SDL.txt"
$revision=if($env:GITHUB_SHA){$env:GITHUB_SHA}elseif((Test-Path .git) -and (Get-Command git -ErrorAction SilentlyContinue)){git rev-parse HEAD}
$repositoryUrl=if($env:GITHUB_SERVER_URL -and $env:GITHUB_REPOSITORY){"$env:GITHUB_SERVER_URL/$env:GITHUB_REPOSITORY"}else{'https://github.com/NeNoModz/Orbit'}
if($revision){"$repositoryUrl/tree/$revision" | Set-Content "$out/SOURCE.txt"}
Get-ChildItem $out -Recurse -File | ForEach-Object {
    (Get-FileHash -LiteralPath $_.FullName).Hash + '  ' + $_.FullName.Substring($out.Length+1)
} | Set-Content "$out/SHA256SUMS.txt" -Encoding UTF8
