# Builds a portable Windows package: dist/<name>/ and dist/<name>.zip
#
#   powershell -ExecutionPolicy Bypass -File tools/package.ps1 [-Version 0.1.0-alpha.1] [-UpdateFeedUrl <HTTPS URL>] -SpeechHelper <absolute verified ct-speech.exe>
#
# Optional Authenticode signing of cinetake.exe and cinetake-cli.exe (see package_signing.ps1):
#   -SignCertificateThumbprint <sha1> -SignTimestampUrl <RFC 3161 URL> [-SignToolPath <signtool.exe>]
#   -SignTestCertificate allows a self-signed certificate without timestamp for local checks only.
#
# Only complete staged packages replace an earlier version. Destination paths must
# be ordinary directories, without junctions or symlinks. A failed rollback keeps
# its staging directory and reports where to recover the original package.
# One invocation per checkout holds the dedicated build and publication lease.

param(
    [string]$Version = "0.1.0-alpha.1",
    [string]$SpeechHelper = "",
    [string]$SpeechTurboHelper = "",
    [string]$SpeechWordsHelper = "",
    [string]$SignCertificateThumbprint = "",
    [string]$SignTimestampUrl = "",
    [string]$SignToolPath = "",
    [switch]$SignTestCertificate,
    [string]$UpdateFeedUrl = ""
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'package_helpers.ps1')
. (Join-Path $PSScriptRoot 'package_speech.ps1')
Assert-PackageVersion $Version
if ($UpdateFeedUrl -ne '' -and (
    $UpdateFeedUrl.Length -gt 2048 -or
    $UpdateFeedUrl -cnotmatch '\Ahttps://(?:[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?\.)+[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?/[!-~]*\z' -or
    $UpdateFeedUrl.Contains('\') -or $UpdateFeedUrl.Contains('#')
)) {
    throw 'UpdateFeedUrl must be an absolute HTTPS URL with a host and a path.'
}
$root = [IO.Path]::GetFullPath((Split-Path -Parent $PSScriptRoot))
$name = "Cinetake-$Version-windows-x64"
$dist = Join-Path $root 'dist'
Assert-PackageDestination $dist $name
$build = Join-Path $root 'target/package-windows-x64'
Assert-PackageChild $root $build
$originalLocation = Get-Location
$originalFfmpeg = $env:FFMPEG_DIR
$originalRustflags = $env:RUSTFLAGS
$originalEncodedFlags = $env:CARGO_ENCODED_RUSTFLAGS
$originalPackageVersion = $env:CINETAKE_PACKAGE_VERSION
$originalUpdateFeedUrl = $env:CINETAKE_UPDATE_FEED_URL
$stage = $null
$speech = $null
$turbo = $null
$words = $null
$lease = $null
$signing = $null

try {
    Set-Location -LiteralPath $root
    if (-not [string]::IsNullOrWhiteSpace($SignCertificateThumbprint)) {
        . (Join-Path $PSScriptRoot 'package_signing.ps1')
        $signing = Open-PackageSigning -Thumbprint $SignCertificateThumbprint -TimestampUrl $SignTimestampUrl -SignToolPath $SignToolPath -Description 'Cinetake' -TestCertificate:$SignTestCertificate
    } elseif ($SignTestCertificate -or -not [string]::IsNullOrWhiteSpace($SignTimestampUrl) -or -not [string]::IsNullOrWhiteSpace($SignToolPath)) {
        throw 'Signing options need -SignCertificateThumbprint.'
    }
    $speech = Open-PackageSpeech $root $SpeechHelper
    if (-not [string]::IsNullOrWhiteSpace($SpeechTurboHelper)) {
        . (Join-Path $PSScriptRoot 'package_turbo.ps1')
        $turbo = Open-PackageTurbo $root $SpeechTurboHelper
    }
    if (-not [string]::IsNullOrWhiteSpace($SpeechWordsHelper)) {
        . (Join-Path $PSScriptRoot 'package_words.ps1')
        $words = Open-PackageWords $root $SpeechWordsHelper
    }
    $sdk = if ($env:FFMPEG_DIR) { $env:FFMPEG_DIR } else {
        Join-Path $root '.deps/ffmpeg-n8.1-latest-win64-gpl-shared-8.1'
    }
    $ffmpeg = Get-Item -LiteralPath $sdk
    if (-not $ffmpeg.PSIsContainer) { throw 'FFmpeg SDK directory not found (see README)' }
    $lease = Open-PackageBuildLease $root $build
    Assert-PackageDestination $dist $name
    Assert-NoInterruptedPackagePublication $dist $name
    # The linker and packaged DLLs must use the same SDK.
    $env:FFMPEG_DIR = $ffmpeg.FullName
    # Static CRT. Build paths are remapped so that no local folder name (repository
    # or Cargo home) reaches the binaries; the encoded form keeps paths with spaces.
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $env:RUSTFLAGS = $null
    $env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static',
        "--remap-path-prefix=$root=/cinetake", "--remap-path-prefix=$cargoHome=/cargo") -join [string][char]0x1f
    $env:CINETAKE_PACKAGE_VERSION = $Version
    $env:CINETAKE_UPDATE_FEED_URL = if ($UpdateFeedUrl -ne '') { $UpdateFeedUrl } else { $null }
    # Explicit CLI paths override Cargo's environment/configuration defaults. Never
    # take an unrelated target/release executable left by an earlier developer build.
    cargo build --release -p ct-app --bins --target x86_64-pc-windows-msvc --target-dir $build
    if ($LASTEXITCODE -ne 0) { throw 'build failed' }
    $artifacts = Join-Path $build 'x86_64-pc-windows-msvc/release'
    $stage = New-PackageStage $dist $name
    foreach ($binary in @('cinetake.exe', 'cinetake-cli.exe')) {
        Copy-Item -LiteralPath (Join-Path $artifacts $binary) -Destination $stage.Folder
    }
    if ($null -ne $signing) {
        Invoke-PackageSigning $signing @(
            (Join-Path $stage.Folder 'cinetake.exe'),
            (Join-Path $stage.Folder 'cinetake-cli.exe'))
    }
    Copy-PackageSpeech $speech $stage.Folder
    if ($null -ne $turbo) { Copy-PackageTurbo $turbo $stage.Folder }
    if ($null -ne $words) { Copy-PackageWords $words $stage.Folder }
    Copy-Item -LiteralPath (Join-Path $root 'docs/local-automation.md') -Destination (Join-Path $stage.Folder 'docs/local-automation.md')
    Copy-Item -LiteralPath (Join-Path $root 'docs/source-transcripts.md') -Destination (Join-Path $stage.Folder 'docs/source-transcripts.md')
    Copy-Item -LiteralPath (Join-Path $root 'docs/caption-typewriter.md') -Destination (Join-Path $stage.Folder 'docs/caption-typewriter.md')
    Copy-Item -LiteralPath (Join-Path $root 'docs/composition-quiet-review.md') -Destination (Join-Path $stage.Folder 'docs/composition-quiet-review.md')
    Copy-Item -LiteralPath (Join-Path $root 'docs/quick-start.md') -Destination (Join-Path $stage.Folder 'docs/quick-start.md')
    $sample = Join-Path $stage.Folder 'sample'
    [IO.Directory]::CreateDirectory($sample) | Out-Null
    foreach ($file in @('getting-started.ctproj', 'screen.mp4', 'music.m4a')) {
        Copy-Item -LiteralPath (Join-Path $root "samples/getting-started/$file") -Destination (Join-Path $sample $file)
    }
    $dlls = @(Get-ChildItem -LiteralPath (Join-Path $ffmpeg.FullName 'bin') -Filter '*.dll' -File)
    if ($dlls.Count -eq 0) { throw 'The FFmpeg SDK has no runtime DLLs.' }
    foreach ($dll in $dlls) { Copy-Item -LiteralPath $dll.FullName -Destination $stage.Folder }
    Copy-Item -LiteralPath (Join-Path $root 'LICENSE') -Destination (Join-Path $stage.Folder 'LICENSE.txt')
    Copy-Item -LiteralPath (Join-Path $root 'NOTICE') -Destination (Join-Path $stage.Folder 'NOTICE.txt')
    Copy-Item -LiteralPath (Join-Path $root 'README.md') -Destination $stage.Folder
    Copy-Item -LiteralPath (Join-Path $ffmpeg.FullName 'LICENSE.txt') -Destination (Join-Path $stage.Folder 'FFmpeg-LICENSE.txt')
    # Drain the native process before validating its exit status; early pipeline
    # termination can kill the producer or hide a failure after the first line.
    $ffmpegVersion = (& (Join-Path $ffmpeg.FullName 'bin/ffmpeg.exe') -hide_banner -version | Select-Object -First 1 -Wait)
    if ($LASTEXITCODE -ne 0 -or -not $ffmpegVersion) { throw 'Could not identify the packaged FFmpeg build.' }
    @"
FFmpeg
======

This package includes FFmpeg libraries (avcodec, avformat, avutil, avfilter,
avdevice, swresample, swscale) as unmodified binaries from the BtbN FFmpeg builds:

  $ffmpegVersion
  Build:   $($ffmpeg.Name)
  Binaries and build scripts: https://github.com/BtbN/FFmpeg-Builds
  FFmpeg source code:         https://github.com/FFmpeg/FFmpeg (tag/commit in the version above)

These libraries are licensed under the GNU General Public License version 3
(see FFmpeg-LICENSE.txt). The complete corresponding source code is available at
the addresses above; on request, the Cinetake project will provide a copy of the
source code of the exact build for at least three years after distributing it.
"@ | Out-File -Encoding utf8 -LiteralPath (Join-Path $stage.Folder 'FFmpeg-SOURCE.txt')
    Assert-StagedPackageSpeech $speech $stage.Folder
    if ($null -ne $turbo) { Assert-StagedPackageTurbo $turbo $stage.Folder }
    if ($null -ne $words) { Assert-StagedPackageWords $words $stage.Folder }
    $zip = Publish-Package $dist $name $stage
    $size = [math]::Round((Get-Item -LiteralPath $zip).Length / 1MB, 1)
    Write-Host "Package: $zip ($size MB)"
} finally {
    try {
        if ($null -ne $speech) { $speech.Stream.Dispose() }
        if ($null -ne $turbo) { $turbo.Stream.Dispose() }
        if ($null -ne $words) { Close-PackageWords $words }
        Set-Location -LiteralPath $originalLocation.Path
        $env:FFMPEG_DIR = $originalFfmpeg
        $env:RUSTFLAGS = $originalRustflags
        $env:CARGO_ENCODED_RUSTFLAGS = $originalEncodedFlags
        $env:CINETAKE_PACKAGE_VERSION = $originalPackageVersion
        $env:CINETAKE_UPDATE_FEED_URL = $originalUpdateFeedUrl
        if ($null -ne $stage -and -not $stage.KeepForRecovery) {
            Remove-PackageTree $dist $stage.Root
        }
    } finally {
        if ($null -ne $lease) { $lease.Dispose() }
    }
}
