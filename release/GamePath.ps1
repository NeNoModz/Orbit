function Resolve-OrbitGame([string]$Path) {
    $Path=$Path.Trim().Trim('"')
    if(!$Path -or $Path -match '[\r\n]'){throw 'Select the game folder or game_scarlett_master.exe.'}
    $item=Get-Item -LiteralPath $Path -ErrorAction Stop
    $selected=''
    if($item.PSIsContainer){$dir=$item.FullName}
    else{
        $dir=$item.DirectoryName
        if($item.Name -ne 'MicrosoftGame.Config'){$selected=$item.Name}
    }
    $cfg=Join-Path $dir 'MicrosoftGame.Config'
    $exe='game_scarlett_master.exe'
    $id='00000000'
    if(Test-Path -LiteralPath $cfg -PathType Leaf){
        $doc=New-Object System.Xml.XmlDocument
        $doc.XmlResolver=$null
        $doc.Load($cfg)
        $title=$doc.SelectSingleNode("/*[local-name()='Game']/*[local-name()='TitleId']")
        if($title -and $title.InnerText.Trim() -match '^[0-9A-Fa-f]{1,8}$'){
            $id=$title.InnerText.Trim().ToUpperInvariant().PadLeft(8,'0')
        }
    }
    if($selected -and $selected -ne $exe){throw "Choose $exe in the game folder."}
    if(!(Test-Path -LiteralPath (Join-Path $dir $exe) -PathType Leaf)){
        throw "Open the folder containing $exe. You can also select the executable directly."
    }
    [pscustomobject]@{Dir=$dir; Exe=$exe; TitleId=$id}
}
