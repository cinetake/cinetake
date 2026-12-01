# Parent verifies membership in its exact Job before permitting native UIA.
function Publish-E8Ownership([string]$Stage, [string]$Token, [uint32]$ChildId) {
    $record = @{ token=$Token; worker_id=[uint32]$PID; child_id=$ChildId } | ConvertTo-Json -Compress
    $pending = Join-Path $Stage 'ownership.pending'
    Write-Exclusive $pending ([Text.Encoding]::ASCII.GetBytes($record))
    [IO.File]::Move($pending, (Join-Path $Stage 'ownership.ready'))
    "$Token|$PID|$ChildId"
}

function Wait-E8OwnershipAck([string]$Stage, [string]$Expected) {
    $path = Join-Path $Stage 'ownership.ack'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not [IO.File]::Exists($path)) {
        if ($clock.Elapsed.TotalSeconds -ge 8) { throw 'Exact private-Job ownership ACK did not arrive' }
        Start-Sleep -Milliseconds 20
    }
    if ((Get-Item -LiteralPath $path).Length -gt 512 -or [IO.File]::ReadAllText($path) -cne $Expected) {
        throw 'Exact private-Job ownership ACK is invalid'
    }
}

function Update-E8Ownership($Owned, [string]$Stage, [string]$Token, $State) {
    if ($State.Confirmed) { return }
    $path = Join-Path $Stage 'ownership.ready'
    if (-not [IO.File]::Exists($path)) { return }
    try {
        Assert-WindowAncestors $path
        if ((Get-Item -LiteralPath $path).Length -gt 512) { throw 'Oversized ownership record' }
        $record = [IO.File]::ReadAllText($path) | ConvertFrom-Json
        $names = @($record.PSObject.Properties.Name | Sort-Object)
        if (($names -join ',') -cne 'child_id,token,worker_id' -or $record.token -cne $Token) { throw 'Invalid ownership token or fields' }
        if ([string]$record.worker_id -cnotmatch '^[1-9][0-9]*$' -or [string]$record.child_id -cnotmatch '^[1-9][0-9]*$') { throw 'Invalid ownership process identifiers' }
        $workerId = [uint32]$record.worker_id
        $childId = [uint32]$record.child_id
        if ($workerId -ne $Owned.Id -or $workerId -eq $childId) { throw 'Ownership record does not identify this worker and its distinct child' }
        if (-not $Owned.ContainsProcess($workerId) -or -not $Owned.ContainsProcess($childId)) { throw 'Worker or GUI is not a member of the exact supervising private Job' }
        $child = [Diagnostics.Process]::GetProcessById([int]$childId)
        try {
            $handle = $child.Handle
            if ($handle -eq [IntPtr]::Zero -or $child.HasExited -or
                -not $Owned.ContainsProcess($workerId) -or -not $Owned.ContainsProcess($childId)) {
                throw 'Cannot retain the live GUI handle with confirmed private-Job membership'
            }
            $State.Process = $child
        } catch { $child.Dispose(); throw }
        $ackPending = Join-Path $Stage 'ownership.ack-pending'
        Write-Exclusive $ackPending ([Text.Encoding]::ASCII.GetBytes("$Token|$workerId|$childId"))
        [IO.File]::Move($ackPending, (Join-Path $Stage 'ownership.ack'))
        $State.Confirmed = $true
    } catch {
        $State.Failure = $_.Exception.Message
        throw
    }
}

function Test-E8OwnedChildExited($State) {
    if (-not $State.Confirmed -or $null -eq $State.Process) { return $false }
    try { $exited = $State.Process.HasExited }
    catch { throw 'Retained GUI handle exit query failed; full process drain remains unconfirmed' }
    if ($exited -isnot [bool]) { throw 'Retained GUI handle exit query returned no Boolean proof' }
    $exited
}

function Close-E8Ownership($State) {
    if ($null -ne $State -and $null -ne $State.Process) { $State.Process.Dispose(); $State.Process = $null }
}

function Assert-E8Ownership($State) {
    if (-not $State.Confirmed) {
        throw "Full process-tree ownership/drain unconfirmed; settings NOT restored, verified backup retained. $($State.Failure)"
    }
}
