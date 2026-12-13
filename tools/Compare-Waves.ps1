# Read-only. Pass the two run-*.log.err paths and matching PresentMon exports.
param(
    [Parameter(Mandatory)][string]$LogA,
    [Parameter(Mandatory)][string]$CsvA,
    [Parameter(Mandatory)][string]$LogB,
    [Parameter(Mandatory)][string]$CsvB
)
$ErrorActionPreference='Stop'
function Read-WaveRun($log,$csv){
    $file=Get-Item -LiteralPath $log
    if($file.Name -notmatch '^run-(\d{8}-\d{6})\.log\.err$'){throw "Expected run-YYYYMMDD-HHMMSS.log.err"}
    $settings=Get-Content -LiteralPath (Join-Path $file.DirectoryName "settings-$($Matches[1]).txt")
    if(!($settings -match '^game: frame_gen = off$')){throw 'Require generation off for both runs'}
    $signature=@($settings[0])+@($settings -match '^(game: |JAXE_UPSCALER=)' | Sort-Object)
    foreach($field in 'game: resolution = ','game: frame_rate = ','game: upscaler_mode = ','JAXE_UPSCALER='){
        if(!($signature -match "^$field.")){throw "Missing $field"}
    }
    $widths=@(Select-String -LiteralPath $log -SimpleMatch 'shaders translated for waves of this many lanes' | ForEach-Object {
        $line=$_.Line -replace '\x1B\[[0-9;]*m',''
        if($line -match '\blanes\s*[=:]\s*(32|64)\b'){[int]$Matches[1]}
    } | Sort-Object -Unique)
    if($widths.Count -ne 1){throw "Missing or ambiguous translation width in $log"}
    $rows=@(Import-Csv -LiteralPath $csv)
    if($rows.Count -lt 100 -or @($rows|Group-Object ProcessID,SwapChainAddress).Count -ne 1){throw 'Need one process and swap chain per capture with 100+ rows'}
    $times=@(foreach($row in $rows){
        if(!$row.ProcessID -or !$row.SwapChainAddress){throw 'Missing process or swap chain'}
        $v=[double]::Parse($row.MsBetweenPresents,[cultureinfo]::InvariantCulture)
        if(!($v -gt 0 -and $v -lt [double]::PositiveInfinity)){throw 'Invalid present interval'}
        $v
    })
    $sorted=@($times | Sort-Object)
    $ms=($times|Measure-Object -Sum).Sum
    $stats=[pscustomobject]@{
        Lanes=$widths[0]
        Seconds=[Math]::Round($ms/1000,2)
        FPS=[Math]::Round(1000*$times.Count/$ms,2)
        P99ms=$sorted[[int][Math]::Ceiling(.99*$times.Count)-1]
        P999ms=$sorted[[int][Math]::Ceiling(.999*$times.Count)-1]
        WorstMs=$sorted[-1]
        Over50PerMin=[Math]::Round(60000*@($times -gt 50).Count/$ms,2)
        EarlyReleases=@(Select-String -LiteralPath $log -SimpleMatch 'Orbit released an empty graphics heap').Count
    }
    [pscustomobject]@{Signature=($signature -join "`n");Stats=$stats;Duration=$ms}
}
if((Resolve-Path -LiteralPath $CsvA).Path -eq (Resolve-Path -LiteralPath $CsvB).Path){throw 'Choose two distinct captures'}
$a=Read-WaveRun $LogA $CsvA
$b=Read-WaveRun $LogB $CsvB
if($a.Stats.Lanes -eq $b.Stats.Lanes){throw 'Both runs translated for the same width'}
if($a.Signature -ne $b.Signature){throw 'Hardware or game settings differ'}
if([Math]::Abs($a.Duration-$b.Duration) -gt .05*[Math]::Min($a.Duration,$b.Duration)){throw 'Capture durations differ by more than 5 percent'}
$a.Stats
$b.Stats
