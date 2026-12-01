# Fixed private speech helper admission for the existing staged packager.
# No process, executable discovery, model access or download occurs here.

function Get-PackageSpeechIdentity([string]$Root, [string]$Profile = 'Small') {
    $path = Join-Path $Root 'crates/ct-app/src/transcription_review/release_identity.rs'
    $text = [IO.File]::ReadAllText($path, [Text.Encoding]::UTF8)
    # The Turbo constants live in their own Rust module and must never be
    # confused with R4. Refuse ambiguous namespaces before reading constants.
    $modules = [regex]::Matches($text, '(?m)^\s*pub\(super\) mod turbo\s*\{')
    if ($modules.Count -gt 1) { throw 'Ambiguous Turbo speech identity module.' }
    if ($modules.Count -eq 1) {
        $start = $modules[0].Index
        $body = $modules[0].Index + $modules[0].Length
        $end = $text.IndexOf('}', $body)
        if ($end -lt 0 -or $text.Substring($body, $end - $body).Contains('{') -or -not [string]::IsNullOrWhiteSpace($text.Substring($end + 1))) {
            throw 'Unexpected Turbo speech identity module shape.'
        }
        if ($Profile -ceq 'Turbo') { $text = $text.Substring($body, $end - $body) }
        elseif ($Profile -ceq 'Small') { $text = $text.Substring(0, $start) }
        else { throw 'Unknown speech package profile.' }
    } elseif ($Profile -cne 'Small') { throw 'Missing Turbo speech identity module.' }
    $patterns = @{
        HELPER_SHA256 = '(?m)^\s*pub(?:\([^)]*\))?\s+const\s+HELPER_SHA256\s*:\s*Option<&str>\s*=\s*Some\("([0-9a-f]{64})"\)\s*;'
        HELPER_BYTES = '(?m)^\s*pub(?:\([^)]*\))?\s+const\s+HELPER_BYTES\s*:\s*Option<u64>\s*=\s*Some\(([0-9_]+)\)\s*;'
        BUILD_ID = '(?m)^\s*pub(?:\([^)]*\))?\s+const\s+BUILD_ID\s*:\s*&str\s*=\s*"([0-9a-f]{64})"\s*;'
    }
    $values = @{}
    foreach ($name in $patterns.Keys) {
        $declarations = [regex]::Matches($text, ('(?m)^\s*pub(?:\([^)]*\))?\s+const\s+' + $name + '\b'))
        $identityMatches = [regex]::Matches($text, $patterns[$name])
        if ($declarations.Count -ne 1 -or $identityMatches.Count -ne 1) {
            throw "A single installed speech identity is required: $name"
        }
        $values[$name] = $identityMatches[0].Groups[1].Value
    }
    [UInt64]$length = 0
    if (-not [UInt64]::TryParse($values.HELPER_BYTES.Replace('_', ''), [ref]$length) -or $length -eq 0 -or $length -gt 64MB) {
        throw 'Invalid speech helper byte count.'
    }
    [PSCustomObject]@{ Hash = $values.HELPER_SHA256; Bytes = $length; BuildId = $values.BUILD_ID }
}

function Get-PackageSpeechStreamHash([IO.Stream]$Stream) {
    $Stream.Position = 0
    $hash = [Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($hash.ComputeHash($Stream)).Replace('-', '').ToLowerInvariant() }
    finally { $hash.Dispose(); $Stream.Position = 0 }
}

function Open-PackageSpeech([string]$Root, [string]$Path) {
    if ([string]::IsNullOrWhiteSpace($Path) -or -not [IO.Path]::IsPathRooted($Path) -or $Path -notmatch '^(?:[A-Za-z]:[\\/]|\\\\)') {
        throw 'An explicit absolute -SpeechHelper path is required.'
    }
    $identity = Get-PackageSpeechIdentity $Root
    if (-not (Test-Path -LiteralPath (Join-Path $Root 'docs/caption-generation-setup.md') -PathType Leaf)) {
        throw 'Missing local caption setup guide.'
    }
    $item = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw 'Speech helper must be an ordinary file.'
    }
    foreach ($license in @('OpenScreen-LICENSE', 'whisper-LICENSE')) {
        if (-not (Test-Path -LiteralPath (Join-Path $Root ('tools/transcription-helper/' + $license)) -PathType Leaf)) {
            throw "Missing speech helper license: $license"
        }
    }
    $stream = [IO.File]::Open($item.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try {
        if ($stream.Length -ne $identity.Bytes) { throw 'Speech helper byte count does not match the app release identity.' }
        if ((Get-PackageSpeechStreamHash $stream) -cne $identity.Hash) { throw 'Speech helper SHA-256 does not match the app release identity.' }
        [PSCustomObject]@{ Stream = $stream; Identity = $identity; Root = $Root }
        $stream = $null
    } finally { if ($null -ne $stream) { $stream.Dispose() } }
}

function Assert-StagedPackageSpeech($Speech, [string]$Folder) {
    $current = Get-PackageSpeechIdentity $Speech.Root
    if ($current.Hash -cne $Speech.Identity.Hash -or $current.Bytes -ne $Speech.Identity.Bytes -or $current.BuildId -cne $Speech.Identity.BuildId) {
        throw 'Speech release identity changed during packaging.'
    }
    $path = Join-Path $Folder 'ct-speech.exe'
    $stream = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try {
        if ($stream.Length -ne $Speech.Identity.Bytes -or (Get-PackageSpeechStreamHash $stream) -cne $Speech.Identity.Hash) {
            throw 'Staged speech helper does not match the app release identity.'
        }
    } finally { $stream.Dispose() }
}

function Copy-PackageSpeech($Speech, [string]$Folder) {
    $docs = Join-Path $Folder 'docs'
    [IO.Directory]::CreateDirectory($docs) | Out-Null
    Copy-Item -LiteralPath (Join-Path $Speech.Root 'docs/caption-generation-setup.md') -Destination (Join-Path $docs 'caption-generation-setup.md')
    $destination = Join-Path $Folder 'ct-speech.exe'
    $output = [IO.File]::Open($destination, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
    try { $Speech.Stream.Position = 0; $Speech.Stream.CopyTo($output); $output.Flush() }
    finally { $output.Dispose() }
    Assert-StagedPackageSpeech $Speech $Folder
    foreach ($license in @('OpenScreen-LICENSE', 'whisper-LICENSE')) {
        Copy-Item -LiteralPath (Join-Path $Speech.Root ('tools/transcription-helper/' + $license)) -Destination (Join-Path $Folder ($license + '.txt'))
    }
    $notice = @"
Private speech helper
=====================

ct-speech.exe: $($Speech.Identity.Bytes) bytes
SHA-256: $($Speech.Identity.Hash)
Protocol build identity: $($Speech.Identity.BuildId)

The application adapter source and build recipe are tools/transcription-helper/main.cpp
and CMakeLists.txt in this application's corresponding source. The adapter follows
the application's GPL-3.0-or-later license (LICENSE.txt).

Stock whisper.cpp/ggml source, MIT (whisper-LICENSE.txt):
https://github.com/ggml-org/whisper.cpp/tree/f049fff95a089aa9969deb009cdd4892b3e74916

VAD concatenation/clock mapping is adapted from OpenScreen's MIT source
electron/native/whisper-stt/src/main.cpp at 8ecc76b7735efcc17866929cdc05a7d877b17008
(OpenScreen-LICENSE.txt). This does not include its Electron/Node product runtime.

The helper uses private one-request pipes, static CPU libraries and no HTTP, DTW,
CTC or network runtime. No speech model, user audio or transcript is bundled.
Models are explicitly selected existing files; see the application README and
docs/caption-generation-setup.md in the corresponding source for exact hashes.
"@
    [IO.File]::WriteAllText((Join-Path $Folder 'SpeechHelper-SOURCE.txt'), $notice, (New-Object Text.UTF8Encoding($false)))
}
