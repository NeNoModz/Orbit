$ErrorActionPreference='Stop'
. "$PSScriptRoot\aurora\Components.ps1"
$catalog=@(Get-AuroraCatalog)
if($catalog.Count -ne 12 -or ($catalog.Id | Sort-Object -Unique).Count -ne 12){throw 'Invalid catalog'}
$root=Join-Path ([IO.Path]::GetTempPath()) ('Aurora component fixture '+[guid]::NewGuid())
[void][IO.Directory]::CreateDirectory($root)
try {
    $script:network=0
    $script:prompts=0
    function Request-AuroraConsent { $script:prompts++; $false }
    function Invoke-WebRequest { $script:network++; throw 'Unexpected network request' }
    foreach($entry in $catalog){
        if($entry.Source -notmatch '^https://' -or $entry.Terms -notmatch '^https://' -or !$entry.Files.Count -or !$entry.Assets.Count){throw "Invalid source: $($entry.Id)"}
        foreach($asset in $entry.Assets){
            if($asset.Sha -notmatch '^[0-9a-f]{64}$' -or $asset.Bytes -lt 1 -or $asset.Uri -notmatch '^https://(api\.nuget\.org|github\.com|raw\.githubusercontent\.com)/'){throw "Bad pin for $($entry.Id)"}
        }
        if((Get-AuroraStatus $entry $root) -ne 'Missing'){throw 'Missing fixture was reported installed'}
        if(Install-AuroraComponent $entry.Id $root){throw 'Decline was ignored'}
    }
    if($network -or $prompts -ne 12 -or (Get-ChildItem -LiteralPath $root -Force)){throw 'Consent must precede network and file operations'}
    $file=Join-Path $root 'fixture.bin'
    [IO.File]::WriteAllBytes($file,[byte[]]@(4,5,6))
    $pin=@{Bytes=3;Sha=(Get-FileHash -LiteralPath $file).Hash}
    Test-AuroraPayload $file $pin
    foreach($bytes in 2,3){
        $pin.Bytes=$bytes
        if($bytes -eq 3){$pin.Sha='0'*64}
        $failed=$false
        try{Test-AuroraPayload $file $pin}catch{$failed=$true}
        if(!$failed){throw 'Invalid payload accepted'}
    }
    $xe=$catalog | Where-Object Id -eq xess
    [void][IO.Directory]::CreateDirectory((Join-Path $root 'bin\xess'))
    foreach($dll in $xe.Files){Copy-Item -LiteralPath $file -Destination (Join-Path $root $dll)}
    if(!(Install-AuroraComponent xess $root) -or $network -or $prompts -ne 12){throw 'Installed XeSS must not prompt or download'}
    Write-Output 'Verified 12 component entries, offline detection, refusal, size and SHA-256 rejection.'
}finally{Remove-Item -LiteralPath $root -Recurse -Force}
