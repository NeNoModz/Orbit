param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference='Stop'
$source=(Resolve-Path -LiteralPath $Folder).Path
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('Aurora native '+[guid]::NewGuid())
$game=Join-Path $fixture ('Fixture Game '+[char]0x4E2D)
$old=$env:JAXE_PREVIOUS_RUN
try{
    [void][IO.Directory]::CreateDirectory($game)
    [void][IO.Directory]::CreateDirectory("$fixture\bin\D3D12")
    foreach($name in 'Aurora-Launcher.exe','jaxe.ps1','Components.ps1','GamePath.ps1'){
        Copy-Item -LiteralPath (Join-Path $source $name) -Destination $fixture
    }
    [IO.File]::WriteAllText("$game\MicrosoftGame.Config",'<Game><TitleId>1</TitleId></Game>')
    [IO.File]::WriteAllText("$game\game_scarlett_master.exe",'')
    Add-Type -TypeDefinition @'
[assembly:System.Reflection.AssemblyFileVersion("1.621.0.0")]
public static class NativeVersionFixture {}
'@ -OutputAssembly "$fixture\bin\D3D12\D3D12Core.dll" -OutputType Library
    Add-Type -TypeDefinition @'
using System;
using System.IO;
public static class NativePlayProbe {
    public static void Main(string[] args) {
        Console.WriteLine("stdout fixture");
        Console.Error.WriteLine("stderr fixture");
        File.AppendAllText("count.txt", "1");
        File.WriteAllLines("args.txt",args);
        File.WriteAllText("cache.txt",Environment.GetEnvironmentVariable("JAXE_CACHE_DIR"));
        File.WriteAllText("stale.txt",Environment.GetEnvironmentVariable("JAXE_PREVIOUS_RUN") ?? "absent");
        File.WriteAllText("done.txt","yes");
    }
}
'@ -OutputAssembly "$fixture\bin\Aurora.exe" -OutputType ConsoleApplication
    $env:JAXE_PREVIOUS_RUN='not inherited'
    # Only the temporary fixture redirects the warning dialog to a file.
    $scriptFile="$fixture\jaxe.ps1"
    $orig=[IO.File]::ReadAllText($scriptFile)
    $dialog="[void][Windows.Forms.MessageBox]::Show("+'$message'+",'Aurora native Play','OK','Warning')"
    if(!$orig.Contains($dialog)){throw 'Missing warning fixture anchor'}
    $orig=$orig.Replace($dialog,'[IO.File]::AppendAllText("$Root\warning.txt",$message)')
    $pin=(Get-FileHash "$fixture\Aurora-Launcher.exe").Hash
    $ini=@("GameDir=$game","CacheDir=$fixture\shader-cache",'SmoothOnce=5','ModMenu=Off','Mods=Off','Multiplayer=Off','Kerosene=Off','Hdr=Off','Console=Series X','Resolution=4K','Upscaler=FSR','FrameGen=Off','StreamBudget=3500')
    $pass=0
    foreach($case in 'native','mismatch','spawn','missing'){
        $pass++
        $expected=if($case -eq 'native'){'native'}else{'PowerShell'}
        # Lower-case legacy INI value is accepted by PowerShell, but not by
        # the canonical Rust planner. It must use the prepared fallback once.
        $intro=if($case -eq 'mismatch'){'skip'}else{'Skip'}
        $scriptText=$orig
        if($case -eq 'spawn'){
            # Remove the probe only during the real native CreateProcess call.
            $scriptText=$orig.Replace('$committed=$false','$committed=$false; [IO.File]::Move($Exe,"$Exe.hold")')
            $scriptText=$scriptText.Replace('$code=$helper.ExitCode','$code=$helper.ExitCode; [IO.File]::Move("$Exe.hold",$Exe)')
        }
        if($case -eq 'missing'){Remove-Item -LiteralPath "$fixture\Aurora-Launcher.exe"}
        [IO.File]::WriteAllText($scriptFile,$scriptText,[Text.UTF8Encoding]::new($true))
        $ini+@("Intro=$intro") | Set-Content -LiteralPath "$fixture\jaxe.ini" -Encoding UTF8
        $start=New-Object System.Diagnostics.ProcessStartInfo
        $start.FileName="$PSHOME\powershell.exe"
        $start.Arguments='-NoProfile -File "'+$scriptFile+'" -NoGui -AuroraPrepare'
        $start.EnvironmentVariables['AURORA_NATIVE_SHA']=$pin
        $start.WorkingDirectory=$fixture
        $start.UseShellExecute=$false
        $start.RedirectStandardOutput=$true
        $start.RedirectStandardError=$true
        $proc=[Diagnostics.Process]::Start($start)
        $out=$proc.StandardOutput.ReadToEndAsync()
        $err=$proc.StandardError.ReadToEndAsync()
        if(!$proc.WaitForExit(60000)){$proc.Kill();throw "Native test timeout $pass"}
        $proc.WaitForExit()
        if($proc.ExitCode -ne 0){throw "Native test failed ($($proc.ExitCode)): $($err.Result)"}
        $owner=Get-Content -LiteralPath "$fixture\logs\native-play.log" -Tail 1
        if(!$owner.EndsWith("Aurora launch owner: $expected")){throw "Wrong launch owner $owner on $pass"}
        $reason=@{mismatch='plan differed';spawn='could not create';missing='missing or could not be verified'}[$case]
        if($reason){
            if($owner -notmatch $reason -or (Get-Content -Raw "$fixture\warning.txt") -notmatch $reason){throw "Missing warning: $owner"}
            Remove-Item "$fixture\warning.txt"
        }
        for($retry=0; $retry -lt 100 -and !(Test-Path "$fixture\done.txt"); $retry++){Start-Sleep -Milliseconds 50}
        if((Get-Content -Raw "$fixture\count.txt") -ne ('1'*$pass)){throw 'Missing or duplicate game launch'}
        if((Get-Content -Raw "$fixture\stale.txt") -cne 'absent'){throw 'Stale environment inherited'}
        if((Get-Content -Raw -Encoding UTF8 "$fixture\cache.txt") -ne "$fixture\shader-cache"){throw 'Wrong cache root'}
        $actual=(Get-Content -Encoding UTF8 "$fixture\args.txt") -join '|'
        if($actual -ne "run|$game\game_scarlett_master.exe|--execute|--console|series-x|--stream-budget|3500|--|-skipToIIS"){throw "Argument mismatch: $actual"}
        if(!(Test-Path "$fixture\data\00000001\launcher-wrote.ini")){throw 'Missing prepared game settings'}
        if($pass -eq 1){
            if((Get-Content -Raw "$fixture\logs\run-*.log").Trim() -ne 'stdout fixture'){throw 'Missing stdout'}
            if((Get-Content -Raw "$fixture\logs\run-*.log.err").Trim() -ne 'stderr fixture'){throw 'Missing stderr'}
        }
        Remove-Item "$fixture\done.txt"
        Write-Output "Verified $expected child ($case): single launch, command, game settings, cache and environment"
    }
}finally{
    $env:JAXE_PREVIOUS_RUN=$old
    if(Test-Path -LiteralPath $fixture){Remove-Item -LiteralPath $fixture -Recurse -Force -ErrorAction SilentlyContinue}
}
