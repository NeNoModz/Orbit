param([Parameter(Mandatory)][string]$Folder,[switch]$ArchiveOnly)
$ErrorActionPreference='Stop'
$path=(Resolve-Path -LiteralPath $Folder).Path
Set-Location -LiteralPath $path
if(!(Test-Path -LiteralPath Components.ps1 -PathType Leaf)){throw 'No component manager'}
if(Test-Path -LiteralPath Aurora-Launcher.exe){throw 'Native launcher must not be shipped'}
foreach($required in 'Library.ps1','Management.ps1','F10Settings.json','Descriptor-Baseline.cmd','Descriptor-Candidate.cmd','docs/Yotikz-Renderer-Review.md','Aurora.cmd','Aurora.ps1','GamePath.ps1','jaxe.ps1','bin/Aurora.exe','bin/SDL3.dll','bin/fsr/amd_fidelityfx_loader_dx12.dll','bin/fsr/amd_fidelityfx_upscaler_dx12.dll','bin/fsr/amd_fidelityfx_framegeneration_dx12.dll','bindings.ini','aurora-sky.png','START.txt','AURORA.md','UPSTREAM.md','docs/Aurora-0.14-Preview.png','SHA256SUMS.txt'){
    if(!(Test-Path -LiteralPath $required -PathType Leaf)){throw "Missing package file $required"}
}
foreach($variant in '','vignette/'){
    $shaderBase="bin/shader-replace/$variant"
    $file='7c649c422f6208e4.pixel.dxil'
    $reference=Get-FileHash -LiteralPath "$shaderBase$file"
    $alternative=Get-FileHash -LiteralPath "${shaderBase}aurora/$file"
    if(!$reference -or !$alternative -or $reference.Hash -eq $alternative.Hash){throw "Missing or duplicate output shader $variant"}
}
foreach($line in Get-Content SHA256SUMS.txt){
    if($line -notmatch '^([0-9a-f]{64})  (.+)$'){throw 'Malformed manifest'}
    if((Get-FileHash -LiteralPath $Matches[2]).Hash -ne $Matches[1]){throw "Damaged file $line"}
}
if(!(Get-ChildItem bin/shader-replace -Recurse -File)){throw 'No compiled shaders'}
if(Test-Path -LiteralPath bin/jaxe.exe){throw 'Old executable in fresh package'}
& .\bin\Aurora.exe --help
if($LASTEXITCODE){throw 'Engine startup failed'}
$translateHelp=& .\bin\Aurora.exe translate --help
if($LASTEXITCODE -or !($translateHelp -match '--paired-audit')){throw 'Offline paired-lane audit command missing'}
$auditEmpty=Join-Path ([IO.Path]::GetTempPath()) ('aurora-pair-audit-'+[guid]::NewGuid().ToString('N'))
$auditWaveBefore=$env:JAXE_HOST_MAX_WAVE
try {
    New-Item -ItemType Directory -Path $auditEmpty | Out-Null
    foreach($auditWave in '32','64'){
        $env:JAXE_HOST_MAX_WAVE=$auditWave
        $auditCsv=Join-Path $auditEmpty "pairing-$auditWave.csv"
        $auditOutput=& .\bin\Aurora.exe translate --paired-audit $auditCsv --jobs 1 $auditEmpty
        if($LASTEXITCODE){throw 'Empty-input paired-lane audit failed'}
        $auditOutput | Write-Output
        if(!($auditOutput -match "paired audit $auditWave-lane baseline target")){throw 'Audit baseline target did not match request'}
        if(!(Test-Path -LiteralPath $auditCsv) -or @(Import-Csv -LiteralPath $auditCsv).Count){throw 'Empty audit must write a header and no candidates'}
        if((Get-Content -LiteralPath $auditCsv -First 1) -notmatch '^hash,native_instructions,.*baseline_target_lanes,.*validation,pipeline,reason$'){throw 'Audit CSV header missing'}
    }
} finally {
    $env:JAXE_HOST_MAX_WAVE=$auditWaveBefore
    if(Test-Path -LiteralPath $auditEmpty){Remove-Item -LiteralPath $auditEmpty -Recurse -Force}
}
$build = & .\bin\Aurora.exe build-info | ConvertFrom-Json
if($LASTEXITCODE -or $build.diagnostics -ne $false -or $build.bench -ne $false -or $build.tracy -ne $false){throw 'Instrumented executable in Play package'}
if($build.orbitLive -ne $true -or $build.debugAssertions -ne $false){throw 'Expected a release executable with Orbit compatibility support'}
if($build.product -cne 'Aurora'){throw 'Unexpected engine identity'}
$build | ConvertTo-Json -Compress | Write-Output
$parseErrors=$null; $tokens=$null
$runtimeAst=[System.Management.Automation.Language.Parser]::ParseFile((Join-Path $path 'jaxe.ps1'),[ref]$tokens,[ref]$parseErrors)
if($parseErrors.Count){throw 'Packaged runtime did not parse'}
$runtimeText=Get-Content -Raw (Join-Path $path 'jaxe.ps1')
if($runtimeText -match 'workers\.dev|JAXE_REPORT_URL|jaxe-launcher'){throw 'Jaxe crash relay or launcher identity in Play package'}
if(!$runtimeText.Contains('$Exe = Join-Path $Bin ''Aurora.exe''') -or $runtimeText -match 'Get-Process jaxe|jaxe\.exe'){throw 'Play engine handoff not updated'}
$toolFunctions=@($runtimeAst.FindAll({param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -in 'Start-Benchmark','Invoke-Tune','Measure-RunFps'},$true))
if($toolFunctions.Count -or @($runtimeAst.ParamBlock.Parameters | Where-Object {$_.Name.VariablePath.UserPath -in 'Benchmark','Tune'}).Count){throw 'Benchmark tools in Play package'}
$frontend=Get-Content -Raw Aurora.ps1
if(!$frontend.Contains('Orbit renderer (experimental)')){throw 'Orbit renderer launcher switch missing'}
if($frontend -match 'Trace a slowdown|Run benchmark|Compare captures|Measure-Capture'){throw 'Performance tools in Play frontend'}
if($frontend -match '\$NativePlay|AuroraPrepare' -or (Get-Content -Raw jaxe.ps1) -match 'AURORA_PLAN_V2|Aurora-Launcher.exe'){throw 'Native launch route in package'}
Write-Output 'Verified PowerShell launch route and release executable capabilities'
if($ArchiveOnly){return}
if(Test-Path jaxe.ini){throw 'Run this only in a fresh disposable copy'}
# Test download markings on disposable copies, never on user files.
$case=New-Item -ItemType Directory -Path 'Launcher test & files'
$names='Aurora.ps1','GamePath.ps1','jaxe.ps1','Components.ps1','Library.ps1','Management.ps1'
Copy-Item Aurora.cmd -Destination $case.FullName
foreach($name in $names){
    $file=Join-Path $case.FullName $name
    Copy-Item $name -Destination $file
    Set-Content -LiteralPath $file -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
}
Push-Location -LiteralPath $case.FullName
try {
    function Count-Marks {
        @(foreach($name in $names){Get-Item -LiteralPath $name -Stream Zone.Identifier -ErrorAction SilentlyContinue}).Count
    }
    if((Count-Marks) -ne $names.Count){throw 'Test streams missing'}
    'NO' | & .\Aurora.cmd --check
    if(!$LASTEXITCODE -or (Count-Marks) -ne $names.Count){throw 'Cancel changed download marks'}
    'YES' | & .\Aurora.cmd --check
    if($LASTEXITCODE -or (Count-Marks) -ne 0){throw 'Approved startup failed'}
    & .\Aurora.cmd --check
    if($LASTEXITCODE){throw 'Repeat startup failed'}
    Add-Content GamePath.ps1 '# altered test file'
    Set-Content -LiteralPath jaxe.ps1 -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3"
    'YES' | & .\Aurora.cmd --check
    if(!$LASTEXITCODE -or (Count-Marks) -ne 1){throw 'Mismatch was not blocked'}
    Write-Output 'Verified cancel, approval, clean restart and mismatch rejection'
} finally { Pop-Location }
$fixture=New-Item -ItemType Directory -Path 'Fixture Game'
Set-Content 'Fixture Game/MicrosoftGame.Config' '<Game><Executable Name="game_scarlett_master.exe"/><TitleId>00000001</TitleId></Game>'
New-Item -Type File -Path 'Fixture Game/game_scarlett_master.exe' | Out-Null
& "$PSScriptRoot/Test-GamePath.ps1" -Resolver (Join-Path $path "GamePath.ps1")
& .\Aurora.ps1 -Test
& .\Aurora.ps1 -Smoke
if(!(Test-Path jaxe.ini.bak)){throw 'Profile backup missing'}
# In this disposable verification copy only, satisfy the runtime checks
# without fetching any vendor files. Never put fixtures in the artifact.
$stubDir=New-Item -ItemType Directory -Path 'bin/D3D12'
Add-Type -TypeDefinition @'
[assembly:System.Reflection.AssemblyFileVersion("1.621.0.0")]
public static class AuroraVersionFixture {}
'@ -OutputAssembly (Join-Path $stubDir.FullName 'D3D12Core.dll') -OutputType Library
$xeStub=New-Item -ItemType Directory -Path 'bin/xess'
foreach($dll in 'libxess.dll','libxess_fg.dll','libxell.dll'){
    [IO.File]::WriteAllText((Join-Path $xeStub.FullName $dll),'offline fixture')
}
powershell.exe -NoProfile -File .\jaxe.ps1 -NoGui -AuroraCheck
if($LASTEXITCODE){throw 'First-run check failed'}

# Exercise the actual -NoGui Play route twice. Only a disposable copy gets
# the stand-in engine, which records its arguments without loading a game.
$playTest=New-Item -ItemType Directory -Path 'Play verification'
$testBin=New-Item -ItemType Directory -Path (Join-Path $playTest.FullName 'bin')
Copy-Item jaxe.ini,jaxe.ps1,GamePath.ps1,Components.ps1,Library.ps1,Management.ps1 -Destination $playTest.FullName
# The process probe does not use D3D12. A local metadata fixture tests
# detection without downloading a vendor SDK or accepting terms in CI.
$stubDir=New-Item -ItemType Directory -Path (Join-Path $testBin.FullName 'D3D12')
Add-Type -TypeDefinition @'
[assembly:System.Reflection.AssemblyFileVersion("1.621.0.0")]
public static class AuroraVersionFixture {}
'@ -OutputAssembly (Join-Path $stubDir.FullName 'D3D12Core.dll') -OutputType Library
Add-Type -TypeDefinition @'
using System.IO;
public static class EngineProbe {
    public static void Main(string[] args) {
        File.WriteAllText("timing.txt", System.Environment.GetEnvironmentVariable("JAXE_CARD_TIMES") ?? "off");
        File.WriteAllText("renderer.txt", System.Environment.GetEnvironmentVariable("ORBIT_RENDERER") ?? "unset");
        File.WriteAllText("process.txt", System.Diagnostics.Process.GetCurrentProcess().ProcessName);
        File.WriteAllText("cache.txt", System.Environment.GetEnvironmentVariable("JAXE_CACHE_DIR") ?? "unset");
        File.WriteAllLines("handoff.txt", args);
    }
}
'@ -OutputAssembly (Join-Path $testBin.FullName 'Aurora.exe') -OutputType ConsoleApplication
$oldLimit = $env:AURORA_STREAM_LIMIT
$oldTrace = $env:AURORA_TRACE_GPU
$oldRenderer = $env:ORBIT_RENDERER
Push-Location -LiteralPath $playTest.FullName
try {
    $settings='data/00000001/settings.ini'
    $previous='data/00000001/launcher-wrote.ini'
    foreach($pass in 1,2){
        $expectedRenderer = if($pass -eq 2){'orbit'}else{'jaxe'}
        $env:ORBIT_RENDERER = $expectedRenderer
        $env:AURORA_STREAM_LIMIT = if($pass -eq 2){'1'}else{'0'}
        $env:AURORA_TRACE_GPU = if($pass -eq 2){'1'}else{'0'}
        if($pass -eq 2){
            # A large manual limit avoids using the CI machine's small-card policy.
            Add-Content jaxe.ini 'StreamBudget=6236'
            if((Get-Content $previous) -notcontains 'upscaler_sharpening=0.3'){throw 'Missing first launch state'}
            $edited=(Get-Content -Raw $settings).Replace('upscaler_sharpening = 0.3','upscaler_sharpening = 0.4')
            Set-Content $settings ($edited.TrimEnd()+"`r`nother_setting = keep")
            if((Get-Content $settings) -notcontains 'upscaler_sharpening = 0.4'){throw 'No changed value to test'}
        }
        $proc=Start-Process "$PSHOME/powershell.exe" -ArgumentList '-NoProfile -File .\jaxe.ps1 -NoGui' -WorkingDirectory $playTest.FullName -PassThru
        if(!$proc.WaitForExit(60000)){$proc.Kill();throw "Play $pass timed out"}
        if($proc.ExitCode -ne 0){throw "Play $pass failed"}
        for($retry=0; $retry -lt 100 -and !(Test-Path handoff.txt); $retry++){Start-Sleep -Milliseconds 50}
        if(!(Test-Path handoff.txt)){throw "No engine handoff on Play $pass"}
        if((Get-Content renderer.txt -Raw) -cne $expectedRenderer){throw "Renderer mismatch on Play $pass"}
        if((Get-Content process.txt -Raw) -ne 'Aurora'){throw 'Unexpected game process name'}
        if((Get-Content cache.txt -Raw) -ne (Join-Path $path 'shader-cache')){throw 'Shader cache location changed'}
        $expectedTiming = 'off'
        if((Get-Content timing.txt -Raw) -ne $expectedTiming){throw "Timing mismatch on Play $pass"}
        $arguments=Get-Content handoff.txt
        if($arguments[0] -ne 'run' -or $arguments[1] -ne (Join-Path $fixture.FullName 'game_scarlett_master.exe') -or $arguments[2] -ne '--execute'){throw 'Wrong engine command'}
        $budgetArg = [array]::IndexOf($arguments,'--stream-budget')
        if($pass -eq 1 -and $budgetArg -ge 0){throw 'Unexpected budget override'}
        if($pass -eq 2 -and ($budgetArg -lt 0 -or $arguments[$budgetArg+1] -ne '5632')){throw 'Limit missing at engine handoff'}
        Move-Item handoff.txt "handoff-$pass.txt"
        if((Get-Content $settings) -notcontains 'upscaler_sharpening = 0.3'){throw "Wrong profile on Play $pass"}
        if($pass -eq 2 -and (Get-Content $settings) -notcontains 'other_setting = keep'){throw 'Lost unrelated setting'}
        Write-Output "Play $pass reached the engine probe with expected settings"
    }
} finally { $env:AURORA_STREAM_LIMIT = $oldLimit; $env:AURORA_TRACE_GPU = $oldTrace; $env:ORBIT_RENDERER = $oldRenderer; Pop-Location }
