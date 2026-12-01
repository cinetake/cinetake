# File readiness is separate from immutable process-exit and settings-restore proof.
function Test-E8FileAvailable([string]$Path) {
    Assert-WindowAncestors $Path
    try {
        $file = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::None)
        $file.Dispose()
        return $true
    } catch {
        $cause = $_.Exception
        while ($null -ne $cause.InnerException) { $cause = $cause.InnerException }
        if ($cause -is [IO.IOException] -and ($cause.HResult -band 0xFFFF) -in @(32,33)) { return $false }
        throw
    }
}

function Invoke-E8LockDiagnostic([string]$Stage, [string]$Token, [string]$Name, [double]$BudgetSeconds) {
    if ($BudgetSeconds -le 0) { return [pscustomobject]@{ Drained=$true; Text='Diagnostic unavailable: teardown budget exhausted' } }
    $shellName = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh.exe' } else { 'powershell.exe' }
    $shell = Join-Path $PSHOME $shellName
    $script = Join-Path $PSScriptRoot 'lock-diagnostic.ps1'
    $arguments = '-NoProfile -NonInteractive -ExecutionPolicy Bypass -File ' + (Quote-Argument $script) +
        ' -Stage ' + (Quote-Argument $Stage) + ' -Token ' + (Quote-Argument $Token) + ' -Name ' + $Name
    $stdout = Join-Path $Stage ($Name + '.lockers.stdout')
    $stderr = Join-Path $Stage ($Name + '.lockers.stderr')
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $owned = $null
    $drained = $false
    $text = 'Diagnostic unavailable'
    try {
        $owned = [CtTools.PackageAcceptance.OwnedProcess]::Start($shell,$arguments,$Stage,[Environment]::GetEnvironmentVariables(),$stdout,$stderr)
        $queryLimit = [Math]::Min(1.5, $BudgetSeconds)
        while (-not ($owned.MainExited -and $owned.ActiveProcesses -eq 0) -and $clock.Elapsed.TotalSeconds -lt $queryLimit) { Start-Sleep -Milliseconds 10 }
        if (-not ($owned.MainExited -and $owned.ActiveProcesses -eq 0)) { $owned.Terminate() }
        while (-not ($owned.MainExited -and $owned.ActiveProcesses -eq 0) -and $clock.Elapsed.TotalSeconds -lt $BudgetSeconds) { Start-Sleep -Milliseconds 10 }
        $drained = $owned.MainExited -and $owned.ActiveProcesses -eq 0
        if ($drained) { $owned.CloseOutputHandles() }
    } catch { $text = 'Diagnostic error: ' + $_.Exception.Message }
    finally { if ($null -ne $owned) { $owned.Dispose() } }
    if ($drained) {
        try {
            if ((Get-Item -LiteralPath $stdout).Length -gt 32768 -or (Get-Item -LiteralPath $stderr).Length -gt 32768) { throw 'Diagnostic output exceeded 32 KiB' }
            $text = ([IO.File]::ReadAllText($stdout) + [IO.File]::ReadAllText($stderr)).Trim()
            if (-not $text) { $text = 'Diagnostic unavailable: no completed snapshot within remaining teardown budget' }
        } catch { $text = 'Diagnostic output unavailable: ' + $_.Exception.Message }
    }
    [pscustomobject]@{ Drained=$drained; Text=$text }
}

function Confirm-E8Resources([string]$Stage, [double]$BudgetSeconds, [scriptblock]$OnLocked) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $reported = New-Object 'Collections.Generic.HashSet[string]'
    $logs = @('worker.stdout','worker.stderr','gui.stdout','gui.stderr')
    do {
        $ready = $true
        foreach ($name in $logs) {
            foreach ($suffix in @('', '.lockers.stdout', '.lockers.stderr')) {
                $path = Join-Path $Stage ($name + $suffix)
                if ([IO.File]::Exists($path) -and -not (Test-E8FileAvailable $path)) {
                    $ready = $false
                    if ($suffix -eq '' -and $reported.Add($name)) {
                        $remaining = [Math]::Max(0, $BudgetSeconds - $clock.Elapsed.TotalSeconds)
                        $diagnostic = & $OnLocked $name $remaining
                        Write-Host ("Owned log locked: $name; " + $diagnostic.Text)
                        if (-not $diagnostic.Drained) { return $false }
                    }
                }
            }
        }
        if ($ready) { return $true }
        if ($clock.Elapsed.TotalSeconds -ge $BudgetSeconds) { return $false }
        Start-Sleep -Milliseconds 20
    } while ($true)
}
