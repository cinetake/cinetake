# One read-only resource query, always launched under a separately bounded Job.
param(
    [string]$Stage, [string]$Token,
    [ValidateSet('worker.stdout','worker.stderr','gui.stdout','gui.stderr')][string]$Name
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
. (Join-Path $PSScriptRoot '../owned_window_acceptance/filesystem.ps1')
$stage = Get-CheckedWindowPath $Stage $true
Assert-WindowCondition ([IO.File]::ReadAllText((Join-Path $stage '.owner')) -ceq $Token) 'Not an owned diagnostic stage'
$path = Get-CheckedWindowPath (Join-Path $stage $Name) $false
Add-Type -Path (Join-Path $PSScriptRoot 'file_lock.cs')
Write-Output ($Name + ': ' + [CtTools.NativeHistoryAcceptance.FileLock]::Query($path))
