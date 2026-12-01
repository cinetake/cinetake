# Small shared helpers; nothing runs when this file is loaded.
function Get-E8Brand([string]$RepositoryRoot) {
    $source = [IO.File]::ReadAllText((Join-Path $RepositoryRoot 'crates/ct-brand/src/lib.rs'), [Text.Encoding]::UTF8)
    $values = @{}
    foreach ($name in @('APP_NAME', 'APP_ORGANIZATION', 'APP_ID', 'PROJECT_EXT')) {
        $pattern = '(?m)^pub const ' + $name + ': &str = "([^"\\\r\n]+)";\r?$'
        $matches = [regex]::Matches($source, $pattern)
        if ($matches.Count -ne 1) { throw "Expected one plain ct-brand string constant: $name" }
        $value = $matches[0].Groups[1].Value
        if ($value -in @('.', '..') -or $value.IndexOfAny([IO.Path]::GetInvalidFileNameChars()) -ge 0) {
            throw "ct-brand constant is not a safe Windows path segment: $name"
        }
        $values[$name] = $value
    }
    if ($values.APP_ID -cnotmatch '^[a-z]+$' -or $values.PROJECT_EXT -cnotmatch '^[a-z]+$') {
        throw 'Expected lower-case ASCII executable identifier and project extension'
    }
    [pscustomobject]@{ Name=$values.APP_NAME; Organization=$values.APP_ORGANIZATION; Id=$values.APP_ID; ProjectExtension=$values.PROJECT_EXT }
}

function Hash-Bytes([byte[]]$Bytes) {
    $hash = [Security.Cryptography.SHA256]::Create()
    try { ([BitConverter]::ToString($hash.ComputeHash($Bytes))).Replace('-', '') }
    finally { $hash.Dispose() }
}
function Same-Bytes([byte[]]$Left, [byte[]]$Right) {
    [Convert]::ToBase64String($Left) -ceq [Convert]::ToBase64String($Right)
}
function Write-Exclusive([string]$Path, [byte[]]$Bytes) {
    $file = [IO.File]::Open($Path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try { $file.Write($Bytes, 0, $Bytes.Length); $file.Flush($true) }
    finally { $file.Dispose() }
}
function Quote-Argument([string]$Value) {
    if ($Value.Contains('"') -or $Value.EndsWith('\')) { throw 'Unsupported quote or trailing slash in process argument' }
    '"' + $Value + '"'
}
function Assert-EditorCandidatesExited([object[]]$Candidates) {
    foreach ($candidate in $Candidates) {
        try { $exited = $candidate.HasExited }
        catch { throw 'Editor/CLI exit state is unknown; refusing settings mutation/restoration and retaining any verified backup.' }
        # Only a positive observation permits ignoring an enumerated process.
        # A failed getter, null, or a still-exiting process is not proof of exit.
        if ($exited -isnot [bool] -or -not $exited) {
            throw 'A foreign editor/CLI is active or its exit is unproven; refusing settings mutation/restoration. Retain any verified backup until ownership is clear.'
        }
    }
}
function Assert-NoEditor([string]$AppId) {
    if ($AppId -cnotmatch '^[a-z]+$') { throw 'Missing validated application identifier' }
    $enumerationErrors = @()
    $candidates = @(Get-Process -Name ($AppId + '*') -ErrorAction SilentlyContinue -ErrorVariable enumerationErrors)
    try {
        if ($enumerationErrors.Count -ne 0) { throw 'Cannot prove editor/CLI absence: process enumeration failed; retaining any verified backup.' }
        Assert-EditorCandidatesExited $candidates
    } finally {
        foreach ($candidate in $candidates) { $candidate.Dispose() }
    }
}
function Assert-OutputBudget([string]$Stage) {
    $total = 0L
    foreach ($name in @('worker.stdout', 'worker.stderr', 'gui.stdout', 'gui.stderr')) {
        $path = Join-Path $Stage $name
        if ([IO.File]::Exists($path)) { $total += (Get-Item -LiteralPath $path).Length }
    }
    if ($total -gt 4MB) { throw 'Combined worker/GUI output exceeded 4 MiB' }
}

function Complete-E8Stage([string]$Stage, [string]$Parent, [string]$Token, [bool]$Marked, [bool]$Restored, [bool]$CleanupReady) {
    if (-not $Restored) { throw "Restoration/drain unconfirmed; retaining verified settings backup and owned stage: $Stage" }
    if (-not $CleanupReady) { throw "Settings restored exactly, but owned files are not confirmed quiescent; retaining entire stage and backup without recursive cleanup: $Stage" }
    if ($Marked) { Remove-WindowStage $Stage $Parent $Token }
    else { Assert-WindowAncestors $Stage; [IO.Directory]::Delete($Stage, $false) }
}
