$ErrorActionPreference='Stop'
. "$PSScriptRoot/../../aurora/Library.ps1"
function Get-AuroraRuntime($root){$false}
$root=Join-Path ([IO.Path]::GetTempPath()) ('aurora-management-'+[guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
try{
    $data=Join-Path $root 'data/12345678';$saves=Join-Path $data 'saves'
    New-Item -ItemType Directory -Path $saves -Force | Out-Null
    'original' | Set-Content (Join-Path $saves 'slot.dat')
    $backup=Backup-AuroraSaves $root $data
    'changed' | Set-Content (Join-Path $saves 'slot.dat')
    Restore-AuroraSaves $root $data $backup
    if((Get-Content (Join-Path $saves 'slot.dat')) -ne 'original'){throw 'Save restore failed'}
    if(@(Get-ChildItem (Join-Path $root 'backups')).Count -ne 2){throw 'Restore lost original backup'}
    $ini=Join-Path $data 'settings.ini'
    [IO.File]::WriteAllLines($ini,@('# kept comment','hdr = off','unknown = retained','hdr = default'))
    Set-AuroraSetting $ini 'hdr' 'on'
    $values=Get-AuroraSettings $ini
    if($values.hdr -ne 'on' -or $values.unknown -ne 'retained'){throw 'Shared settings damaged'}
    if(@(Get-Content $ini | Where-Object {$_ -match '^hdr\s*='}).Count -ne 1){throw 'Duplicate setting'}
    Set-AuroraSetting $ini 'texture_detail' '2 levels down'
    Set-AuroraSetting $ini 'frame_rate' '120'
    Set-AuroraSetting $ini 'host_ray_tracing' 'off'
    $markers=@(Get-Content (Join-Path $data 'aurora-managed-keys.txt'))
    if($markers.Count -ne 4 -or 'texture_detail' -notin $markers){throw 'Managed-key tracking failed'}
    # Exercise the exact launcher helper without loading the launcher's UI or
    # probing hardware. Functions are extracted from the parsed source.
    $tokens=$null;$errors=$null
    $ast=[Management.Automation.Language.Parser]::ParseFile((Join-Path $PSScriptRoot '../../release/jaxe.ps1'),[ref]$tokens,[ref]$errors)
    if($errors.Count){throw "Launcher parse failed: $errors"}
    $fn=$ast.Find({param($n) $n -is [Management.Automation.Language.FunctionDefinitionAst] -and $n.Name -eq 'Apply-AuroraSettings'},$true)
    . ([scriptblock]::Create($fn.Extent.Text))
    $game=@{texture_detail='full';frame_rate='60';motion_blur='off'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e
    if($e.JAXE_HDR -ne 1 -or $e.JAXE_RT -ne 'off' -or $game.texture_detail -ne '2 levels down' -or $game.frame_rate -ne '60' -or $game.motion_blur -ne 'off'){throw 'Launcher ownership mismatch'}
    Set-AuroraSetting $ini 'hdr' 'default'
    $game=@{texture_detail='full'};$e=[ordered]@{JAXE_HDR=0}
    Apply-AuroraSettings $data $game $e
    if($e.JAXE_HDR -ne 0){throw 'Default did not preserve launcher profile'}
    foreach($key in 'JAXE_FPS_MODE','JAXE_POPULATION_HOOKS','JAXE_FIRST_PERSON_FOV','JAXE_VSYNC','JAXE_ANTILAG2_MAX_FPS','AURORA_AF','JAXE_FSR_HUDLESS','JAXE_RT_PRESET','JAXE_HEAT_HAZE','JAXE_AIM_VIGNETTE','JAXE_DRAW_SCALE','JAXE_EXPERT_SETTINGS','JAXE_PERF_SCALE','JAXE_DS_ADAPTIVE_TRIGGERS','JAXE_DS_HAPTICS','JAXE_DS_LIGHTBAR','JAXE_DS_TRIGGER_STRENGTH_L','JAXE_DS_TRIGGER_STRENGTH_R'){if($e.Contains($key)){throw "Absent optional control changed default: $key"}}
    Set-AuroraSetting $ini 'fps_mode' 'max'
    Set-AuroraSetting $ini 'crowd_density' '75%'
    Set-AuroraSetting $ini 'first_person_fov' '100'
    Set-AuroraSetting $ini 'vsync' 'on'
    Set-AuroraSetting $ini 'expert_settings' 'off'
    Set-AuroraSetting $ini 'performance_overlay_scale' '150%'
    Set-AuroraSetting $ini 'dualsense_adaptive_triggers' 'off'
    Set-AuroraSetting $ini 'dualsense_haptics' 'auto'
    Set-AuroraSetting $ini 'dualsense_lightbar' 'red'
    Set-AuroraSetting $ini 'dualsense_trigger_strength_l' 'weak'
    Set-AuroraSetting $ini 'dualsense_trigger_strength_r' 'medium'
    Set-AuroraSetting $ini 'heat_haze' 'off'
    Set-AuroraSetting $ini 'aim_vignette' 'off'
    Set-AuroraSetting $ini 'fsr_hudless' 'off'
    Set-AuroraSetting $ini 'anti_lag_cap' '60'
    Set-AuroraSetting $ini 'anisotropic_filtering' '16x'
    $s=@{};$e=[ordered]@{};$game=@{local_shadow_quality='2';reflection_quality='2';mirror_quality='2';small_cull_threshold='0'}
    Apply-AuroraSettings $data $game $e
    if($e.JAXE_FPS_MODE -ne 'max' -or $e.JAXE_POPULATION_HOOKS -ne 1 -or $e.JAXE_CROWD_DENSITY -ne '0.75' -or $e.JAXE_FIRST_PERSON_FOV -ne '100' -or $e.JAXE_VSYNC -ne 1 -or $e.JAXE_EXPERT_SETTINGS -ne 'off' -or $e.JAXE_PERF_SCALE -ne '1.5' -or $e.JAXE_HEAT_HAZE -ne 'off' -or $e.JAXE_AIM_VIGNETTE -ne 'off' -or $e.JAXE_FSR_HUDLESS -ne 0 -or $e.JAXE_ANTILAG2_MAX_FPS -ne '60' -or $e.AURORA_AF -ne '16' -or $game.local_shadow_quality -ne '2' -or $game.small_cull_threshold -ne 'default'){throw 'Preset failed to leave effective quality to runtime'}
    if($e.JAXE_DS_ADAPTIVE_TRIGGERS -ne 'off' -or $e.JAXE_DS_HAPTICS -ne 'auto' -or $e.JAXE_DS_LIGHTBAR -ne 'red' -or $e.JAXE_DS_TRIGGER_STRENGTH_L -ne 'weak' -or $e.JAXE_DS_TRIGGER_STRENGTH_R -ne 'medium'){throw 'Independent controller mapping failed'}
    Set-AuroraSetting $ini 'local_shadow_quality' 'high'
    $s=@{D_reflection_quality='high'};$e=[ordered]@{};$game=@{local_shadow_quality='2';reflection_quality='2';mirror_quality='2'}
    Apply-AuroraSettings $data $game $e $s
    if($game.local_shadow_quality -ne 'high' -or $game.reflection_quality -ne '2' -or $game.mirror_quality -ne '2'){throw 'Preset overrode explicit quality choice'}
    Set-AuroraSetting $ini 'reflection_quality' 'high'
    $game=@{reflection_quality='medium'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e
    if($game.reflection_quality -ne 'high'){throw 'Owned reflection setting lost'}
    Set-AuroraSetting $ini 'fps_mode' 'off'
    $game=@{local_shadow_quality='high';mirror_quality='high'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e
    if($e.JAXE_FPS_MODE -ne 'off' -or $game.local_shadow_quality -ne 'high' -or $game.mirror_quality -ne 'high'){throw 'Disabled population preset changed graphics'}
    Set-AuroraSetting $ini 'title_rt_preset' 'lite'
    Set-AuroraSetting $ini 'rt_local_shadows' 'high'
    $game=@{rt_directional_shadows='high';rt_local_shadows='medium';bvh_quality='ultra'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e @{D_rt_directional_shadows='high'}
    if($e.JAXE_RT_PRESET -ne 'lite' -or $game.rt_directional_shadows -ne 'high' -or $game.rt_local_shadows -ne 'high' -or $game.bvh_quality -ne 'default'){throw 'RT preset lost explicit rows or retained profile-generated RT values'}
    Set-AuroraSetting $ini 'title_rt_preset' 'default'
    $game=@{bvh_quality='ultra'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e
    if($e.Contains('JAXE_RT_PRESET') -or $game.bvh_quality -ne 'ultra'){throw 'Cleared RT preset failed to restore launcher baseline'}
    Set-AuroraSetting $ini 'title_rt_preset' 'LITE'
    Set-AuroraSetting $ini 'fps_mode' 'MAX'
    $game=@{bvh_quality='ultra';small_cull_threshold='0'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e @{Extra='JAXE_RT_PRESET=FULL;JAXE_FPS_MODE=OFF'}
    if($game.bvh_quality -ne 'ultra' -or $game.small_cull_threshold -ne '0' -or $e.JAXE_RT_PRESET -ne 'full' -or $e.JAXE_FPS_MODE -ne 'off'){throw 'Advanced disable failed to preserve profile values'}
    $game=@{bvh_quality='ultra'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e
    if($e.JAXE_RT_PRESET -ne 'lite' -or $e.JAXE_FPS_MODE -ne 'max' -or $game.bvh_quality -ne 'default'){throw 'Preset case normalization mismatch'}
    $empty=Join-Path $root 'new-profile';New-Item -ItemType Directory $empty | Out-Null
    $game=@{bvh_quality='ultra';reflection_quality='medium'};$e=[ordered]@{}
    Apply-AuroraSettings $empty $game $e @{Extra='JAXE_RT_PRESET=lite;JAXE_FPS_MODE=on'}
    if($game.bvh_quality -ne 'default' -or $game.reflection_quality -ne 'default' -or $e.JAXE_POPULATION_HOOKS -ne 1){throw 'Advanced enable failed on fresh settings folder'}
    Set-AuroraSetting $ini 'draw_scale' '50%'
    $game=@{lod_scale='1.5';grass_lod='2';small_cull_threshold='0'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e @{D_grass_lod='2';Extra='JAXE_RT_PRESET=full;JAXE_FPS_MODE=off'}
    if($e.JAXE_DRAW_SCALE -ne '0.5' -or $game.lod_scale -ne 'default' -or $game.grass_lod -ne '2' -or $game.small_cull_threshold -ne 'default'){throw 'Draw composite erased explicit detail or retained generated profile'}
    $game=@{lod_scale='1.5';grass_lod='1'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e @{Extra='JAXE_RT_PRESET=full;JAXE_FPS_MODE=off;JAXE_DRAW_SCALE=NaN'}
    if($e.Contains('JAXE_DRAW_SCALE') -or $game.lod_scale -ne '1.5' -or $game.grass_lod -ne '1'){throw 'Invalid draw override changed baseline'}
    Set-AuroraSetting $ini 'draw_scale' 'default'
    $game=@{lod_scale='1.5'};$e=[ordered]@{}
    Apply-AuroraSettings $data $game $e @{Extra='JAXE_RT_PRESET=full;JAXE_FPS_MODE=off'}
    if($e.Contains('JAXE_DRAW_SCALE') -or $game.lod_scale -ne '1.5'){throw 'Cleared draw scale did not restore profile'}
    $game=@{lod_scale='1.5'};$e=[ordered]@{}
    Apply-AuroraSettings $empty $game $e @{Extra='JAXE_DRAW_SCALE=1.5'}
    if($e.JAXE_DRAW_SCALE -ne '1.5' -or $game.lod_scale -ne 'default'){throw 'Advanced draw enable failed on new profile'}
    $zip=Join-Path $root 'bad.zip'
    Add-Type -AssemblyName System.IO.Compression
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $z=[IO.Compression.ZipFile]::Open($zip,[IO.Compression.ZipArchiveMode]::Create)
    [void]$z.CreateEntry('../escape.txt');$z.Dispose()
    $rejected=$false;try{Expand-AuroraCheckedZip $zip (Join-Path $root 'extract')}catch{$rejected=$true}
    if(!$rejected -or (Test-Path (Join-Path $root 'escape.txt'))){throw 'Archive traversal accepted'}
    $rejected=$false;try{Restore-AuroraSaves $root $data $data}catch{$rejected=$true}
    if(!$rejected -or (Get-Content (Join-Path $saves 'slot.dat')) -ne 'original'){throw 'Recursive save source accepted or data changed'}
    $rejected=$false;try{Install-AuroraVersion $root ([pscustomobject]@{tag_name='..'})}catch{$rejected=$_.Exception.Message -match 'Unsupported release name'}
    if(!$rejected){throw 'Unsafe release name accepted'}
    $package=Join-Path $root 'package';New-Item -ItemType Directory (Join-Path $package 'bin') -Force | Out-Null
    $manifest=Join-Path $package 'SHA256SUMS.txt'
    [IO.File]::WriteAllText($manifest,'')
    $rejected=$false;try{Test-AuroraManifest $package -StrictInventory}catch{$rejected=$true}
    if(!$rejected){throw 'Empty manifest accepted'}
    'test cmd' | Set-Content (Join-Path $package 'Aurora.cmd')
    'test binary' | Set-Content (Join-Path $package 'bin/Aurora.exe')
    @('Aurora.cmd','bin/Aurora.exe') | ForEach-Object {
        (Get-FileHash (Join-Path $package $_)).Hash+'  '+$_
    } | Set-Content $manifest
    if(!(Test-AuroraManifest $package -StrictInventory)){throw 'Valid manifest rejected'}
    'extra' | Set-Content (Join-Path $package 'extra.dll')
    $rejected=$false;try{Test-AuroraManifest $package -StrictInventory}catch{$rejected=$true}
    if(!$rejected){throw 'Unmanifested package file accepted'}
    $logs=Join-Path $root 'logs';New-Item -ItemType Directory $logs | Out-Null
    @('INFO host: 20.0 fps, 50.0 ms/frame, 3000 draws/frame','INFO host: 40.0 fps, 25.0 ms/frame, 5000 draws/frame') | Set-Content (Join-Path $logs 'run.log.err')
    $r=@(Get-AuroraPerformance $root)
    if($r.Count -ne 1 -or $r[0].MedianLoggedFPS -ne 30 -or $r[0].AverageDraws -ne 4000){throw 'Performance sample summary failed'}
    Write-Output 'Verified save backup/restore, original retention, shared INI, archive traversal rejection and logged performance summaries'
}finally{Remove-Item -LiteralPath $root -Recurse -Force}
