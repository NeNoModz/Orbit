param($Resolver="$PSScriptRoot/release/GamePath.ps1")
$ErrorActionPreference='Stop'
. $Resolver
$tmp=Join-Path ([IO.Path]::GetTempPath()) ("Orbit "+[guid]::NewGuid()+" [Game]")
[void][IO.Directory]::CreateDirectory($tmp)
try {
    $exe=Join-Path $tmp 'game_scarlett_master.exe'
    $cfg=Join-Path $tmp 'MicrosoftGame.Config'
    [IO.File]::WriteAllText($exe,'')
    foreach($path in $exe,$tmp,('"' + $exe + '"')){
        $r=Resolve-OrbitGame $path
        if($r.Dir -ne $tmp -or $r.Exe -ne 'game_scarlett_master.exe' -or $r.TitleId -ne '00000000'){throw 'Direct selection failed'}
    }
    [IO.File]::WriteAllText($cfg,'<Game><Executable Id="game" Name="game_scarlett_master.exe"/><TitleId>abc12345</TitleId></Game>')
    foreach($path in $exe,$cfg,$tmp){
        if((Resolve-OrbitGame $path).TitleId -ne 'ABC12345'){throw 'Save ID mismatch'}
    }
    $other=Join-Path $tmp 'Other.exe'
    [IO.File]::WriteAllText($other,'')
    $rejected=$false
    try{Resolve-OrbitGame $other}catch{$rejected=$true}
    if(!$rejected){throw 'Wrong EXE accepted'}
    $sub=Join-Path $tmp 'Aurora'
    [void][IO.Directory]::CreateDirectory($sub)
    if((Find-OrbitGame $sub '') -ne $tmp -or (Find-OrbitGame $tmp '') -ne $tmp){throw 'Detection failed'}
    [IO.File]::WriteAllText((Join-Path $sub 'game_scarlett_master.exe'),'')
    if((Find-OrbitGame $sub $tmp) -ne $tmp){throw 'Saved path changed'}
    'Path checks passed'
}finally{[IO.Directory]::Delete($tmp,$true)}
