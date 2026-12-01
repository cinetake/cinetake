# Filesystem operations used by the Windows packager and its isolated fault tests.

function Assert-PackageVersion([string]$Version) {
    $number = '(0|[1-9][0-9]*)'
    $identifier = '(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)'
    $pattern = "\A$number\.$number\.$number(?:-$identifier(?:\.$identifier)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?\z"
    if ($Version.Length -gt 96 -or $Version -notmatch $pattern) {
        throw 'Version must be a semantic version of at most 96 characters, for example 0.1.0-alpha.1.'
    }
}

function Assert-PackagePlainPath([string]$Path) {
    # Check existing ancestors too: a lexical child of a junction can leave dist.
    $current = [IO.Path]::GetFullPath($Path)
    while ($current) {
        if (Test-Path -LiteralPath $current) {
            $item = Get-Item -LiteralPath $current -Force
            if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw "Packaging refuses redirected paths: $current"
            }
        }
        $parent = [IO.Path]::GetDirectoryName($current)
        if ($parent -eq $current) { break }
        $current = $parent
    }
}

function Assert-PackageChild([string]$Root, [string]$Path) {
    $base = [IO.Path]::GetFullPath($Root).TrimEnd('\', '/')
    $child = [IO.Path]::GetFullPath($Path)
    if (-not $child.StartsWith($base + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) {
        throw "Packaging path leaves its destination: $child"
    }
    Assert-PackagePlainPath $child
}

function Assert-PackageTree([string]$Path) {
    Assert-PackagePlainPath $Path
    if (Test-Path -LiteralPath $Path -PathType Container) {
        # Recurse explicitly so no PowerShell version follows a directory link first.
        foreach ($item in Get-ChildItem -LiteralPath $Path -Force) {
            if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
                throw "Packaging refuses redirected entries: $($item.FullName)"
            }
            if ($item.PSIsContainer) { Assert-PackageTree $item.FullName }
        }
    }
}

function Assert-PackageDestination([string]$Dist, [string]$Name) {
    $folder = Join-Path $Dist $Name
    $zip = "$folder.zip"
    Assert-PackageChild $Dist $folder
    Assert-PackageChild $Dist $zip
    Assert-PackageTree $folder
    if ((Test-Path -LiteralPath $folder) -and -not (Test-Path -LiteralPath $folder -PathType Container)) {
        throw "Package folder is an existing file: $folder"
    }
    if (Test-Path -LiteralPath $zip -PathType Container) { throw "Package archive is a directory: $zip" }
}

function Open-PackageBuildLease([string]$Root, [string]$Build) {
    Assert-PackageChild $Root $Build
    [IO.Directory]::CreateDirectory($Build) | Out-Null
    $path = Join-Path $Build '.cinetake-package.lock'
    Assert-PackageChild $Build $path
    try {
        # Keep the same file across runs. Leaving its name in place lets Windows
        # release the lease on process exit without a check/delete/reopen race.
        [IO.File]::Open($path, [IO.FileMode]::OpenOrCreate, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
    } catch [IO.IOException] {
        if (($_.Exception.HResult -band 0xffff) -eq 32) {
            throw "A packaging process already holds the build lease: $path"
        }
        throw
    }
}

function Get-PackageItemIfPresent([string]$Path) {
    try { Get-Item -LiteralPath $Path -Force -ErrorAction Stop }
    catch [System.Management.Automation.ItemNotFoundException] {}
}

function Assert-NoInterruptedPackagePublication([string]$Dist, [string]$Name) {
    # The caller holds the build/publication lease. Inspect only direct staging
    # directories created by New-PackageStage and this package's exact entries.
    Assert-PackagePlainPath $Dist
    if (-not (Test-Path -LiteralPath $Dist -PathType Container)) { return }
    $publicPath = Join-Path $Dist $Name
    $publicFolder = Get-PackageItemIfPresent $publicPath
    $publicFolderOnly = $null -ne $publicFolder -and $publicFolder.PSIsContainer -and
        ($publicFolder.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0 -and
        $null -eq (Get-PackageItemIfPresent "$publicPath.zip")
    foreach ($stage in Get-ChildItem -LiteralPath $Dist -Directory -Filter '.package-*' -Force) {
        if ($stage.Name -notmatch '\A\.package-[0-9a-f]{32}\z' -or
            ($stage.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
            continue
        }
        $previous = Get-PackageItemIfPresent (Join-Path $stage.FullName 'previous')
        if ($null -ne $previous -and $previous.PSIsContainer -and
            ($previous.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) {
            $folder = Join-Path $previous.FullName $Name
            foreach ($path in @($folder, "$folder.zip")) {
                $entry = Get-PackageItemIfPresent $path
                if ($null -ne $entry -and
                    ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0 -and
                    $entry.PSIsContainer -eq ($path -eq $folder)) {
                    throw "Interrupted publication for $Name left an original package entry in '$($previous.FullName)'. Recover it before republishing this version."
                }
            }
        }
        # Publish-Package archives first, then moves the folder, then the archive.
        # A first publication may have split outputs without any old backups.
        if ($publicFolderOnly) {
            $stagedPath = Join-Path $stage.FullName $Name
            $stagedArchive = Get-PackageItemIfPresent "$stagedPath.zip"
            if ($null -ne $stagedArchive -and -not $stagedArchive.PSIsContainer -and
                ($stagedArchive.Attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0 -and
                $null -eq (Get-PackageItemIfPresent $stagedPath)) {
                throw "Interrupted publication for $Name left a staged archive in '$($stage.FullName)' while its public folder has no archive. Inspect both locations before republishing this version."
            }
        }
    }
}

function New-PackageStage([string]$Dist, [string]$Name) {
    Assert-PackageDestination $Dist $Name
    [IO.Directory]::CreateDirectory($Dist) | Out-Null
    $root = Join-Path $Dist ('.package-' + [Guid]::NewGuid().ToString('N'))
    Assert-PackageChild $Dist $root
    New-Item -ItemType Directory -Path $root -ErrorAction Stop | Out-Null
    $folder = Join-Path $root $Name
    [IO.Directory]::CreateDirectory($folder) | Out-Null
    [PSCustomObject]@{ Root = $root; Folder = $folder; Zip = "$folder.zip"; KeepForRecovery = $false }
}

function Remove-PackageTree([string]$Dist, [string]$Path) {
    Assert-PackageChild $Dist $Path
    Assert-PackageTree $Path
    if (Test-Path -LiteralPath $Path) { Remove-Item -LiteralPath $Path -Recurse -Force }
}

function Move-PackageEntry([string]$Dist, [string]$Source, [string]$Destination) {
    Assert-PackageChild $Dist $Source
    Assert-PackageChild $Dist $Destination
    Assert-PackageTree $Source
    # Both APIs are literal and refuse an existing destination instead of nesting
    # a source folder inside it. All moves stay on the same destination volume.
    if (Test-Path -LiteralPath $Source -PathType Container) {
        [IO.Directory]::Move($Source, $Destination)
    } else {
        [IO.File]::Move($Source, $Destination)
    }
}

function Publish-Package([string]$Dist, [string]$Name, $Stage) {
    Assert-PackageDestination $Dist $Name
    Assert-PackageChild $Dist $Stage.Root
    Assert-PackageChild $Stage.Root $Stage.Folder
    Assert-PackageChild $Stage.Root $Stage.Zip
    Assert-PackageTree $Stage.Folder
    # Archiving must succeed before either existing output is moved.
    Compress-Archive -LiteralPath $Stage.Folder -DestinationPath $Stage.Zip -CompressionLevel Optimal
    $out = Join-Path $Dist $Name
    $zip = "$out.zip"
    $backup = Join-Path $Stage.Root 'previous'
    [IO.Directory]::CreateDirectory($backup) | Out-Null
    $oldFolder = Join-Path $backup $Name
    $oldZip = "$oldFolder.zip"
    $savedFolder = $false
    $savedZip = $false
    $publishedFolder = $false
    $publishedZip = $false
    try {
        if (Test-Path -LiteralPath $out) {
            Move-PackageEntry $Dist $out $oldFolder
            $savedFolder = $true
        }
        if (Test-Path -LiteralPath $zip) {
            Move-PackageEntry $Dist $zip $oldZip
            $savedZip = $true
        }
        Move-PackageEntry $Dist $Stage.Folder $out
        $publishedFolder = $true
        Move-PackageEntry $Dist $Stage.Zip $zip
        $publishedZip = $true
    } catch {
        $publicationError = $_
        try {
            if ($publishedZip) { Remove-PackageTree $Dist $zip }
            if ($publishedFolder) { Remove-PackageTree $Dist $out }
            if ($savedZip) { Move-PackageEntry $Dist $oldZip $zip }
            if ($savedFolder) { Move-PackageEntry $Dist $oldFolder $out }
        } catch {
            # Never let the caller's cleanup erase an original that could not be restored.
            $Stage.KeepForRecovery = $true
            throw "Package publication failed; rollback also failed. Recover original files from $($Stage.Root). Publication: $publicationError. Rollback: $_"
        }
        throw $publicationError
    }
    $zip
}
