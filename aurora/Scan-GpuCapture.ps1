param([Parameter(Mandatory)][string]$Folder,[Parameter(Mandatory)][string]$Report)
$ErrorActionPreference='Stop'
$result=[ordered]@{status='unavailable';source='a3e18086e15c7dff98f2f2ae344402b1a270b628';startedUtc=[DateTime]::UtcNow.ToString('o');files=@();definitionsUpdated=$false;detections=@();error=$null}
try {
    $folderPath=(Resolve-Path -LiteralPath $Folder).Path
    foreach($line in Get-Content -LiteralPath (Join-Path $folderPath 'GPU-Capture-SHA256SUMS.txt')){
        if($line -notmatch '^([0-9a-f]{64})  (.+)$'){throw 'Invalid capture manifest'}
        $file=Join-Path $folderPath $Matches[2]
        $hash=(Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLower()
        if($hash -ne $Matches[1]){throw 'Capture file hash mismatch'}
        $result.files+=@{name=$Matches[2];sha256=$hash}
    }
    if($result.files.Count -ne 6){throw 'Unexpected manifest file count'}
    Get-Command Get-MpComputerStatus,Start-MpScan,Get-MpThreatDetection -ErrorAction Stop | Out-Null
    $status=Get-MpComputerStatus
    if(!$status.AMServiceEnabled){Start-Service WinDefend -ErrorAction Stop;$status=Get-MpComputerStatus}
    if(!$status.AMServiceEnabled -or !$status.AntivirusEnabled){throw 'Defender antivirus is not active on this runner'}
    try {Update-MpSignature -ErrorAction Stop;$result.definitionsUpdated=$true}catch{$result.definitionUpdateError=$_.Exception.Message}
    $status=Get-MpComputerStatus
    $result.engineVersion=$status.AMEngineVersion
    $result.signatureVersion=$status.AntivirusSignatureVersion
    $result.signatureUpdated=$status.AntivirusSignatureLastUpdated.ToUniversalTime().ToString('o')
    $scanStarted=Get-Date
    Start-MpScan -ScanType CustomScan -ScanPath $folderPath -ErrorAction Stop
    $result.detections=@(Get-MpThreatDetection -ErrorAction Stop | Where-Object {$_.InitialDetectionTime -ge $scanStarted.AddSeconds(-5)} | Select-Object ThreatID,InitialDetectionTime,Resources,ActionSuccess)
    $result.status=if($result.detections.Count){'detections_reported'}else{'scan_completed_no_detections_reported'}
}catch{$result.error=$_.Exception.Message}
$result.finishedUtc=[DateTime]::UtcNow.ToString('o')
$result | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $Report -Encoding UTF8
$result | ConvertTo-Json -Depth 8 | Write-Output
if($result.status -ne 'scan_completed_no_detections_reported'){throw 'Scan did not establish a completed scan without detections; see report'}
