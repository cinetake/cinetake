# Actual session/resource/cleanup helpers with only generated settings and logs.
param([Parameter(Mandatory=$true)][string]$RepositoryRoot)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = (Resolve-Path -LiteralPath $RepositoryRoot).Path
. (Join-Path $repo 'tools/owned_window_acceptance/filesystem.ps1')
. (Join-Path $PSScriptRoot 'support.ps1')
. (Join-Path $PSScriptRoot 'session.ps1')
. (Join-Path $PSScriptRoot 'resources.ps1')
$helper = Get-CheckedWindowPath (Join-Path $repo 'tools/portable_acceptance/owned_process.cs') $false
if ($null -eq ('CtTools.PackageAcceptance.OwnedProcess' -as [type])) { Add-Type -Path $helper }
$parent = Get-CheckedWindowPath ([IO.Path]::GetTempPath()) $true
$original = [byte[]](0,255,13,10,0,42,128,254)
foreach ($case in @('ReleasedHandles','PersistentLocker','LockerDiagnostic')) {
    $token = [guid]::NewGuid().ToString('N')
    $stage = Join-Path $parent ('ct-owned-window-stage-' + $token)
    New-ExclusiveWindowDirectory $stage
    $passed = $false
    $failure = $null
    $box = [pscustomobject]@{ Lock=$null; Disposed=$false; Released=$false; Diagnosed=0; Diagnostic='' }
    try {
        Write-WindowOwner (Join-Path $stage '.owner') $token
        $settings = Join-Path $stage 'fixture-settings.json'
        Write-Exclusive $settings $original
        $factory = {
            param($Executable,$Arguments,$Stage,$Environment,$Stdout,$Stderr)
            Write-Exclusive $Stdout ([Text.Encoding]::ASCII.GetBytes('PASS: resource ordering'))
            Write-Exclusive $Stderr ([byte[]]@())
            $box.Lock = [IO.File]::Open($Stdout,[IO.FileMode]::Open,[IO.FileAccess]::Read,[IO.FileShare]::None)
            $proxy = [pscustomobject]@{ MainExited=$true; ActiveProcesses=0; ExitCode=0 }
            $proxy | Add-Member ScriptMethod CloseOutputHandles { }
            $proxy | Add-Member ScriptMethod Dispose { $box.Disposed=$true }.GetNewClosure()
            $proxy
        }.GetNewClosure()
        $restored = $true
        $cleanupReady = $true
        $errorSeen = $null
        $budget = if ($case -eq 'LockerDiagnostic') { 5 } else { 0.3 }
        try {
            $null = Invoke-E8Session -Settings $settings -ExpectedOriginal $original -Temporary ([Text.Encoding]::ASCII.GetBytes('temporary')) -Stage $stage -ExpectedMarker 'PASS: resource ordering' -RestorationConfirmed ([ref]$restored) -CleanupReady ([ref]$cleanupReady) -DeadlineSeconds 8 -DrainSeconds $budget -ProcessFactory $factory -ReleaseAdditionalHandles {
                Assert-WindowCondition $box.Disposed 'Additional handles released before immutable process proof/owner disposal'
                if ($case -eq 'ReleasedHandles') { $box.Lock.Dispose(); $box.Lock=$null }
                $box.Released=$true
            } -BeforeRestore {
                Assert-WindowCondition $box.Released 'Settings restore preceded release of parent process handles'
            } -ProbeResources {
                param($RemainingSeconds)
                Confirm-E8Resources $stage $RemainingSeconds {
                    param($Name,$BudgetSeconds)
                    Assert-WindowCondition ($Name -ceq 'worker.stdout') 'Diagnostic escaped the expected private log'
                    $box.Diagnosed++
                    if ($case -eq 'LockerDiagnostic') {
                        $result = Invoke-E8LockDiagnostic $stage $token $Name $BudgetSeconds
                        $box.Diagnostic=$result.Text
                        Assert-WindowCondition ($result.Drained -and $result.Text.Contains('pid=' + $PID + ' ')) "Restart Manager did not identify this actual fixture locker: $($result.Text)"
                        $box.Lock.Dispose(); $box.Lock=$null
                        $result
                    } else { [pscustomobject]@{ Drained=$true; Text='controlled persistent fixture lock' } }
                }
            }
        } catch { $errorSeen=$_ }
        Assert-WindowCondition ($restored -and (Same-Bytes ([IO.File]::ReadAllBytes($settings)) $original)) 'Log lock prevented exact settings restoration'
        if ($case -eq 'PersistentLocker') {
            Assert-WindowCondition ($null -ne $errorSeen -and -not $cleanupReady -and $box.Diagnosed -eq 1) 'Persistent log lock did not refuse cleanup'
            $refused = $false
            try { Complete-E8Stage $stage $parent $token $true $restored $cleanupReady } catch { $refused=$true }
            Assert-WindowCondition ($refused -and [IO.File]::Exists((Join-Path $stage '.owner')) -and [IO.File]::Exists((Join-Path $stage 'settings.original'))) 'Cleanup began deleting ownership/backup before resource proof'
            $box.Lock.Dispose(); $box.Lock=$null
            $cleanupReady = Confirm-E8Resources $stage 0 { throw 'Released fixture unexpectedly locked' }
        } else {
            Assert-WindowCondition ($null -eq $errorSeen -and $cleanupReady) "Resource control failed: $errorSeen"
            if ($case -eq 'ReleasedHandles') { Assert-WindowCondition ($box.Diagnosed -eq 0) 'Released handles still required a locker diagnostic' }
            else { Assert-WindowCondition ($box.Diagnosed -eq 1) 'Actual locker was not diagnosed exactly once' }
        }
        Complete-E8Stage $stage $parent $token $true $restored $cleanupReady
        $passed=$true
        Write-Output ('PASS resource control: ' + $case)
    } catch { $failure=$_; throw }
    finally {
        if ($null -ne $box.Lock) { $box.Lock.Dispose() }
        if (-not $passed) { throw "Resource control $case failed: $failure. Retaining owned stage: $stage" }
    }
}
Write-Output 'PASS: independent settings restoration, pre-cleanup resource proof and actual owned-log locker diagnostic'
