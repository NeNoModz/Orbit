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
$fixture=New-Item -ItemType Directory -Path 'Fixture Game'
Set-Content 'Fixture Game/MicrosoftGame.Config' '<Game><Executable Name="game_scarlett_master.exe"/><TitleId>00000001</TitleId></Game>'
New-Item -Type File -Path 'Fixture Game/game_scarlett_master.exe' | Out-Null
& "$PSScriptRoot/Test-GamePath.ps1" -Resolver (Join-Path $path "GamePath.ps1")
& .\Aurora.ps1 -Test
& .\Aurora.ps1 -Smoke
if(!(Test-Path jaxe.ini.bak)){throw 'Profile backup missing'}
powershell.exe -NoProfile -File .\jaxe.ps1 -NoGui -AuroraCheck
if($LASTEXITCODE){throw 'First-run check failed'}
