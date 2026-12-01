# Exercises the actual packaging script in a private repository-shaped fixture.
# Cargo always throws before the old script's first removal; no build is executed.
# Run with Windows PowerShell 5.1 or PowerShell 7, without external dependencies.

$ErrorActionPreference = 'Stop'
$repository = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$source = Join-Path $repository 'tools/package.ps1'
. (Join-Path $PSScriptRoot 'package_speech/fixture.ps1')
$target = [IO.Path]::GetFullPath((Join-Path $repository 'target'))
$fixture = Join-Path $target ('package-safety-' + [Guid]::NewGuid().ToString('N'))
$originalLocation = Get-Location
$originalFfmpeg = $env:FFMPEG_DIR
$originalRustflags = $env:RUSTFLAGS
$originalEncodedFlags = $env:CARGO_ENCODED_RUSTFLAGS
$originalTargetDir = $env:CARGO_TARGET_DIR
$originalBuildTarget = $env:CARGO_BUILD_TARGET
$originalExitCode = $global:LASTEXITCODE
$failures = New-Object 'System.Collections.Generic.List[string]'
$ownsFixture = $false

function Invoke-PackageProbe([string]$Version) {
    # Mutate a shared object: $script: inside Cargo refers to the called script.
    $probeState = [PSCustomObject]@{ BuildReached = $false }
    function cargo {
        $probeState.BuildReached = $true
        throw 'PACKAGE_SAFETY_BUILD_STOP'
    }
    $failure = $null
    try {
        & $script:packager -Version $Version -SpeechHelper $script:speechHelper
    } catch {
        $failure = $_.Exception.Message
    }
    [PSCustomObject]@{ BuildReached = $probeState.BuildReached; Failure = $failure }
}

function Invoke-PackageCopyFailure {
    $probeState = [PSCustomObject]@{ Arguments = @() }
    function cargo {
        $probeState.Arguments = @($args)
        $global:LASTEXITCODE = 0
    }
    $failure = $null
    try { & $script:packager -Version '0.1.0' -SpeechHelper $script:speechHelper } catch { $failure = $_.Exception.Message }
    [PSCustomObject]@{ Arguments = $probeState.Arguments; Failure = $failure }
}

try {
    # create_dir_all is deliberately avoided for the unique ownership boundary.
    New-Item -ItemType Directory -Path $fixture -ErrorAction Stop | Out-Null
    $ownsFixture = $true
    foreach ($relative in @('tools', 'sdk', 'dist/Cinetake-0.1.0-windows-x64', 'victim-windows-x64')) {
        New-Item -ItemType Directory -Path (Join-Path $fixture $relative) | Out-Null
    }
    $script:packager = Join-Path $fixture 'tools/package.ps1'
    Copy-Item -LiteralPath $source -Destination $script:packager
    if ((Get-FileHash -LiteralPath $source).Hash -ne (Get-FileHash -LiteralPath $script:packager).Hash) {
        throw 'The test must run an unchanged copy of the production packager.'
    }
    $helpers = Join-Path $repository 'tools/package_helpers.ps1'
    if (Test-Path -LiteralPath $helpers) {
        Copy-Item -LiteralPath $helpers -Destination (Join-Path $fixture 'tools/package_helpers.ps1')
    }
    $script:speechHelper = Initialize-PackageSpeechFixture $fixture $repository
    $env:FFMPEG_DIR = Join-Path $fixture 'sdk'
    $sentinels = @(
        (Join-Path $fixture 'dist/Cinetake-0.1.0-windows-x64/keep.txt'),
        (Join-Path $fixture 'dist/Cinetake-0.1.0-windows-x64.zip'),
        (Join-Path $fixture 'victim-windows-x64/keep.txt')
    )
    $sentinelBytes = [Text.Encoding]::UTF8.GetBytes('Existing package and unrelated data must survive.')
    foreach ($sentinel in $sentinels) { [IO.File]::WriteAllBytes($sentinel, $sentinelBytes) }
    $expectedHash = (Get-FileHash -LiteralPath $sentinels[0]).Hash

    $build = Join-Path $fixture 'target/package-windows-x64'
    [IO.Directory]::CreateDirectory($build) | Out-Null
    $leasePath = Join-Path $build '.cinetake-package.lock'
    $held = [IO.File]::Open($leasePath, [IO.FileMode]::CreateNew, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    try {
        foreach ($version in @('0.1.0', '0.1.0-alpha.1')) {
            $collision = Invoke-PackageProbe $version
            if ($collision.BuildReached -or $collision.Failure -notlike '*already holds the build lease*') {
                throw "A competing package reached Cargo or hid the lock conflict: $($collision.Failure)"
            }
        }
        foreach ($sentinel in $sentinels) {
            if ((Get-FileHash -LiteralPath $sentinel).Hash -ne $expectedHash) {
                throw 'A competing package changed a previous output.'
            }
        }
    } finally {
        $held.Dispose()
    }
    Write-Host 'PASS: an exclusive build lease blocks same-version and different-version package builds before Cargo.'

    $control = Invoke-PackageProbe '0.1.0-alpha.1'
    if (-not $control.BuildReached -or $control.Failure -ne 'PACKAGE_SAFETY_BUILD_STOP') {
        throw ("Valid-version control did not reach the scoped Cargo stop; unsafe probes cannot run. " +
            "BuildReached=$($control.BuildReached); Failure=$($control.Failure)")
    }

    $unsafeVersions = @(
        '', '..', 'x/../../victim', 'x\..\..\victim', '*', '?', '[0-9]',
        '0.1.0:stream', '0.1.0 ', ' 0.1.0', '0.1.0.', "0.1.0`nunsafe", '0.1.0/child'
    )
    foreach ($version in $unsafeVersions) {
        $result = Invoke-PackageProbe $version
        foreach ($sentinel in $sentinels) {
            if (-not (Test-Path -LiteralPath $sentinel -PathType Leaf) -or
                (Get-FileHash -LiteralPath $sentinel).Hash -ne $expectedHash) {
                throw "Packaging modified the sentinel: $sentinel"
            }
        }
        if ($result.BuildReached -or $null -eq $result.Failure) {
            $display = $version.Replace("`n", '\n')
            $failures.Add("Unsafe Version '$display' was not rejected before Cargo.")
        }
    }
    if ($failures.Count -gt 0) { throw ($failures -join [Environment]::NewLine) }
    Write-Host "PASS: $($unsafeVersions.Count) unsafe versions rejected before Cargo; sentinels unchanged."

    # A successful mocked build with an incomplete artifact set must not consume
    # stale developer binaries or erase the previous package before copying fails.
    $artifacts = Join-Path $build 'x86_64-pc-windows-msvc/release'
    [IO.Directory]::CreateDirectory($artifacts) | Out-Null
    [IO.File]::WriteAllText((Join-Path $artifacts 'cinetake.exe'), 'new GUI artifact')
    $stale = Join-Path $fixture 'target/release'
    [IO.Directory]::CreateDirectory($stale) | Out-Null
    foreach ($binary in @('cinetake.exe', 'cinetake-cli.exe')) {
        [IO.File]::WriteAllText((Join-Path $stale $binary), 'stale developer artifact')
    }
    $env:CARGO_TARGET_DIR = Join-Path $fixture 'redirected-target'
    $env:CARGO_BUILD_TARGET = 'aarch64-pc-windows-msvc'
    $result = Invoke-PackageCopyFailure
    $targetIndex = [Array]::IndexOf($result.Arguments, '--target')
    $dirIndex = [Array]::IndexOf($result.Arguments, '--target-dir')
    if ($targetIndex -lt 0 -or $result.Arguments[$targetIndex + 1] -ne 'x86_64-pc-windows-msvc' -or
        $dirIndex -lt 0 -or $result.Arguments[$dirIndex + 1] -ne $build) {
        throw 'The package must build and read from its explicit Windows x64 artifact directory.'
    }
    if ($result.Failure -notmatch 'cinetake-cli\.exe') {
        throw "Expected the missing current CLI artifact to fail copying, got: $($result.Failure)"
    }
    foreach ($sentinel in $sentinels) {
        if ((Get-FileHash -LiteralPath $sentinel).Hash -ne $expectedHash) {
            throw 'Copy failure damaged an existing output.'
        }
    }
    if (@(Get-ChildItem -LiteralPath (Join-Path $fixture 'dist') -Filter '.package-*' -Force).Count -ne 0) {
        throw 'A normal copy failure leaked its private staging directory.'
    }
    Write-Host 'PASS: explicit artifact selection and copy-failure preservation.'

    $dist = Join-Path $fixture 'dist'
    $splitFiles = @()
    foreach ($case in @(@{Version = '0.2.0'; SavedFolder = $true}, @{Version = '0.3.0'; SavedFolder = $false})) {
        $packageName = "Cinetake-$($case.Version)-windows-x64"
        $stageRoot = Join-Path $dist ('.package-' + [Guid]::NewGuid().ToString('N'))
        $previous = Join-Path $stageRoot 'previous'
        $savedFolder = Join-Path $previous $packageName
        $publicFolder = Join-Path $dist $packageName
        [IO.Directory]::CreateDirectory($previous) | Out-Null
        if ($case.SavedFolder) {
            $folder = $savedFolder
            $archive = "$publicFolder.zip"
            $absent = $publicFolder
        } else {
            $folder = $publicFolder
            $archive = "$savedFolder.zip"
            $absent = "$publicFolder.zip"
        }
        [IO.Directory]::CreateDirectory($folder) | Out-Null
        $item = Join-Path $folder 'keep.txt'
        foreach ($path in @($item, $archive)) { [IO.File]::WriteAllBytes($path, $sentinelBytes) }
        $splitFiles += @($item, $archive)
        $result = Invoke-PackageProbe $case.Version
        if ($result.BuildReached -or -not $result.Failure.Contains($previous) -or
            $result.Failure -notlike '*Interrupted publication*' -or (Test-Path -LiteralPath $absent)) {
            throw "An interrupted package must be blocked before Cargo with its exact recovery directory: $($result.Failure)"
        }
    }
    Write-Host 'PASS: each split backup blocks only its own version before Cargo and identifies its recovery directory.'

    $firstVersion = '0.4.0'
    $firstName = "Cinetake-$firstVersion-windows-x64"
    $firstRoot = Join-Path $dist ('.package-' + [Guid]::NewGuid().ToString('N'))
    $firstPublic = Join-Path $dist $firstName
    $firstStaged = Join-Path $firstRoot $firstName
    [IO.Directory]::CreateDirectory((Join-Path $firstRoot 'previous')) | Out-Null
    [IO.Directory]::CreateDirectory($firstPublic) | Out-Null
    $firstFiles = @((Join-Path $firstPublic 'keep.txt'), "$firstStaged.zip")
    foreach ($path in $firstFiles) { [IO.File]::WriteAllBytes($path, $sentinelBytes) }
    $result = Invoke-PackageProbe $firstVersion
    if ($result.BuildReached -or $result.Failure -notlike '*Interrupted publication*' -or
        -not $result.Failure.Contains($firstRoot) -or (Test-Path -LiteralPath "$firstPublic.zip") -or
        (Test-Path -LiteralPath $firstStaged)) {
        throw "A first publication split without backups must report its staging directory before Cargo: $($result.Failure)"
    }

    $finishedVersion = '0.5.0'
    $finishedName = "Cinetake-$finishedVersion-windows-x64"
    $finishedPublic = Join-Path $dist $finishedName
    [IO.Directory]::CreateDirectory($finishedPublic) | Out-Null
    $finishedFiles = @((Join-Path $finishedPublic 'keep.txt'), "$finishedPublic.zip", (Join-Path $firstRoot "$finishedName.zip"))
    foreach ($path in $finishedFiles) { [IO.File]::WriteAllBytes($path, $sentinelBytes) }
    $result = Invoke-PackageProbe $finishedVersion
    if (-not $result.BuildReached -or $result.Failure -ne 'PACKAGE_SAFETY_BUILD_STOP') {
        throw "A complete public pair with an unused staged archive must remain usable: $($result.Failure)"
    }

    [IO.Directory]::CreateDirectory($firstStaged) | Out-Null
    $firstStagedFile = Join-Path $firstStaged 'keep.txt'
    [IO.File]::WriteAllBytes($firstStagedFile, $sentinelBytes)
    $result = Invoke-PackageProbe $firstVersion
    if (-not $result.BuildReached -or $result.Failure -ne 'PACKAGE_SAFETY_BUILD_STOP') {
        throw "A pre-move folder and archive must not be mistaken for interrupted publication: $($result.Failure)"
    }
    $splitFiles += $firstFiles + $finishedFiles + $firstStagedFile
    Write-Host 'PASS: first publication split is blocked; pre-move and completed layouts remain usable.'

    $controlName = 'Cinetake-0.1.0-windows-x64'
    $freshStage = Join-Path $dist ('.package-' + [Guid]::NewGuid().ToString('N'))
    [IO.Directory]::CreateDirectory((Join-Path $freshStage $controlName)) | Out-Null
    [IO.Directory]::CreateDirectory((Join-Path $freshStage 'previous')) | Out-Null
    $stagedArchive = Join-Path $freshStage "$controlName.zip"
    [IO.File]::WriteAllBytes($stagedArchive, $sentinelBytes)
    $unrelated = Join-Path $dist '.package-not-a-guid/previous'
    [IO.Directory]::CreateDirectory($unrelated) | Out-Null
    $unrelatedArchive = Join-Path $unrelated "$controlName.zip"
    [IO.File]::WriteAllBytes($unrelatedArchive, $sentinelBytes)

    $redirected = Join-Path $fixture 'redirected'
    $redirectedPrevious = Join-Path $redirected 'previous'
    [IO.Directory]::CreateDirectory($redirectedPrevious) | Out-Null
    $redirectedArchive = Join-Path $redirectedPrevious "$controlName.zip"
    [IO.File]::WriteAllBytes($redirectedArchive, $sentinelBytes)
    $links = @()
    try {
        $stageLink = Join-Path $dist ('.package-' + [Guid]::NewGuid().ToString('N'))
        New-Item -ItemType Junction -Path $stageLink -Target $redirected | Out-Null
        $links += $stageLink
        $ordinaryStage = Join-Path $dist ('.package-' + [Guid]::NewGuid().ToString('N'))
        [IO.Directory]::CreateDirectory($ordinaryStage) | Out-Null
        $backupLink = Join-Path $ordinaryStage 'previous'
        New-Item -ItemType Junction -Path $backupLink -Target $redirectedPrevious | Out-Null
        $links += $backupLink

        $result = Invoke-PackageProbe '0.1.0'
        if (-not $result.BuildReached -or $result.Failure -ne 'PACKAGE_SAFETY_BUILD_STOP') {
            throw "Unrelated backups, an unused stage and redirected locations must not block Cargo: $($result.Failure)"
        }
        foreach ($path in ($sentinels + $splitFiles + @($stagedArchive, $unrelatedArchive, $redirectedArchive))) {
            if ((Get-FileHash -LiteralPath $path).Hash -ne $expectedHash) {
                throw "The restart guard changed a package or an unrelated entry: $path"
            }
        }
    } finally {
        foreach ($link in $links) {
            # Remove the exact freshly created junction, without recursion.
            $item = Get-Item -LiteralPath $link -Force
            if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) {
                throw "Refusing to clean up a replaced fixture junction: $link"
            }
            [IO.Directory]::Delete($item.FullName)
        }
    }
    Write-Host 'PASS: unrelated, unused and redirected stages remain usable without changing their bytes.'
} finally {
    Set-Location -LiteralPath $originalLocation.Path
    $env:FFMPEG_DIR = $originalFfmpeg
    $env:RUSTFLAGS = $originalRustflags
    $env:CARGO_ENCODED_RUSTFLAGS = $originalEncodedFlags
    $env:CARGO_TARGET_DIR = $originalTargetDir
    $env:CARGO_BUILD_TARGET = $originalBuildTarget
    $global:LASTEXITCODE = $originalExitCode
    # Only remove the freshly allocated fixture, never an existing package or target root.
    $resolved = [IO.Path]::GetFullPath($fixture)
    $prefix = $target.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
    if (-not $resolved.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase) -or
        [IO.Path]::GetFileName($resolved) -notmatch '^package-safety-[0-9a-f]{32}$') {
        throw 'Refusing cleanup outside the owned package fixture.'
    }
    if ($ownsFixture -and (Test-Path -LiteralPath $resolved)) {
        $item = Get-Item -LiteralPath $resolved
        if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
            throw 'Refusing cleanup of a redirected package fixture.'
        }
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
