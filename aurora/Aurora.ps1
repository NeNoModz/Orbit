param([switch]$Test,[switch]$Smoke)
$ErrorActionPreference='Stop'
if(Test-Path -LiteralPath (Join-Path $PSScriptRoot 'GamePath.ps1')){. (Join-Path $PSScriptRoot 'GamePath.ps1')}else{. (Join-Path $PSScriptRoot '../release/GamePath.ps1')}
function Update-Ini($lines,$values){
    $result = foreach($line in $lines){
        if($line -match '^(\w+)=' -and $values.Contains($Matches[1])){continue}
        $line
    }
    $result
    foreach($key in $values.Keys){"$key=$($values[$key])"}
}
function Measure-Capture($rows){
    $times = @(foreach($r in $rows){
        $v=[double]::Parse($r.MsBetweenPresents,[cultureinfo]::InvariantCulture)
        if($v -gt 0 -and $v -lt [double]::PositiveInfinity){$v}
    })
    if($times.Count -lt 100){throw 'Need 100 or more valid MsBetweenPresents values.'}
    $sorted=@($times | Sort-Object)
    $p99=$sorted[[int][math]::Ceiling(.99*$times.Count)-1]
    $p999=$sorted[[int][math]::Ceiling(.999*$times.Count)-1]
    $duration=($times|Measure-Object -Sum).Sum
    $slow=@($times|Where-Object {$_ -gt 50}).Count
    $severe=@($times|Where-Object {$_ -gt 100}).Count
    "{0:N1} FPS   |   p99 {1:N2} ms   |   {2} frames over 50 ms`np99.9 {3:N2} ms   |   worst {4:N2} ms   |   {5} over 100 ms   |   {6:N2} over 50 ms/min`n" -f (1000*$times.Count/$duration),$p99,$slow,$p999,$sorted[-1],$severe,($slow*60000/$duration)
}
if($Test){
    $a=Update-Ini @('X=1','Other=a=b','X=2') @{X='3'}
    if(($a -join ',') -ne 'Other=a=b,X=3'){throw 'INI'}
    $m=Measure-Capture (@([pscustomobject]@{MsBetweenPresents='20'})*98+@([pscustomobject]@{MsBetweenPresents='60'})*2)
    if($m -notmatch 'p99 60.+2 frames'){throw $m}
    $hitch=Measure-Capture (@([pscustomobject]@{MsBetweenPresents='33.33'})*999+@([pscustomobject]@{MsBetweenPresents='160'}) )
    if($hitch -notmatch 'worst 160.+1 over 100'){throw $hitch}
    return $m
}
Add-Type -AssemblyName System.Windows.Forms,System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()
$f=New-Object Windows.Forms.Form
$f.Text='Orbit  /  Aurora 0.12.1'
$f.AutoScroll=$true
$f.ClientSize=New-Object Drawing.Size(674,[Math]::Min(804,[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Height-64))
$f.StartPosition='CenterScreen'
$f.FormBorderStyle='FixedDialog'
$f.MaximizeBox=$false
$f.BackColor=[Drawing.ColorTranslator]::FromHtml('#101625')
$f.ForeColor='White'
$f.Font=New-Object Drawing.Font('Segoe UI',11)
$f.AutoScaleMode='Dpi'
function Item($type,$title,$x,$y,$w,$h){
    $c=New-Object "Windows.Forms.$type"
    $c.SetBounds($x,$y,$w,$h)
    $c.Text=$title
    if($type -ne 'Label'){$c.BackColor=[Drawing.ColorTranslator]::FromHtml('#25324A');$c.ForeColor='White'}
    if($type -eq 'Button'){$c.FlatStyle='Flat';$c.FlatAppearance.BorderSize=0}
    $f.Controls.Add($c)
    return $c
}
function Choice($title,$x,$y,$options,$width=275){
    $null=Item Label $title $x $y $width 25
    $c=Item ComboBox '' $x ($y+26) $width 32
    $c.DropDownStyle='DropDownList'
    $c.Items.AddRange($options)
    $c.SelectedIndex=0
    return $c
}
$logo=Item Label 'A U R O R A' 30 20 300 45
$logo.Font=New-Object Drawing.Font('Segoe UI',22, [Drawing.FontStyle]::Bold)
$logo.ForeColor=[Drawing.ColorTranslator]::FromHtml('#67E8CF')
$null=Item Label 'ORBIT    /    WINDOWS 11' 440 36 200 26
$info=Item Label 'Display detection unavailable' 32 77 590 25
try{
    $gpu=Get-CimInstance Win32_VideoController | Where-Object CurrentHorizontalResolution | Sort-Object CurrentHorizontalResolution -Descending | Select-Object -First 1
    if($gpu){$info.Text="$($gpu.Name)    /    $($gpu.CurrentHorizontalResolution) x $($gpu.CurrentVerticalResolution)    /    $($gpu.CurrentRefreshRate) Hz"}
}catch{}
$mode=Choice 'Output and reconstruction' 32 133 @('4K   /   Quality','1440p   /   Native AA','4K   /   Balanced','4K   /   Ultra Quality')
$up=Choice 'Upscaler' 342 133 @('FSR','XeSS')
$fg=Choice 'Frame generation' 32 216 @('Off','XeSS 2x','FSR 2x')
$rate=Choice 'Game FPS cap' 342 216 @('30','60','Uncapped')
$consoleBox=Choice 'Console profile' 32 299 @('Series X','Series S')
$clarity=Choice 'FSR output sharpening' 342 299 @('0.3   /   Original','0.4   /   Crisp','0.2   /   Soft','Off')
$hint=Item Label '' 32 101 600 28
$hint.ForeColor=[Drawing.ColorTranslator]::FromHtml('#67E8CF')
function Update-Picture {
    $clarity.Enabled=$up.Text -eq 'FSR'
    $hint.Text=@('2560 x 1440 to 4K   /   Original render size',
        '2560 x 1440   /   Native anti-aliasing',
        '2224 x 1248 to 4K   /   Lower GPU load',
        '2960 x 1664 to 4K   /   34% more pixels than Quality')[$mode.SelectedIndex]
}
$mode.Add_SelectedIndexChanged({Update-Picture})
$up.Add_SelectedIndexChanged({Update-Picture})
Update-Picture
$af=Choice 'Texture filtering' 32 365 @('Profile','8x','16x') 175
$distance=Choice 'Object distance' 237 365 @('Profile','1.5') 175
$reflection=Choice 'Reflections' 442 365 @('Profile','High') 175
$detail=Item CheckBox "Experimental texture detail" 32 433 286 29
$cadence=Item CheckBox "FSR 2x timing (experimental)" 326 433 306 29
$cadence.Enabled=$false
$fg.Add_SelectedIndexChanged({$cadence.Enabled=$fg.Text -eq 'FSR 2x'})
$pacing=Item CheckBox "Experimental pacing (short CPU waits, test with FG off)" 32 468 580 29
$preload=Item CheckBox "Learn late graphics pipelines for next launch (experimental)" 32 507 585 30
$vram=Item CheckBox "Release idle graphics memory under pressure (experimental)" 32 547 585 30
$compare=Item Button 'Compare captures' 32 592 275 42
$bench=Item Button 'Jaxe benchmark   /   1080p' 342 592 275 42
$play=Item Button 'Apply profile and play' 32 725 585 52
$play.BackColor=[Drawing.ColorTranslator]::FromHtml('#67E8CF')
$play.ForeColor=[Drawing.ColorTranslator]::FromHtml('#101625')
$compare.Add_Click({
    try{
        $d=New-Object Windows.Forms.OpenFileDialog
        $d.Filter='PresentMon CSV|*.csv'
        $d.Multiselect=$true
        if($d.ShowDialog() -ne 'OK'){return}
        $report=foreach($path in $d.FileNames){
            $rows=Import-Csv -LiteralPath $path
            if(@($rows|Group-Object ProcessID,SwapChainAddress).Count -gt 1){throw 'Filter to a single process and swap chain first.'}
            [IO.Path]::GetFileName($path)
            Measure-Capture $rows
        }
        [void][Windows.Forms.MessageBox]::Show(($report -join [Environment]::NewLine),'Present intervals')
    }catch{[void][Windows.Forms.MessageBox]::Show($_.Exception.Message)}
})
$ini=Join-Path $PSScriptRoot 'jaxe.ini'
$pick=Item Button 'Browse EXE' 32 653 130 42
$browseDir=Item Button 'Folder' 170 653 90 42
$folder=Item TextBox '' 270 659 347 32
$null=Item Label 'Paste the game folder or full executable path above.' 32 697 585 24
if(Test-Path -LiteralPath $ini){
    foreach($line in Get-Content -LiteralPath $ini -Encoding UTF8){
        if($line -match '^GameDir=(.+)$'){$folder.Text=$Matches[1]}
    }
}
$folder.Text=Find-OrbitGame $PSScriptRoot $folder.Text
function Pick-Game($directory){
    if($directory){
        $dialog=New-Object Windows.Forms.FolderBrowserDialog
        $dialog.ShowNewFolderButton=$false
        $dialog.Description='Choose the folder containing the game executable'
    }else{
        $dialog=New-Object Windows.Forms.OpenFileDialog
        $dialog.Filter='Game executable or config|*.exe;MicrosoftGame.Config'
    }
    try{
        if($dialog.ShowDialog() -eq 'OK'){
            $path=if($directory){$dialog.SelectedPath}else{$dialog.FileName}
            $folder.Text=(Resolve-OrbitGame $path).Dir
        }
    }catch{[void][Windows.Forms.MessageBox]::Show($_.Exception.Message)}
    finally{$dialog.Dispose()}
}
$pick.Add_Click({Pick-Game $false})
$browseDir.Add_Click({Pick-Game $true})
function Save-Profile {
    $game=Resolve-OrbitGame $folder.Text
    if($game.TitleId -eq '00000000'){
        $answer=[Windows.Forms.MessageBox]::Show('No usable title ID. Saves use data/00000000 and storage may fail. Restore the original MicrosoftGame.Config beside the EXE for normal saves. Continue anyway?', 'Game configuration missing','YesNo','Warning','Button2')
        if($answer -ne 'Yes'){throw 'Launch canceled. No profile changes saved.'}
    }
    $folder.Text=$game.Dir
    $lines=@()
    if(Test-Path -LiteralPath $ini){$lines=@(Get-Content -LiteralPath $ini -Encoding UTF8)}
    $values=[ordered]@{
        GameDir=$folder.Text; SmoothOnce='5'; ModMenu='Off'; Mods='Off'; Multiplayer='Off'
        Kerosene='Off'; CrashReports='Off'; CacheDir=(Join-Path $PSScriptRoot 'shader-cache')
        Profile='High end'; Compile='Smooth'; Console=$consoleBox.Text; Ultrawide='Off'
        Resolution=@('4K','1440p','4K','4K')[$mode.SelectedIndex]
        UpscaleQuality=@('Quality','Native','Balanced','Ultra Quality')[$mode.SelectedIndex]
        D_lod_scale=$distance.Text; D_reflection_quality=$(if($reflection.SelectedIndex){'high'}else{'Profile'})
        D_upscaler_sharpening=$(if($up.Text -eq 'FSR'){@('0.3','0.4','0.2','off')[$clarity.SelectedIndex]}else{'Profile'})
        Upscaler=$up.Text; FrameGen=$fg.Text; FrameRate=$rate.Text
        FsrVersion='3.1 (FSR 3)'; Overlay='Off'
        AntiLag=$(if($fg.SelectedIndex -eq 1){'Off'}else{'On'})
    }
    $tmp="$ini.$([guid]::NewGuid()).tmp"
    Update-Ini $lines $values | Set-Content -LiteralPath $tmp -Encoding UTF8
    if(Test-Path -LiteralPath $ini){
        [IO.File]::Replace($tmp,$ini,"$ini.bak")
    }else{[IO.File]::Move($tmp,$ini)}
}
function Set-Experiments($benchmark){
    $env:AURORA_VRAM=if($vram.Checked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_PRELOAD=if($preload.Checked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_PACING=if($pacing.Checked -and !$benchmark){"1"}else{"0"}
    $env:AURORA_FSR_CADENCE=if($cadence.Checked -and $fg.Text -eq 'FSR 2x' -and !$benchmark){'1'}else{'0'}
    $env:AURORA_AF=if($benchmark){'1'}else{@('1','8','16')[$af.SelectedIndex]}
    $env:AURORA_DETAIL=if($detail.Checked -and !$benchmark){"1"}else{"0"}
}
function Run-Jaxe($benchmark){
    try{
        $scriptPath=Join-Path $PSScriptRoot 'jaxe.ps1'
        if(Get-Process jaxe -ErrorAction SilentlyContinue){throw 'Close the running game first.'}
        if(!(Test-Path -LiteralPath $scriptPath)){throw 'Extract the full archive first.'}
        Save-Profile
        $arguments='-NoProfile -File "'+$scriptPath+'" -NoGui'
        if($benchmark){$arguments+=' -Benchmark'}
        Set-Experiments $benchmark
        Start-Process -FilePath "$PSHOME\powershell.exe" -WorkingDirectory $PSScriptRoot -ArgumentList $arguments
        $f.Close()
    }catch{[void][Windows.Forms.MessageBox]::Show($_.Exception.Message)}
}
$play.Add_Click({Run-Jaxe $false})
$bench.Add_Click({Run-Jaxe $true})
if($Smoke){
    Set-Experiments $false
    if($env:AURORA_VRAM -ne '0'){throw 'Pressure control must default off'}
    if($env:AURORA_AF -ne '1'){throw 'AF default'}
    $af.SelectedIndex=1
    Set-Experiments $false
    if($env:AURORA_AF -ne '8'){throw 'AF 8'}
    $af.SelectedIndex=2
    $distance.SelectedIndex=1
    $reflection.SelectedIndex=1
    $fg.SelectedIndex=2
    $cadence.Checked=$true
    Set-Experiments $false
    if(!$cadence.Enabled -or $env:AURORA_FSR_CADENCE -ne '1'){throw 'FSR cadence'}
    Set-Experiments $true
    if($env:AURORA_FSR_CADENCE -ne '0'){throw 'Benchmark cadence'}
    $fg.SelectedIndex=1
    Set-Experiments $false
    if($cadence.Enabled -or $env:AURORA_FSR_CADENCE -ne '0'){throw 'XeSS cadence'}
    $fg.SelectedIndex=0
    $vram.Checked=$true
    Set-Experiments $false
    if($env:AURORA_AF -ne '16' -or $env:AURORA_VRAM -ne '1'){throw 'Pressure control failed'}
    Set-Experiments $true
    if($env:AURORA_AF -ne '1' -or $env:AURORA_VRAM -ne '0'){throw 'Benchmark should use baseline memory settings'}
    $vram.Checked=$false
    $folder.Text=Join-Path $PSScriptRoot 'Fixture Game/Sample.exe'
    Save-Profile
    $rate.SelectedIndex=2
    $mode.SelectedIndex=3
    $clarity.SelectedIndex=1
    Save-Profile
    $written=Get-Content -LiteralPath $ini
    foreach($expect in 'FrameRate=Uncapped','D_lod_scale=1.5','D_reflection_quality=high','Resolution=4K','UpscaleQuality=Ultra Quality','D_upscaler_sharpening=0.4','FrameGen=Off'){
        if($written -notcontains $expect){throw "Missing setting $expect"}
    }
    $up.SelectedIndex=1
    Save-Profile
    if($clarity.Enabled -or (Get-Content -LiteralPath $ini) -notcontains 'D_upscaler_sharpening=Profile'){throw 'FSR setting leaked to XeSS'}
    $af.SelectedIndex=0
    $distance.SelectedIndex=0
    $reflection.SelectedIndex=0
    $rate.SelectedIndex=0
    $mode.SelectedIndex=0
    $clarity.SelectedIndex=0
    $up.SelectedIndex=0
    Save-Profile
    $f.Dispose()
    return
}
[void]$f.ShowDialog()
