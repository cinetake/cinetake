# Real native version-producer controls against an unchanged packager copy.
# No Cargo build, actual FFmpeg, capture device, user media or existing package is used.
# Run this script from Windows PowerShell 5.1 and PowerShell 7 independently.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repository = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
. (Join-Path $repository 'tools/package_helpers.ps1')
. (Join-Path $PSScriptRoot 'package_speech/fixture.ps1')
. (Join-Path $repository 'tools/portable_acceptance/helpers.ps1')
$target = [IO.Path]::GetFullPath((Join-Path $repository 'target'))
$owned = Join-Path $target ('package-version-' + [guid]::NewGuid().ToString('N'))
$ownsFixture = $false
$failures = New-Object 'System.Collections.Generic.List[string]'
$windows = [Environment]::GetFolderPath('Windows')
$compiler = Join-Path $windows 'Microsoft.NET/Framework64/v4.0.30319/csc.exe'
$shell = if ($PSVersionTable.PSEdition -eq 'Core') {
    Join-Path $PSHOME 'pwsh.exe'
} else {
    Join-Path $PSHOME 'powershell.exe'
}
$name = 'Cinetake-0.0.0-version-probe-windows-x64'
$header = 'ffmpeg version package-version-fixture'
$sentinel = [Text.Encoding]::UTF8.GetBytes('An earlier private package must survive metadata failures.')

function Assert-Case([bool]$Condition, [string]$Message) {
    if (-not $Condition) { throw $Message }
}

try {
    Assert-Case (Test-Path -LiteralPath $compiler -PathType Leaf) 'The Windows .NET Framework C# compiler is required for this native fixture.'
    Assert-Case (Test-Path -LiteralPath $shell -PathType Leaf) 'The current PowerShell executable is missing.'
    [IO.Directory]::CreateDirectory($target) | Out-Null
    Assert-PackageChild $target $owned
    New-Item -ItemType Directory -Path $owned -ErrorAction Stop | Out-Null
    $ownsFixture = $true
    $compileRoot = Join-Path $owned 'compiler'
    [IO.Directory]::CreateDirectory($compileRoot) | Out-Null
    $fixtureExe = Join-Path $compileRoot 'ffmpeg.exe'
    $fixtureSource = Join-Path $PSScriptRoot 'package_version/ffmpeg_fixture.cs'
    $null = Invoke-CheckedProcess -Executable $compiler -Arguments @('/noconfig', '/nologo', '/target:exe', '/platform:anycpu', ('/out:' + $fixtureExe), $fixtureSource) -WorkingDirectory $compileRoot -StateDirectory $compileRoot -Label 'compile private version producer' -TimeoutSeconds 20

    foreach ($mode in @('success', 'late-error', 'no-output')) {
        $case = Join-Path $owned $mode
        [IO.Directory]::CreateDirectory($case) | Out-Null
        foreach ($relative in @('tools', 'sdk/bin', 'target/package-windows-x64/x86_64-pc-windows-msvc/release', ('dist/' + $name), 'process-state')) {
            [IO.Directory]::CreateDirectory((Join-Path $case $relative)) | Out-Null
        }
        foreach ($scriptName in @('package.ps1', 'package_helpers.ps1')) {
            $original = Join-Path $repository ('tools/' + $scriptName)
            $copy = Join-Path $case ('tools/' + $scriptName)
            Copy-Item -LiteralPath $original -Destination $copy
            Assert-Case ((Get-FileHash -LiteralPath $original).Hash -eq (Get-FileHash -LiteralPath $copy).Hash) 'The production packaging scripts must be copied unchanged.'
        }
        $null = Initialize-PackageSpeechFixture $case $repository
        Copy-Item -LiteralPath (Join-Path $repository 'docs/local-automation.md') -Destination (Join-Path $case 'docs/local-automation.md')
        Copy-Item -LiteralPath (Join-Path $repository 'docs/source-transcripts.md') -Destination (Join-Path $case 'docs/source-transcripts.md')
        Copy-Item -LiteralPath (Join-Path $repository 'docs/caption-typewriter.md') -Destination (Join-Path $case 'docs/caption-typewriter.md')
        Copy-Item -LiteralPath (Join-Path $repository 'docs/composition-quiet-review.md') -Destination (Join-Path $case 'docs/composition-quiet-review.md')
        Copy-Item -LiteralPath (Join-Path $repository 'docs/quick-start.md') -Destination (Join-Path $case 'docs/quick-start.md')
        [IO.Directory]::CreateDirectory((Join-Path $case 'samples/getting-started')) | Out-Null
        foreach ($file in @('getting-started.ctproj', 'screen.mp4', 'music.m4a')) {
            Copy-Item -LiteralPath (Join-Path $repository "samples/getting-started/$file") -Destination (Join-Path $case "samples/getting-started/$file")
        }
        Copy-Item -LiteralPath $fixtureExe -Destination (Join-Path $case 'sdk/bin/ffmpeg.exe')
        [IO.File]::WriteAllText((Join-Path $case 'sdk/bin/mode.txt'), $mode)
        [IO.File]::WriteAllText((Join-Path $case 'sdk/bin/fixture.dll'), 'private generated runtime placeholder')
        foreach ($relative in @('LICENSE', 'NOTICE', 'README.md', 'sdk/LICENSE.txt')) {
            [IO.File]::WriteAllText((Join-Path $case $relative), 'private generated package document')
        }
        foreach ($binary in @('cinetake.exe', 'cinetake-cli.exe')) {
            [IO.File]::WriteAllText((Join-Path $case ('target/package-windows-x64/x86_64-pc-windows-msvc/release/' + $binary)), 'private current artifact ' + $binary)
        }
        $folder = Join-Path $case ('dist/' + $name)
        $zip = $folder + '.zip'
        $oldFile = Join-Path $folder 'keep.txt'
        [IO.File]::WriteAllBytes($oldFile, $sentinel)
        [IO.File]::WriteAllBytes($zip, $sentinel)
        $oldHash = (Get-FileHash -LiteralPath $oldFile).Hash
        try {
            $scenario = Join-Path $PSScriptRoot 'package_version/scenario.ps1'
            $null = Invoke-CheckedProcess -Executable $shell -Arguments @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $scenario, '-Fixture', $case) -WorkingDirectory $case -StateDirectory (Join-Path $case 'process-state') -Label ('private packager ' + $mode) -TimeoutSeconds 20
            $result = Get-Content -LiteralPath (Join-Path $case 'result.json') -Raw | ConvertFrom-Json
            Write-Host ($mode + ': ' + ($result | ConvertTo-Json -Depth 4 -Compress))
            Assert-Case ($result.BuildCalls -eq 1) 'The mocked current build was not reached exactly once.'
            $expectedFeed = if ($mode -eq 'no-output') { $null } else { 'https://release.example.com/cinetake/windows.json' }
            Assert-Case ($result.BuildVersion -eq '0.0.0-version-probe' -and $result.BuildFeed -eq $expectedFeed) 'Cargo did not receive the selected package version and feed.'
            Assert-Case ($result.RestoredVersion -eq 'fixture-original-version' -and $result.RestoredFeed -eq 'fixture-original-feed') 'Packaging did not restore the caller update environment.'
            $targetIndex = [Array]::IndexOf([object[]]$result.BuildArguments, '--target')
            $dirIndex = [Array]::IndexOf([object[]]$result.BuildArguments, '--target-dir')
            Assert-Case ($targetIndex -ge 0 -and $result.BuildArguments[$targetIndex + 1] -eq 'x86_64-pc-windows-msvc') 'The package did not select the explicit Windows x64 target.'
            Assert-Case ($dirIndex -ge 0 -and $result.BuildArguments[$dirIndex + 1] -eq (Join-Path $case 'target/package-windows-x64')) 'The package did not select its owned current artifact directory.'
            Assert-Case ([IO.File]::ReadAllText((Join-Path $case 'sdk/bin/started.txt')) -eq ($mode + ':-hide_banner|-version')) 'The real fixture executable did not receive the exact version arguments.'
            Assert-Case ($result.RestoredFfmpeg -eq (Join-Path $case 'sdk') -and $result.RestoredRustflags -eq 'fixture-original-rustflags' -and $result.RestoredEncodedFlags -eq 'fixture-original-encoded-flags') 'Packaging did not restore its caller environment.'
            Assert-Case (@(Get-ChildItem -LiteralPath (Join-Path $case 'dist') -Filter '.package-*' -Force).Count -eq 0) 'Metadata processing leaked an owned staging directory.'
            if (-not $result.Success) {
                Assert-Case ((Get-FileHash -LiteralPath $oldFile).Hash -eq $oldHash -and (Get-FileHash -LiteralPath $zip).Hash -eq $oldHash) 'Metadata failure replaced an earlier private package.'
            }

            if ($mode -eq 'success') {
                Assert-Case ($result.MarkerAtReturn -and $result.MarkerTextAtReturn -eq 'success:0') 'Packager returned before the native producer completed its full output.'
                Assert-Case ($result.Success -and $result.NativeExitAtReturn -eq 0) ('A valid complete version producer was rejected: ' + $result.Failure)
                Assert-Case (-not (Test-Path -LiteralPath $oldFile)) 'Success did not replace the old private package.'
                $sourceText = [IO.File]::ReadAllText((Join-Path $folder 'FFmpeg-SOURCE.txt'))
                Assert-Case ($sourceText.Contains($header) -and -not $sourceText.Contains('fixture-tail-')) 'Package source notice must contain the first version line without the tail.'
                Add-Type -AssemblyName System.IO.Compression.FileSystem
                $archive = [IO.Compression.ZipFile]::OpenRead($zip)
                try {
                    $entries = @($archive.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq ($name + '/FFmpeg-SOURCE.txt') })
                    Assert-Case ($entries.Count -eq 1) 'The archive must contain exactly one source notice.'
                    $reader = New-Object IO.StreamReader($entries[0].Open())
                    try { $archivedText = $reader.ReadToEnd() } finally { $reader.Dispose() }
                    Assert-Case ($archivedText -eq $sourceText) 'Published source notice differs between folder and archive.'
                    foreach ($asset in @('ct-speech.exe', 'SpeechHelper-SOURCE.txt', 'OpenScreen-LICENSE.txt', 'whisper-LICENSE.txt', 'docs/caption-generation-setup.md', 'docs/local-automation.md', 'docs/source-transcripts.md', 'docs/caption-typewriter.md', 'docs/composition-quiet-review.md')) {
                        $assetEntries = @($archive.Entries | Where-Object { $_.FullName.Replace('\', '/') -eq ($name + '/' + $asset) })
                        Assert-Case ($assetEntries.Count -eq 1) ('Missing or duplicate portable payload: ' + $asset)
                        $memory = New-Object IO.MemoryStream
                        $entryStream = $assetEntries[0].Open()
                        try { $entryStream.CopyTo($memory); $archivedBytes = $memory.ToArray() }
                        finally { $entryStream.Dispose(); $memory.Dispose() }
                        $folderBytes = [IO.File]::ReadAllBytes((Join-Path $folder $asset))
                        Assert-Case (([Convert]::ToBase64String($archivedBytes)) -ceq ([Convert]::ToBase64String($folderBytes))) ('Portable archive/folder mismatch: ' + $asset)
                    }
                    Assert-Case ((Get-FileHash -LiteralPath (Join-Path $folder 'ct-speech.exe')).Hash -eq (Get-FileHash -LiteralPath (Join-Path $case 'owned-generated-speech.exe')).Hash) 'Packaged helper differs from admitted bytes.'
                    Assert-Case ((Get-FileHash -LiteralPath (Join-Path $folder 'docs/local-automation.md')).Hash -eq (Get-FileHash -LiteralPath (Join-Path $case 'docs/local-automation.md')).Hash) 'Packaged automation guide differs from source.'
                    foreach ($relative in @(@('docs/quick-start.md', 'docs/quick-start.md'), @('sample/getting-started.ctproj', 'samples/getting-started/getting-started.ctproj'), @('sample/screen.mp4', 'samples/getting-started/screen.mp4'), @('sample/music.m4a', 'samples/getting-started/music.m4a'))) {
                        Assert-Case ((Get-FileHash -LiteralPath (Join-Path $folder $relative[0])).Hash -eq (Get-FileHash -LiteralPath (Join-Path $case $relative[1])).Hash) "Packaged $($relative[0]) differs from source."
                    }
                    Assert-Case ((Get-FileHash -LiteralPath (Join-Path $folder 'docs/source-transcripts.md')).Hash -eq (Get-FileHash -LiteralPath (Join-Path $case 'docs/source-transcripts.md')).Hash) 'Packaged transcript guide differs from source.'
                    Assert-Case ((Get-FileHash -LiteralPath (Join-Path $folder 'docs/caption-typewriter.md')).Hash -eq (Get-FileHash -LiteralPath (Join-Path $case 'docs/caption-typewriter.md')).Hash) 'Packaged Typewriter guide differs from source.'
                    Assert-Case ((Get-FileHash -LiteralPath (Join-Path $folder 'docs/composition-quiet-review.md')).Hash -eq (Get-FileHash -LiteralPath (Join-Path $case 'docs/composition-quiet-review.md')).Hash) 'Packaged composition quiet-review guide differs from source.'
                } finally { $archive.Dispose() }
            } else {
                $expectedExit = if ($mode -eq 'late-error') { 7 } else { 0 }
                Assert-Case ($result.MarkerAtReturn -and $result.MarkerTextAtReturn -eq ($mode + ':' + $expectedExit)) 'Packager did not observe the native producer finishing before metadata validation.'
                Assert-Case ($result.NativeExitAtReturn -eq $expectedExit) 'Native exit status was lost or replaced by premature pipeline termination.'
                Assert-Case (-not $result.Success -and $result.Failure -eq 'Could not identify the packaged FFmpeg build.') 'Invalid or failed version output must fail metadata validation.'
            }
            Write-Host ('PASS: ' + $mode + ' version-producer control.')
        } catch {
            $failures.Add($mode + ': ' + $_.Exception.Message)
        }
    }
    if ($failures.Count -gt 0) { throw ($failures -join [Environment]::NewLine) }
} finally {
    # The existing package helper checks ancestors and refuses redirected entries.
    if ($ownsFixture) {
        if ([IO.Path]::GetFileName($owned) -notmatch '^package-version-[0-9a-f]{32}$') {
            throw 'Refusing cleanup outside the unique version-probe fixture.'
        }
        Remove-PackageTree $target $owned
        Assert-Case (-not (Test-Path -LiteralPath $owned)) 'The owned version-probe fixture remained after cleanup.'
    }
}
Write-Host 'PASS: native version completion, late failure, empty output, publication and owned cleanup.'
