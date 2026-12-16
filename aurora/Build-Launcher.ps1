param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference='Stop'
$cmd=Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot 'Aurora.cmd.in')
foreach($name in 'Aurora','GamePath','jaxe','Components','Library','Management'){
    $hash=(Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $Folder "$name.ps1")).Hash
    $cmd=$cmd.Replace("@$($name.ToUpperInvariant())@",$hash)
}
$cmd=$cmd -replace '\r?\n', "`r`n"
[IO.File]::WriteAllText((Join-Path $Folder 'Aurora.cmd'),$cmd,[Text.Encoding]::ASCII)
