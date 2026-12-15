param([switch]$Build)
$ErrorActionPreference='Stop'
$repoRoot=Split-Path $PSScriptRoot -Parent
Set-Location -LiteralPath $repoRoot
if($Build){
    cargo build --locked -p aurora --release --features bench
    if($LASTEXITCODE){throw 'GPU timing executable build failed'}
}
$out=Join-Path (Get-Location) 'target/GPU-Capture'
New-Item -ItemType Directory -Path "$out/bin" -Force | Out-Null
Copy-Item target/release/aurora.exe "$out/bin/jaxe-gpu-capture.exe"
Copy-Item aurora/GPU-Capture.cmd,aurora/GPU-Capture.ps1,aurora/RGP-Capture.cmd $out
& ./aurora/Write-PlayLauncher.ps1 -Source release/jaxe.ps1 -Destination "$out/gpu-capture-runtime.ps1"
function Replace-One([string]$text,[string]$from,[string]$to){
    if(([regex]::Matches($text,[regex]::Escape($from))).Count -ne 1){throw "Capture generation anchor changed: $from"}
    return $text.Replace($from,$to)
}
$runtime=[IO.File]::ReadAllText("$out/gpu-capture-runtime.ps1")
$playRuntime=$runtime
$runtime=Replace-One $runtime '$Exe = Join-Path $Bin ''Aurora.exe''' '$Exe = Join-Path $Bin ''jaxe-gpu-capture.exe'''
$timingLine='$e.JAXE_CARD_TIMES = 1; $e.Remove(''JAXE_GPU_TIMING''); if($env:AURORA_RGP_MARKERS -eq ''1''){$e.Remove(''JAXE_CARD_TIMES'')}'
$runtime=Replace-One $runtime '$e.JAXE_LOG = ''info''' ('$e.JAXE_LOG = ''info'''+"`r`n        "+$timingLine)
$runtime=Replace-One $runtime 'Start-Game $s $hw | Out-Null' ('$captureGame = Start-Game $s $hw'+"`r`n"+'if(!$captureGame){throw ''The game did not start''}'+"`r`n"+'$captureGame.WaitForExit()'+"`r`n"+'if($captureGame.ExitCode){exit $captureGame.ExitCode}')
[IO.File]::WriteAllText("$out/gpu-capture-runtime.ps1",$runtime,[Text.UTF8Encoding]::new($true))
# The entire profile/environment builder must match Play except for the
# explicit async timing request and removal of the old serial timing mode.
function Launch-Function([string]$text){
    $tokens=$null;$errors=$null
    $ast=[Management.Automation.Language.Parser]::ParseInput($text,[ref]$tokens,[ref]$errors)
    if($errors.Count){throw 'Generated runtime did not parse'}
    $fn=@($ast.FindAll({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Get-Launch'},$true))
    if($fn.Count -ne 1){throw 'Expected one profile builder'}
    return $fn[0].Extent.Text
}
$timedLaunch=(Launch-Function $runtime).Replace("`r`n        "+$timingLine,'')
if($timedLaunch -cne (Launch-Function $playRuntime)){throw 'Capture changed graphics, frame generation or pacing configuration'}
$frontend=[IO.File]::ReadAllText('aurora/Aurora.ps1')
$frontend=Replace-One $frontend "'jaxe.ps1'" "'gpu-capture-runtime.ps1'"
$frontend=Replace-One $frontend "'-NoProfile -File " "'-NoProfile -ExecutionPolicy Bypass -File "
$frontend=Replace-One $frontend ' -ArgumentList $arguments' ' -ArgumentList $arguments -Wait'
$frontend=Replace-One $frontend '[void]$f.ShowDialog()' 'Run-Aurora'
[IO.File]::WriteAllText("$out/gpu-capture-launcher.ps1",$frontend,[Text.UTF8Encoding]::new($true))
$sha=git rev-parse HEAD
$wrapper=[IO.File]::ReadAllText("$out/GPU-Capture.ps1").Replace('CAPTURE_SOURCE_SHA',$sha)
[IO.File]::WriteAllText("$out/GPU-Capture.ps1",$wrapper,[Text.UTF8Encoding]::new($true))
Copy-Item release/GamePath.ps1 $out
$locationBefore=(Get-Location).Path
& "$out/GPU-Capture.ps1" -Check
if($LASTEXITCODE){throw 'Capture package checks failed'}
if((Get-Location).Path -ne $locationBefore){throw 'Capture check changed the caller working directory'}
& "$out/GPU-Capture.ps1" -Check -RgpMarkers
if($LASTEXITCODE){throw 'RGP capture package checks failed'}
# Patch is additive: no normal executable, user settings or game files.
Remove-Item -LiteralPath "$out/GamePath.ps1"
Copy-Item (Join-Path $repoRoot 'docs/One-Click-GPU-Capture.md') "$out/README.md"
Remove-Item -LiteralPath "$out/GPU-Capture-SHA256SUMS.txt" -ErrorAction SilentlyContinue
$manifest=@(Get-ChildItem -LiteralPath $out -File -Recurse | Sort-Object FullName | ForEach-Object {
    (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLower()+'  '+$_.FullName.Substring($out.Length+1)
})
$manifest | Set-Content -LiteralPath "$out/GPU-Capture-SHA256SUMS.txt"
