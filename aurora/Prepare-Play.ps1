# Build-time fragment inserted immediately before Start-Game's Start-Process.
# No replay: the same invocation owns files, setup and optional fallback.
if($AuroraPrepare){
    function Convert-PlanField([string]$value){
        [BitConverter]::ToString([Text.Encoding]::UTF8.GetBytes($value)).Replace('-','')
    }
    function Write-PlanField($tag,$key,$value){
        [Console]::Out.WriteLine(('{0}:{1}:{2}' -f $tag,(Convert-PlanField $key),(Convert-PlanField $value)))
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
    [Console]::Out.WriteLine('AURORA_PLAN_V1')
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
    [Console]::Out.WriteLine('AURORA_READY')
    [Console]::Out.Flush()
    $decision=[Console]::In.ReadLine()
    if($decision -ceq 'started'){return}
    if($decision -cne 'fallback'){throw 'Native launcher disconnected. Check whether the game is running before retrying.'}
}
