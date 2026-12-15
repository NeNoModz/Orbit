# Run only in a disposable test process. Never dot-source the launcher or run
# Start-Game: select pure functions and the plan-building statements by AST.
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
function Parse-File($path){
    $tokens=$null; $errors=$null
    $ast=[Management.Automation.Language.Parser]::ParseFile((Resolve-Path $path).Path,[ref]$tokens,[ref]$errors)
    if($errors.Count){throw $errors[0].Message}
    $ast.EndBlock.Statements
}
function Definition($nodes,$name){
    $d=@($nodes | Where-Object {$_ -is [Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -eq $name})
    if($d.Count -ne 1){throw "Expected one definition: $name"}
    $d[0]
}
function Section($nodes,$first,$after){
    $i=@(0..($nodes.Count-1) | Where-Object {$nodes[$_].Extent.Text.StartsWith($first)})
    $j=@(0..($nodes.Count-1) | Where-Object {$nodes[$_].Extent.Text.StartsWith($after)})
    if($i.Count -ne 1 -or $j.Count -ne 1 -or $i[0] -ge $j[0]){throw "Play boundary changed: $first / $after"}
    ($nodes[$i[0]..($j[0]-1)] | ForEach-Object {$_.Extent.Text}) -join [Environment]::NewLine
}
$temp=[IO.Path]::GetTempFileName()
try {
    & ./aurora/Write-PlayLauncher.ps1 -Source release/jaxe.ps1 -Destination $temp | Out-Null
    $runtime=Parse-File $temp
} finally { Remove-Item -LiteralPath $temp }
$window=Parse-File 'aurora/Aurora.ps1'
$NoGui=$true
$Root='C:\Test Aurora'
$GameExeName='game_scarlett_master.exe'
$Bin=Join-Path $Root 'bin'
$engineAssignment=@($runtime | Where-Object {$_ -is [Management.Automation.Language.AssignmentStatementAst] -and $_.Left.Extent.Text -eq '$Exe'})
if($engineAssignment.Count -ne 1){throw 'Expected one Play engine'}
. ([scriptblock]::Create($engineAssignment[0].Extent.Text))
$UwDll=Join-Path $Root 'ultrawide\ultrawide-mod.dll'
foreach($node in $runtime){
    if($node -is [Management.Automation.Language.AssignmentStatementAst] -and
        $node.Left.Extent.Text -match '^\$(Defaults|GameKeys|HighGame|LowGame|UltraGame|SeriesProfiles|LinkedQuality|LinkedFsr|LinkedRes|LinkedUw|LinkedDisplay)$'){
        . ([scriptblock]::Create($node.Extent.Text))
    }
}
foreach($name in 'Get-Launch','Remove-Star','Get-ThemeHex','Get-Profile','Get-Series','Get-SeriesProfile','Get-GameQuality','Get-GameFsrVersion','Get-GameResolution','Get-GameUltrawide','Get-GameDisplay','Get-UltrawideSize','Set-FrameGenKey'){
    $text=(Definition $runtime $name).Extent.Text.Replace('[System.Windows.Forms.Screen]::PrimaryScreen.Bounds','$screen')
    . ([scriptblock]::Create($text))
}
. ([scriptblock]::Create((Definition $window 'Set-Experiments').Extent.Text))
$save=(Definition $window 'Save-Profile').Body.EndBlock.Statements
$makeProfile=[scriptblock]::Create((Section $save '$values=' '$tmp=').Replace('$PSScriptRoot','$Root'))
$start=(Definition $runtime 'Start-Game').Body.EndBlock.Statements
$logic=Section $start '$l = Get-Launch' 'Set-GameSettings'
$child=Section $start 'Get-ChildItem env:' 'New-Item -ItemType Directory'
$argv=Section $start '$a = @(' 'try {'
$source=@($logic,$child,$argv) -join [Environment]::NewLine
$build=[scriptblock]::Create($source)
$allow='Get-Launch','Get-Xess','Show-Msg','Out-Null','Get-PnpDevice','Where-Object','Join-Path','Get-UltrawideMod','Get-UltrawideSize','Get-Anr','Repair-OwnOptiScaler','Set-OptiScaler','Set-FrameGenKey','Get-ChildItem','ForEach-Object'
foreach($call in $build.Ast.FindAll({param($n) $n -is [Management.Automation.Language.CommandAst]},$true)){
    if($call.GetCommandName() -in $allow){continue}
    if($call.Extent.Text -ceq 'Remove-Item "env:$($_.Name)"' -or $call.Extent.Text -ceq 'Set-Item "env:$k" ([string]$l.Env[$k])'){continue}
    throw "Unexpected command in plan oracle: $($call.Extent.Text)"
}

# Inject results, not implementation. All paths are synthetic; no SDK, GPU,
# network, controller, display, existing INI or writable game folder needed.
function Get-Xess { $data.Xess }
function Get-UltrawideMod { $data.Wide }
function Get-Anr { $data.Anr }
function Repair-OwnOptiScaler {}
function Set-OptiScaler($request) { $script:OwnOpti=($data.Opti -eq 'Personal'); !$request -or $data.Opti -eq 'Bundled' }
function Test-WindowsHdr { $data.Hdr }
function Show-Msg {}
function Get-PnpDevice([switch]$PresentOnly){if($data.Dualsense){[pscustomobject]@{InstanceId='USB\VID_054C&PID_0CE6'}}}

$options=@{
    resolution=@('3840x2160','2560x1440','1920x1080','1664x936','1280x720')
    mode=@('Native','Ultra Quality','Quality','Balanced','Performance','Ultra Performance')
    up=@('FSR','XeSS');fg=@('Off','XeSS 2x','FSR 2x');rate=@('30','60','Uncapped')
    console=@('Series X','Series S');clarity=@('Original','Crisp','Soft','Off')
    af=@('Profile','8x','16x','4x');distance=@('Profile','1.5');reflection=@('Profile','High')
    outputMode=@('Original','Highlights');xeClarity=@('Off','Subtle','Natural','Crisp','Edge detail')
}
$flagNames='orbitRenderer','gatherExp','xessShared','detail','cadence','pacing','preload','xclCompile','dxilCompact','vram','compact','rtReuse','shareTargets','streamLimit','pairedScene'
$rows=[Collections.Generic.List[string]]::new()
function Emit($prefix,$table){
    foreach($k in $table.Keys){$rows.Add("$prefix"+":$k=$($table[$k])")}
}
function Compare-Case($label,$choices=@{},$on=@(),$overrides=@{},$observed=@{}){
    $data=@{Root=$Root;Exe=$Exe;Gen='RDNA4';VramGB=16;RamGB=32;Threads=16;Mobile=$false;Width=3840;Height=2160;Hdr=$true;Dualsense=$false;Xess=$true;Wide=$true;Anr=$true;Opti='Bundled';Benchmark=$false}
    foreach($k in $observed.Keys){$data[$k]=$observed[$k]}
    $screen=[pscustomobject]@{Width=$data.Width;Height=$data.Height}
    $hw=[pscustomobject]@{Gen=$data.Gen;Gpu=$(if($data.Mobile){'Radeon 890M'}else{'Desktop'});Threads=$data.Threads;RamGB=$data.RamGB;VramGB=$data.VramGB}
    $folder=[pscustomobject]@{Text='C:\Game Files'}
    $rows.Add("CASE:$label")
    Emit data $data
    foreach($k in $options.Keys){
        $index=[int]$choices[$k]
        $variable=if($k -eq 'console'){'consoleBox'}else{$k}
        Set-Variable -Name $variable -Value ([pscustomobject]@{SelectedIndex=$index;SelectedItem=$options[$k][$index]})
        $rows.Add("idx:$k=$index")
    }
    foreach($k in $flagNames){
        $checked=$k -in $on
        Set-Variable -Name $k -Value ([pscustomobject]@{IsChecked=$checked})
        $rows.Add("flag:$k=$checked")
    }
    . $makeProfile
    Emit prof $values
    $s=@{}
    foreach($table in $Defaults,$values,$overrides){foreach($k in $table.Keys){$s[$k]=$table[$k]}}
    $Cache=$s.CacheDir
    Emit cfg $s
    Get-ChildItem env: | Where-Object Name -match '^(AURORA_|ORBIT_)' | ForEach-Object {Remove-Item "env:$($_.Name)"}
    Set-Experiments $data.Benchmark
    Get-ChildItem env: | Where-Object Name -match '^(AURORA_|ORBIT_)' | ForEach-Object {$rows.Add("sw:$($_.Name)=$($_.Value)")}
    $env:JAXE_STALE_FIXTURE='1'
    . $build
    Get-ChildItem env: | Where-Object Name -match '^JAXE_' | ForEach-Object {$rows.Add("env:$($_.Name)=$($_.Value)")}
    Emit game $l.Game
    if($l.Opti){foreach($prop in $l.Opti.psobject.Properties){$rows.Add("opti:$($prop.Name)=$($prop.Value)")}}
    foreach($token in $l.Cmd){$rows.Add("cmd:$token")}
    foreach($token in $a){$rows.Add("arg:$token")}
}
foreach($m in 0..4){foreach($u in 0..1){foreach($f in 0..2){foreach($r in 0..2){foreach($c in 0..1){
    Compare-Case "mode$m-up$u-fg$f-rate$r-console$c" @{mode=$m;up=$u;fg=$f;rate=$r;console=$c}
}}}}}
foreach($switch in $flagNames){
    $pick=@{up=1;fg=$(if($switch -eq 'cadence'){2}else{1})}
    Compare-Case $switch $pick @($switch)
    Compare-Case "$switch-benchmark" $pick @($switch) @{} @{Benchmark=$true}
}
foreach($i in 0..4){
    Compare-Case "clarity$i" @{up=1;fg=1;xeClarity=$i;af=$i%4;distance=1;outputMode=1;reflection=1} $flagNames
    Compare-Case "fsr$i" @{fg=2;clarity=$i%4} $flagNames
}
foreach($g in 'RDNA2','RDNA3','RDNA3.5','RDNA4','Other'){
    foreach($v in 8,10,12,16){
        Compare-Case "$g-$v" @{} @('streamLimit') @{Resolution='Monitor';FrameRate='30 game, 60 shown'} @{Gen=$g;VramGB=$v;Threads=$v;RamGB=($v+6);Height=($v*135);Hdr=$false;Mobile=($g -eq 'RDNA3.5')}
    }
}
foreach($variant in 'XeSS 2x','XeSS 3x','XeSS 4x (OptiScaler)','ANR 3x (OptiScaler)'){
    foreach($install in 'Bundled','Missing','Personal'){
        Compare-Case "$variant-$install" @{up=1} $flagNames @{FrameGen=$variant} @{Opti=$install}
    }
    Compare-Case "$variant-offline" @{up=1} $flagNames @{FrameGen=$variant} @{Xess=$false;Anr=$false}
}
Compare-Case 'custom' @{} @() @{Extra='JAXE_CARD_BUDGET_MB=6144; JAXE_CARD_TIMES=1; JAXE_LOG=debug;JAXE_COOP=1;JAXE_CACHE_DIR=other';StreamBudget='6000 MB';Controls='Controller only';Prompts='Xbox';Intro='Show';DebugMode='On';CrashFix='Off';Window='Borderless (fix)';CompileThreads='Max';WaveWidth='32';Ultrawide='3440x1440 (21:9)'} @{Dualsense=$true}
Compare-Case 'wide-fallback' @{} @() @{Ultrawide='Auto (this monitor)';Upscaler='Off';FrameGen='FSR 2x';Extra='JAXE_DS_TRIGGERS=off';Controls='Mouse and keyboard';Compile='Complete';DepthOfField='On';Vignette='On';FirstPerson='On';Ultimate='Off';Overlay='On'} @{Width=3440;Height=1440;Wide=$false;Dualsense=$true}
[Console]::WriteLine(($rows -join [Environment]::NewLine))
