# Aurora management tools. Feature review: ByBogdy/victory-bogdy launcher 1.7.3
# (8fbff64, GPL-3.0-or-later). Original implementation for Aurora's layout.
$ErrorActionPreference='Stop'
function Get-AuroraDataPath([string]$Root,[string]$Game){
    $title=Resolve-OrbitGame $Game
    if($title.TitleId -notmatch '^[0-9A-Fa-f]{8}$' -or $title.TitleId -eq '00000000'){throw 'Select a valid game folder first.'}
    Join-Path $Root "data/$($title.TitleId)"
}
function Assert-AuroraStopped([string]$Root){
    if(Get-AuroraRuntime $Root){throw 'Close the game before changing saves, caches, or versions.'}
}
function Get-AuroraTreeSize([string]$Path){
    if(!(Test-Path -LiteralPath $Path)){return [long]0}
    [long](Get-ChildItem -LiteralPath $Path -Recurse -File -Force | Measure-Object Length -Sum).Sum
}
function Copy-AuroraTree([string]$Source,[string]$Destination){
    # Never follow a junction/symlink into unrelated files.
    if(!(Test-Path -LiteralPath $Source -PathType Container)){return}
    $src=[IO.Path]::GetFullPath($Source).TrimEnd([char[]]@('\','/'))+[IO.Path]::DirectorySeparatorChar
    $dst=[IO.Path]::GetFullPath($Destination).TrimEnd([char[]]@('\','/'))+[IO.Path]::DirectorySeparatorChar
    if($dst.StartsWith($src,[StringComparison]::OrdinalIgnoreCase)){throw 'Backup destination cannot be inside its source.'}
    $items=@(Get-Item -LiteralPath $Source)+@(Get-ChildItem -LiteralPath $Source -Recurse -Force)
    if(@($items | Where-Object {$_.Attributes -band [IO.FileAttributes]::ReparsePoint}).Count){throw 'Linked directories are not supported in backups.'}
    New-Item -ItemType Directory -Path $Destination -Force | Out-Null
    Get-ChildItem -LiteralPath $Source -Force | Copy-Item -Destination $Destination -Recurse -Force
}
function Backup-AuroraSaves([string]$Root,[string]$Data){
    Assert-AuroraStopped $Root
    $source=Join-Path $Data 'saves'
    if(!(Test-Path -LiteralPath $source -PathType Container)){throw 'No saved games found.'}
    $out=Join-Path $Root ('backups/saves-'+[DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss')+'-'+[guid]::NewGuid().ToString('N').Substring(0,6))
    Copy-AuroraTree $source $out
    return $out
}
function Restore-AuroraSaves([string]$Root,[string]$Data,[string]$Source){
    Assert-AuroraStopped $Root
    if(!(Test-Path -LiteralPath $Source -PathType Container)){throw 'Choose a saved-game backup directory.'}
    $target=Join-Path $Data 'saves'
    if([IO.Path]::GetFullPath($Source).TrimEnd([char[]]@('\','/')) -eq [IO.Path]::GetFullPath($target).TrimEnd([char[]]@('\','/'))){throw 'Select a saved-game backup, not the active saves.'}
    # Stage and validate before touching live data; retain rollback directory.
    $stage=Join-Path $Data ('saves-stage-'+[guid]::NewGuid().ToString('N'))
    Copy-AuroraTree $Source $stage
    try{
        if(Test-Path -LiteralPath $target){
            [void](Backup-AuroraSaves $Root $Data)
            Move-Item -LiteralPath $target -Destination ($target+'.before-'+[guid]::NewGuid().ToString('N'))
        }
        Move-Item -LiteralPath $stage -Destination $target
    }finally{if(Test-Path -LiteralPath $stage){Remove-Item -LiteralPath $stage -Recurse -Force}}
}
function Expand-AuroraCheckedZip([string]$Archive,[string]$Destination){
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip=[IO.Compression.ZipFile]::OpenRead($Archive)
    try{
        $base=[IO.Path]::GetFullPath($Destination).TrimEnd('\','/')+[IO.Path]::DirectorySeparatorChar
        $total=[long]0
        foreach($entry in $zip.Entries){
            $name=$entry.FullName.Replace('\','/')
            if($name -match '(^/|(^|/)\.\.(/|$)|:)' -or $name.Contains([char]0)){throw 'Unsafe archive path.'}
            $full=[IO.Path]::GetFullPath((Join-Path $Destination $name))
            if(!$full.StartsWith($base,[StringComparison]::OrdinalIgnoreCase)){throw 'Archive escapes destination.'}
            $type=($entry.ExternalAttributes -shr 16) -band 0xF000
            if($type -eq 0xA000){throw 'Archive links are not supported.'}
            $total+=$entry.Length
            if($total -gt 8GB){throw 'Archive exceeds 8 GiB extraction limit.'}
        }
        foreach($entry in $zip.Entries){
            $out=Join-Path $Destination $entry.FullName
            if($entry.FullName.EndsWith('/')){New-Item -ItemType Directory -Force $out | Out-Null;continue}
            New-Item -ItemType Directory -Force ([IO.Path]::GetDirectoryName($out)) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$out,$false)
        }
    }finally{$zip.Dispose()}
}
function Test-AuroraManifest([string]$Root,[switch]$StrictInventory){
    $file=Join-Path $Root 'SHA256SUMS.txt'
    if(!(Test-Path -LiteralPath $file -PathType Leaf)){throw 'Package manifest is missing.'}
    $base=[IO.Path]::GetFullPath($Root).TrimEnd([char[]]@('\','/'))+[IO.Path]::DirectorySeparatorChar
    $seen=@{}
    foreach($line in Get-Content -LiteralPath $file){
        if($line -notmatch '^([0-9a-fA-F]{64})  (.+)$'){throw 'Malformed package manifest.'}
        $hash=$Matches[1];$relative=$Matches[2]
        $path=[IO.Path]::GetFullPath((Join-Path $Root $relative))
        if(!$path.StartsWith($base,[StringComparison]::OrdinalIgnoreCase)){throw 'Manifest escapes package.'}
        $key=$path.Substring($base.Length).Replace('\','/')
        if($seen.ContainsKey($key)){throw "Duplicate manifest entry: $relative"}
        $seen[$key]=$true
        if(!(Test-Path -LiteralPath $path -PathType Leaf) -or (Get-Item -LiteralPath $path).Attributes -band [IO.FileAttributes]::ReparsePoint){throw "Missing or linked file: $relative"}
        if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $hash){throw "Checksum mismatch: $relative"}
    }
    foreach($required in 'Aurora.cmd','bin/Aurora.exe'){
        if(!$seen.ContainsKey($required)){throw "Package manifest lacks $required"}
    }
    if($StrictInventory){
        foreach($item in Get-ChildItem -LiteralPath $Root -Recurse -Force){
            if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Package contains a reparse point.'}
            if($item.PSIsContainer){continue}
            $relative=$item.FullName.Substring($base.Length).Replace('\','/')
            if($relative -ne 'SHA256SUMS.txt' -and !$seen.ContainsKey($relative)){throw "Unmanifested package file: $relative"}
        }
    }
    return $true
}
function Get-AuroraReleases {
    $all=Invoke-RestMethod -Uri 'https://api.github.com/repos/NeNoModz/Orbit/releases?per_page=50' -Headers @{'User-Agent'='Aurora/0.3.0'}
    @($all | Where-Object {!$_.draft})
}
function Install-AuroraVersion([string]$Root,$Release){
    Assert-AuroraStopped $Root
    if($Release.tag_name -notmatch '^[A-Za-z0-9][A-Za-z0-9._-]*$' -or $Release.tag_name.EndsWith('.')){throw 'Unsupported release name.'}
    $asset=@($Release.assets | Where-Object {$_.name -match '^Aurora.*Windows.*\.zip$' -and $_.name -notmatch 'Update|Capture'})
    if($asset.Count -ne 1){throw 'This release needs manual installation; no unique full Windows package.'}
    $asset=$asset[0]
    if($asset.browser_download_url -notmatch '^https://github\.com/NeNoModz/Orbit/releases/download/'){throw 'Unexpected download source.'}
    if($asset.digest -notmatch '^sha256:([0-9a-f]{64})$'){throw 'Release has no GitHub SHA-256 digest. Use manual installation.'}
    $expected=$Matches[1];$versions=Join-Path $Root 'versions'
    New-Item -ItemType Directory -Force $versions | Out-Null
    $dest=Join-Path $versions $Release.tag_name
    if(Test-Path -LiteralPath $dest){throw 'Version already installed; use Open version.'}
    $temp=Join-Path $versions ('.stage-'+[guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $temp | Out-Null
    try{
        $zip=Join-Path $temp 'package.zip'
        Invoke-WebRequest -UseBasicParsing -Uri $asset.browser_download_url -OutFile $zip
        if((Get-FileHash -LiteralPath $zip).Hash -ne $expected){throw 'Release download checksum mismatch.'}
        $unpack=Join-Path $temp 'unpacked'
        Expand-AuroraCheckedZip $zip $unpack
        [void](Test-AuroraManifest $unpack -StrictInventory)
        if(!(Test-Path -LiteralPath (Join-Path $unpack 'Aurora.cmd'))){throw 'Package has no normal launcher.'}
        Move-Item -LiteralPath $unpack -Destination $dest
        return $dest
    }finally{Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue}
}
function Set-AuroraSetting([string]$File,[string]$Key,[string]$Value){
    if($Key -notmatch '^[a-z_0-9]+$' -or $Value -match '[\r\n]'){throw 'Invalid setting.'}
    $lines=if(Test-Path -LiteralPath $File){@(Get-Content -LiteralPath $File -Encoding UTF8)}else{@()}
    $lines=@($lines | Where-Object {$_ -notmatch ('^\s*'+[regex]::Escape($Key)+'\s*=')})
    $lines+= "$Key = $Value"
    $dir=[IO.Path]::GetDirectoryName($File);New-Item -ItemType Directory -Force $dir | Out-Null
    $tmp=$File+'.'+[guid]::NewGuid().ToString('N')+'.tmp'
    [IO.File]::WriteAllLines($tmp,[string[]]$lines,[Text.UTF8Encoding]::new($false))
    if(Test-Path -LiteralPath $File){[IO.File]::Replace($tmp,$File,$File+'.bak')}else{[IO.File]::Move($tmp,$File)}
    $owned=Join-Path $dir 'aurora-managed-keys.txt'
    $keys=@(if(Test-Path -LiteralPath $owned){Get-Content -LiteralPath $owned})
    if($Key -notin $keys){
        $marker=$owned+'.'+[guid]::NewGuid().ToString('N')+'.tmp'
        [IO.File]::WriteAllLines($marker,[string[]]@($keys+$Key),[Text.UTF8Encoding]::new($false))
        if(Test-Path -LiteralPath $owned){[IO.File]::Replace($marker,$owned,$owned+'.bak')}else{[IO.File]::Move($marker,$owned)}
    }
}
function Get-AuroraSettings([string]$File){
    $values=@{}
    if(Test-Path -LiteralPath $File){foreach($line in Get-Content -LiteralPath $File -Encoding UTF8){if($line -match '^\s*([a-z_0-9]+)\s*=\s*(.*?)\s*$'){$values[$Matches[1]]=$Matches[2]}}}
    $values
}
function Get-AuroraPerformance([string]$Root){
    $logs=@(Get-ChildItem -LiteralPath (Join-Path $Root 'logs') -Filter '*.log*' -File -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 12)
    foreach($file in $logs){
        $samples=@();foreach($line in Get-Content -LiteralPath $file.FullName -Tail 10000){
            if($line -match ': ([0-9.]+) fps, ([0-9.]+) ms/frame.*?, ([0-9]+) draws/frame'){
                $samples+= [pscustomobject]@{fps=[double]::Parse($Matches[1],[Globalization.CultureInfo]::InvariantCulture);ms=[double]::Parse($Matches[2],[Globalization.CultureInfo]::InvariantCulture);draws=[int]$Matches[3]}
            }
        }
        if(!$samples.Count){continue}
        $ordered=@($samples.fps | Sort-Object);$i=[int][math]::Floor($ordered.Count/2)
        $median=if($ordered.Count%2){$ordered[$i]}else{($ordered[$i-1]+$ordered[$i])/2}
        [pscustomobject]@{Run=$file.Name;Samples=$samples.Count;MedianLoggedFPS=[math]::Round($median,1);AverageDraws=[int](($samples.draws | Measure-Object -Average).Average);Path=$file.FullName}
    }
}
function Get-AuroraPcSummary {
    $cpu=Get-CimInstance Win32_Processor | Select-Object -First 1
    $pc=Get-CimInstance Win32_ComputerSystem
    $gpu=@(Get-CimInstance Win32_VideoController | ForEach-Object {"$($_.Name) / driver $($_.DriverVersion)"})
    "CPU: $($cpu.Name)`nMemory: $([math]::Round($pc.TotalPhysicalMemory/1GB,1)) GiB`nGPU: $($gpu -join '; ')`nWindows: $([Environment]::OSVersion.Version)`nThese are hardware facts, not an FPS prediction."
}
