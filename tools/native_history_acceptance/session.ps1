# Private supervisor implementation used by the native entry and synthetic controls.
# The native entry does not expose these fault-injection/deadline seams as options.
function New-E8OwnedProcess($Executable, $Arguments, $Stage, $Environment, $Stdout, $Stderr) {
    [CtTools.PackageAcceptance.OwnedProcess]::Start($Executable, $Arguments, $Stage, $Environment, $Stdout, $Stderr)
}

function Restore-E8Settings([string]$Settings, [string]$Backup, [byte[]]$Original) {
    Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($Backup)) $Original) 'Verified settings backup changed; refusing restoration'
    [IO.File]::WriteAllBytes($Settings, $Original)
    Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($Settings)) $Original) 'Settings restoration was not byte-identical'
}

function Test-E8AdditionalDrained([scriptblock]$Check) {
    $result = & $Check
    if ($result -isnot [bool]) { throw 'Additional process drain query returned no Boolean proof' }
    $result
}

function Invoke-E8Session {
    param(
        [string]$Settings, [byte[]]$ExpectedOriginal, [byte[]]$Temporary,
        [string]$Stage, [string]$Executable, [string]$Arguments,
        [Collections.IDictionary]$Environment, [string]$ExpectedMarker,
        [ref]$RestorationConfirmed,
        [ref]$CleanupReady,
        [double]$DeadlineSeconds = 60, [double]$DrainSeconds = 5,
        [scriptblock]$BeforeMutation = {}, [scriptblock]$BeforeRestore = {},
        [scriptblock]$PollOwned = { param($Owned) },
        [scriptblock]$AdditionalDrained = { $true },
        [scriptblock]$ReleaseAdditionalHandles = {},
        [scriptblock]$ProbeResources = { param($RemainingSeconds) $true },
        [scriptblock]$ProcessFactory = ${function:New-E8OwnedProcess}
    )
    if ($DeadlineSeconds -le 0 -or $DrainSeconds -le 0) { throw 'Invalid private supervisor deadline' }
    $RestorationConfirmed.Value = $true
    if ($null -ne $CleanupReady) { $CleanupReady.Value = $true }
    $original = [IO.File]::ReadAllBytes($Settings)
    Assert-WindowCondition (Same-Bytes $original $ExpectedOriginal) 'Settings changed since native preflight'
    $backup = Join-Path $Stage 'settings.original'
    Write-Exclusive $backup $original
    Assert-WindowCondition (Same-Bytes ([IO.File]::ReadAllBytes($backup)) $original) 'Settings backup verification failed'
    $owned = $null
    $mutated = $false
    $drained = $true
    $failure = $null
    $exitCode = $null
    $drainClock = $null
    try {
        & $BeforeMutation
        $mutated = $true
        $RestorationConfirmed.Value = $false
        if ($null -ne $CleanupReady) { $CleanupReady.Value = $false }
        [IO.File]::WriteAllBytes($Settings, $Temporary)
        $stdout = Join-Path $Stage 'worker.stdout'
        $stderr = Join-Path $Stage 'worker.stderr'
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $drained = $false
        $owned = & $ProcessFactory $Executable $Arguments $Stage $Environment $stdout $stderr
        while (-not ($owned.MainExited -and $owned.ActiveProcesses -eq 0)) {
            & $PollOwned $owned
            Assert-WindowCondition ($clock.Elapsed.TotalSeconds -lt $DeadlineSeconds) 'UIA worker/GUI exceeded its total deadline'
            Assert-OutputBudget $Stage
            if ($owned.MainExited -and $owned.ExitCode -ne 0) { throw ('UIA worker failed with exit ' + $owned.ExitCode) }
            Start-Sleep -Milliseconds 20
        }
        & $PollOwned $owned
        # Job accounting alone is not a retained child-process exit observation.
        # This wait shares the existing drain limit and total execution deadline.
        $drainClock = [Diagnostics.Stopwatch]::StartNew()
        while (-not (Test-E8AdditionalDrained $AdditionalDrained)) {
            Assert-WindowCondition ($drainClock.Elapsed.TotalSeconds -lt $DrainSeconds -and $clock.Elapsed.TotalSeconds -lt $DeadlineSeconds) 'Additional process exit exceeded the existing drain/total deadline'
            & $PollOwned $owned
            Start-Sleep -Milliseconds 20
        }
        $drained = $true
        $exitCode = $owned.ExitCode
        Assert-WindowCondition ($exitCode -eq 0) 'UIA worker failed'
    } catch { $failure = $_ }
    finally {
        if ($null -eq $drainClock) { $drainClock = [Diagnostics.Stopwatch]::StartNew() }
        $drainError = $null
        if ($null -ne $owned) {
            try {
                # Do not reuse an earlier successful sample as proof after a
                # later status-query failure. Disposal still kills the owned Job.
                $drained = $false
                if (-not ($owned.MainExited -and $owned.ActiveProcesses -eq 0 -and (Test-E8AdditionalDrained $AdditionalDrained))) {
                    $owned.Terminate()
                    while (-not ($owned.MainExited -and $owned.ActiveProcesses -eq 0 -and (Test-E8AdditionalDrained $AdditionalDrained)) -and $drainClock.Elapsed.TotalSeconds -lt $DrainSeconds) { Start-Sleep -Milliseconds 20 }
                }
                $drained = $owned.MainExited -and $owned.ActiveProcesses -eq 0 -and (Test-E8AdditionalDrained $AdditionalDrained)
                if ($drained) { $exitCode = $owned.ExitCode; $owned.CloseOutputHandles() }
            } catch { $drainError = $_ }
            finally { $owned.Dispose() }
        }
        if (-not $drained) {
            throw "Process drain unconfirmed; settings were NOT restored. Verified backup remains at $backup. $drainError"
        }
        # Exit proof is now immutable. Release the parent's remaining process
        # handles before log/resource inspection, without changing the proof.
        & $ReleaseAdditionalHandles
        if ($mutated) {
            & $BeforeRestore
            Restore-E8Settings $Settings $backup $original
            $RestorationConfirmed.Value = $true
        }
        $remaining = [Math]::Max(0, $DrainSeconds - $drainClock.Elapsed.TotalSeconds)
        $resources = & $ProbeResources $remaining
        if ($resources -isnot [bool] -or -not $resources) {
            throw "Owned file quiescence unconfirmed; settings restoration confirmed=$($RestorationConfirmed.Value). Retain the entire stage and backup; do not start recursive cleanup. $failure"
        }
        if ($null -ne $CleanupReady) { $CleanupReady.Value = $true }
    }
    if ($null -ne $failure) {
        # Preserve bounded scalar failure evidence before the parent removes its
        # private stage. Native UIA failures must not collapse to only "exit 1".
        Assert-OutputBudget $Stage
        $details = @()
        foreach ($name in @('worker.stdout', 'worker.stderr')) {
            $path = Join-Path $Stage $name
            if ([IO.File]::Exists($path)) {
                $details += $name + ': ' + [IO.File]::ReadAllText($path)
            }
        }
        throw ($failure.ToString() + [Environment]::NewLine + ($details -join [Environment]::NewLine))
    }
    Assert-OutputBudget $Stage
    $out = [IO.File]::ReadAllText($stdout)
    $err = [IO.File]::ReadAllText($stderr)
    try {
        Assert-WindowCondition ($clock.Elapsed.TotalSeconds -lt $DeadlineSeconds) 'Worker/output reads exceeded the total deadline'
        Assert-WindowCondition ($exitCode -eq 0) 'UIA worker failed'
        Assert-WindowCondition ([regex]::Matches($out, '(?m)^' + [regex]::Escape($ExpectedMarker) + '\r?$').Count -eq 1) 'Missing or duplicated complete worker proof'
        Assert-WindowCondition ([string]::IsNullOrWhiteSpace($err)) 'Unexpected worker stderr'
    } catch {
        throw ($_.ToString() + [Environment]::NewLine + 'worker.stdout: ' + $out + [Environment]::NewLine + 'worker.stderr: ' + $err)
    }
    [pscustomobject]@{ Output=$out.TrimEnd(); Elapsed=$clock.Elapsed.TotalSeconds; OriginalHash=(Hash-Bytes $original) }
}
