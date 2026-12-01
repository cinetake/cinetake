# Runs only synthetic console children against the actual runner. No capture.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'filesystem.ps1')
. ([IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../portable_acceptance/helpers.ps1')))

$windows = [Environment]::GetFolderPath('Windows')
$shell = Get-CheckedWindowPath (Join-Path $windows 'System32/WindowsPowerShell/v1.0/powershell.exe') $false
$framework = if ([Environment]::Is64BitOperatingSystem) { 'Framework64' } else { 'Framework' }
$compiler = Get-CheckedWindowPath (Join-Path $windows ('Microsoft.NET/' + $framework + '/v4.0.30319/csc.exe')) $false
$runner = Get-CheckedWindowPath (Join-Path $PSScriptRoot 'accept-owned-window.ps1') $false
$source = Get-CheckedWindowPath (Join-Path $PSScriptRoot 'fault_child.cs') $false
$parent = Get-CheckedWindowPath ([IO.Path]::GetTempPath()) $true
$token = [guid]::NewGuid().ToString('N')
$stage = Join-Path $parent ('ct-owned-window-stage-' + $token)
New-ExclusiveWindowDirectory $stage
$marked = $false
$safeToClean = $true
try {
    Write-WindowOwner (Join-Path $stage '.owner') $token
    $marked = $true
    $state = Join-Path $stage 'control-state'
    $sdk = Join-Path $stage 'synthetic-dll-names'
    $runnerStages = Join-Path $stage 'runner-stages'
    foreach ($directory in @($state, $sdk, $runnerStages)) { New-ExclusiveWindowDirectory $directory }
    foreach ($family in @('avcodec', 'avformat', 'avutil', 'avfilter', 'avdevice', 'swresample', 'swscale')) {
        # The synthetic child never loads FFmpeg. Real preflight is exercised
        # without copying developer libraries or changing the accepted runner.
        Write-NewBytes (Join-Path $sdk ($family + '-control.dll')) ([byte[]]@())
    }
    $template = Join-Path $stage 'probe-template.exe'
    $safeToClean = $false
    $null = Invoke-CheckedProcess -Executable $compiler -Arguments @('/nologo', '/target:exe', '/optimize+', ('/out:' + $template), $source) -WorkingDirectory $stage -StateDirectory $state -Label 'synthetic console compilation' -TimeoutSeconds 30
    $safeToClean = $true
    Assert-WindowCondition ([IO.File]::Exists($template)) 'Synthetic compiler did not produce its owned executable'

    $cases = @(
        @{ Mode='positive'; Exit=0; Reason='PASS: owned-window native capture, exact generated pixels and explicit encoder PTS; private process tree stopped and files removed.' },
        @{ Mode='missing'; Exit=1; Reason='The exact owned-window PASS marker is absent or duplicated' },
        @{ Mode='wrong'; Exit=1; Reason='The exact owned-window PASS marker is absent or duplicated' },
        @{ Mode='duplicate'; Exit=1; Reason='The exact owned-window PASS marker is absent or duplicated' },
        @{ Mode='zero-tests'; Exit=1; Reason='The exact native test did not run once' },
        @{ Mode='nonzero'; Exit=1; Reason='Owned-window child exited 7' },
        @{ Mode='leftover'; Exit=1; Reason='Generated media remain after the child reported success' },
        @{ Mode='occluded-positive'; Occluded=$true; Exit=0; Reason='PASS: owned-window controlled occlusion, exact generated pixels and explicit encoder PTS; private process tree stopped and files removed.' },
        @{ Mode='occluded-original-marker'; Occluded=$true; Exit=1; Reason='The exact owned-window PASS marker is absent or duplicated' },
        @{ Mode='occluded-leftover'; Occluded=$true; Exit=1; Reason='Generated media remain after the child reported success' }
    )
    foreach ($case in $cases) {
        $binary = Join-Path $stage ('probe-' + $case.Mode + '.exe')
        Copy-Item -LiteralPath $template -Destination $binary -ErrorAction Stop
        Assert-WindowCondition (@(Get-ChildItem -LiteralPath $runnerStages -Force).Count -eq 0) 'Prior control left a runner stage'
        # The actual entry runs under a separate outer owned Job as well. A
        # broken runner cannot leave its synthetic child outside our ownership.
        $safeToClean = $false
        $runnerArguments = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $runner, '-TestBinary', $binary, '-FFmpegBin', $sdk, '-WorkParent', $runnerStages)
        if ($case.ContainsKey('Occluded') -and $case.Occluded) { $runnerArguments += '-Occluded' }
        $result = Invoke-CheckedProcess -Executable $shell -Arguments $runnerArguments -WorkingDirectory $stage -StateDirectory $state -Label ('runner control ' + $case.Mode) -ExpectedExit $case.Exit -TimeoutSeconds 45
        $safeToClean = $true
        $diagnostic = $result.Stdout + "`n" + $result.Stderr
        Assert-WindowCondition ($diagnostic.Contains('CONTROL mode=' + $case.Mode)) ('Synthetic child did not reach mode ' + $case.Mode)
        Assert-WindowCondition ($diagnostic.Contains($case.Reason)) ('Runner missed the intended result for ' + $case.Mode + "`n" + $diagnostic)
        Assert-WindowCondition (@(Get-ChildItem -LiteralPath $runnerStages -Force).Count -eq 0) ('Runner left owned files after ' + $case.Mode)
        Write-Host ('PASS control: ' + $case.Mode)
    }
} finally {
    Assert-WindowCondition $safeToClean "Synthetic process drain is unconfirmed; owned control stage remains: $stage"
    if ($marked) { Remove-WindowStage $stage $parent $token }
    else {
        Assert-WindowAncestors $stage
        [IO.Directory]::Delete($stage, $false)
        Assert-WindowCondition (-not (Test-Path -LiteralPath $stage)) 'Unmarked control stage remains'
    }
}
Write-Host 'PASS: ten synthetic runner controls and owned cleanup; no window or capture was created.'
