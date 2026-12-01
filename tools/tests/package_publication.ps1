# Faults exercise the production archive/publication helpers on owned files only.
# No Cargo, FFmpeg, desktop capture or external test framework is used.
$ErrorActionPreference = 'Stop'
$repository = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $repository 'tools/package_helpers.ps1')
$target = [IO.Path]::GetFullPath((Join-Path $repository 'target'))
$fixture = Join-Path $target ('package-publication-' + [Guid]::NewGuid().ToString('N'))
$ownsFixture = $false
$dist = Join-Path $fixture 'dist'
$name = 'Cinetake-0.1.0-windows-x64'
$out = Join-Path $dist $name
$zip = "$out.zip"
$stage = $null
$junction = $null

function Assert-OriginalPackage {
    if ([IO.File]::ReadAllText((Join-Path $out 'old.txt')) -ne 'original folder' -or
        [IO.File]::ReadAllText($zip) -ne 'original archive') {
        throw 'Publication failure changed the original folder or archive.'
    }
}

function New-FilledStage {
    $result = New-PackageStage $dist $name
    [IO.File]::WriteAllText((Join-Path $result.Folder 'new.txt'), 'replacement package')
    $result
}

function Invoke-ArchiveFailure($Stage) {
    function Compress-Archive {
        param($LiteralPath, $DestinationPath, $CompressionLevel)
        throw 'INJECTED_ARCHIVE_FAILURE'
    }
    try { Publish-Package $dist $name $Stage | Out-Null } catch { return $_.Exception.Message }
    throw 'The archive failure did not reach the publication helper.'
}

function Invoke-CommitFailure($Stage, [bool]$FailRollback) {
    $originalMove = (Get-Command Move-PackageEntry).ScriptBlock
    $fault = [PSCustomObject]@{ Calls = 0; Rollback = $FailRollback }
    function Move-PackageEntry($Dist, $Source, $Destination) {
        $fault.Calls++
        if ($fault.Calls -eq 4 -or ($fault.Rollback -and $fault.Calls -eq 5)) {
            throw 'INJECTED_MOVE_FAILURE'
        }
        & $originalMove $Dist $Source $Destination
    }
    $failure = $null
    try { Publish-Package $dist $name $Stage | Out-Null } catch { $failure = $_.Exception.Message }
    [PSCustomObject]@{ Failure = $failure; Calls = $fault.Calls }
}

try {
    New-Item -ItemType Directory -Path $fixture -ErrorAction Stop | Out-Null
    $ownsFixture = $true
    [IO.Directory]::CreateDirectory($out) | Out-Null
    [IO.File]::WriteAllText((Join-Path $out 'old.txt'), 'original folder')
    [IO.File]::WriteAllText($zip, 'original archive')

    $outside = Join-Path $fixture 'outside'
    [IO.Directory]::CreateDirectory($outside) | Out-Null
    [IO.File]::WriteAllText((Join-Path $outside 'keep.txt'), 'unrelated fixture')
    foreach ($path in @($outside, (Join-Path $fixture 'dist-other/file'))) {
        $rejected = $false
        try { Assert-PackageChild $dist $path } catch { $rejected = $true }
        if (-not $rejected) { throw 'Containment must reject siblings and similar path prefixes.' }
    }
    $junction = Join-Path $dist 'Cinetake-0.2.0-windows-x64'
    New-Item -ItemType Junction -Path $junction -Target $outside | Out-Null
    $rejected = $false
    try { Assert-PackageDestination $dist 'Cinetake-0.2.0-windows-x64' } catch { $rejected = $true }
    if (-not $rejected -or [IO.File]::ReadAllText((Join-Path $outside 'keep.txt')) -ne 'unrelated fixture') {
        throw 'A redirected destination must be rejected without touching its target.'
    }
    # Non-recursive Directory.Delete removes this owned junction only.
    [IO.Directory]::Delete($junction)
    $junction = $null
    Write-Host 'PASS: resolved path containment and junction refusal.'

    $stage = New-FilledStage
    $failure = Invoke-ArchiveFailure $stage
    if ($failure -ne 'INJECTED_ARCHIVE_FAILURE') { throw "Unexpected archive failure: $failure" }
    Assert-OriginalPackage
    Remove-PackageTree $dist $stage.Root
    Write-Host 'PASS: archive failure preserves both existing outputs.'

    $stage = New-FilledStage
    $result = Invoke-CommitFailure $stage $false
    if ($result.Failure -ne 'INJECTED_MOVE_FAILURE' -or $result.Calls -ne 6 -or $stage.KeepForRecovery) {
        throw "Commit/rollback did not follow the injected failure: $($result | Out-String)"
    }
    Assert-OriginalPackage
    Remove-PackageTree $dist $stage.Root
    Write-Host 'PASS: second-output publication failure restores folder and ZIP.'

    $stage = New-FilledStage
    $result = Invoke-CommitFailure $stage $true
    if (-not $stage.KeepForRecovery -or $result.Failure -notmatch 'Recover original files' -or $result.Calls -ne 5) {
        throw 'Failed rollback must retain its original backups and report their recovery path.'
    }
    $oldFolder = Join-Path $stage.Root "previous/$name"
    if ([IO.File]::ReadAllText((Join-Path $oldFolder 'old.txt')) -ne 'original folder' -or
        [IO.File]::ReadAllText("$oldFolder.zip") -ne 'original archive') {
        throw 'Failed rollback lost original backup bytes.'
    }
    # Recover the synthetic originals explicitly, then clean only this owned stage.
    Move-PackageEntry $dist $oldFolder $out
    Move-PackageEntry $dist "$oldFolder.zip" $zip
    Assert-OriginalPackage
    Remove-PackageTree $dist $stage.Root
    Write-Host 'PASS: rollback failure retains recoverable originals.'

    $stage = New-FilledStage
    $published = Publish-Package $dist $name $stage
    if ($published -ne $zip -or [IO.File]::ReadAllText((Join-Path $out 'new.txt')) -ne 'replacement package' -or
        (Test-Path -LiteralPath (Join-Path $out 'old.txt'))) {
        throw 'Successful publication did not replace both package outputs.'
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        $entry = @($archive.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq "$name/new.txt" })
        if ($entry.Count -ne 1) { throw 'The archive must contain the public package name, not the private stage name.' }
        $reader = New-Object IO.StreamReader($entry[0].Open())
        try { if ($reader.ReadToEnd() -ne 'replacement package') { throw 'Archive payload mismatch.' } }
        finally { $reader.Dispose() }
    } finally { $archive.Dispose() }
    Remove-PackageTree $dist $stage.Root
    Write-Host 'PASS: successful publication contains the new bytes and correct archive layout.'
} finally {
    $resolved = [IO.Path]::GetFullPath($fixture)
    $prefix = $target.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
    if (-not $resolved.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) -or
        [IO.Path]::GetFileName($resolved) -notmatch '^package-publication-[0-9a-f]{32}$') {
        throw 'Refusing cleanup outside the owned publication fixture.'
    }
    if ($ownsFixture -and (Test-Path -LiteralPath $resolved)) {
        if ($junction -and (Test-Path -LiteralPath $junction)) {
            $linkPath = [IO.Path]::GetFullPath($junction)
            if ([IO.Path]::GetDirectoryName($linkPath) -ne $dist -or
                ((Get-Item -LiteralPath $linkPath -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) {
                throw 'Refusing to remove anything other than the owned junction.'
            }
            [IO.Directory]::Delete($linkPath)
        }
        Assert-PackageTree $resolved
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
