param([Parameter(Mandatory)][string]$Source,[Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference='Stop'
# Keep the tested profile/runtime backend, excluding the legacy window and
# its benchmark commands. AST extents avoid matching braces inside strings.
$text=[IO.File]::ReadAllText((Resolve-Path -LiteralPath $Source))
function Parse-Launcher([string]$value){
    $tokens=$null; $errors=$null
    $tree=[System.Management.Automation.Language.Parser]::ParseInput($value,[ref]$tokens,[ref]$errors)
    if($errors.Count){throw "Launcher parse failed: $($errors[0].Message)"}
    return $tree
}
$tree=Parse-Launcher $text
$handoff=@($tree.FindAll({param($node) $node -is [System.Management.Automation.Language.IfStatementAst] -and $node.Extent.Text.StartsWith('if ($NoGui) { if ($Benchmark)')},$true))
if($handoff.Count -ne 1){throw 'Expected one headless launcher handoff'}
$outer=@($tree.EndBlock.Statements | Where-Object {$_ -is [System.Management.Automation.Language.TryStatementAst] -and $_.Extent.StartOffset -lt $handoff[0].Extent.StartOffset -and $_.Extent.EndOffset -gt $handoff[0].Extent.EndOffset})
if($outer.Count -ne 1 -or $outer[0].Finally){throw 'Expected one launcher error boundary'}
# Retain the enclosing error handler; all of the legacy window is inside
# that same try block, after the terminal NoGui handoff.
$catches=@($outer[0].CatchClauses | ForEach-Object {$_.Extent.Text}) -join "`r`n"
$text=$text.Substring(0,$handoff[0].Extent.StartOffset)+"Start-Game `$s `$hw | Out-Null`r`nexit`r`n} $catches`r`n"
$tree=Parse-Launcher $text
$edits=@()
$edits+=@{Start=$tree.ParamBlock.Extent.StartOffset;End=$tree.ParamBlock.Extent.EndOffset;Text="param([switch]`$NoGui,[switch]`$AuroraCheck,[switch]`$AuroraPrepare)`r`n`$NoGui=`$true"}
foreach($statement in $tree.FindAll({param($node) $node -is [System.Management.Automation.Language.StatementAst]},$true)){
    $remove=$false
    if($statement -is [System.Management.Automation.Language.FunctionDefinitionAst]){
        $remove=$statement.Name -in 'Start-Benchmark','Invoke-Tune','Measure-RunFps'
    }elseif($statement -is [System.Management.Automation.Language.AssignmentStatementAst]){
        $remove=$statement.Left.Extent.Text -in '$TuneSteps','$BenchPreset'
    }elseif($statement -is [System.Management.Automation.Language.IfStatementAst]){
        $remove=$statement.Extent.Text.StartsWith('if ($Tune) { Invoke-Tune')
    }
    if($remove){$edits+=@{Start=$statement.Extent.StartOffset;End=$statement.Extent.EndOffset;Text=''}}
}
if($edits.Count -ne 7){throw "Unexpected Play launcher sections: $($edits.Count)"}
$previousStart=$text.Length
foreach($edit in ($edits | Sort-Object { [int]$_.Start } -Descending)){
    if($edit.Start -lt 0 -or $edit.End -lt $edit.Start -or $edit.End -gt $previousStart){
        throw "Invalid or overlapping launcher extent $($edit.Start)..$($edit.End), previous start $previousStart"
    }
    $text=$text.Remove($edit.Start,$edit.End-$edit.Start).Insert($edit.Start,$edit.Text)
    $previousStart=$edit.Start
}
# Aurora identity: no crash relay, jaxe-branded dialog title or user agent in the Play runtime.
$relay="`$ReportUrl = 'https://jaxe-report-relay.jaxe-reports.workers.dev/v1/report'"
if(([regex]::Matches($text,[regex]::Escape($relay))).Count -ne 1){throw 'Expected one crash relay address'}
$text=$text.Replace($relay,"`$ReportUrl = ''")
$override='if ($env:JAXE_REPORT_URL -match ''^https://'') { $ReportUrl = $env:JAXE_REPORT_URL }'
if(([regex]::Matches($text,[regex]::Escape($override))).Count -ne 1){throw 'Expected one crash relay override'}
$text=$text.Replace($override,'# Aurora: crash reports stay off.')
$agent='jaxe-launcher'
if(!$text.Contains($agent)){throw 'Expected launcher user agents'}
$text=$text.Replace($agent,'aurora-launcher')
$title="[Windows.Forms.MessageBox]::Show(`$text, 'jaxe', `$buttons, `$icon)"
if(([regex]::Matches($text,[regex]::Escape($title))).Count -lt 1){throw 'Expected launcher dialog title'}
$text=$text.Replace($title,"[Windows.Forms.MessageBox]::Show(`$text, 'Aurora', `$buttons, `$icon)")
# Keep the upstream source intact and fail closed if its launch anchors move.
$engine='$Exe = Join-Path $Bin ''jaxe.exe'''
$guard='Get-Process jaxe -ErrorAction SilentlyContinue'
if(([regex]::Matches($text,[regex]::Escape($engine))).Count -ne 1 -or !$text.Contains($guard)){
    throw 'Play engine or process guard changed'
}
$text=$text.Replace('jaxe.exe','Aurora.exe').Replace($guard,'Get-AuroraRuntime $Root')
# Route every reachable download through one catalog and consent dialog.
# Remove old network helpers rather than leaving a second way to fetch.
$tree=Parse-Launcher $text
$redirect=@{
    'Get-Agility'='Install-AuroraComponent agility $Root'
    'Get-Xess'='Install-AuroraComponent xess $Root'
    'Get-Anr'='Install-AuroraComponent anr $Root'
    'Get-Radio'='Install-AuroraComponent radio $Root'
    'Get-Vise'='Restore-ViseTree; Install-AuroraComponent vise $Root'
    'Get-Sixm'='Install-AuroraComponent sixm $Root'
    'Get-Kerosene'='Install-AuroraComponent kerosene $Root'
}
$changes=@()
foreach($node in $tree.EndBlock.Statements){
    $replace=$null
    if($node -is [Management.Automation.Language.FunctionDefinitionAst]){
        if($redirect.ContainsKey($node.Name)){
            $replace="function $($node.Name) { $($redirect[$node.Name]) }"
        }elseif($node.Name -eq 'Get-UltrawideMod'){
            $node=$node.Body.EndBlock.Statements[0]
            if(!$node.Extent.Text.Contains('Invoke-WebRequest')){throw 'Ultrawide download changed'}
            $replace='if (!(Install-AuroraComponent ultrawide $Root)) { return $false }'
        }elseif($node.Name -in 'Update-Vise','Update-Kerosene','Install-Update','Check-Update','Send-Report'){
            $replace='# Removed from Play'
        }
    }elseif($node -is [Management.Automation.Language.AssignmentStatementAst] -and $node.Left.Extent.Text -in '$PinnedFetch','$ViseFetch'){
        $replace='# Removed from Play'
    }
    if($null -ne $replace){$changes+=@{Start=$node.Extent.StartOffset;End=$node.Extent.EndOffset;Text=$replace}}
}
if($changes.Count -ne 15){throw "Unexpected Play network sections: $($changes.Count)"}
foreach($edit in ($changes | Sort-Object { [int]$_.Start } -Descending)){
    $text=$text.Remove($edit.Start,$edit.End-$edit.Start).Insert($edit.Start,$edit.Text)
}
$load='. (Join-Path $PSScriptRoot ''GamePath.ps1'')'
$text=$text.Replace($load,$load+[Environment]::NewLine+'. (Join-Path $PSScriptRoot ''Components.ps1'')')
$text=$text.Replace("if (-not (Get-Agility)) { throw 'DirectX setup failed' }","if (!(Get-Command Get-AuroraCatalog)) { throw 'Missing catalog' }")
$text=$text.Replace("if (-not (Get-Xess)) { throw 'Intel setup failed' }","if (@(Get-AuroraCatalog).Count -ne 12) { throw 'Incomplete catalog' }")
if($text -match 'Invoke-WebRequest|Invoke-RestMethod|HttpClient|WebClient' -or !$text.Contains("'Components.ps1'") -or $text.Contains("throw 'Intel setup failed'")){throw 'Unexpected network path in Play'}
$tree=Parse-Launcher $text
$play=@($tree.EndBlock.Statements | Where-Object {$_ -is [Management.Automation.Language.FunctionDefinitionAst] -and $_.Name -eq 'Start-Game'})
$spawn=$play[0].Body.EndBlock.Statements[-1].Extent
if($play.Count -ne 1 -or !$spawn.Text.StartsWith('Start-Process -FilePath $Exe -WorkingDirectory $Root -ArgumentList $a ')){throw 'Unexpected process handoff'}
$prepare=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'Prepare-Play.ps1'))
$text=$text.Insert($spawn.StartOffset,$prepare+[Environment]::NewLine)
$null=Parse-Launcher $text
[IO.File]::WriteAllText([IO.Path]::GetFullPath($Destination),$text,[Text.UTF8Encoding]::new($true))
Write-Output "Wrote play-only runtime $Destination ($($text.Length) characters)"
