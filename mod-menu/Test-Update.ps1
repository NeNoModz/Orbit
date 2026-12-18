[CmdletBinding()]
param([string]$UpdateDirectory)
$ErrorActionPreference='Stop'
$repo=Split-Path -Parent $PSScriptRoot
. (Join-Path $repo 'aurora/ModMenu.ps1')
# Parse every delivered/build script with Windows PowerShell before executing it.
foreach($path in @('aurora/Aurora.ps1','aurora/ModMenu.ps1','aurora/Build-ModMenu.ps1','mod-menu/update/UPDATE.ps1','mod-menu/Package-Update.ps1')){
    $tokens=$null;$errors=$null
    [void][Management.Automation.Language.Parser]::ParseFile((Join-Path $repo $path),[ref]$tokens,[ref]$errors)
    if($errors.Count){throw "$path : $($errors[0].Message)"}
}
$tmp=Join-Path ([IO.Path]::GetTempPath()) ('orbit-menu-test-'+[guid]::NewGuid().ToString('N'))
try{
    $root=Join-Path $tmp 'Existing Orbit'
    $payload=Join-Path $root 'orbit-menu/payload'
    New-Item -ItemType Directory -Force (Join-Path $payload 'mods/BogdyMenu'),(Join-Path $payload 'licenses') | Out-Null
    foreach($name in 'ViceHook.dll','BogdyMenu.asi'){Set-Content -LiteralPath (Join-Path $payload "mods/$name") -Value $name}
    Set-Content -LiteralPath (Join-Path $payload 'mods/BogdyMenu/settings.ini') -Value 'shipped'
    $manifest=[ordered]@{}
    foreach($file in Get-ChildItem -LiteralPath $payload -Recurse -File){$manifest[$file.FullName.Substring($payload.Length+1).Replace('\','/')]=(Get-FileHash $file.FullName).Hash}
    $manifest | ConvertTo-Json | Set-Content (Join-Path $payload 'SHA256SUMS.json')
    Set-OrbitModMenu -Root $root -Enabled $false
    if(Test-Path (Join-Path $root 'bin/mods/ViceHook.dll')){throw 'Default off installed plugin'}
    Set-OrbitModMenu -Root $root -Enabled $true
    Set-Content -LiteralPath (Join-Path $root 'bin/mods/BogdyMenu/settings.ini') -Value 'personal'
    Set-Content -LiteralPath (Join-Path $root 'bin/mods/Other.asi') -Value 'personal plugin'
    Set-OrbitModMenu -Root $root -Enabled $false
    foreach($name in 'ViceHook.dll','BogdyMenu.asi'){if(Test-Path (Join-Path $root "bin/mods/$name")){throw 'Off left menu binary active'}}
    if(!(Test-Path (Join-Path $root 'bin/mods/Other.asi'))){throw 'Off deleted unrelated mod'}
    Set-OrbitModMenu -Root $root -Enabled $true
    if((Get-Content (Join-Path $root 'bin/mods/BogdyMenu/settings.ini')) -ne 'personal'){throw 'Toggle replaced saved preferences'}
    Set-OrbitModMenu -Root $root -Enabled $false
    Set-Content -LiteralPath (Join-Path $root 'bin/mods/ViceHook.dll') -Value 'personal host'
    $blocked=$false
    try{Set-OrbitModMenu -Root $root -Enabled $true}catch{$blocked=$true}
    if(!$blocked -or (Get-Content (Join-Path $root 'bin/mods/ViceHook.dll')) -ne 'personal host'){throw 'Overwrote an unowned hook'}
    Remove-Item (Join-Path $root 'bin/mods/ViceHook.dll')
    Set-Content -LiteralPath (Join-Path $payload 'mods/BogdyMenu.asi') -Value 'corrupt'
    $blocked=$false
    try{Set-OrbitModMenu -Root $root -Enabled $true}catch{$blocked=$true}
    if(!$blocked -or (Test-Path (Join-Path $root 'bin/mods/BogdyMenu.asi'))){throw 'Checksum failure activated plugin'}
    if($UpdateDirectory){
        New-Item -ItemType Directory -Force (Join-Path $root 'bin') | Out-Null
        foreach($name in 'Aurora.ps1','GamePath.ps1','jaxe.ps1','Components.ps1','Aurora.cmd','bin/Aurora.exe','jaxe.ini','aurora-settings.json'){
            Set-Content -LiteralPath (Join-Path $root $name) -Value "keep $name"
        }
        $before=@{}
        foreach($name in 'GamePath.ps1','jaxe.ps1','Components.ps1','bin/Aurora.exe','jaxe.ini','aurora-settings.json'){$before[$name]=(Get-FileHash (Join-Path $root $name)).Hash}
        & (Join-Path $UpdateDirectory 'UPDATE.ps1') -Root $root
        foreach($name in $before.Keys){if((Get-FileHash (Join-Path $root $name)).Hash -ne $before[$name]){throw "Updater changed $name"}}
        $cmd=Get-Content -LiteralPath (Join-Path $root 'Aurora.cmd') -Raw
        if(!$cmd.Contains((Get-FileHash (Join-Path $root 'ModMenu.ps1')).Hash)){throw 'New wrapper does not pin menu helper'}
        if(!(Get-ChildItem (Join-Path $root 'launcher-backups') -Directory)){throw 'Updater made no backup'}
        # Real payload checks and on/off behavior after updating an existing installation.
        Set-OrbitModMenu -Root $root -Enabled $true
        Set-OrbitModMenu -Root $root -Enabled $false
    }
    Write-Output 'Passed menu on/off, saved preferences, unrelated mods, checksums, ownership and essential-update preservation checks.'
}finally{Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue}
