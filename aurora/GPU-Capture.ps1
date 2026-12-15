param([switch]$Check,[switch]$RgpMarkers)
$ErrorActionPreference='Stop'
$engine=Join-Path $PSScriptRoot 'bin/jaxe-gpu-capture.exe'
foreach($file in 'bin/jaxe-gpu-capture.exe','gpu-capture-runtime.ps1','gpu-capture-launcher.ps1','GamePath.ps1'){
    if(!(Test-Path -LiteralPath (Join-Path $PSScriptRoot $file))){throw "Missing $file. Extract the entire capture patch into your Aurora folder."}
}
$build=& $engine build-info | ConvertFrom-Json
if($LASTEXITCODE -or !$build.bench -or $build.diagnostics -or $build.tracy){throw 'Expected the separate GPU timing build'}
foreach($file in 'gpu-capture-runtime.ps1','gpu-capture-launcher.ps1'){
    $tokens=$null;$errors=$null
    $null=[Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot $file),[ref]$tokens,[ref]$errors)
    if($errors.Count){throw "Invalid capture script: $file"}
}
if($Check){Write-Output 'GPU capture scripts and executable verified';return}
Set-Location -LiteralPath $PSScriptRoot
if(Get-Process -Name Aurora,jaxe,jaxe-gpu-capture -ErrorAction SilentlyContinue){throw 'Close the game before starting a capture.'}
if(!(Test-Path -LiteralPath 'jaxe.ini')){throw 'Open Aurora, select your normal settings, and use Play once before capturing.'}
Write-Host 'GPU capture: launching with your saved Aurora settings.'
Write-Host 'After loading: F7 marks STOPPED, F8 marks DRIVING. Hold each scene for at least 20 seconds.'
Write-Host 'Exit the game normally when done. This window will create and open the results ZIP.'
Write-Host 'Timing adds overhead. This is a diagnostic run, not an FPS benchmark.'
if($RgpMarkers){
    Write-Host 'RGP shader markers requested. Open Radeon Developer Panel BEFORE launching this command.'
    Write-Host 'Use Ctrl+Alt+C in-game to capture. Built-in GPU timestamps are disabled for this mode.'
}
$before=@{}
Get-ChildItem -LiteralPath 'logs' -File -ErrorAction SilentlyContinue | ForEach-Object {$before[$_.Name]=$true}
$stamp=Get-Date -Format 'yyyyMMdd-HHmmss-fff'
$bundle=Join-Path $PSScriptRoot "captures/gpu-$stamp"
New-Item -ItemType Directory -Path $bundle -Force | Out-Null
$marks=Join-Path $bundle 'markers.csv'
'utc,event' | Set-Content -LiteralPath $marks
Add-Type -TypeDefinition 'using System.Runtime.InteropServices; public static class AuroraCaptureKeys { [DllImport("user32.dll")] public static extern short GetAsyncKeyState(int key); }'
$arguments='-NoProfile -ExecutionPolicy Bypass -File "'+(Join-Path $PSScriptRoot 'gpu-capture-launcher.ps1')+'"'
$previousRgp=$env:AURORA_RGP_MARKERS
try {
    if($RgpMarkers){$env:AURORA_RGP_MARKERS='1'}else{Remove-Item Env:AURORA_RGP_MARKERS -ErrorAction SilentlyContinue}
    $child=Start-Process -FilePath "$PSHOME/powershell.exe" -WorkingDirectory $PSScriptRoot -ArgumentList $arguments -PassThru
} finally {
    if($null -eq $previousRgp){Remove-Item Env:AURORA_RGP_MARKERS -ErrorAction SilentlyContinue}else{$env:AURORA_RGP_MARKERS=$previousRgp}
}
$held=@{118=$false;119=$false}
while(!$child.HasExited){
    foreach($key in 118,119){
        $down=([AuroraCaptureKeys]::GetAsyncKeyState($key) -band 0x8000) -ne 0
        if($down -and !$held[$key]){
            $phase=if($key -eq 118){'stopped'}else{'driving'}
            ('{0},{1}' -f [DateTime]::UtcNow.ToString('o'),$phase) | Add-Content -LiteralPath $marks
            Write-Host "Marked $phase"
        }
        $held[$key]=$down
    }
    Start-Sleep -Milliseconds 200
    $child.Refresh()
}
$child.WaitForExit()
$new=@(Get-ChildItem -LiteralPath 'logs' -File -ErrorAction SilentlyContinue | Where-Object {!$before.ContainsKey($_.Name) -and $_.Name -match '^(run-.*\.log(\.err)?|settings-.*\.txt)$'})
foreach($file in $new){Copy-Item -LiteralPath $file.FullName -Destination $bundle}
$timed=@($new | Where-Object Name -like '*.log.err' | Select-String -SimpleMatch "the card's time by what ran" )
@("Capture source: https://github.com/NeNoModz/Orbit/tree/CAPTURE_SOURCE_SHA", "Timing reports: $($timed.Count)", "RGP shader markers requested: $RgpMarkers", "Launcher exit code: $($child.ExitCode)", 'markers.csv uses UTC. F7=stopped; F8=driving.', 'Per-queue timestamp intervals include surrounding work and contention. Do not add overlapping queues or presentation CPU time.', 'RGP profiles are saved separately by Radeon Developer Panel. The normal Play executable is unchanged.') | Set-Content -LiteralPath (Join-Path $bundle 'CAPTURE.txt')
if(!$new.Count){throw 'No new run logs were produced. Check the launcher error and try again.'}
$zip="$bundle.zip"
Compress-Archive -Path (Join-Path $bundle '*') -DestinationPath $zip
if(!$timed.Count -and !$RgpMarkers){Write-Warning 'No GPU timing reports were recorded. Send the ZIP so the startup problem can be checked.'}
Write-Host "Upload this file: $zip"
Start-Process explorer.exe -ArgumentList ('/select,"'+$zip+'"')
