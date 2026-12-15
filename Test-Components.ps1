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

    # Real zip handling with synthetic contents. No production URL or payload.
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $payload=Join-Path $root 'payload'
    [void][IO.Directory]::CreateDirectory($payload)
    [IO.File]::WriteAllText("$payload\first",'new')
    [IO.File]::WriteAllText("$payload\second",'second')
    [IO.File]::WriteAllText("$payload\ignored",'not selected')
    $fixtureZip=Join-Path $root 'fixture.zip'
    [IO.Compression.ZipFile]::CreateFromDirectory($payload,$fixtureZip)
    $fixtureItem=[pscustomobject]@{
        Id='fixture';Title='Fixture';Files=@('first.bin','second.bin')
        Assets=@(@{Uri='fixture';Bytes=(Get-Item $fixtureZip).Length;Sha=(Get-FileHash $fixtureZip).Hash})
        Extract=[ordered]@{first='first.bin';second='second.bin'}
    }
    function Get-AuroraCatalog { $fixtureItem }
    function Request-AuroraConsent { $script:prompts++; $true }
    function Invoke-WebRequest {
        param($Uri,$OutFile,[switch]$UseBasicParsing,$TimeoutSec,$Headers,$ErrorAction)
        if($Uri -ne 'fixture' -or $prompts -ne (13+$network)){throw 'Unapproved fixture request'}
        $script:network++
        Copy-Item -LiteralPath $fixtureZip -Destination $OutFile
    }
    function Show-AuroraComponentFailure($Message,$Title){$script:reported=$Message}
    [IO.File]::WriteAllText("$root\first.bin",'old')
    # Force the second file move to fail after the first file was replaced.
    [void][IO.Directory]::CreateDirectory("$root\second.bin")
    if(Install-AuroraComponent fixture $root){throw 'Partial install succeeded'}
    if(!$reported -or [IO.File]::ReadAllText("$root\first.bin") -ne 'old'){throw "Rollback failed: $reported"}
    [IO.Directory]::Delete("$root\second.bin")
    if(!(Install-AuroraComponent fixture $root)){throw "Install failed: $reported"}
    if([IO.File]::ReadAllText("$root\first.bin") -ne 'new' -or [IO.File]::ReadAllText("$root\second.bin") -ne 'second'){throw 'Wrong fixture contents'}
    if(!(Install-AuroraComponent fixture $root -Repair) -or $network -ne 3 -or $prompts -ne 15){throw 'Explicit repair must confirm again'}
    if((Test-Path "$root\ignored") -or (Get-ChildItem -LiteralPath $root -Filter '.aurora-component-*' -Force)){throw 'Unexpected fixture leftovers'}
    Write-Output 'Verified accepted ZIP install, rollback after partial replace, repair consent and cleanup.'
}finally{Remove-Item -LiteralPath $root -Recurse -Force}
