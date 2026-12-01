# Fault-injected accounting cannot substitute for a retained child exit handle.
param([Parameter(Mandatory=$true)][string]$RepositoryRoot)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = (Resolve-Path -LiteralPath $RepositoryRoot).Path
. (Join-Path $repo 'tools/owned_window_acceptance/filesystem.ps1')
. (Join-Path $PSScriptRoot 'support.ps1')
. (Join-Path $PSScriptRoot 'session.ps1')
. (Join-Path $PSScriptRoot 'ownership.ps1')
$helper = Get-CheckedWindowPath (Join-Path $repo 'tools/portable_acceptance/owned_process.cs') $false
if ($null -eq ('CtTools.PackageAcceptance.OwnedProcess' -as [type])) { Add-Type -Path $helper }
$shellName = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh.exe' } else { 'powershell.exe' }
$shell = Get-CheckedWindowPath (Join-Path $PSHOME $shellName) $false
$worker = Get-CheckedWindowPath (Join-Path $PSScriptRoot 'exit-worker.ps1') $false
$parent = Get-CheckedWindowPath ([IO.Path]::GetTempPath()) $true
$original = [byte[]](0,255,13,10,0,42,128,254)

function Close-ControlTree($Box) {
    if ($null -eq $Box.Inner) { return }
    try {
        if (-not ($Box.Inner.MainExited -and $Box.Inner.ActiveProcesses -eq 0 -and $Box.Process.HasExited)) { $Box.Inner.Terminate() }
        $wait = [Diagnostics.Stopwatch]::StartNew()
        while (-not ($Box.Inner.MainExited -and $Box.Inner.ActiveProcesses -eq 0 -and $Box.Process.HasExited) -and $wait.Elapsed.TotalSeconds -lt 2) { Start-Sleep -Milliseconds 20 }
        Assert-WindowCondition ($Box.Inner.MainExited -and $Box.Inner.ActiveProcesses -eq 0 -and $Box.Process.HasExited) 'Actual control child did not drain; retain fixture backup'
        $Box.Inner.CloseOutputHandles()
    } finally { $Box.Inner.Dispose(); $Box.Inner = $null }
}

foreach ($case in @('ObservedExit', 'UnknownExit')) {
    $token = [guid]::NewGuid().ToString('N')
    $stage = Join-Path $parent ('ct-owned-window-stage-' + $token)
    New-ExclusiveWindowDirectory $stage
    $safeToClean = $false
    $failure = $null
    $box = [pscustomobject]@{ Inner=$null; Process=$null; Polls=0; Restoring=$false; Disposed=$false }
    try {
        Write-WindowOwner (Join-Path $stage '.owner') $token
        $settings = Join-Path $stage 'fixture-settings.json'
        Write-Exclusive $settings $original
        $factory = {
            param($Executable,$Arguments,$Stage,$Environment,$Stdout,$Stderr)
            $box.Inner = [CtTools.PackageAcceptance.OwnedProcess]::Start($Executable,$Arguments,$Stage,$Environment,(Join-Path $Stage 'child.stdout'),(Join-Path $Stage 'child.stderr'))
            $box.Process = [Diagnostics.Process]::GetProcessById([int]$box.Inner.Id)
            $handle = $box.Process.Handle
            if ($handle -eq [IntPtr]::Zero -or -not $box.Inner.ContainsProcess($box.Inner.Id)) { throw 'Control child handle/ownership unavailable' }
            $wait = [Diagnostics.Stopwatch]::StartNew()
            while (-not [IO.File]::Exists((Join-Path $Stage 'child.ready'))) {
                if ($box.Process.HasExited -or $wait.Elapsed.TotalSeconds -ge 5) { throw 'Control child did not lock fixture' }
                Start-Sleep -Milliseconds 20
            }
            # Simulate accounting already reporting an exited worker and empty
            # Job while this separately retained real child is still alive.
            Write-Exclusive $Stdout ([Text.Encoding]::ASCII.GetBytes('PASS: retained child exit'))
            Write-Exclusive $Stderr ([byte[]]@())
            $proxy = [pscustomobject]@{ MainExited=$true; ActiveProcesses=0; ExitCode=0 }
            $proxy | Add-Member ScriptMethod Terminate { $box.Inner.Terminate() }.GetNewClosure()
            $proxy | Add-Member ScriptMethod CloseOutputHandles { }
            # Keep real ownership in the outer control so a broken supervisor's
            # early Dispose cannot hide an early-restoration defect by killing it.
            $proxy | Add-Member ScriptMethod Dispose { $box.Disposed=$true }.GetNewClosure()
            $proxy
        }.GetNewClosure()
        $arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Quote-Argument $worker) + ' -Settings ' + (Quote-Argument $settings) + ' -Token ' + (Quote-Argument $token)
        $restored = $true
        $errorSeen = $null
        try {
            $null = Invoke-E8Session -Settings $settings -ExpectedOriginal $original -Temporary ([Text.Encoding]::ASCII.GetBytes('temporary')) -Stage $stage -Executable $shell -Arguments $arguments -Environment ([Environment]::GetEnvironmentVariables()) -ExpectedMarker 'PASS: retained child exit' -RestorationConfirmed ([ref]$restored) -DeadlineSeconds 8 -DrainSeconds 2 -ProcessFactory $factory -PollOwned {
                param($Owned)
                $box.Polls++
                if ($case -eq 'ObservedExit' -and $box.Polls -eq 2) { Write-Exclusive (Join-Path $stage 'child.release') ([Text.Encoding]::ASCII.GetBytes($token)) }
            } -AdditionalDrained {
                if ($case -eq 'UnknownExit') { throw 'Injected retained-handle query failure' }
                Test-E8OwnedChildExited ([pscustomobject]@{ Confirmed=$true; Process=$box.Process })
            } -BeforeRestore {
                Assert-WindowCondition $box.Process.HasExited 'Restoration began before retained child exited'
                $box.Restoring=$true
            }
        } catch { $errorSeen = $_ }
        Assert-WindowCondition $box.Disposed 'Supervisor did not close its proxy ownership'
        if ($case -eq 'ObservedExit') {
            Assert-WindowCondition ($null -eq $errorSeen -and $restored -and $box.Restoring -and $box.Polls -ge 2 -and $box.Process.HasExited) "Early-zero accounting bypassed retained exit: $errorSeen"
        } else {
            Assert-WindowCondition ($null -ne $errorSeen -and -not $restored -and -not $box.Restoring) 'Unknown retained exit permitted restoration'
            Assert-WindowCondition ($errorSeen.ToString().Contains('drain unconfirmed')) 'Wrong failure for unknown retained child exit'
        }
        Close-ControlTree $box
        $backup = Join-Path $stage 'settings.original'
        Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($backup)) $original) 'Retained-exit control lost its original backup'
        if (-not $restored) { Restore-E8Settings $settings $backup $original }
        Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($settings)) $original) 'Retained-exit fixture restoration differs'
        $safeToClean = $true
        Write-Output ('PASS retained-exit control: ' + $case)
    } catch { $failure = $_; throw }
    finally {
        Close-ControlTree $box
        if ($null -ne $box.Process) { $box.Process.Dispose() }
        if (-not $safeToClean) { throw "Retained-exit control $case failed: $failure. Retaining owned stage: $stage" }
        Remove-WindowStage $stage $parent $token
    }
}
Write-Output 'PASS: retained real child exit overrides early-zero/unknown accounting; no native GUI or real profile'
