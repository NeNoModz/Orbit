[CmdletBinding()]
param([string]$Root)
$ErrorActionPreference='Stop'
if(!$Root){
    $parent=Split-Path -Parent $PSScriptRoot
    if(Test-Path -LiteralPath (Join-Path $parent 'Aurora.ps1')){$Root=$parent}
    else{
        Add-Type -AssemblyName System.Windows.Forms
        $pick=[Windows.Forms.FolderBrowserDialog]::new()
        $pick.Description='Select your existing Orbit / Aurora folder (containing Aurora.cmd and bin)'
        try{if($pick.ShowDialog() -ne 'OK'){throw 'Update cancelled'};$Root=$pick.SelectedPath}finally{$pick.Dispose()}
    }
}
$Root=(Resolve-Path -LiteralPath $Root).Path
foreach($name in 'Aurora.ps1','GamePath.ps1','jaxe.ps1','Components.ps1','bin/Aurora.exe'){
    if(!(Test-Path -LiteralPath (Join-Path $Root $name) -PathType Leaf)){throw "This is not a complete Orbit installation: missing $name"}
}
if(Get-Process Aurora -ErrorAction SilentlyContinue){throw 'Close the game before applying this update.'}
$hashes=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'UPDATE-SHA256.json') -Raw | ConvertFrom-Json
foreach($entry in $hashes.PSObject.Properties){
    if([IO.Path]::IsPathRooted($entry.Name) -or $entry.Name -match '(^|[\\/])\.\.([\\/]|$)'){throw 'Invalid update manifest path'}
    $path=Join-Path $PSScriptRoot $entry.Name
    if(!(Test-Path -LiteralPath $path -PathType Leaf) -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $entry.Value){throw "Update checksum failed: $($entry.Name)"}
}
$payload=Join-Path $PSScriptRoot 'files'
$backup=Join-Path $Root ('launcher-backups/menu-'+[guid]::NewGuid().ToString('N'))
$files=@(Get-ChildItem -LiteralPath $payload -Recurse -File)
# Back up every replaced file, plus the generated startup wrapper, before writing.
$replaced=@{}
foreach($file in $files){
    $rel=$file.FullName.Substring($payload.Length).TrimStart('\','/')
    $dest=Join-Path $Root $rel
    $replaced[$rel]=(Test-Path -LiteralPath $dest)
    if($replaced[$rel]){
        $keep=Join-Path $backup $rel
        New-Item -ItemType Directory -Force (Split-Path -Parent $keep) | Out-Null
        Copy-Item -LiteralPath $dest -Destination $keep
    }
}
$replaced['Aurora.cmd']=(Test-Path -LiteralPath (Join-Path $Root 'Aurora.cmd'))
if($replaced['Aurora.cmd']){
    New-Item -ItemType Directory -Force $backup | Out-Null
    Copy-Item -LiteralPath (Join-Path $Root 'Aurora.cmd') -Destination (Join-Path $backup 'Aurora.cmd')
}
try{
    foreach($file in $files){
        $rel=$file.FullName.Substring($payload.Length).TrimStart('\','/')
        $dest=Join-Path $Root $rel
        New-Item -ItemType Directory -Force (Split-Path -Parent $dest) | Out-Null
        Copy-Item -LiteralPath $file.FullName -Destination $dest -Force
    }
    # Pin the installed runtime/component scripts, so no engine or runtime replacement is needed.
    & (Join-Path $PSScriptRoot 'tools/Build-Launcher.ps1') -Folder $Root
    Write-Output "Updated Orbit launcher and menu. Backup: $backup"
    Write-Output 'Open Aurora.cmd, enable Settings > Orbit Mod Menu, and press Play. F2 opens it; F11 toggles flight.'
}catch{
    foreach($rel in $replaced.Keys){
        $dest=Join-Path $Root $rel
        if($replaced[$rel]){Copy-Item -LiteralPath (Join-Path $backup $rel) -Destination $dest -Force}
        elseif(Test-Path -LiteralPath $dest){Remove-Item -LiteralPath $dest -Force}
    }
    throw
}
