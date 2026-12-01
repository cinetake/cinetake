# Controls use only private temporary settings and real owned child processes.
param([Parameter(Mandatory=$true)][string]$RepositoryRoot)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = (Resolve-Path -LiteralPath $RepositoryRoot).Path
. (Join-Path $repo 'tools/owned_window_acceptance/filesystem.ps1')
. (Join-Path $PSScriptRoot 'support.ps1')
. (Join-Path $PSScriptRoot 'session.ps1')
$helper = Get-CheckedWindowPath (Join-Path $repo 'tools/portable_acceptance/owned_process.cs') $false
if ($null -eq ('CtTools.PackageAcceptance.OwnedProcess' -as [type])) { Add-Type -Path $helper }
$shellName = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh.exe' } else { 'powershell.exe' }
$shell = Get-CheckedWindowPath (Join-Path $PSHOME $shellName) $false
$worker = Get-CheckedWindowPath (Join-Path $PSScriptRoot 'control-worker.ps1') $false
$parent = Get-CheckedWindowPath ([IO.Path]::GetTempPath()) $true
$original = [byte[]](0,255,13,10,0,42,128,254)
$temporary = [Text.Encoding]::ASCII.GetBytes('temporary control settings')
foreach ($case in @('Good','BadMarker','Hang','UnknownDrain','RestoreDenied')) {
    $token = [guid]::NewGuid().ToString('N')
    $stage = Join-Path $parent ('ct-owned-window-stage-' + $token)
    New-ExclusiveWindowDirectory $stage
    $marked = $false
    $safeToClean = $false
    $controlFailure = $null
    $restored = $true
    $box = [pscustomobject]@{ Inner=$null; ActualDrained=$false; RejectQuery=($case -eq 'UnknownDrain'); Lock=$null; BeforeRestoreSeen=$false }
    try {
        Write-WindowOwner (Join-Path $stage '.owner') $token
        $marked = $true
        $settings = Join-Path $stage 'fixture-settings.json'
        $sentinel = Join-Path $stage 'unrelated.original'
        Write-Exclusive $settings $original
        Write-Exclusive $sentinel $original
        $mode = if ($case -in @('UnknownDrain','RestoreDenied')) { 'Good' } else { $case }
        $arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Quote-Argument $worker) +
            ' -Mode ' + $mode + ' -Settings ' + (Quote-Argument $settings) + ' -Token ' + (Quote-Argument $token)
        # Wrap real queries solely to inject a status-observation failure after
        # actual exit. No child escapes ownership or becomes deliberately unkillable.
        $factory = {
            param($Executable,$Arguments,$Stage,$Environment,$Stdout,$Stderr)
            $box.Inner = [CtTools.PackageAcceptance.OwnedProcess]::Start($Executable,$Arguments,$Stage,$Environment,$Stdout,$Stderr)
            $proxy = New-Object PSObject
            $proxy | Add-Member ScriptProperty MainExited { $box.Inner.MainExited }.GetNewClosure()
            $proxy | Add-Member ScriptProperty ActiveProcesses {
                if ($box.RejectQuery -and $box.Inner.MainExited) { throw 'injected process-status query failure' }
                $box.Inner.ActiveProcesses
            }.GetNewClosure()
            $proxy | Add-Member ScriptProperty ExitCode { $box.Inner.ExitCode }.GetNewClosure()
            $proxy | Add-Member ScriptMethod Terminate { $box.Inner.Terminate() }.GetNewClosure()
            $proxy | Add-Member ScriptMethod CloseOutputHandles { $box.Inner.CloseOutputHandles() }.GetNewClosure()
            $proxy | Add-Member ScriptMethod Dispose {
                try {
                    $poll = [Diagnostics.Stopwatch]::StartNew()
                    while (-not ($box.Inner.MainExited -and $box.Inner.ActiveProcesses -eq 0) -and $poll.Elapsed.TotalSeconds -lt 1) { Start-Sleep -Milliseconds 10 }
                    $box.ActualDrained = $box.Inner.MainExited -and $box.Inner.ActiveProcesses -eq 0
                } finally { $box.Inner.Dispose() }
            }.GetNewClosure()
            $proxy
        }.GetNewClosure()
        $beforeRestore = {
            if (-not $box.ActualDrained) { throw 'Restoration began before real process drain' }
            $box.BeforeRestoreSeen = $true
            if ($case -eq 'RestoreDenied') {
                # Parent-held Windows file sharing denies the actual restore write.
                $box.Lock = [IO.File]::Open($settings, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
            }
        }.GetNewClosure()
        $errorSeen = $null
        try {
            $proof = Invoke-E8Session -Settings $settings -ExpectedOriginal $original -Temporary $temporary -Stage $stage -Executable $shell -Arguments $arguments -Environment ([Environment]::GetEnvironmentVariables()) -ExpectedMarker 'PASS: synthetic E8 supervisor control' -RestorationConfirmed ([ref]$restored) -DeadlineSeconds 8 -DrainSeconds 2 -ProcessFactory $factory -BeforeRestore $beforeRestore
        } catch { $errorSeen = $_ }
        Assert-WindowCondition $box.ActualDrained ('Real worker tree did not drain in control ' + $case)
        Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($sentinel)) $original) 'Unrelated sentinel changed'
        $backup = Join-Path $stage 'settings.original'
        Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($backup)) $original) 'Verified backup was not retained intact'
        $out = [IO.File]::ReadAllText((Join-Path $stage 'worker.stdout'))
        Assert-WindowCondition ($out.Contains('CONTROL mode=' + $mode)) 'Synthetic worker did not reach its intended behavior'
        if ($case -eq 'Good') {
            Assert-WindowCondition ($null -eq $errorSeen -and $restored) 'Positive control failed'
            Assert-WindowCondition ($proof.Output.Contains('PASS: synthetic E8 supervisor control')) 'Positive proof missing'
        } else {
            Assert-WindowCondition ($null -ne $errorSeen) ('Negative control incorrectly passed: ' + $case)
        }
        if ($case -eq 'BadMarker') { Assert-WindowCondition ($errorSeen.ToString().Contains('complete worker proof')) 'Wrong failure for malformed output' }
        if ($case -eq 'Hang') {
            Assert-WindowCondition ($errorSeen.ToString().Contains('total deadline')) 'Wrong failure for hung worker'
            Assert-WindowCondition ([IO.File]::Exists((Join-Path $stage 'holder.ready'))) 'Timeout did not exercise a live descendant/file lock'
        }
        if ($case -in @('UnknownDrain','RestoreDenied')) {
            Assert-WindowCondition (-not $restored) 'Unproven restoration was marked successful'
            if ($case -eq 'UnknownDrain') {
                Assert-WindowCondition ($errorSeen.ToString().Contains('drain unconfirmed') -and -not $box.BeforeRestoreSeen) 'Unknown drain incorrectly reached restoration'
            } else {
                Assert-WindowCondition ($box.BeforeRestoreSeen -and $null -ne $box.Lock) 'Actual file denial was not exercised'
                $cause = $errorSeen.Exception
                while ($null -ne $cause.InnerException) { $cause = $cause.InnerException }
                Assert-WindowCondition (($cause.HResult -band 0xFFFF) -eq 32) 'Restore did not fail with the intended Windows sharing violation'
                $box.Lock.Dispose(); $box.Lock = $null
            }
            Assert-WindowCondition ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($settings)) -ceq 'worker changed fixture') 'Failed restore silently changed fixture bytes'
            # The control separately proved actual drain and now releases its own
            # injected lock. Recover only this private fixture with the same helper.
            Restore-E8Settings $settings $backup $original
        } else {
            Assert-WindowCondition ($restored -and $box.BeforeRestoreSeen) 'Timeout/failure bypassed restoration'
        }
        Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($settings)) $original) 'Final fixture restoration differs byte-for-byte'
        $safeToClean = $true
        Write-Host ('PASS control: ' + $case + '; real process drain and exact private-settings restoration')
    } catch {
        $controlFailure = $_
        throw
    } finally {
        if ($null -ne $box.Lock) { $box.Lock.Dispose() }
        if (-not $safeToClean) { throw "Control $case failed: $controlFailure. Owned stage and any verified backup retained: $stage" }
        if ($marked) { Remove-WindowStage $stage $parent $token }
        else { Assert-WindowAncestors $stage; [IO.Directory]::Delete($stage, $false) }
    }
}
Write-Host 'PASS: five actual-supervisor synthetic controls; no native GUI or real AppData mutation'
