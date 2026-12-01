# Runs an unchanged packager copy with only Cargo replaced. Called by the bounded
# private-process helper; never invoked against the user's repository or SDK.
param([Parameter(Mandatory = $true)][string]$Fixture)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$fixtureRoot = [IO.Path]::GetFullPath($Fixture)
$packager = Join-Path $fixtureRoot 'tools/package.ps1'
$marker = Join-Path $fixtureRoot 'sdk/bin/completed.txt'
$env:FFMPEG_DIR = Join-Path $fixtureRoot 'sdk'
# The owned-process harness strips inherited variables. Permit this child's
# explicit executable path without importing the user's command environment.
$env:PATHEXT = '.EXE'
$env:RUSTFLAGS = 'fixture-original-rustflags'
$env:CARGO_ENCODED_RUSTFLAGS = 'fixture-original-encoded-flags'
$probe = [PSCustomObject]@{ Calls = 0; Arguments = @() }
function cargo {
    $probe.Calls++
    $probe.Arguments = @($args)
    $global:LASTEXITCODE = 0
}
$success = $false
$failure = $null
$markerAtReturn = $false
$markerTextAtReturn = $null
$observedExit = $null
try {
    & $packager -Version '0.0.0-version-probe' -SpeechHelper (Join-Path $fixtureRoot 'owned-generated-speech.exe')
    $markerAtReturn = [IO.File]::Exists($marker)
    if ($markerAtReturn) { $markerTextAtReturn = [IO.File]::ReadAllText($marker) }
    $observedExit = $global:LASTEXITCODE
    $success = $true
} catch {
    # Snapshot now: an outer job wait must not conceal an unfinished producer.
    $markerAtReturn = [IO.File]::Exists($marker)
    if ($markerAtReturn) { $markerTextAtReturn = [IO.File]::ReadAllText($marker) }
    $observedExit = $global:LASTEXITCODE
    $failure = $_.Exception.Message
}
[PSCustomObject]@{
    Success = $success
    Failure = $failure
    MarkerAtReturn = $markerAtReturn
    MarkerTextAtReturn = $markerTextAtReturn
    NativeExitAtReturn = $observedExit
    BuildCalls = $probe.Calls
    BuildArguments = $probe.Arguments
    RestoredFfmpeg = $env:FFMPEG_DIR
    RestoredRustflags = $env:RUSTFLAGS
    RestoredEncodedFlags = $env:CARGO_ENCODED_RUSTFLAGS
} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $fixtureRoot 'result.json') -Encoding UTF8
