param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference='Stop'
$cmd=Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'Aurora.cmd.in')
foreach($name in 'Aurora','GamePath','jaxe','Components'){
    $hash=(Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $Folder "$name.ps1")).Hash
    $cmd=$cmd.Replace("@$($name.ToUpperInvariant())@",$hash)
}
$native=(Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $Folder 'Aurora-Launcher.exe')).Hash
$cmd=$cmd.Replace('@NATIVE@',$native)
$cmd=$cmd -replace '\r?\n', "`r`n"
[IO.File]::WriteAllText((Join-Path $Folder 'Aurora.cmd'),$cmd,[Text.Encoding]::ASCII)
