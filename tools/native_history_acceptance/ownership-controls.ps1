# Real private-Job controls; all settings and children belong to this invocation.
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
$worker = Get-CheckedWindowPath (Join-Path $PSScriptRoot 'ownership-worker.ps1') $false
$parent = Get-CheckedWindowPath ([IO.Path]::GetTempPath()) $true
$original = [byte[]](0,255,13,10,0,42,128,254)
foreach ($case in @('Owned', 'Outside', 'Missing')) {
    $token = [guid]::NewGuid().ToString('N')
    $stage = Join-Path $parent ('ct-owned-window-stage-' + $token)
    New-ExclusiveWindowDirectory $stage
    $safeToClean = $false
    $failure = $null
    $box = [pscustomobject]@{ Inner=$null; Drained=$false }
    $ownership = $null
    try {
        Write-WindowOwner (Join-Path $stage '.owner') $token
        $settings = Join-Path $stage 'fixture-settings.json'
        Write-Exclusive $settings $original
        $ownership = [pscustomobject]@{ Confirmed=$false; Process=$null; Failure='No ownership handshake completed' }
        $factory = {
            param($Executable,$Arguments,$Stage,$Environment,$Stdout,$Stderr)
            $box.Inner = [CtTools.PackageAcceptance.OwnedProcess]::Start($Executable,$Arguments,$Stage,$Environment,$Stdout,$Stderr)
            $proxy = New-Object PSObject
            foreach ($name in @('Id','MainExited','ActiveProcesses','ExitCode')) {
                $proxy | Add-Member ScriptProperty $name { $box.Inner.$name }.GetNewClosure()
            }
            $proxy | Add-Member ScriptMethod ContainsProcess { param($ProcessId) $box.Inner.ContainsProcess([uint32]$ProcessId) }.GetNewClosure()
            $proxy | Add-Member ScriptMethod Terminate { $box.Inner.Terminate() }.GetNewClosure()
            $proxy | Add-Member ScriptMethod CloseOutputHandles { $box.Inner.CloseOutputHandles() }.GetNewClosure()
            $proxy | Add-Member ScriptMethod Dispose {
                try { $box.Drained = $box.Inner.MainExited -and $box.Inner.ActiveProcesses -eq 0 }
                finally { $box.Inner.Dispose() }
            }.GetNewClosure()
            $proxy
        }.GetNewClosure()
        $arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Quote-Argument $worker) +
            ' -Mode ' + $case + ' -Settings ' + (Quote-Argument $settings) + ' -Token ' + (Quote-Argument $token) + ' -OutsideId ' + $PID
        $restored = $true
        $errorSeen = $null
        try {
            $null = Invoke-E8Session -Settings $settings -ExpectedOriginal $original -Temporary ([Text.Encoding]::ASCII.GetBytes('temporary')) -Stage $stage -Executable $shell -Arguments $arguments -Environment ([Environment]::GetEnvironmentVariables()) -ExpectedMarker 'PASS: exact private-Job ownership handshake' -RestorationConfirmed ([ref]$restored) -DeadlineSeconds 8 -DrainSeconds 2 -ProcessFactory $factory -PollOwned { param($Owned) Update-E8Ownership $Owned $stage $token $ownership } -BeforeRestore { Assert-E8Ownership $ownership }
        } catch { $errorSeen = $_ }
        Assert-WindowCondition $box.Drained 'Actual synthetic private Job did not drain'
        Assert-WindowCondition ([IO.File]::Exists((Join-Path $stage 'child.ready'))) 'Control did not start its real owned descendant'
        $backup = Join-Path $stage 'settings.original'
        Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($backup)) $original) 'Ownership failure lost the original backup'
        if ($case -eq 'Owned') {
            Assert-WindowCondition ($null -eq $errorSeen -and $restored -and $ownership.Confirmed) "Owned handshake failed: $errorSeen"
        } else {
            Assert-WindowCondition ($null -ne $errorSeen -and -not $restored -and -not $ownership.Confirmed) 'Unconfirmed ownership incorrectly permitted restoration'
            Assert-WindowCondition ($errorSeen.ToString().Contains('ownership/drain unconfirmed')) 'Unexpected ownership refusal'
            if ($case -eq 'Outside') { Assert-WindowCondition ($ownership.Failure.Contains('exact supervising private Job')) 'Outsider was not rejected by actual Job membership' }
            Assert-WindowCondition (-not [IO.File]::Exists((Join-Path $stage 'ownership.ack'))) 'Unconfirmed ownership emitted an ACK'
            Assert-WindowCondition ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($settings)) -ceq 'worker changed fixture') 'Unconfirmed ownership silently restored settings'
            # Only the fabricated record named an outsider; the real descendants
            # were independently observed drained. Recover this fixture alone.
            Restore-E8Settings $settings $backup $original
        }
        Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($settings)) $original) 'Private settings were not restored exactly'
        $safeToClean = $true
        Write-Output ('PASS ownership control: ' + $case)
    } catch { $failure = $_; throw }
    finally {
        Close-E8Ownership $ownership
        if (-not $safeToClean) { throw "Ownership control $case failed: $failure. Retaining owned stage: $stage" }
        Remove-WindowStage $stage $parent $token
    }
}
Write-Output 'PASS: three exact private-Job controls; no GUI, real settings or outsider process controlled'
