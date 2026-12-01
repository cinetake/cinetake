# Captures only the generated HWND in an explicitly supplied, already-built test.
param(
    [Parameter(Mandatory=$true)][string]$TestBinary,
    [Parameter(Mandatory=$true)][string]$FFmpegBin,
    [string]$WorkParent = [IO.Path]::GetTempPath(),
    [switch]$Occluded
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'filesystem.ps1')
. (Join-Path $PSScriptRoot 'process.ps1')

Assert-WindowCondition ([Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT) 'Owned-window acceptance requires Windows'
$binary = Get-CheckedWindowPath $TestBinary $false
$ffmpeg = Get-CheckedWindowPath $FFmpegBin $true
$parent = Get-CheckedWindowPath $WorkParent $true
Assert-WindowCondition ([IO.Path]::GetExtension($binary) -ieq '.exe') 'TestBinary must be the already-built test executable'
Assert-WindowCondition (-not $ffmpeg.Contains(';')) 'FFmpegBin must be one PATH directory'
foreach ($family in @('avcodec', 'avformat', 'avutil', 'avfilter', 'avdevice', 'swresample', 'swscale')) {
    $libraries = @(Get-ChildItem -LiteralPath $ffmpeg -File -Filter ($family + '-*.dll'))
    Assert-WindowCondition ($libraries.Count -eq 1) "Expected one explicit $family DLL"
    Assert-WindowAncestors $libraries[0].FullName
}
Write-Host ('Host: PowerShell {0}; {1}' -f $PSVersionTable.PSVersion, [Environment]::OSVersion.VersionString)
Write-Host ('Test SHA256: ' + (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash)
Write-Host ('FFmpeg bin: ' + $ffmpeg)

$token = [guid]::NewGuid().ToString('N')
$stage = Join-Path $parent ('ct-owned-window-stage-' + $token)
New-ExclusiveWindowDirectory $stage
$marked = $false
$drainConfirmed = $true
try {
    Write-WindowOwner (Join-Path $stage '.owner') $token
    $marked = $true
    $media = Join-Path $stage ('ct-owned-window-' + $token)
    $state = Join-Path $stage 'child-state'
    New-ExclusiveWindowDirectory $media
    New-ExclusiveWindowDirectory $state
    Invoke-OwnedWindowChild -Binary $binary -Stage $stage -Media $media -State $state -FfmpegBin $ffmpeg -DrainConfirmed ([ref]$drainConfirmed) -Occluded:$Occluded
    Assert-WindowAncestors $media
    Assert-WindowCondition (@(Get-ChildItem -LiteralPath $media -Force).Count -eq 0) 'Generated media remain after the child reported success'
} finally {
    Assert-WindowCondition $drainConfirmed "Child drain could not be proved; refusing cleanup while it may still run. Owned stage: $stage"
    if ($marked) {
        Remove-WindowStage $stage $parent $token
    } else {
        # Marker creation failed before a child could launch. Remove only an empty
        # atomically created directory; never recursively adopt an unmarked tree.
        Assert-WindowAncestors $stage
        [IO.Directory]::Delete($stage, $false)
        Assert-WindowCondition (-not (Test-Path -LiteralPath $stage)) 'Unmarked owned stage remains'
    }
}
if ($Occluded) {
    Write-Host 'PASS: owned-window controlled occlusion, exact generated pixels and explicit encoder PTS; private process tree stopped and files removed.'
} else {
    Write-Host 'PASS: owned-window native capture, exact generated pixels and explicit encoder PTS; private process tree stopped and files removed.'
}
