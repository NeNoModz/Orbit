param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference='Stop'
$source=(Resolve-Path -LiteralPath $Folder).Path
$fixture=Join-Path ([IO.Path]::GetTempPath()) ('Aurora native '+[guid]::NewGuid())
$game=Join-Path $fixture 'Fixture Game'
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
    $old=$env:JAXE_PREVIOUS_RUN
    $env:JAXE_PREVIOUS_RUN='not inherited'
    $ini=@("GameDir=$game","CacheDir=$fixture\shader-cache",'SmoothOnce=5','ModMenu=Off','Mods=Off','Multiplayer=Off','Kerosene=Off','Hdr=Off','Console=Series X','Resolution=4K','Upscaler=FSR','FrameGen=Off','StreamBudget=3500')
    $pass=0
    foreach($expected in 'native','PowerShell'){
        $pass++
        # Lower-case legacy INI value is accepted by PowerShell, but not by
        # the canonical Rust planner. It must use the prepared fallback once.
        $intro=if($pass -eq 1){'Skip'}else{'skip'}
        $ini+@("Intro=$intro") | Set-Content -LiteralPath "$fixture\jaxe.ini" -Encoding UTF8
        $start=New-Object System.Diagnostics.ProcessStartInfo
        $start.FileName="$fixture\Aurora-Launcher.exe"
        $start.Arguments='--play'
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
        $owner=$out.Result
        if($owner.Trim() -cne "Aurora launch owner: $expected"){throw "Wrong launch owner $owner on $pass"}
        for($retry=0; $retry -lt 100 -and !(Test-Path "$fixture\done.txt"); $retry++){Start-Sleep -Milliseconds 50}
        if((Get-Content -Raw "$fixture\count.txt") -ne ('1'*$pass)){throw 'Missing or duplicate game launch'}
        if((Get-Content -Raw "$fixture\stale.txt") -cne 'absent'){throw 'Stale environment inherited'}
        if((Get-Content -Raw "$fixture\cache.txt") -ne "$fixture\shader-cache"){throw 'Wrong cache root'}
        $actual=(Get-Content "$fixture\args.txt") -join '|'
        if($actual -ne "run|$game\game_scarlett_master.exe|--execute|--console|series-x|--stream-budget|3500|--|-skipToIIS"){throw "Argument mismatch: $actual"}
        if(!(Test-Path "$fixture\data\00000001\launcher-wrote.ini")){throw 'Missing prepared game settings'}
        if($pass -eq 1){
            if((Get-Content -Raw "$fixture\logs\run-*.log").Trim() -ne 'stdout fixture'){throw 'Missing stdout'}
            if((Get-Content -Raw "$fixture\logs\run-*.log.err").Trim() -ne 'stderr fixture'){throw 'Missing stderr'}
        }
        Remove-Item "$fixture\done.txt"
        Write-Output "Verified $expected child: single launch, command, game settings, cache and environment"
    }
}finally{
    $env:JAXE_PREVIOUS_RUN=$old
    if(Test-Path -LiteralPath $fixture){Remove-Item -LiteralPath $fixture -Recurse -Force -ErrorAction SilentlyContinue}
}
