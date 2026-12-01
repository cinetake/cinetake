# Uses the existing suspended-process/private-Job helper; no process-name killing.
Set-StrictMode -Version Latest

function Assert-WindowOutputBudget([string]$Stdout, [string]$Stderr) {
    $bytes = (Get-Item -LiteralPath $Stdout).Length + (Get-Item -LiteralPath $Stderr).Length
    Assert-WindowCondition ($bytes -le 4MB) 'Owned-window child exceeded its combined 4 MiB output budget'
}

function Write-WindowDiagnostic([string]$Label, [string]$Text) {
    # Native test diagnostics are scalar. Strip terminal control sequences from
    # display and bound a failing child's console excerpt separately from reads.
    $text = [regex]::Replace($Text, '[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]', '?')
    if ($text.Length -gt 12000) { $text = $text.Substring($text.Length - 12000) }
    if ($text.Length -gt 0) { Write-Host ($Label + ': ' + $text.TrimEnd()) }
}

function Invoke-OwnedWindowChild {
    param([string]$Binary, [string]$Stage, [string]$Media, [string]$State, [string]$FfmpegBin,
        [ref]$DrainConfirmed, [switch]$Occluded)
    $helper = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../portable_acceptance/owned_process.cs'))
    Assert-WindowAncestors $helper
    if ($null -eq ('CtTools.PackageAcceptance.OwnedProcess' -as [type])) { Add-Type -Path $helper }
    $windows = [Environment]::GetFolderPath('Windows')
    $environment = @{ SystemRoot=$windows; WINDIR=$windows }
    $environment['ComSpec'] = Join-Path $windows 'System32/cmd.exe'
    $environment['PATH'] = $FfmpegBin + ';' + (Join-Path $windows 'System32') + ';' + $windows
    foreach ($key in @('TEMP', 'TMP', 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA')) { $environment[$key] = $State }
    $environment['CT_OWNED_WINDOW_CAPTURE'] = '1'
    if ($Occluded) { $environment['CT_OWNED_WINDOW_OCCLUDED'] = '1' }
    $environment['CT_OWNED_WINDOW_OUTPUT_DIR'] = $Media
    $stdout = Join-Path $Stage 'child.stdout'
    $stderr = Join-Path $Stage 'child.stderr'
    # The fixed arguments cannot select other ignored native recording tests.
    $arguments = if ($Occluded) {
        '--ignored --exact captures_owned_window_through_owned_occluder --nocapture --test-threads=1'
    } else {
        '--ignored --exact captures_only_the_owned_generated_window --nocapture --test-threads=1'
    }
    $process = $null
    $failure = $null
    $drained = $false
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try {
        $DrainConfirmed.Value = $false
        $process = [CtTools.PackageAcceptance.OwnedProcess]::Start($Binary, $arguments,
            $Stage, $environment, $stdout, $stderr)
        while (-not ($process.MainExited -and $process.ActiveProcesses -eq 0)) {
            Assert-WindowCondition ($clock.Elapsed.TotalSeconds -lt 30) 'Owned-window child exceeded its 30 second total budget'
            Assert-WindowOutputBudget $stdout $stderr
            Start-Sleep -Milliseconds 20
        }
        $drained = $true
    } catch { $failure = $_ }
    finally {
        if ($null -ne $process) {
            try {
                if (-not $drained) {
                    $process.Terminate()
                    $teardown = [Diagnostics.Stopwatch]::StartNew()
                    while (-not ($process.MainExited -and $process.ActiveProcesses -eq 0) -and $teardown.Elapsed.TotalSeconds -lt 5) {
                        Start-Sleep -Milliseconds 20
                    }
                    $drained = $process.MainExited -and $process.ActiveProcesses -eq 0
                    Assert-WindowCondition $drained 'Owned-window child tree did not drain within five teardown seconds'
                }
                $DrainConfirmed.Value = $true
                $process.CloseOutputHandles()
                $exitCode = $process.ExitCode
            } finally { $process.Dispose() }
        }
    }
    if ($null -eq $process) { throw $failure }
    Assert-WindowOutputBudget $stdout $stderr
    $outText = [IO.File]::ReadAllText($stdout)
    $errText = [IO.File]::ReadAllText($stderr)
    Write-Host ('Owned child: exit {0}, {1:F3}s, active processes zero' -f $exitCode, $clock.Elapsed.TotalSeconds)
    Write-WindowDiagnostic 'stdout' $outText
    Write-WindowDiagnostic 'stderr' $errText
    if ($null -ne $failure) { throw $failure }
    Assert-WindowCondition ($clock.Elapsed.TotalSeconds -lt 30) 'Owned-window child and output reads exceeded the 30 second total budget'
    Assert-WindowCondition ($exitCode -eq 0) "Owned-window child exited $exitCode"
    $marker = if ($Occluded) {
        'PASS: four owned 320x240 patterns while fully covered; exact RGBA and raw/decoded 4-fps PTS; output removed'
    } else {
        'PASS: four owned 320x240 patterns; exact RGBA and raw/decoded 4-fps PTS; output removed'
    }
    # libtest may prefix this line with its current test name, so match the exact
    # marker as a complete line suffix, once. No zero-test false success is allowed.
    $markerMatches = [regex]::Matches($outText, '(?m)(?:^|\.\.\. )' + [regex]::Escape($marker) + '\r?$')
    Assert-WindowCondition ($markerMatches.Count -eq 1) 'The exact owned-window PASS marker is absent or duplicated'
    Assert-WindowCondition ($outText -match 'test result: ok\. 1 passed; 0 failed; 0 ignored;') 'The exact native test did not run once'
}
