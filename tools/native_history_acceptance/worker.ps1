# UIA child. Settings and cleanup always belong to the parent.
param(
    [Parameter(Mandatory=$true)][string]$RepositoryRoot,
    [Parameter(Mandatory=$true)][string]$BinaryPath,
    [Parameter(Mandatory=$true)][string]$ProjectPath,
    [Parameter(Mandatory=$true)][string]$Token
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
# Preserve the exact title's Unicode punctuation in redirected PS5/PS7 evidence.
[Console]::OutputEncoding = New-Object Text.UTF8Encoding($false)
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
. (Join-Path $RepositoryRoot 'tools/owned_window_acceptance/filesystem.ps1')
. (Join-Path $PSScriptRoot 'support.ps1')
. (Join-Path $PSScriptRoot 'uia.ps1')
. (Join-Path $PSScriptRoot 'ownership.ps1')
$script:gui = $null
$script:clock = [Diagnostics.Stopwatch]::StartNew()
$repo = Get-CheckedWindowPath $RepositoryRoot $true
$brand = Get-E8Brand $repo
$binary = Get-CheckedWindowPath $BinaryPath $false
$projectPath = Get-CheckedWindowPath $ProjectPath $false
$stage = [IO.Path]::GetDirectoryName($projectPath)
Assert-WindowCondition ($env:CT_E8_WORKER_TOKEN -ceq $Token -and [IO.File]::ReadAllText((Join-Path $stage '.owner')) -ceq $Token) 'Worker is missing its parent-owned token'
Assert-NoEditor $brand.Id
$stem = [IO.Path]::GetFileNameWithoutExtension($projectPath)
$script:cleanTitle = $stem + ' ' + [char]0x2013 + ' ' + $brand.Name
$script:dirtyTitle = $stem + ' ' + [char]0x2022 + ' ' + [char]0x2013 + ' ' + $brand.Name
$initial = [IO.File]::ReadAllBytes($projectPath)
function Write-Evidence([string]$Message) { Write-Output $Message }
function Assert-File([byte[]]$Expected) {
    Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($projectPath)) $Expected) 'Owned project bytes changed without Save'
}
function Message([string]$Key) {
    $text = [IO.File]::ReadAllText((Join-Path $repo 'crates/ct-i18n/locales/en/app.ftl'), [Text.Encoding]::UTF8)
    $matches = [regex]::Matches($text, '(?m)^' + [regex]::Escape($Key) + ' = ([^\r\n]+)\r?$')
    Assert-WindowCondition ($matches.Count -eq 1) "Missing unambiguous English label: $Key"
    $value = $matches[0].Groups[1].Value.Trim()
    Assert-WindowCondition (-not $value.Contains('{')) 'Expected label now needs Fluent formatting'
    $value
}
try {
    # Start-Process requests no Job breakaway. Retain the GUI handle, then require
    # the parent to prove both PIDs belong to its exact private Job before UIA.
    $script:gui = Start-Process -FilePath $binary -ArgumentList (Quote-Argument $projectPath) -WorkingDirectory $repo -PassThru -WindowStyle Normal -RedirectStandardOutput (Join-Path $stage 'gui.stdout') -RedirectStandardError (Join-Path $stage 'gui.stderr')
    $retainedHandle = $script:gui.Handle
    Assert-WindowCondition ($retainedHandle -ne [IntPtr]::Zero) 'GUI handle unavailable'
    $ack = Publish-E8Ownership $stage $Token ([uint32]$script:gui.Id)
    Wait-E8OwnershipAck $stage $ack
    $null = Wait-For 'owned saved project title exposed by native UIA' { Get-TestWindow } -Seconds 15
    Assert-Title $false
    Assert-File $initial
    Invoke-Named (Message 'tool-animations')
    Invoke-Named (Message 'camera-title')
    Invoke-Named (Message 'camera-enable')
    Assert-Title $true
    Assert-File $initial
    Invoke-MenuAction (Message 'menu-edit') (Message 'action-undo')
    Assert-CameraDisabled
    Assert-Title $false
    Assert-File $initial
    Invoke-MenuAction (Message 'menu-edit') (Message 'action-redo')
    Assert-Title $true
    Assert-File $initial
    Invoke-MenuAction (Message 'menu-file') (Message 'action-save-project')
    Assert-Title $false
    $saved = [IO.File]::ReadAllBytes($projectPath)
    Assert-WindowCondition ((Hash-Bytes $saved) -cne (Hash-Bytes $initial)) 'Save did not publish the camera edit'
    $savedProject = [Text.Encoding]::UTF8.GetString($saved) | ConvertFrom-Json
    Assert-WindowCondition ($null -ne $savedProject.timeline.camera -and $savedProject.media.Count -eq 0) 'Saved project lacks the intended camera edit'
    Invoke-MenuAction (Message 'menu-edit') (Message 'action-undo')
    Assert-CameraDisabled
    Assert-Title $true
    Assert-File $saved
    Invoke-MenuAction (Message 'menu-edit') (Message 'action-redo')
    Assert-Title $false
    Assert-File $saved
    Invoke-MenuAction (Message 'menu-file') (Message 'action-quit')
    Assert-WindowCondition ($script:gui.WaitForExit(10000)) 'Normal File/Exit did not terminate the GUI'
    Assert-WindowCondition ($script:gui.ExitCode -eq 0) 'Normal GUI exit was nonzero'
    Assert-File $saved
    Write-Output 'PASS: native E8 titles/files/savepoints and normal GUI Exit0'
} catch {
    Write-Output ('FAIL worker: ' + $_.Exception.Message)
    exit 1
}
# No settings restoration/forced cleanup in this worker: the parent owns it even
# when the worker never returns from native UIA. It also owns all GUI descendants.
exit 0
