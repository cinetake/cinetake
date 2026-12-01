# Optional private Word helper. No discovery, process execution or model access.
# Existing package_speech.ps1 supplies only the stream hash helper.

function Open-PackageWordsFile([string]$Path) {
    $item = Get-Item -LiteralPath $Path -ErrorAction Stop
    if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw 'Word package input must be an ordinary file.'
    }
    $stream = [IO.File]::Open($item.FullName, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
    try {
        if ($stream.Length -gt 64MB) { throw 'Word package input exceeds its byte bound.' }
        $result = [PSCustomObject]@{ Path=$item.FullName; Stream=$stream; Bytes=$stream.Length; Hash=(Get-PackageSpeechStreamHash $stream) }
        $stream = $null
        return $result
    } finally { if ($null -ne $stream) { $stream.Dispose() } }
}

function Read-PackageWordsText($File) {
    if ($File.Bytes -gt 4MB) { throw 'Word package text input exceeds its byte bound.' }
    $File.Stream.Position = 0
    $reader = [IO.StreamReader]::new($File.Stream, [Text.UTF8Encoding]::new($false, $true), $false, 4096, $true)
    try { return $reader.ReadToEnd() }
    finally { $reader.Dispose(); $File.Stream.Position = 0 }
}

function Get-PackageWordsIdentity([string]$Text) {
    $patterns = @{
        HELPER_SHA256='(?m)^\s*pub(?:\([^)]*\))?\s+const\s+HELPER_SHA256\s*:\s*Option<&str>\s*=\s*Some\("([0-9a-f]{64})"\)\s*;'
        HELPER_BYTES='(?m)^\s*pub(?:\([^)]*\))?\s+const\s+HELPER_BYTES\s*:\s*Option<u64>\s*=\s*Some\(([0-9_]+)\)\s*;'
        BUILD_ID='(?m)^\s*pub(?:\([^)]*\))?\s+const\s+BUILD_ID\s*:\s*&str\s*=\s*"([0-9a-f]{64})"\s*;'
    }
    $values = @{}
    foreach ($key in $patterns.Keys) {
        $declarations = [regex]::Matches($Text, ('(?m)^\s*pub(?:\([^)]*\))?\s+const\s+' + $key + '\b'))
        $found = [regex]::Matches($Text, $patterns[$key])
        if ($declarations.Count -ne 1 -or $found.Count -ne 1) { throw "One qualified Word identity is required: $key" }
        $values[$key] = $found[0].Groups[1].Value
    }
    [UInt64]$length = 0
    if (-not [UInt64]::TryParse($values.HELPER_BYTES.Replace('_',''), [ref]$length) -or $length -eq 0 -or $length -gt 64MB) { throw 'Invalid Word helper byte count.' }
    return [PSCustomObject]@{ Hash=$values.HELPER_SHA256; Bytes=$length; BuildId=$values.BUILD_ID }
}

function Close-PackageWords($Words) {
    foreach ($file in $Words.Files) { $file.Stream.Dispose() }
}

function Open-PackageWords([string]$Root, [string]$Path) {
    if ([string]::IsNullOrWhiteSpace($Path) -or $Path -notmatch '^[A-Za-z]:[\\/]') {
        throw 'An explicit absolute local -SpeechWordsHelper path is required.'
    }
    $files = [Collections.Generic.List[object]]::new()
    $directory = Join-Path $Root 'tools/transcription-helper/words'
    try {
        $rust = Open-PackageWordsFile (Join-Path $Root 'crates/ct-app/src/transcription_review/backend/word_release_identity.rs'); $files.Add($rust)
        $identity = Get-PackageWordsIdentity (Read-PackageWordsText $rust)
        $policyFile = Open-PackageWordsFile (Join-Path $directory 'private-package.json'); $files.Add($policyFile)
        $policy = Read-PackageWordsText $policyFile | ConvertFrom-Json
        if ($policy.schema -cne 'cinetake-word-private-package-v1' -or $policy.scope -cne 'private-portable-only-not-public-distribution' -or $policy.private_package_authorized -isnot [bool] -or -not $policy.private_package_authorized -or $policy.application_acceptance -isnot [bool] -or -not $policy.application_acceptance) {
            throw 'Word helper has not been admitted for a private package after application acceptance.'
        }
        $build = Open-PackageWordsFile (Join-Path $directory 'PACKAGE-BUILD.json'); $files.Add($build)
        $record = Read-PackageWordsText $build | ConvertFrom-Json
        if ($record.schema -cne 'cinetake-word-package-build-v1') { throw 'Unexpected Word build notice schema.' }
        foreach ($entry in @($policy.helper, $record.helper)) {
            if ($entry.sha256 -cne $identity.Hash -or $entry.bytes -ne $identity.Bytes -or $entry.build_id -cne $identity.BuildId) { throw 'Word package identity differs from the application.' }
        }
        $required = @('main.cpp','CMakeLists.txt','whisper.cpp','01-decode-time-pcm-support.patch','02-dtw-support-domain.patch','03-quiet-word-result.patch','stock-tree-manifest.json','build-identity-input.json','build-id.txt','whisper-LICENSE','OpenScreen-LICENSE','NOTICE.md','PROTOCOL.md','PACKAGE-SOURCE.txt')
        $names = @($record.source_files | ForEach-Object { $_.path })
        if ((($names | Sort-Object) -join '|') -cne (($required | Sort-Object) -join '|')) { throw 'Word source notice inventory differs from the fixed closure.' }
        $sources = @{}
        foreach ($row in $record.source_files) {
            if ($row.path -notmatch '^[A-Za-z0-9._-]+$' -or $row.sha256 -cnotmatch '^[0-9a-f]{64}$') { throw 'Unsafe Word source inventory.' }
            $source = Open-PackageWordsFile (Join-Path $directory $row.path); $files.Add($source)
            if ($source.Bytes -ne $row.bytes -or $source.Hash -cne $row.sha256) { throw "Changed Word source: $($row.path)" }
            $sources[$row.path] = $source
        }
        # Git may retain LF or CRLF on the display-only identity line. Both
        # exact forms are explicit; the inventory still binds its raw bytes/hash.
        $idLine = Read-PackageWordsText $sources['build-id.txt']
        if ($sources['build-identity-input.json'].Hash -cne $identity.BuildId -or ($idLine -cne ($identity.BuildId + "`n") -and $idLine -cne ($identity.BuildId + "`r`n"))) { throw 'Word canonical build recipe mismatch.' }
        $recipe = Read-PackageWordsText $sources['build-identity-input.json'] | ConvertFrom-Json
        foreach ($property in $recipe.source_files.PSObject.Properties) {
            if (-not $sources.ContainsKey($property.Name) -or $sources[$property.Name].Hash -cne $property.Value) { throw 'Word compiled source differs from its build recipe.' }
        }
        $helper = Open-PackageWordsFile $Path; $files.Add($helper)
        if ($helper.Bytes -ne $identity.Bytes -or $helper.Hash -cne $identity.Hash) { throw 'Word helper differs from the app release identity.' }
        $payloads = @{
            'ct-speech-words.exe'=$helper
            'SpeechWordsHelper-SOURCE.txt'=$sources['PACKAGE-SOURCE.txt']
            'SpeechWordsHelper-BUILD.json'=$build
            'SpeechWordsHelper-whisper-LICENSE.txt'=$sources['whisper-LICENSE']
            'SpeechWordsHelper-OpenScreen-LICENSE.txt'=$sources['OpenScreen-LICENSE']
        }
        $answer = [PSCustomObject]@{ Files=$files; Payloads=$payloads; Identity=$identity }
        $files = $null
        return $answer
    } finally { if ($null -ne $files) { foreach ($file in $files) { $file.Stream.Dispose() } } }
}

function Assert-StagedPackageWords($Words, [string]$Folder) {
    foreach ($file in $Words.Files) {
        if ($file.Stream.Length -ne $file.Bytes -or (Get-PackageSpeechStreamHash $file.Stream) -cne $file.Hash) { throw 'Pinned Word package source changed.' }
        # Also reject a changed path binding, rather than validating only an old open handle.
        $current = Open-PackageWordsFile $file.Path
        try { if ($current.Bytes -ne $file.Bytes -or $current.Hash -cne $file.Hash) { throw 'Word package path binding changed.' } }
        finally { $current.Stream.Dispose() }
    }
    foreach ($name in $Words.Payloads.Keys) {
        $expected = $Words.Payloads[$name]
        $current = Open-PackageWordsFile (Join-Path $Folder $name)
        try { if ($current.Bytes -ne $expected.Bytes -or $current.Hash -cne $expected.Hash) { throw "Staged Word payload changed: $name" } }
        finally { $current.Stream.Dispose() }
    }
}

function Copy-PackageWords($Words, [string]$Folder) {
    foreach ($name in $Words.Payloads.Keys) {
        $source = $Words.Payloads[$name]
        $output = [IO.File]::Open((Join-Path $Folder $name), [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::None)
        try { $source.Stream.Position = 0; $source.Stream.CopyTo($output); $output.Flush() }
        finally { $output.Dispose(); $source.Stream.Position = 0 }
    }
    Assert-StagedPackageWords $Words $Folder
}
