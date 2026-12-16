# Shared F10 settings and management pages. Loaded after the normal Play controls.
function Add-AuroraPage($name,$title,$description){
    $panel=[Windows.Controls.StackPanel]::new();$panel.Visibility='Collapsed'
    [void]$quick.Parent.Children.Add($panel)
    $button=[Windows.Controls.RadioButton]::new();$button.Style=$f.Resources['Nav'];$button.Content=$name;$button.Height=34
    $button.Tag=[string][char]0xE8B7
    $button.Resources['AuroraPage']=[pscustomobject]@{Panel=$panel;Title=$title;Hint=$description}
    [void]$homeNav.Parent.Children.Add($button)
    $script:pages+=,$panel
    $button.Add_Checked({
        foreach($p in $pages){$p.Visibility='Collapsed'}
        $pageInfo=$this.Resources['AuroraPage'];$pageInfo.Panel.Visibility='Visible';$titleText.Text=$pageInfo.Title;$hint.Text=$pageInfo.Hint;$kicker.Text='AURORA 0.3.0';$scroll.ScrollToTop()
    })
    $panel
}
function Add-AuroraAction($panel,$title,$description,$caption,$handler){
    $b=[Windows.Controls.Button]::new();$b.Content=$caption;$b.MinWidth=150
    [void](Row $panel $title $description $b)
    $b.Add_Click($handler)
    $b
}
function Invoke-AuroraAction($operation){
    try{& $operation}catch{[void][Windows.MessageBox]::Show($_.Exception.Message,'Aurora')}
}
function Select-AuroraDirectory($description){
    $d=[Windows.Forms.FolderBrowserDialog]::new();$d.Description=$description
    try{if($d.ShowDialog() -eq 'OK'){$d.SelectedPath}}finally{$d.Dispose()}
}
$savesPage=Add-AuroraPage 'Saved games' 'Saved games' 'Back up before restoring. Existing saves remain recoverable.'
[void](Add-AuroraAction $savesPage 'Back up current saves' 'Copy the selected title saves into a dated Aurora backup.' 'Back up' {
    Invoke-AuroraAction { $data=Get-AuroraDataPath $PSScriptRoot $folder.Text;$path=Backup-AuroraSaves $PSScriptRoot $data;Start-Process explorer.exe -ArgumentList ('"'+$path+'"') }
})
[void](Add-AuroraAction $savesPage 'Restore / import saves' 'Choose a backup or extracted save directory. Current saves are backed up first.' 'Choose directory' {
    Invoke-AuroraAction {
        $source=Select-AuroraDirectory 'Select the saved-game directory to restore';if(!$source){return}
        if([Windows.MessageBox]::Show('Back up current saves and restore this directory?','Restore saves','YesNo') -ne 'Yes'){return}
        Restore-AuroraSaves $PSScriptRoot (Get-AuroraDataPath $PSScriptRoot $folder.Text) $source
    }
})
[void](Add-AuroraAction $savesPage 'Open saves and backups' 'Find the active title data and your existing backups.' 'Open folder' {
    Invoke-AuroraAction {Start-Process explorer.exe -ArgumentList ('"'+(Get-AuroraDataPath $PSScriptRoot $folder.Text)+'"')}
})
$storagePage=Add-AuroraPage 'Storage' 'Storage' 'Measure caches separately from saves. No files are deleted automatically.'
$storageText=[Windows.Controls.TextBlock]::new();$storageText.TextWrapping='Wrap';[void]$storagePage.Children.Add($storageText)
[void](Add-AuroraAction $storagePage 'Measure storage' 'Shader caches, saved games, backups and installed versions.' 'Measure' {
    Invoke-AuroraAction {
        $rows=foreach($n in 'shader-cache','data','backups','versions'){'{0}: {1:N1} MiB' -f $n,((Get-AuroraTreeSize (Join-Path $PSScriptRoot $n))/1MB)}
        $storageText.Text=$rows -join "`n"
    }
})
[void](Add-AuroraAction $storagePage 'Reset shader cache' 'Moves the cache to a dated backup. Shaders will prepare again; saves are untouched.' 'Back up / reset' {
    Invoke-AuroraAction {
        Assert-AuroraStopped $PSScriptRoot
        if([Windows.MessageBox]::Show('Move shader-cache aside? The next run prepares shaders again.','Reset shader cache','YesNo') -ne 'Yes'){return}
        $p=Join-Path $PSScriptRoot 'shader-cache';if(Test-Path -LiteralPath $p){Move-Item -LiteralPath $p -Destination ($p+'.backup-'+[guid]::NewGuid().ToString('N'))}
    }
})
$versionsPage=Add-AuroraPage 'Versions' 'Versions' 'Install releases side by side; the current package and saves are preserved.'
$versionsList=[Windows.Controls.ComboBox]::new();$versionsList.Height=34;$versionsList.DisplayMemberPath='name';[void]$versionsPage.Children.Add($versionsList)
[void](Add-AuroraAction $versionsPage 'Available Aurora releases' 'Fetch release metadata from NeNoModz/Orbit. No automatic update.' 'Refresh releases' {
    Invoke-AuroraAction {$versionsList.ItemsSource=@(Get-AuroraReleases);$versionsList.SelectedIndex=0}
})
[void](Add-AuroraAction $versionsPage 'Install selected version' 'Verifies the GitHub download digest and every package manifest entry before installation.' 'Install' {
    Invoke-AuroraAction {if(!$versionsList.SelectedItem){throw 'Refresh and choose a release.'};$p=Install-AuroraVersion $PSScriptRoot $versionsList.SelectedItem;Start-Process explorer.exe -ArgumentList ('"'+$p+'"')}
})
[void](Add-AuroraAction $versionsPage 'Open installed version / rollback' 'Choose an installed Aurora folder and open its normal launcher. Nothing replaces this version.' 'Choose version' {
    Invoke-AuroraAction {$p=Select-AuroraDirectory 'Choose an installed Aurora version';if(!$p){return};Assert-AuroraStopped $PSScriptRoot;[void](Test-AuroraManifest $p);Start-Process -FilePath (Join-Path $p 'Aurora.cmd') -WorkingDirectory $p}
})
$pcPage=Add-AuroraPage 'My PC' 'My PC' 'Hardware information only; no automatic driver, registry or power-plan changes.'
$pcText=[Windows.Controls.TextBlock]::new();$pcText.TextWrapping='Wrap';[void]$pcPage.Children.Add($pcText)
[void](Add-AuroraAction $pcPage 'System information' 'CPU, RAM, graphics adapter and driver.' 'Refresh' {Invoke-AuroraAction {$pcText.Text=Get-AuroraPcSummary}})
$perfPage=Add-AuroraPage 'Performance' 'Performance' 'Logged samples are scene dependent and are not matched-route benchmarks.'
$perfGrid=[Windows.Controls.DataGrid]::new();$perfGrid.IsReadOnly=$true;$perfGrid.AutoGenerateColumns=$true;$perfGrid.Height=225;[void]$perfPage.Children.Add($perfGrid)
[void](Add-AuroraAction $perfPage 'Recent run summaries' 'Median of logged FPS intervals and average draw count, without combining unrelated processes.' 'Read logs' {Invoke-AuroraAction {$perfGrid.ItemsSource=@(Get-AuroraPerformance $PSScriptRoot)}})
[void](Add-AuroraAction $perfPage 'Export performance summary' 'Writes the displayed numeric summary locally. Nothing is uploaded.' 'Export CSV' {
    Invoke-AuroraAction {$d=[Windows.Forms.SaveFileDialog]::new();$d.Filter='CSV|*.csv';$d.FileName='Aurora-performance.csv';if($d.ShowDialog() -eq 'OK'){@(Get-AuroraPerformance $PSScriptRoot) | Select-Object Run,Samples,MedianLoggedFPS,AverageDraws | Export-Csv -LiteralPath $d.FileName -NoTypeInformation};$d.Dispose()}
})
$f10Page=Add-AuroraPage 'F10 settings' 'In-game settings' 'Uses the engine settings catalog and the same settings.ini as F10. Close the game before editing.'
[void](Add-AuroraAction $f10Page 'Load title settings' 'Every engine-supported row, including its actual choices and restart requirements.' 'Load settings' {
    Invoke-AuroraAction {
        Assert-AuroraStopped $PSScriptRoot
        $path=Join-Path (Get-AuroraDataPath $PSScriptRoot $folder.Text) 'settings.ini'
        $values=Get-AuroraSettings $path
        while($f10Page.Children.Count -gt 1){$f10Page.Children.RemoveAt(1)}
        $catalog=Get-Content -LiteralPath (Join-Path $PSScriptRoot 'F10Settings.json') -Raw | ConvertFrom-Json
        $delegated=@('resolution','ultrawide','frame_rate','upscaler','upscaler_mode','fsr_version','frame_gen','frame_generation','frame_generator','display_mode','borderless','anti_lag','scaling_mode','taa','lod_scale','reflection_quality','upscaler_sharpening','first_person','language')
        $names=(@(Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue).Name -join ' ')
        $vendors=@();if($names -match 'NVIDIA'){$vendors+=4318};if($names -match 'AMD|Radeon'){$vendors+=4098};if($names -match 'Intel'){$vendors+=32902}
        foreach($entry in $catalog){
            if($null -ne $entry.vendor -and $vendors.Count -eq 1 -and [int]$entry.vendor -ne $vendors[0]){continue}
            $box=[Windows.Controls.ComboBox]::new();$box.Width=220;$box.Height=32
            foreach($v in @('default')+@($entry.choices)){[void]$box.Items.Add([string]$v)}
            $box.SelectedIndex=0;if($values.ContainsKey($entry.key) -and $box.Items.Contains($values[$entry.key])){$box.SelectedItem=$values[$entry.key]}
            $box.Tag=[pscustomobject]@{File=$path;Key=$entry.key}
            $box.Add_SelectionChanged({
                try{Assert-AuroraStopped $PSScriptRoot;Set-AuroraSetting $this.Tag.File $this.Tag.Key ([string]$this.SelectedItem)}catch{[void][Windows.MessageBox]::Show($_.Exception.Message)}
            })
            if($entry.key -in $delegated){
                $box.IsEnabled=$false
                Row $f10Page $entry.label ($entry.about+' / managed by Play controls, active launcher profile or runtime dependencies') $box
            }else{
                Row $f10Page $entry.label ($entry.about+' / '+$entry.when+' / explicit editor selection persists; Extra has final override') $box
            }
        }
    }
})
$phonePage=Add-AuroraPage 'Phone' 'Phone streaming' 'Sunshine on the PC and Moonlight on your phone. Streaming does not raise native FPS.'
[void](Add-AuroraAction $phonePage 'Sunshine' 'Install and configure Sunshine from its official project, then pair Moonlight on your local network.' 'Official guide' {Start-Process 'https://docs.lizardbyte.dev/projects/sunshine/latest/'})
[void](Add-AuroraAction $phonePage 'Moonlight' 'Choose your phone platform and follow the pairing instructions.' 'Get Moonlight' {Start-Process 'https://moonlight-stream.org'})
[void](Add-AuroraAction $phonePage 'Local Sunshine settings' 'Opens the local management page. Aurora does not receive or store its password.' 'Open local page' {Start-Process 'https://localhost:47990'})
$newsPage=Add-AuroraPage 'News' 'Release notes' 'Aurora release notes and source history.'
[void](Add-AuroraAction $newsPage 'Aurora releases' 'Published release notes, downloads, checksums and known issues.' 'Open releases' {Start-Process 'https://github.com/NeNoModz/Orbit/releases'})
# Keep navigation usable at the minimum supported window size.
$nav=$homeNav.Parent
$navScroll=[Windows.Controls.ScrollViewer]::new();$navScroll.VerticalScrollBarVisibility='Auto';$navScroll.MaxHeight=420
$parent=$nav.Parent;$slot=$parent.Children.IndexOf($nav);$parent.Children.Remove($nav);$navScroll.Content=$nav;$parent.Children.Insert($slot,$navScroll)
[void](Add-AuroraAction $tools 'Export launcher profile' 'Save current launcher choices locally; game files and saves are not included.' 'Export profile' {
    Invoke-AuroraAction {
        Save-Preferences
        $d=[Windows.Forms.SaveFileDialog]::new();$d.Filter='Aurora profile|*.json';$d.FileName='Aurora-profile.json'
        if($d.ShowDialog() -eq 'OK'){Copy-Item -LiteralPath $statePath -Destination $d.FileName}
        $d.Dispose()
    }
})
[void](Add-AuroraAction $tools 'Import launcher profile' 'Imports known controls only, then shows their values before Play. Existing profile is backed up.' 'Import profile' {
    Invoke-AuroraAction {
        $d=[Windows.Forms.OpenFileDialog]::new();$d.Filter='Aurora profile|*.json'
        if($d.ShowDialog() -ne 'OK'){$d.Dispose();return}
        $profile=Get-Content -LiteralPath $d.FileName -Raw | ConvertFrom-Json;$d.Dispose()
        foreach($key in $choices.Keys){if($null -ne $profile.$key){$value=$profile.$key;if($value -isnot [int] -or $value -lt 0 -or $value -ge $choices[$key].Items.Count){throw "Invalid profile choice: $key"}}}
        foreach($key in $flags.Keys){if($null -ne $profile.$key -and $profile.$key -isnot [bool]){throw "Invalid profile switch: $key"}}
        Save-Preferences
        foreach($key in $choices.Keys){if($null -ne $profile.$key){$choices[$key].SelectedIndex=$profile.$key}}
        foreach($key in $flags.Keys){if($null -ne $profile.$key){$flags[$key].IsChecked=$profile.$key}}
        Save-Preferences
    }
})
[void](Add-AuroraAction $tools 'Advanced launch settings' 'Extra JAXE overrides, HDR, controllers, mods, ultrawide and all existing runtime tools. Uses the same jaxe.ini.' 'Open runtime settings' {
    Invoke-AuroraAction {Save-Profile;Start-Process -FilePath "$PSHOME\powershell.exe" -WorkingDirectory $PSScriptRoot -ArgumentList ('-NoProfile -File "'+(Join-Path $PSScriptRoot 'jaxe.ps1')+'"')}
})
