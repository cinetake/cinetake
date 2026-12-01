# Diagnostic control only. No archive, application, FFmpeg, Cargo or capture runs.
# The outer owned Job Object is required even while the old helper can hang.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'helpers.ps1')
Add-Type -Path (Join-Path $PSScriptRoot 'owned_process.cs')
$parent = [IO.Path]::GetFullPath($PSScriptRoot)
$owned = Join-Path $parent ('ct-portable-timeout-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $owned -ErrorAction Stop
$watchdog = $null
try {
    $shell = [Diagnostics.Process]::GetCurrentProcess().MainModule.FileName
    Assert-Condition ([IO.Path]::GetFileName($shell) -in @('powershell.exe','pwsh.exe')) 'Run this fixture from a console PowerShell host'
    $utf8 = [Text.UTF8Encoding]::new($true)
    $sleeper = Join-Path $owned 'sleeping-child.ps1'
    $parentScript = Join-Path $owned 'exiting-parent.ps1'
    $worker = Join-Path $owned 'watched-worker.ps1'
    $parentMarker = Join-Path $owned 'parent.json'
    $workerMarker = Join-Path $owned 'worker.json'
    [IO.File]::WriteAllText($sleeper, 'Write-Output "owned descendant has inherited stdout"; Start-Sleep -Seconds 60', $utf8)
    # CreateProcess inherits the parent's redirected pipes. The fixture does not
    # request breakaway, so both generations remain in the outer watchdog job.
    $parentText = @'
param([string]$Shell,[string]$Sleeper,[string]$Marker)
$ErrorActionPreference='Stop'
Add-Type -TypeDefinition @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class PipeDescendant {
 [StructLayout(LayoutKind.Sequential)] public struct SI { public int cb; public IntPtr r,d,t; public uint x,y,w,h,cx,cy,f,flags; public ushort show,rn; public IntPtr rb,input,output,error; }
 [StructLayout(LayoutKind.Sequential)] public struct PI { public IntPtr process,thread; public uint pid,tid; }
 [DllImport("kernel32.dll",SetLastError=true)] public static extern IntPtr GetStdHandle(int which);
 [DllImport("kernel32.dll",SetLastError=true)] public static extern bool SetHandleInformation(IntPtr handle,uint mask,uint flags);
 [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)] public static extern bool CreateProcessW(string app,StringBuilder args,IntPtr pa,IntPtr ta,bool inherit,uint flags,IntPtr env,string cwd,ref SI si,out PI pi);
 [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr handle);
}
"@
$info=New-Object PipeDescendant+SI
$info.cb=[Runtime.InteropServices.Marshal]::SizeOf($info); $info.flags=0x100
$info.input=[PipeDescendant]::GetStdHandle(-10); $info.output=[PipeDescendant]::GetStdHandle(-11); $info.error=[PipeDescendant]::GetStdHandle(-12)
foreach($handle in @($info.input,$info.output,$info.error)){if(-not [PipeDescendant]::SetHandleInformation($handle,1,1)){throw 'Could not make owned standard handle inheritable'}}
$started=New-Object PipeDescendant+PI
$command=New-Object Text.StringBuilder ('"'+$Shell+'" -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$Sleeper+'"')
if(-not [PipeDescendant]::CreateProcessW($Shell,$command,[IntPtr]::Zero,[IntPtr]::Zero,$true,0x08000000,[IntPtr]::Zero,(Split-Path -Parent $Sleeper),[ref]$info,[ref]$started)){throw 'Could not start owned descendant'}
[void][PipeDescendant]::CloseHandle($started.thread); [void][PipeDescendant]::CloseHandle($started.process)
@{Parent=$PID;Descendant=$started.pid}|ConvertTo-Json|Set-Content -LiteralPath ($Marker+'.partial') -Encoding UTF8
Move-Item -LiteralPath ($Marker+'.partial') -Destination $Marker
exit 0
'@
    [IO.File]::WriteAllText($parentScript, $parentText, $utf8)
    $workerText = @'
param([string]$Helpers,[string]$Shell,[string]$ParentScript,[string]$Sleeper,[string]$ParentMarker,[string]$WorkerMarker,[string]$Root)
$ErrorActionPreference='Stop'
. $Helpers
$clock=[Diagnostics.Stopwatch]::StartNew()
try {
 $null=Invoke-CheckedProcess -Executable $Shell -Arguments @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',$ParentScript,'-Shell',$Shell,'-Sleeper',$Sleeper,'-Marker',$ParentMarker) -WorkingDirectory $Root -StateDirectory $Root -Label 'pipe descendant control' -TimeoutSeconds 4
 @{UnexpectedSuccess=$true;Seconds=$clock.Elapsed.TotalSeconds}|ConvertTo-Json|Set-Content -LiteralPath $WorkerMarker -Encoding UTF8
 exit 2
} catch {
 @{ExpectedTimeout=($_.Exception.Message -match 'exceeded.*budget');Error=$_.Exception.Message;Seconds=$clock.Elapsed.TotalSeconds}|ConvertTo-Json|Set-Content -LiteralPath $WorkerMarker -Encoding UTF8
 if($_.Exception.Message -notmatch 'exceeded.*budget'){exit 3}
 exit 0
}
'@
    [IO.File]::WriteAllText($worker, $workerText, $utf8)
    $windows = [Environment]::GetFolderPath('Windows')
    $environment = @{SystemRoot=$windows;WINDIR=$windows;PATH=(Join-Path $windows 'System32');TEMP=$owned;TMP=$owned;USERPROFILE=$owned;APPDATA=$owned;LOCALAPPDATA=$owned}
    $arguments = @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',$worker,
        '-Helpers',(Join-Path $PSScriptRoot 'helpers.ps1'),'-Shell',$shell,'-ParentScript',$parentScript,
        '-Sleeper',$sleeper,'-ParentMarker',$parentMarker,'-WorkerMarker',$workerMarker,'-Root',$owned)
    $command = ($arguments | ForEach-Object { Quote-NativeArgument $_ }) -join ' '
    $watchdog = [CtTools.PackageAcceptance.OwnedProcess]::Start($shell,$command,$owned,$environment,
        (Join-Path $owned 'watch.stdout'),(Join-Path $owned 'watch.stderr'))
    $deadline = [Diagnostics.Stopwatch]::StartNew()
    $roles = $null
    $observedExitedParentWithLiveDescendant = $false
    while ($deadline.Elapsed.TotalSeconds -lt 12 -and -not ($watchdog.MainExited -and $watchdog.ActiveProcesses -eq 0)) {
        if ($null -eq $roles -and (Test-Path -LiteralPath $parentMarker)) {
            $roles = Get-Content -LiteralPath $parentMarker -Raw | ConvertFrom-Json
        }
        if ($null -ne $roles -and -not $watchdog.ContainsProcess($roles.Parent) -and $watchdog.ContainsProcess($roles.Descendant)) {
            $observedExitedParentWithLiveDescendant = $true
        }
        Start-Sleep -Milliseconds 20
    }
    $forced = -not ($watchdog.MainExited -and $watchdog.ActiveProcesses -eq 0)
    if ($forced) {
        $watchdog.Terminate()
        $cleanup = [Diagnostics.Stopwatch]::StartNew()
        while (-not ($watchdog.MainExited -and $watchdog.ActiveProcesses -eq 0) -and $cleanup.Elapsed.TotalSeconds -lt 5) { Start-Sleep -Milliseconds 20 }
    }
    $finished = $watchdog.MainExited -and $watchdog.ActiveProcesses -eq 0
    Write-Host "Outer elapsed=$($deadline.Elapsed.TotalSeconds), mainExited=$($watchdog.MainExited), active=$($watchdog.ActiveProcesses), observedParentExit=$observedExitedParentWithLiveDescendant, forced=$forced"
    if ($finished) { $watchdog.CloseOutputHandles() }
    $diagnostics = @($parentMarker, $workerMarker)
    if ($finished) { $diagnostics += @((Join-Path $owned 'watch.stdout'), (Join-Path $owned 'watch.stderr')) }
    foreach ($diagnostic in $diagnostics) {
        if (Test-Path -LiteralPath $diagnostic) {
            $text = [IO.File]::ReadAllText($diagnostic)
            if ($text.Length -gt 4000) { $text = $text.Substring($text.Length - 4000) }
            Write-Host ([IO.Path]::GetFileName($diagnostic) + ': ' + $text)
        }
    }
    Assert-Condition $finished 'Outer job did not finish terminating its owned processes'
    Assert-Condition (Test-Path -LiteralPath $parentMarker) ('Fixture did not spawn its descendant: ' + [IO.File]::ReadAllText((Join-Path $owned 'watch.stderr')))
    Assert-Condition $observedExitedParentWithLiveDescendant 'Fixture did not observe an exited parent with a still-owned live descendant'
    Write-Host "Owned main $($roles.Parent), descendant $($roles.Descendant); forced outer teardown=$forced"
    Assert-Condition (-not $forced) 'RED: helper exceeded its 4 second deadline after the parent exited; descendant kept its pipes open (outer owned job terminated everything)'
    Assert-Condition (Test-Path -LiteralPath $workerMarker) 'Worker produced no outcome'
    $result = Get-Content -LiteralPath $workerMarker -Raw | ConvertFrom-Json
    Assert-Condition ($result.ExpectedTimeout -and $result.Seconds -lt 9 -and $watchdog.ExitCode -eq 0) ('Unexpected worker result: ' + ($result | ConvertTo-Json -Compress))
} finally {
    if ($null -ne $watchdog) { $watchdog.Dispose() }
    Remove-OwnedDirectory $owned $parent
}
Write-Host 'PASS: whole-process-tree deadline rejected the held-pipe child and closed its descendants; private files removed.'
