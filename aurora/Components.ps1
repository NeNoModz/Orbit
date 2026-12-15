# Shared by the window and headless Play. Reading the catalog and checking
# local status do not contact the network. No persistent consent or telemetry.
function Get-AuroraCatalog {
    function Asset($uri,$size,$sha,$target){
        [pscustomobject]@{Uri=$uri;Bytes=[long]$size;Sha=$sha;Target=$target}
    }
    function Item($id,$title,$need,$version,$source,$terms,$files,$assets,$extract=@{},$manual=''){
        [pscustomobject]@{Id=$id;Title=$title;Need=$need;Version=$version;Source=$source;Terms=$terms
            Files=@($files);Assets=@($assets);Extract=$extract;Manual=$manual}
    }
    $agility='https://www.nuget.org/packages/Microsoft.Direct3D.D3D12/1.621.0'
    Item agility 'Microsoft DirectX Agility SDK' 'Required for Play' '1.621.0' $agility "$agility/License" 'bin\D3D12\D3D12Core.dll' @(
        Asset 'https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.621.0/microsoft.direct3d.d3d12.1.621.0.nupkg' 35577910 '560FB6B1904812529FB505A71840674EC1F34BBE48FBA47729170370CDAF0141' ''
    ) @{
        'build/native/bin/x64/D3D12Core.dll'='bin\D3D12\D3D12Core.dll'
        'build/native/bin/x64/d3d12SDKLayers.dll'='bin\D3D12\d3d12SDKLayers.dll'
    }
    $intel='https://github.com/intel/xess'
    Item xess 'Intel XeSS' 'XeSS upscaling, frame generation and XeLL' '3.0.2' "$intel/releases/tag/v3.0.2" "$intel/blob/v3.0.2/LICENSE.txt" @('bin\xess\libxess.dll','bin\xess\libxess_fg.dll','bin\xess\libxell.dll') @(
        Asset "$intel/releases/download/v3.0.2/XeSS_SDK_3.0.2.zip" 76839749 '88B8A373F30E33F3558A77A93E634F11B8132FC3047EA1A8EDEEAD32B8471990' ''
    ) @{
        'bin/libxess.dll'='bin\xess\libxess.dll'
        'bin/libxess_fg.dll'='bin\xess\libxess_fg.dll'
        'bin/libxell.dll'='bin\xess\libxell.dll'
        'LICENSE.txt'='bin\xess\LICENSE-XeSS.txt'
    }
    $amd='GPUOpen-LibrariesAndSDKs/FidelityFX-SDK'
    $rev='7539ae8b6568ad29ed78a753404351daf3b5cca7'
    $base="https://raw.githubusercontent.com/$amd/$rev/Kits/FidelityFX"
    $fsr=@(
        Asset "$base/signedbin/amd_fidelityfx_loader_dx12.dll" 39184 'E2191D3C0828BE45EB8AFFD4E3EC0378F2293ADC345B772A7170EDCF3B021ECB' 'bin\fsr\amd_fidelityfx_loader_dx12.dll'
        Asset "$base/signedbin/amd_fidelityfx_upscaler_dx12.dll" 57664272 'AAD4FCCCCB29084A655F9A4F9F613BD22C8C03FB4A0F8840148CC6543B4CCACE' 'bin\fsr\amd_fidelityfx_upscaler_dx12.dll'
        Asset "$base/signedbin/amd_fidelityfx_framegeneration_dx12.dll" 29679376 'E6843252F58B0341A0D80F6A20BC0D840643EE95BC48C22CAC08745344577BB6' 'bin\fsr\amd_fidelityfx_framegeneration_dx12.dll'
        Asset "$base/docs/license.md" 65770 '32357259B965D6A8001E9E508BA60EDA6034027C5923A7D226FFBAFF813C2BFB' 'licenses\AMD.md'
    )
    Item fsr 'AMD FidelityFX' 'FSR upscaling, FSR frame generation and XeSS fallback' '7539ae8' "https://github.com/$amd/tree/$rev" "https://github.com/$amd/blob/$rev/Kits/FidelityFX/docs/license.md" $fsr[0..2].Target $fsr
    $sdl='https://github.com/libsdl-org/SDL'
    Item sdl 'SDL3' 'Controller support' '3.4.20' "$sdl/releases/tag/release-3.4.20" "$sdl/blob/release-3.4.20/LICENSE.txt" 'bin\SDL3.dll' @(
        Asset "$sdl/releases/download/release-3.4.20/SDL3-3.4.20-win32-x64.zip" 1166032 '368BED8B24E44AD9EA372990814F2343FCFB9E468ABB7F8F4A3BC146C7304752' ''
    ) @{'SDL3.dll'='bin\SDL3.dll';'LICENSE.txt'='licenses\SDL.txt'}
    # Model file pins computed against the immutable NVIDIA tree. NGX core
    # comes from the installed driver; never install a driver here.
    $nvidia='9981c6350dc58c0ce21f024fd65e31e851c31689'
    $models="https://raw.githubusercontent.com/NVIDIA/DLSS/$nvidia/lib/Windows_x86_64/rel"
    Item dlss 'NVIDIA DLSS models' 'Optional DLSS SR / FG integration. Requires compatible NVIDIA driver with NGX.' '9981c63' "https://github.com/NVIDIA/DLSS/tree/$nvidia" "https://github.com/NVIDIA/DLSS/blob/$nvidia/LICENSE.txt" @('bin\dlss\nvngx_dlss.dll','bin\dlss\nvngx_dlssg.dll') @(
        Asset "$models/nvngx_dlss.dll" 58956912 'd00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e' 'bin\dlss\nvngx_dlss.dll'
        Asset "$models/nvngx_dlssg.dll" 7506544 '8d59d49b36410dd6b62fef2503a5871d347415bd85d943fa0848563a95dd50c7' 'bin\dlss\nvngx_dlssg.dll'
    )
    $uw='https://github.com/outcome/VI-Ultrawide'
    Item ultrawide 'VI Ultrawide' 'Optional ultrawide mode' '0.1.6' "$uw/releases/tag/v0.1.6" "$uw/blob/master/LICENSE" 'ultrawide\ultrawide-mod.dll' @(
        Asset "$uw/releases/download/v0.1.6/dxgi.dll" 414720 '668A2831C01467D7D9375156E5836AEFAF5FCB9A94F9C850ECAC63C3BA7E41DA' 'ultrawide\ultrawide-mod.dll'
    )
    $six='https://github.com/traidy2222/sixm'
    Item sixm 'sixm' 'Optional multiplayer with Mods enabled' 'p11.196' "$six/releases/tag/p11.196" "$six/blob/main/LICENSE" @('sixm\mods\sixm_host.dll','sixm\mods\sixm\sixm.dll') @(
        Asset "$six/releases/download/p11.196/sixm_host.dll" 1090048 '0e30e4733f943bace4a039a78007200b9343ac54c699149107429345352525f6' 'sixm\mods\sixm_host.dll'
        Asset "$six/releases/download/p11.196/sixm.dll" 23913472 'e6b7b96011c2012e5ddfb03f555919d36947d41a0c16043b150eeb985b84569d' 'sixm\mods\sixm\sixm.dll'
    )
    $vise='https://github.com/letilav0/VISE'
    Item vise 'VISE' 'Optional mod menu' '0.3.1' "$vise/releases/tag/v0.3.1" "$vise/blob/main/LICENSE" @('vise\vise_core.dll','vise\xinput1_4.dll','vise\plugins\vise-menu.asi') @(
        Asset "$vise/releases/download/v0.3.1/VISE-Runner-Bundle-0.3.1-windows-x64.zip" 3493386 '22FF9FFBA72709A61097597B82C5112A81E2294E123D322492BD9913B0493031' 'downloads\VISE-0.3.1.zip'
    ) @{} 'Extract the Runner bundle contents into vise. Keep your scripts.'
    $ker='https://github.com/ACDevkit/Kerosene'
    Item kerosene 'Kerosene' 'Optional mod menu with Mods enabled' '0.10.1-alpha' "$ker/releases/tag/v0.10.1-alpha" "$ker/blob/main/LICENSE" @('kerosene\mods\ViceHook.dll','kerosene\mods\Kerosene.asi') @(
        Asset "$ker/releases/download/v0.10.1-alpha/Kerosene-0.10.1-alpha-larp.zip" 2720281 'EAE4D5C6810EFA65087279B0241FBA6A45CDFAA9B43CEE0549D60D37D0FEF537' 'downloads\Kerosene-0.10.1.zip'
    ) @{} 'Extract the mods directory under kerosene.'
    $opti='https://github.com/optiscaler/OptiScaler'
    Item opti 'OptiScaler' 'Optional XeSS or ANR OptiScaler modes' '0.9.5' "$opti/releases/tag/v0.9.5" "$opti/blob/master/LICENSE" @('optiscaler\OptiScaler.dll','optiscaler\OptiScaler.ini') @(
        Asset "$opti/releases/download/v0.9.5/Optiscaler_0.9.5-final.20261116.7z" 70418897 '77e3ed76bed04e1fb32bacb5a72799ff172f3da22ed5231c0cf3e84fe6761662' 'downloads\OptiScaler-0.9.5.7z'
    ) @{} 'Extract the distribution under optiscaler. Do not replace a personal installation in bin.'
    $anr='https://github.com/apex-compute/ANR'
    Item anr 'ANR frame generation' 'Optional ANR mode with OptiScaler' 'FG-V.B20' "$anr/releases/tag/FG-V.B20" $anr 'bin\OptiScaler\custom\Apex Neural Rendering FG\dlssg\nvngx_dlssg.dll' @(
        Asset "$anr/releases/download/FG-V.B20/anr-fg-V.B20-addon.zip" 4130422 '750885D982B0E58E815004DA698999F3B85F20C84A28C33CC15AE54E555F70AE' 'downloads\ANR-V.B20.zip'
    ) @{} 'Terms unknown. Check the publisher before use. Extract Apex Neural Rendering FG under bin\OptiScaler\custom.'
    $radio='https://github.com/kunaiss/GTA-6-Custom-Radio-Station'
    Item radio 'Custom Radio Station' 'Optional VISE plugin' '1.5.1' "$radio/releases/tag/v1.5.1" $radio 'bin\plugins\*Radio*.asi' @(
        Asset "$radio/releases/download/v1.5.1/GTA6-Custom-Radio.zip" 16778840 'A2DE59A442A136E3664E187F35A8416FD2FD13E741DF7FC708A5EF56D2DA09CA' 'downloads\Custom-Radio-1.5.1.zip'
    ) @{} 'Terms unknown. Check the publisher before use. Place the ASI and matching directory in bin\plugins. Keep music and settings.'
}

function Get-AuroraStatus($Component,$InstallRoot){
    $found=$null
    foreach($relative in $Component.Files){
        $path=Join-Path $InstallRoot $relative
        $file=if($Component.Id -eq 'radio'){
            Get-ChildItem -LiteralPath (Join-Path $InstallRoot 'bin\plugins') -Filter '*Radio*.asi' -File -ErrorAction SilentlyContinue | Select-Object -First 1
        }else{Get-Item -LiteralPath $path -ErrorAction SilentlyContinue}
        if(!$file -or $file.PSIsContainer -or !$file.Length){return 'Missing'}
        if(!$found){$found=$file}
    }
    $v=[string]$found.VersionInfo.FileVersion
    if($Component.Id -eq 'agility' -and !$v.StartsWith('1.621.0.')){return "Needs repair ($v)"}
    if($v){return "Present ($v)"}
    return 'Present (version unavailable)'
}

function Test-AuroraPayload($File,$Asset){
    if((Get-Item -LiteralPath $File).Length -ne $Asset.Bytes){throw 'Unexpected component size. No installation.'}
    if((Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash -ne $Asset.Sha){throw 'Component SHA-256 mismatch. No installation.'}
}

function Request-AuroraConsent($Component,$InstallRoot){
    $size=[math]::Round(($Component.Assets | Measure-Object Bytes -Sum).Sum/1MB,1)
    $targets=if($Component.Extract.Count){$Component.Extract.Values}else{$Component.Assets.Target}
    $summary=@($Component.Need,"Download $($Component.Version) ($size MiB) from:",$Component.Source,'', 'Review the publisher terms before accepting:', $Component.Terms,'',$Component.Manual,"Destination: $InstallRoot",($targets -join ', '),'','Only continue if you agree to the applicable terms. Replace these component files?') -join [Environment]::NewLine
    Add-Type -AssemblyName System.Windows.Forms
    $dialog=[Windows.Forms.Form]::new()
    try{
        $dialog.Text="Aurora  /  $($Component.Title)"
        $dialog.StartPosition='CenterScreen'
        $dialog.ClientSize=[Drawing.Size]::new(620,450)
        $dialog.FormBorderStyle='FixedDialog'
        $dialog.MaximizeBox=$false
        $body=[Windows.Forms.RichTextBox]::new()
        $body.SetBounds(16,16,588,342)
        $body.ReadOnly=$true
        $body.BackColor=[Drawing.Color]::White
        $body.DetectUrls=$true
        $body.Text=$summary
        $body.Add_LinkClicked({
            param($sender,$eventArgs)
            if($eventArgs.LinkText -in $Component.Source,$Component.Terms){Start-Process -FilePath $eventArgs.LinkText}
        })
        $accept=[Windows.Forms.CheckBox]::new()
        $accept.SetBounds(16,365,580,32)
        $accept.Text='I have reviewed the publisher information and agree to the applicable terms.'
        $get=[Windows.Forms.Button]::new()
        $get.SetBounds(470,404,134,32)
        $get.Text='Download'
        $get.Enabled=$false
        $get.DialogResult='OK'
        $accept.Add_CheckedChanged({$get.Enabled=$this.Checked})
        $cancel=[Windows.Forms.Button]::new()
        $cancel.SetBounds(326,404,134,32)
        $cancel.Text='Cancel'
        $cancel.DialogResult='Cancel'
        $dialog.CancelButton=$cancel
        $dialog.Controls.AddRange(@($body,$accept,$get,$cancel))
        return ($dialog.ShowDialog() -eq 'OK' -and $accept.Checked)
    }finally{$dialog.Dispose()}
}

function Show-AuroraComponentFailure($Message,$Title){
    [void][Windows.Forms.MessageBox]::Show($Message,$Title,'OK','Warning')
}

function Install-AuroraComponent([string]$Id,[string]$InstallRoot,[switch]$Repair){
    $component=Get-AuroraCatalog | Where-Object Id -eq $Id
    if(!$component){throw "Unknown component: $Id"}
    $ready=(Get-AuroraStatus $component $InstallRoot) -like 'Present*'
    if($ready -and !$Repair){return $true}
    if(!(Request-AuroraConsent $component $InstallRoot)){return $false}
    $scratch=Join-Path $InstallRoot ('.aurora-component-'+[guid]::NewGuid().ToString('N'))
    $pending=[ordered]@{}
    $changed=[Collections.Generic.List[object]]::new()
    $ProgressPreference='SilentlyContinue'
    try{
        [void][IO.Directory]::CreateDirectory($scratch)
        [Net.ServicePointManager]::SecurityProtocol=[Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
        foreach($asset in $component.Assets){
            $download=Join-Path $scratch ([guid]::NewGuid().ToString('N'))
            Invoke-WebRequest -UseBasicParsing -Uri $asset.Uri -OutFile $download -TimeoutSec 900 -Headers @{'User-Agent'='aurora-launcher'} -ErrorAction Stop
            Test-AuroraPayload $download $asset
            if($asset.Target){$pending[$asset.Target]=$download;continue}
            Add-Type -AssemblyName System.IO.Compression.FileSystem
            $zip=[IO.Compression.ZipFile]::OpenRead($download)
            try{
                foreach($pair in $component.Extract.GetEnumerator()){
                    $entry=$zip.GetEntry($pair.Key)
                    if(!$entry -or !$entry.Length){throw "Required file missing: $($pair.Key)"}
                    $file=Join-Path $scratch ([guid]::NewGuid().ToString('N'))
                    [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$file)
                    $pending[$pair.Value]=$file
                }
            }finally{$zip.Dispose()}
        }
        # No package file is replaced until all assets verify. Archive entry
        # names never become filesystem paths. Backups stay on this volume.
        foreach($relative in $pending.Keys){
            $target=Join-Path $InstallRoot $relative
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
            $backup=$null
            if([IO.File]::Exists($target)){
                $backup=Join-Path $scratch ([guid]::NewGuid().ToString('N'))
                [IO.File]::Replace($pending[$relative],$target,$backup)
            }else{[IO.File]::Move($pending[$relative],$target)}
            $changed.Add(@{Path=$target;Backup=$backup})
        }
        if($component.Manual){
            [void][Windows.Forms.MessageBox]::Show("Verified file: $target$([Environment]::NewLine)$($component.Manual)",$component.Title)
            return $false
        }
        if((Get-AuroraStatus $component $InstallRoot) -notlike 'Present*'){throw 'Installed component did not pass the local status check.'}
        return $true
    }catch{
        $failure=$_.Exception.Message
        try{
            for($i=$changed.Count-1;$i -ge 0;$i--){
                $file=$changed[$i]
                if($file.Backup){[IO.File]::Replace($file.Backup,$file.Path,($file.Backup+'.discard'))}else{[IO.File]::Delete($file.Path)}
            }
        }catch{$failure+=" Restore original files from $scratch."; $scratch=$null}
        Show-AuroraComponentFailure $failure $component.Title
        return $false
    }finally{if($scratch -and [IO.Directory]::Exists($scratch)){Remove-Item -LiteralPath $scratch -Recurse -Force -ErrorAction SilentlyContinue}}
}
