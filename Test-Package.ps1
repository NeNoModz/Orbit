param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference='Stop'
$path=(Resolve-Path -LiteralPath $Folder).Path
Set-Location -LiteralPath $path
foreach($line in Get-Content SHA256SUMS.txt){
    if($line -notmatch '^([0-9a-f]{64})  (.+)$'){throw 'Malformed manifest'}
    if((Get-FileHash -LiteralPath $Matches[2]).Hash -ne $Matches[1]){throw "Damaged file $line"}
}
if(!(Get-ChildItem bin/shader-replace -Recurse -File)){throw 'No compiled shaders'}
& .\bin\jaxe.exe --help
if($LASTEXITCODE){throw 'Engine startup failed'}
if(Test-Path jaxe.ini){throw 'Run this only in a fresh disposable copy'}
# Test download markings on disposable copies, never on user files.
$case=New-Item -ItemType Directory -Path 'Launcher test & files'
$names='Aurora.ps1','GamePath.ps1','jaxe.ps1'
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
    if((Count-Marks) -ne 3){throw 'Test streams missing'}
    'NO' | & .\Aurora.cmd --check
    if(!$LASTEXITCODE -or (Count-Marks) -ne 3){throw 'Cancel changed download marks'}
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
powershell.exe -NoProfile -File .\jaxe.ps1 -NoGui -AuroraCheck
if($LASTEXITCODE){throw 'First-run check failed'}
