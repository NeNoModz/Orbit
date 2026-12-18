[CmdletBinding()]
param([Parameter(Mandatory)][string]$MenuDirectory,[Parameter(Mandatory)][string]$OutDirectory)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$OutDirectory=[IO.Path]::GetFullPath($OutDirectory)
$stage=Join-Path $OutDirectory 'Orbit-Mod-Menu-Update'
if(Test-Path -LiteralPath $stage){throw "Update staging already exists: $stage"}
$files=Join-Path $stage 'files'
$payload=Join-Path $files 'orbit-menu/payload'
New-Item -ItemType Directory -Force $files,(Join-Path $stage 'tools'),$payload | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'aurora/Aurora.ps1'),(Join-Path $root 'aurora/ModMenu.ps1') -Destination $files
Copy-Item -LiteralPath (Join-Path $root 'aurora/Build-Launcher.ps1'),(Join-Path $root 'aurora/Aurora.cmd.in') -Destination (Join-Path $stage 'tools')
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'update/UPDATE.cmd'),(Join-Path $PSScriptRoot 'update/UPDATE.ps1'),(Join-Path $PSScriptRoot 'UPDATE-README.txt') -Destination $stage
foreach($name in 'mods','licenses'){
    Copy-Item -LiteralPath (Join-Path $MenuDirectory $name) -Destination (Join-Path $payload $name) -Recurse
}
$hashes=[ordered]@{}
foreach($file in Get-ChildItem -LiteralPath $payload -Recurse -File){
    $rel=$file.FullName.Substring($payload.Length+1).Replace('\','/')
    $hashes[$rel]=(Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
}
$hashes | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $payload 'SHA256SUMS.json') -Encoding UTF8
$hashes=[ordered]@{}
foreach($file in Get-ChildItem -LiteralPath $stage -Recurse -File){
    $rel=$file.FullName.Substring($stage.Length+1).Replace('\','/')
    $hashes[$rel]=(Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash
}
$hashes | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $stage 'UPDATE-SHA256.json') -Encoding UTF8
$zip=Join-Path $OutDirectory 'Orbit-Mod-Menu-Update-1.0.0.zip'
Compress-Archive -LiteralPath $stage -DestinationPath $zip
(Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash | Set-Content "$zip.sha256" -Encoding ascii
Write-Output $zip
