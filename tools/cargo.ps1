# Runs Cargo from the repository root with the optional Windows FFmpeg SDK config.
# Example: powershell -ExecutionPolicy Bypass -File tools/cargo.ps1 test --workspace
# Keep raw arguments: advanced parameter binding consumes Cargo's -p option.
# Invoke with PowerShell -File to also preserve Cargo's -- separator.
$cargoArgs = $args

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$previousSdk = $env:FFMPEG_DIR
$previousPath = $env:PATH
$exitCode = 1
Push-Location -LiteralPath $root
try {
    # Cargo's external subcommands (notably Clippy) do not inherit --config.
    # Export the same opt-in SDK default so their child Cargo can also find it.
    if (-not $env:FFMPEG_DIR) {
        $env:FFMPEG_DIR = Join-Path $root ".deps/ffmpeg-n8.1-latest-win64-gpl-shared-8.1"
    }
    $env:PATH = "$(Join-Path $env:FFMPEG_DIR 'bin');$env:PATH"
    & cargo --config (Join-Path $root ".cargo/windows.toml") @cargoArgs
    $exitCode = $LASTEXITCODE
} finally {
    $env:FFMPEG_DIR = $previousSdk
    $env:PATH = $previousPath
    Pop-Location
}
exit $exitCode
