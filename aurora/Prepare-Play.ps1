# Build-time fragment inserted immediately before Start-Game's Start-Process.
# Only an unambiguous pre-spawn failure allows this script to launch instead.
if($AuroraPrepare){
    function Write-NativeStatus([string]$message){
        try{[IO.File]::AppendAllText("$Root\logs\native-play.log",([DateTime]::UtcNow.ToString('o')+' '+$message+[Environment]::NewLine))}catch{}
    }
    function Show-NativeWarning([string]$message){
        [void][Windows.Forms.MessageBox]::Show($message,'Aurora native Play','OK','Warning')
    }
    $helper=$null
    $committed=$false
    $reason='Could not prepare the native plan.'
    Write-NativeStatus 'Preparing native handoff.'
    try{
    $frame=[Text.StringBuilder]::new()
    function Convert-PlanField([string]$value){
        [BitConverter]::ToString([Text.Encoding]::UTF8.GetBytes($value)).Replace('-','')
    }
    function Write-PlanField($tag,$key,$value){
        [void]$frame.AppendLine(('{0}:{1}:{2}' -f $tag,(Convert-PlanField $key),(Convert-PlanField $value)))
    }
    $bounds=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $observed=@{
        Exe=$Exe;Root=$Root;Cache=$Cache;Stamp=$stamp;Gen=$hw.Gen;VramGB=$hw.VramGB;RamGB=$hw.RamGB;Threads=$hw.Threads
        Mobile=($hw.Gpu -match 'RX\s*\d{4}\s*M\b|Radeon\s*\d{3}M|8\d0M')
        Width=$bounds.Width;Height=$bounds.Height;Hdr=($s.Hdr -eq 'Auto' -and (Test-WindowsHdr))
        Dualsense=[bool]$ds.Count
        Opti=$(if($script:OwnOpti){'Personal'}elseif(Test-Path -LiteralPath "$Root\optiscaler\OptiScaler.dll"){'Bundled'}else{'Missing'})
    }
    foreach($component in Get-AuroraCatalog){
        if($component.Id -in 'xess','anr','ultrawide'){
            $key=@{xess='Xess';anr='Anr';ultrawide='Wide'}[$component.Id]
            $observed[$key]=(Get-AuroraStatus $component $Root) -like 'Present*'
        }
    }
    [void]$frame.AppendLine('AURORA_PLAN_V2')
    foreach($key in $observed.Keys){Write-PlanField data $key $observed[$key]}
    foreach($key in $s.Keys){
        if($key -notin 'TesterKey','CrashSeen','Shortcut','Language','Theme'){Write-PlanField cfg $key $s[$key]}
    }
    foreach($key in 'AURORA_SHARE_POOL','AURORA_XEFG_PAIRED_SCENE','AURORA_XESS_CLARITY','AURORA_STREAM_LIMIT'){
        Write-PlanField sw $key ([Environment]::GetEnvironmentVariable($key))
    }
    foreach($entry in (Get-ChildItem env: | Where-Object Name -match '^JAXE_')){
        Write-PlanField env $entry.Name $entry.Value
    }
    foreach($key in $l.Game.Keys){Write-PlanField game $key $l.Game[$key]}
    if($l.Opti){foreach($prop in $l.Opti.psobject.Properties){Write-PlanField opti $prop.Name $prop.Value}}
    foreach($token in $l.Cmd){Write-PlanField cmd '' $token}
    foreach($token in $a){Write-PlanField arg '' $token}
    [void]$frame.AppendLine('AURORA_READY')
    $bytes=[Text.Encoding]::ASCII.GetBytes($frame.ToString())
    if($bytes.Length -gt 2MB){throw 'Native frame too long'}
    $reason='Aurora-Launcher.exe is missing or could not be verified.'
    $owner=Join-Path $Root 'Aurora-Launcher.exe'
    $file=Get-Item -LiteralPath $owner
    if($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        (Get-FileHash -LiteralPath $owner).Hash -ne $env:AURORA_NATIVE_SHA){throw 'Native pin mismatch'}
    $reason='Windows could not start Aurora-Launcher.exe.'
    $start=[Diagnostics.ProcessStartInfo]::new()
    $start.FileName=$owner
    $start.Arguments='--play'
    $start.WorkingDirectory=$Root
    $start.UseShellExecute=$false
    $start.CreateNoWindow=$true
    $start.RedirectStandardInput=$true
    $helper=[Diagnostics.Process]::Start($start)
    $stream=$helper.StandardInput.BaseStream
    $committed=$true
    $stream.Write($bytes,0,$bytes.Length)
    $stream.Close()
    if(!$helper.WaitForExit(30000)){throw 'No native acknowledgement'}
    $code=$helper.ExitCode
    if($code -eq 0){
        Write-NativeStatus 'Aurora launch owner: native'
        return
    }
    $reason=switch($code){
        20 {'The native helper rejected the handoff.'}
        21 {'The native plan differed from the prepared settings.'}
        22 {'Native startup could not create the game process or its logs.'}
        default {throw 'Unknown native exit status'}
    }
    }catch{
        if($committed){
            Write-NativeStatus 'Unknown native result. No replay.'
            throw 'Native startup was not confirmed. Check for a running game before retrying. See logs\native-play.log.'
        }
    }finally{
        if($helper){$helper.Dispose()}
    }
    Write-NativeStatus "$reason Aurora launch owner: PowerShell"
    Show-NativeWarning "$reason PowerShell will launch the game instead. See logs\native-play.log."
}
