# Optional explicit Turbo helper packaging. Never selects or ships models.

function Open-PackageTurbo([string]$Root, [string]$Path) {
    if ([string]::IsNullOrWhiteSpace($Path) -or -not [IO.Path]::IsPathRooted($Path)) {
        throw 'An explicit absolute -SpeechTurboHelper path is required.'
    }
    $identity = Get-PackageSpeechIdentity $Root 'Turbo'
    $directory = Join-Path $Root 'tools/transcription-helper/turbo'
    $release = Get-Content -LiteralPath (Join-Path $directory 'release.json') -Raw | ConvertFrom-Json
    if (-not $release.product_adopted -or -not $release.combined_product_compiled -or -not $release.distribution_authorized) {
        throw 'Turbo source has not been approved for this distribution milestone.'
    }
    if ($release.executable.sha256 -cne $identity.Hash -or $release.executable.bytes -ne $identity.Bytes -or $release.build_id -cne $identity.BuildId) {
        throw 'Turbo release metadata differs from the application identity.'
    }
    foreach ($file in $release.files) {
        if ($file.path -notmatch '^[A-Za-z0-9._-]+$') { throw 'Unexpected Turbo source inventory path.' }
        $source = Join-Path $directory $file.path
        if ((Get-Item -LiteralPath $source).Length -ne $file.bytes -or (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant() -cne $file.sha256) {
            throw "Turbo source inventory changed: $($file.path)"
        }
    }
    $item = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) { throw 'Turbo helper must be an ordinary file.' }
    $stream = [IO.File]::Open($item.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try {
        if ($stream.Length -ne $identity.Bytes -or (Get-PackageSpeechStreamHash $stream) -cne $identity.Hash) { throw 'Turbo helper differs from the app release identity.' }
        [PSCustomObject]@{ Stream = $stream; Identity = $identity; Root = $Root }
        $stream = $null
    } finally { if ($null -ne $stream) { $stream.Dispose() } }
}

function Assert-StagedPackageTurbo($Turbo, [string]$Folder) {
    $current = Get-PackageSpeechIdentity $Turbo.Root 'Turbo'
    if ($current.Hash -cne $Turbo.Identity.Hash -or $current.Bytes -ne $Turbo.Identity.Bytes -or $current.BuildId -cne $Turbo.Identity.BuildId) { throw 'Turbo release identity changed during packaging.' }
    $stream = [IO.File]::Open((Join-Path $Folder 'ct-speech-turbo.exe'), [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try {
        if ($stream.Length -ne $current.Bytes -or (Get-PackageSpeechStreamHash $stream) -cne $current.Hash) { throw 'Staged Turbo helper differs from the app release identity.' }
    } finally { $stream.Dispose() }
}

function Copy-PackageTurbo($Turbo, [string]$Folder) {
    $output = [IO.File]::Open((Join-Path $Folder 'ct-speech-turbo.exe'), [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try { $Turbo.Stream.Position = 0; $Turbo.Stream.CopyTo($output); $output.Flush() }
    finally { $output.Dispose() }
    $docs = Join-Path $Folder 'docs'
    [IO.Directory]::CreateDirectory($docs) | Out-Null
    Copy-Item -LiteralPath (Join-Path $Turbo.Root 'docs/long-caption-generation.md') -Destination $docs
    $notice = @"
Optional Turbo speech helper
===========================
ct-speech-turbo.exe: $($Turbo.Identity.Bytes) bytes
SHA-256: $($Turbo.Identity.Hash)
Protocol build identity: $($Turbo.Identity.BuildId)

Complete application adapter, exact build recipe/identity, MIT source notices
and the pinned whisper.cpp support patch are in tools/transcription-helper/turbo
in this application's corresponding source. The adapter is GPL-3.0-or-later;
whisper.cpp/ggml and the cited OpenScreen portions use their retained MIT notices.
This helper differs from stock whisper.cpp and the separate Small/R4 helper.

One model context processes original source-clock VAD areas with fixed real
context. No model, user source or transcript is bundled. Setup, hashes and the
checked limits are in docs/caption-generation-setup.md and long-caption-generation.md.
"@
    [IO.File]::WriteAllText((Join-Path $Folder 'SpeechTurboHelper-SOURCE.txt'), $notice, (New-Object Text.UTF8Encoding($false)))
    Assert-StagedPackageTurbo $Turbo $Folder
}
