# A generated child keeps only its private settings fixture locked until release.
param([string]$Settings, [string]$Token)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'support.ps1')
$stage = [IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($Settings))
if ([IO.Path]::GetFileName($Settings) -cne 'fixture-settings.json' -or [IO.File]::ReadAllText((Join-Path $stage '.owner')) -cne $Token) { throw 'Not an owned exit-control fixture' }
[IO.File]::WriteAllBytes($Settings, [Text.Encoding]::ASCII.GetBytes('worker changed fixture'))
$held = [IO.File]::Open($Settings, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
try {
    Write-Exclusive (Join-Path $stage 'child.ready') ([Text.Encoding]::ASCII.GetBytes($Token))
    $wait = [Diagnostics.Stopwatch]::StartNew()
    while (-not [IO.File]::Exists((Join-Path $stage 'child.release'))) {
        if ($wait.Elapsed.TotalSeconds -ge 20) { throw 'Exit-control release missing' }
        Start-Sleep -Milliseconds 20
    }
} finally { $held.Dispose() }
exit 0
