# Orbit's optional menu. Only launcher-owned binaries are removed on Off.
function Set-OrbitModMenu {
    [CmdletBinding()]
    param([Parameter(Mandatory)][string]$Root, [Parameter(Mandatory)][bool]$Enabled)
    $live=Join-Path $Root 'bin/mods'
    $marker=Join-Path $live '.orbit-menu-owned.json'
    $names=@('ViceHook.dll','BogdyMenu.asi')
    if(!$Enabled){
        if(Test-Path -LiteralPath $marker){
            $owned=Get-Content -LiteralPath $marker -Raw | ConvertFrom-Json
            foreach($name in $names){
                $path=Join-Path $live $name
                if(!(Test-Path -LiteralPath $path)){continue}
                if((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $owned.$name){
                    throw "Menu file changed outside Orbit: $path. Close the game and move it aside before disabling."
                }
            }
            foreach($name in $names){Remove-Item -LiteralPath (Join-Path $live $name) -Force -ErrorAction SilentlyContinue}
            Remove-Item -LiteralPath $marker -Force
        }
        return
    }
    $payload=Join-Path $Root 'orbit-menu/payload'
    $manifest=Join-Path $payload 'SHA256SUMS.json'
    if(!(Test-Path -LiteralPath $manifest)){throw 'Orbit menu files are missing. Extract the complete menu update first.'}
    $hashes=Get-Content -LiteralPath $manifest -Raw | ConvertFrom-Json
    foreach($entry in $hashes.PSObject.Properties){
        $rel=$entry.Name
        if([IO.Path]::IsPathRooted($rel) -or $rel -match '(^|[\\/])\.\.([\\/]|$)'){throw 'Invalid menu manifest path'}
        $path=Join-Path $payload $rel
        if(!(Test-Path -LiteralPath $path -PathType Leaf) -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $entry.Value){throw "Menu checksum failed: $rel"}
    }
    foreach($name in $names){
        if(!$hashes.PSObject.Properties["mods/$name"]){throw "Menu manifest missing $name"}
        $path=Join-Path $live $name
        if((Test-Path -LiteralPath $path) -and !(Test-Path -LiteralPath $marker)){throw "Another menu owns $path. Move it aside before enabling Orbit Menu."}
    }
    New-Item -ItemType Directory -Force $live | Out-Null
    $owned=[ordered]@{}
    foreach($name in $names){
        Copy-Item -LiteralPath (Join-Path $payload "mods/$name") -Destination (Join-Path $live $name) -Force
        $owned[$name]=$hashes.PSObject.Properties["mods/$name"].Value
    }
    # Settings and saved NPCs, cars, outfits and bookmarks survive every toggle/update.
    $data=Join-Path $payload 'mods/BogdyMenu'
    foreach($file in Get-ChildItem -LiteralPath $data -Recurse -File){
        $rel=$file.FullName.Substring($data.Length).TrimStart('\','/')
        $dest=Join-Path (Join-Path $live 'BogdyMenu') $rel
        if(Test-Path -LiteralPath $dest){continue}
        New-Item -ItemType Directory -Force (Split-Path -Parent $dest) | Out-Null
        Copy-Item -LiteralPath $file.FullName -Destination $dest
    }
    $owned | ConvertTo-Json | Set-Content -LiteralPath $marker -Encoding UTF8
}
