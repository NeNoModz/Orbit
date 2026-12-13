param([switch]$Test,[switch]$Smoke)
$ErrorActionPreference='Stop'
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
$f.Text='Orbit  /  Aurora 0.7'
$f.AutoScroll=$true
$f.ClientSize=New-Object Drawing.Size(674,[Math]::Min(734,[Windows.Forms.Screen]::PrimaryScreen.WorkingArea.Height-64))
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
function Choice($title,$x,$y,$options){
    $null=Item Label $title $x $y 275 25
    $c=Item ComboBox '' $x ($y+26) 275 32
    $c.DropDownStyle='DropDownList'
    $c.Items.AddRange($options)
    $c.SelectedIndex=0
    return $c
}
$logo=Item Label 'A U R O R A' 30 20 300 45
$logo.Font=New-Object Drawing.Font('Segoe UI',22, [Drawing.FontStyle]::Bold)
$logo.ForeColor=[Drawing.ColorTranslator]::FromHtml('#67E8CF')
$null=Item Label 'ORBIT    /    WINDOWS 11' 440 36 200 26
$info=Item Label 'Display detection unavailable' 32 77 590 52
try{
    $gpu=Get-CimInstance Win32_VideoController | Where-Object CurrentHorizontalResolution | Sort-Object CurrentHorizontalResolution -Descending | Select-Object -First 1
    if($gpu){$info.Text="$($gpu.Name)    /    $($gpu.CurrentHorizontalResolution) x $($gpu.CurrentVerticalResolution)    /    $($gpu.CurrentRefreshRate) Hz"}
}catch{}
$mode=Choice 'Output and reconstruction' 32 133 @('4K   /   Quality','1440p   /   Native AA','4K   /   Balanced')
$up=Choice 'Upscaler' 342 133 @('FSR','XeSS')
$fg=Choice 'Frame generation' 32 216 @('Off','XeSS 2x','FSR 2x')
$rate=Choice 'Game FPS cap' 342 216 @('30','60')
$consoleBox=Choice 'Console profile' 32 299 @('Series X','Series S')
$null=Item Label "FSR Quality at 4K targets 2560 x 1440 internally. Check F10 after launch." 342 321 278 60
$detail=Item CheckBox "Experimental texture detail" 32 363 540 29
$pacing=Item CheckBox "Experimental pacing (short CPU waits, test with FG off)" 32 398 580 29
$preload=Item CheckBox "Learn late graphics pipelines for next launch (experimental)" 32 437 585 30
$vram=Item CheckBox "Release idle graphics memory under pressure (experimental)" 32 477 585 30
$compare=Item Button 'Compare captures' 32 522 275 42
$bench=Item Button 'Jaxe benchmark   /   1080p' 342 522 275 42
$play=Item Button 'Apply profile and play' 32 655 585 52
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
$pick=Item Button 'Choose game' 32 583 160 44
$folder=Item Label '' 205 591 410 53
$folder.AutoEllipsis=$true
$folder.Text='Select MicrosoftGame.Config'
$folder.Tag=''
if(Test-Path -LiteralPath $ini){
    foreach($line in Get-Content -LiteralPath $ini -Encoding UTF8){
        if($line -match '^GameDir=(.+)$'){$folder.Tag=$Matches[1]; $folder.Text=$folder.Tag}
    }
}
function Check-Game($dir){
    if(!$dir){throw 'Choose MicrosoftGame.Config first.'}
    $cfg=Join-Path $dir 'MicrosoftGame.Config'
    $xml=Get-Content -LiteralPath $cfg -Raw
    $exe=[regex]::Match($xml,'<Executable\s+Name="([^"]+)"').Groups[1].Value
    if(!$exe -or $exe -match '[\\/:]' -or !$exe.EndsWith('.exe',[StringComparison]::OrdinalIgnoreCase) -or !(Test-Path -LiteralPath (Join-Path $dir $exe) -PathType Leaf)){
        throw 'Expected a supported MicrosoftGame.Config and its named .exe in the same folder.'
    }
}
$pick.Add_Click({
    $dialog=New-Object Windows.Forms.OpenFileDialog
    $dialog.Filter='Game configuration|MicrosoftGame.Config'
    try{
        if($dialog.ShowDialog() -eq 'OK'){
            $dir=Split-Path -LiteralPath $dialog.FileName
            Check-Game $dir
            $folder.Tag=$dir
            $folder.Text=$dir
        }
    }catch{[void][Windows.Forms.MessageBox]::Show($_.Exception.Message)}
    finally{$dialog.Dispose()}
})
function Save-Profile {
    Check-Game $folder.Tag
    $lines=@()
    if(Test-Path -LiteralPath $ini){$lines=@(Get-Content -LiteralPath $ini -Encoding UTF8)}
    $values=[ordered]@{
        GameDir=$folder.Tag; SmoothOnce='5'; ModMenu='Off'; Mods='Off'; Multiplayer='Off'
        Kerosene='Off'; CrashReports='Off'; CacheDir=(Join-Path $PSScriptRoot 'shader-cache')
        Profile='High end'; Compile='Smooth'; Console=$consoleBox.Text; Ultrawide='Off'
        Resolution=@('4K','1440p','4K')[$mode.SelectedIndex]
        UpscaleQuality=@('Quality','Native','Balanced')[$mode.SelectedIndex]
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
    $vram.Checked=$true
    Set-Experiments $false
    if($env:AURORA_VRAM -ne '1'){throw 'Pressure control failed'}
    Set-Experiments $true
    if($env:AURORA_VRAM -ne '0'){throw 'Benchmark should use baseline memory settings'}
    $vram.Checked=$false
    $folder.Tag=Join-Path $PSScriptRoot 'Fixture Game'
    Save-Profile
    Save-Profile
    $f.Dispose()
    return
}
[void]$f.ShowDialog()
