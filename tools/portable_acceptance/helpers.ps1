# Helpers for the local generated-media acceptance script; no build or capture.
Set-StrictMode -Version Latest

function Assert-Condition([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

function Write-NewBytes([string]$Path, [byte[]]$Bytes) {
    $stream = [IO.File]::Open($Path, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
    try { $stream.Write($Bytes, 0, $Bytes.Length) } finally { $stream.Dispose() }
}

function Assert-Amd64Pe([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    $reader = New-Object IO.BinaryReader $stream
    try {
        Assert-Condition ($stream.Length -ge 64 -and $reader.ReadUInt16() -eq 0x5A4D) "Invalid DOS executable header: $Path"
        $stream.Position = 60
        $offset = $reader.ReadUInt32()
        Assert-Condition ($offset -ge 64 -and $offset -le $stream.Length - 6) "Invalid PE offset: $Path"
        $stream.Position = $offset
        Assert-Condition ($reader.ReadUInt32() -eq 0x4550 -and $reader.ReadUInt16() -eq 0x8664) "Package member is not AMD64 PE: $Path"
    } finally { $reader.Dispose(); $stream.Dispose() }
}

function Quote-NativeArgument([string]$Value) {
    # Windows CommandLineToArgvW / CRT quoting, also on Windows PowerShell 5.1.
    $builder = New-Object Text.StringBuilder
    [void]$builder.Append([char]34)
    $slashes = 0
    foreach ($character in $Value.ToCharArray()) {
        if ($character -eq [char]92) { $slashes++; continue }
        if ($character -eq [char]34) {
            [void]$builder.Append(('\' * (2 * $slashes + 1)))
            [void]$builder.Append([char]34)
        } else {
            [void]$builder.Append(('\' * $slashes))
            [void]$builder.Append($character)
        }
        $slashes = 0
    }
    [void]$builder.Append(('\' * (2 * $slashes)))
    [void]$builder.Append([char]34)
    $builder.ToString()
}

function Read-ProcessCapture([string]$Path, [int]$MaxBytes, [switch]$Tail) {
    $share = [IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete
    $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, $share)
    try {
        if ($Tail) { $stream.Position = [Math]::Max(0, $stream.Length - $MaxBytes) }
        Assert-Condition ($stream.Length - $stream.Position -le $MaxBytes) 'Process capture exceeds its read budget'
        $buffer = New-Object byte[] $MaxBytes
        $count = 0
        while ($count -lt $buffer.Length) {
            $read = $stream.Read($buffer, $count, $buffer.Length - $count)
            if ($read -eq 0) { break }
            $count += $read
        }
        [Text.Encoding]::UTF8.GetString($buffer, 0, $count).TrimStart([char]0xfeff)
    } finally { $stream.Dispose() }
}

function Invoke-CheckedProcess {
    param([string]$Executable, [string[]]$Arguments, [string]$WorkingDirectory,
        [string]$StateDirectory, [string]$Label, [int]$ExpectedExit = 0,
        [int]$TimeoutSeconds = 90, [switch]$UseGuestProfile, [switch]$KeepCaptures)
    if ($null -eq ('CtTools.PackageAcceptance.OwnedProcess' -as [type])) {
        Add-Type -Path (Join-Path $PSScriptRoot 'owned_process.cs')
    }
    # The packaged CLI never sees a developer SDK, Cargo target, or user PATH.
    $windows = [Environment]::GetFolderPath('Windows')
    $environment = @{SystemRoot=$windows; WINDIR=$windows}
    $environment['ComSpec'] = Join-Path $windows 'System32/cmd.exe'
    $environment['PATH'] = (Join-Path $windows 'System32') + ';' + $windows
    foreach ($key in @('TEMP', 'TMP', 'USERPROFILE', 'APPDATA', 'LOCALAPPDATA')) {
        $environment[$key] = $StateDirectory
    }
    if ($UseGuestProfile) {
        # Only the interactive clean-guest worker needs the logged-in profile.
        # Keep its Windows-only PATH and owned temporary streams.
        foreach ($key in @('USERPROFILE', 'APPDATA', 'LOCALAPPDATA', 'USERDOMAIN', 'USERNAME')) {
            $value = [Environment]::GetEnvironmentVariable($key)
            if ($value) { $environment[$key] = $value }
        }
        $environment['PSModulePath'] = Join-Path $windows 'System32/WindowsPowerShell/v1.0/Modules'
    }
    $stem = Join-Path $StateDirectory ('process-' + [guid]::NewGuid().ToString('N'))
    $stdoutPath = $stem + '.stdout'
    $stderrPath = $stem + '.stderr'
    $command = ($Arguments | ForEach-Object { Quote-NativeArgument $_ }) -join ' '
    $process = $null
    $failed = $false
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try {
        # The native handle is retained immediately. Assignment to the owned job
        # happens while suspended; descendants cannot escape before assignment.
        # File captures avoid an unbounded pipe drain after the parent exits.
        $process = [CtTools.PackageAcceptance.OwnedProcess]::Start($Executable,$command,
            $WorkingDirectory,$environment,$stdoutPath,$stderrPath)
        while (-not ($process.MainExited -and $process.ActiveProcesses -eq 0)) {
            if ($process.MainExited -and $process.ExitCode -ne $ExpectedExit) {
                throw "$Label exited $($process.ExitCode); expected $ExpectedExit. Retiring its owned descendants."
            }
            if ($clock.Elapsed.TotalSeconds -ge $TimeoutSeconds) {
                throw "$Label exceeded its $TimeoutSeconds second budget"
            }
            Assert-Condition (((Get-Item -LiteralPath $stdoutPath).Length + (Get-Item -LiteralPath $stderrPath).Length) -le 4MB) "$Label exceeded its output budget"
            Start-Sleep -Milliseconds 20
        }
        $process.CloseOutputHandles()
        $exitCode = $process.ExitCode
        Assert-Condition (((Get-Item -LiteralPath $stdoutPath).Length + (Get-Item -LiteralPath $stderrPath).Length) -le 4MB) "$Label exceeded its output budget"
        $outText = Read-ProcessCapture $stdoutPath 4MB
        $errText = Read-ProcessCapture $stderrPath 4MB
        if ($clock.Elapsed.TotalSeconds -ge $TimeoutSeconds) {
            throw "$Label exceeded its $TimeoutSeconds second budget"
        }
        $clock.Stop()
        Write-Host ("{0}: exit {1}, {2:F3}s" -f $Label, $exitCode, $clock.Elapsed.TotalSeconds)
        if ($exitCode -ne $ExpectedExit) {
            $diagnostic = $outText + "`n" + $errText
            if ($diagnostic.Length -gt 12000) { $diagnostic = $diagnostic.Substring($diagnostic.Length - 12000) }
            throw "$Label exited $exitCode; expected $ExpectedExit`n$diagnostic"
        }
        [pscustomobject]@{ ExitCode=$exitCode; Stdout=$outText; Stderr=$errText }
    } catch {
        $failed = $true
        if ($KeepCaptures) {
            $diagnostics = @(foreach ($capture in @($stdoutPath,$stderrPath)) {
                if (Test-Path -LiteralPath $capture -PathType Leaf) {
                    try { [IO.Path]::GetFileName($capture) + ":`n" + (Read-ProcessCapture $capture 6000 -Tail) }
                    catch { 'Capture unavailable: ' + $_.Exception.Message }
                }
            })
            throw [InvalidOperationException]::new(($_.Exception.Message + "`n" + ($diagnostics -join "`n")), $_.Exception)
        }
        throw
    } finally {
        if ($null -ne $process) {
            try {
                if (-not ($process.MainExited -and $process.ActiveProcesses -eq 0)) {
                    $process.Terminate()
                    $cleanup = [Diagnostics.Stopwatch]::StartNew()
                    while (-not ($process.MainExited -and $process.ActiveProcesses -eq 0) -and $cleanup.Elapsed.TotalSeconds -lt 5) {
                        Start-Sleep -Milliseconds 20
                    }
                    Assert-Condition ($process.MainExited -and $process.ActiveProcesses -eq 0) "$Label owned process tree did not stop within its teardown budget"
                }
                $process.CloseOutputHandles()
            } catch {
                if (-not $failed) { throw }
                Write-Warning ("Unable to verify teardown for '{0}'. {1}" -f $Label,$_.Exception.Message)
            } finally { $process.Dispose() }
        }
        if (-not $KeepCaptures) {
            foreach ($capture in @($stdoutPath,$stderrPath)) {
                if (Test-Path -LiteralPath $capture) {
                    try { Remove-Item -LiteralPath $capture -ErrorAction Stop }
                    catch {
                        if (-not $failed) { throw }
                        Write-Warning ("Preserved process capture '{0}'. {1}" -f $capture,$_.Exception.Message)
                    }
                }
            }
        }
    }
}

function Assert-NoExportStaging([string]$Directory) {
    # Export staging uses directories; matching only files would miss a leak.
    $staging = @(Get-ChildItem -LiteralPath $Directory -Recurse -Force -Filter '.ct-export-*')
    Assert-Condition ($staging.Count -eq 0) 'Export left staging files or directories behind'
}

function Expand-CheckedZip([string]$Archive, [string]$Destination) {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::OpenRead($Archive)
    try {
        Assert-Condition ($zip.Entries.Count -gt 0 -and $zip.Entries.Count -le 512) 'ZIP entry count outside the acceptance budget'
        $names = New-Object 'Collections.Generic.HashSet[string]' ([StringComparer]::OrdinalIgnoreCase)
        $rootPrefix = [IO.Path]::GetFullPath($Destination).TrimEnd('\') + '\'
        $total = [long]0
        # Validate all names before extracting anything. Do not follow ZIP links.
        foreach ($entry in $zip.Entries) {
            $name = $entry.FullName.Replace('\', '/')
            $parts = $name.TrimEnd('/').Split('/')
            Assert-Condition (-not [IO.Path]::IsPathRooted($name) -and $name -notmatch ':') "Rooted ZIP member: $name"
            foreach ($part in $parts) {
                Assert-Condition ($part -ne '' -and $part -ne '.' -and $part -ne '..' -and $part -notmatch '[<>:"|?*\x00-\x1f]' -and $part -notmatch '[ .]$') "Unsafe ZIP member: $name"
                Assert-Condition ($part -notmatch '^(?i:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9]|CONIN\$|CONOUT\$)(?:\.|$)') "Reserved Windows ZIP member: $name"
            }
            Assert-Condition ($names.Add($name.TrimEnd('/'))) "Duplicate ZIP member: $name"
            $kind = ($entry.ExternalAttributes -shr 16) -band 0xF000
            Assert-Condition ($kind -ne 0xA000 -and ($entry.ExternalAttributes -band 0x400) -eq 0) "Linked ZIP member: $name"
            Assert-Condition ($entry.Length -ge 0 -and $entry.Length -le 512MB) "ZIP member too large: $name"
            $total += $entry.Length
            Assert-Condition ($total -le 2GB) 'ZIP expanded size exceeds 2 GiB'
            $target = [IO.Path]::GetFullPath((Join-Path $Destination $name))
            Assert-Condition ($target.StartsWith($rootPrefix, [StringComparison]::OrdinalIgnoreCase)) "ZIP member escapes its owned directory: $name"
        }
        foreach ($entry in $zip.Entries) {
            $target = [IO.Path]::GetFullPath((Join-Path $Destination $entry.FullName.Replace('\', '/')))
            if ($entry.FullName.EndsWith('/') -or $entry.FullName.EndsWith('\')) {
                [void][IO.Directory]::CreateDirectory($target)
                continue
            }
            [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))
            $entryStream = $entry.Open()
            try {
                $entryOutput = [IO.File]::Open($target, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write)
                try {
                    $buffer = New-Object byte[] 65536
                    $written = [long]0
                    while (($count = $entryStream.Read($buffer, 0, $buffer.Length)) -gt 0) {
                        $written += $count
                        Assert-Condition ($written -le $entry.Length) 'ZIP expansion exceeded its declared bound'
                        $entryOutput.Write($buffer, 0, $count)
                    }
                    Assert-Condition ($written -eq $entry.Length) 'Truncated ZIP member'
                } finally { $entryOutput.Dispose() }
            } finally { $entryStream.Dispose() }
        }
    } finally { $zip.Dispose() }
}

function New-GeneratedProject([string]$Directory) {
    $picture = Join-Path $Directory 'Bild 世界.bmp'
    $sound = Join-Path $Directory 'Ton русский.wav'
    $project = Join-Path $Directory 'Projekt été.ctproj'
    $width = 64; $height = 48; $frames = 24000; $duration = [long]352800000
    $memory = New-Object IO.MemoryStream
    $writer = New-Object IO.BinaryWriter $memory
    try {
        $writer.Write([byte[]](66,77)); $writer.Write([int](54 + $width * $height * 3))
        $writer.Write([int]0); $writer.Write([int]54); $writer.Write([int]40)
        $writer.Write([int]$width); $writer.Write([int]$height)
        $writer.Write([int16]1); $writer.Write([int16]24)
        $writer.Write([int]0); $writer.Write([int]($width * $height * 3))
        foreach ($unused in 1..4) { $writer.Write([int]0) }
        # BMP rows are bottom-up: blue below, red above. No font or image library.
        for ($y=0; $y -lt $height; $y++) {
            for ($x=0; $x -lt $width; $x++) {
                if ($y -lt 24) { $writer.Write([byte[]](220,20,20)) }
                else { $writer.Write([byte[]](20,20,220)) }
            }
        }
        Write-NewBytes $picture $memory.ToArray()
    } finally { $writer.Dispose(); $memory.Dispose() }
    $memory = New-Object IO.MemoryStream
    $writer = New-Object IO.BinaryWriter $memory
    try {
        $writer.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $writer.Write([int](36 + $frames * 4))
        $writer.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $writer.Write([int]16)
        $writer.Write([int16]1); $writer.Write([int16]2); $writer.Write([int]48000)
        $writer.Write([int]192000); $writer.Write([int16]4); $writer.Write([int16]16)
        $writer.Write([Text.Encoding]::ASCII.GetBytes('data')); $writer.Write([int]($frames * 4))
        for ($i=0; $i -lt $frames; $i++) {
            # A 1 kHz square wave with distinct opposite stereo channels. The
            # half-time phase flip is exact in PCM and the AAC path stays audible.
            $positive = ([int][Math]::Floor($i / 24.0) % 2) -eq 0
            if ($i -ge 12000) { $positive = -not $positive }
            if ($positive) { $writer.Write([int16]8192); $writer.Write([int16]-4096) }
            else { $writer.Write([int16]-8192); $writer.Write([int16]4096) }
        }
        Write-NewBytes $sound $memory.ToArray()
    } finally { $writer.Dispose(); $memory.Dispose() }
    $pictureInfo = @{ duration=0; container='bmp_pipe'; video=@(@{index=0; width=64; height=48; frame_rate=$null; codec='bmp'; pixel_format='bgr24'; rotation=0; bit_rate=$null; title=$null}); audio=@(); file_size=(Get-Item -LiteralPath $picture).Length; is_still_image=$true }
    $soundInfo = @{ duration=$duration; container='wav'; video=@(); audio=@(@{index=0; sample_rate=48000; channels=2; codec='pcm_s16le'; bit_rate=1536000; title=$null}); file_size=(Get-Item -LiteralPath $sound).Length; is_still_image=$false }
    $data = @{version=1; settings=@{canvas=@(64,48); frame_rate=@{num=30;den=1}; sample_rate=48000; background=@(0,0,0,255)}; media=@(
        @{id=1; path=[IO.Path]::GetFileName($picture); name='Generated picture'; info=$pictureInfo},
        @{id=2; path=[IO.Path]::GetFileName($sound); name='Generated PCM'; info=$soundInfo}
    ); timeline=@{tracks=@(
        @{id=1; clips=@(@{id=3;start=0;duration=$duration;source=@{Media=@{media=1;video_stream=0;audio_stream=$null}};source_in=0;source_len=$null})},
        @{id=2; clips=@(@{id=4;start=0;duration=$duration;source=@{Media=@{media=2;video_stream=$null;audio_stream=0}};source_in=0;source_len=$duration})}
    )}}
    Write-NewBytes $project ([Text.UTF8Encoding]::new($false).GetBytes(($data | ConvertTo-Json -Depth 16)))
    [pscustomobject]@{Project=$project; Picture=$picture; Sound=$sound}
}

function Remove-OwnedDirectory([string]$Directory, [string]$Parent) {
    $full = [IO.Path]::GetFullPath($Directory).TrimEnd('\')
    $prefix = [IO.Path]::GetFullPath($Parent).TrimEnd('\') + '\'
    Assert-Condition ($full.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) 'Cleanup path escaped its explicit parent'
    Assert-Condition ([IO.Path]::GetFileName($full).StartsWith('ct-portable-')) 'Cleanup target is not this test directory'
    # Reject reparse points before traversing or recursively deleting any member.
    $pending = New-Object 'Collections.Generic.Stack[string]'
    $pending.Push($full)
    while ($pending.Count -gt 0) {
        $item = $pending.Pop()
        $attributes = [IO.File]::GetAttributes($item)
        Assert-Condition (($attributes -band [IO.FileAttributes]::ReparsePoint) -eq 0) "Cleanup refuses a reparse point: $item"
        if (($attributes -band [IO.FileAttributes]::Directory) -ne 0) {
            foreach ($child in [IO.Directory]::EnumerateFileSystemEntries($item)) { $pending.Push($child) }
        }
    }
    Remove-Item -LiteralPath $full -Recurse -Force
    Assert-Condition (-not (Test-Path -LiteralPath $full)) 'Owned acceptance files remain after cleanup'
}
