# Synthetic child only: no UIAutomation, GUI, real profile, audio or capture APIs.
param(
    [ValidateSet('Good','BadMarker','Hang','Holder')][string]$Mode,
    [string]$Settings, [string]$Token
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'support.ps1')
$stage = [IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($Settings))
if ([IO.Path]::GetFileName($Settings) -cne 'fixture-settings.json' -or
    [IO.File]::ReadAllText((Join-Path $stage '.owner')) -cne $Token) { throw 'Not an owned control settings fixture' }
if ($Mode -eq 'Holder') {
    $held = [IO.File]::Open($Settings, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    try {
        Write-Exclusive (Join-Path $stage 'holder.ready') ([Text.Encoding]::ASCII.GetBytes('owned child holds fixture'))
        while ($true) { Start-Sleep -Milliseconds 100 }
    } finally { $held.Dispose() }
    exit 0
}
[IO.File]::WriteAllBytes($Settings, [Text.Encoding]::ASCII.GetBytes('worker changed fixture'))
Write-Output ('CONTROL mode=' + $Mode)
if ($Mode -eq 'Hang') {
    $shellName = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh.exe' } else { 'powershell.exe' }
    $arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Quote-Argument $PSCommandPath) +
        ' -Mode Holder -Settings ' + (Quote-Argument $Settings) + ' -Token ' + (Quote-Argument $Token)
    # This synthetic descendant inherits the supervisor's Job and holds the file
    # until that Job is terminated. Its window stays hidden and it emits no data.
    $child = Start-Process -FilePath (Join-Path $PSHOME $shellName) -ArgumentList $arguments -WorkingDirectory $stage -WindowStyle Hidden -PassThru
    $handle = $child.Handle
    if ($handle -eq [IntPtr]::Zero) { throw 'Missing owned synthetic descendant handle' }
    $until = [Diagnostics.Stopwatch]::StartNew()
    while (-not [IO.File]::Exists((Join-Path $stage 'holder.ready'))) {
        if ($child.HasExited -or $until.Elapsed.TotalSeconds -ge 5) { throw 'Synthetic file-lock child did not become ready' }
        Start-Sleep -Milliseconds 20
    }
    while ($true) { Start-Sleep -Milliseconds 100 }
}
if ($Mode -eq 'BadMarker') { Write-Output 'wrong marker' }
else { Write-Output 'PASS: synthetic E8 supervisor control' }
exit 0
