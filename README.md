# Cinetake

Cinetake is a fast, lean, open-source **screen recorder and video editor** for
tutorials, product demos and training videos. Record your screen, camera,
microphone and system audio, cut on a multitrack timeline, add annotations, zooms
and cursor effects, and export to common video formats, HTML players and SCORM 1.2.

> **Pre-release for Windows 10/11 (x64).** Usable for real projects, but expect
> rough edges and keep backups of important projects.

- Native Rust application (egui + wgpu) with GPU-accelerated preview and export
- FFmpeg for decoding and encoding, including NVENC, AMF and Quick Sync hardware encoders
- Local caption generation with Whisper models, no cloud service
- User interface in 18 languages, including Arabic, Hebrew and Persian with a
  right-to-left layout, and Hindi
- No account, no telemetry, works offline

![Cinetake editor with media bin, preview, caption lane and multitrack timeline](docs/screenshots/editor.png)

| Annotations | Transitions | Export |
|---|---|---|
| ![Annotations panel](docs/screenshots/annotations.png) | ![Transitions panel](docs/screenshots/transitions.png) | ![Export dialog](docs/screenshots/export.png) |

## Download

Get the latest version from the [Releases](../../releases) page:

- `Cinetake-<version>-windows-x64-setup.exe`: installer for the current user, with
  Start menu entry, optional desktop shortcut and file associations
- `Cinetake-<version>-windows-x64.zip`: portable version, unpack and run `cinetake.exe`
- `SHA256SUMS.txt`: checksums of all release files

Check a download before running it, for example in PowerShell:

```powershell
Get-FileHash .\Cinetake-<version>-windows-x64-setup.exe -Algorithm SHA256
```

The value must match the line in `SHA256SUMS.txt`.

### Windows SmartScreen

The current releases are not code-signed yet. Windows may therefore show
"Windows protected your PC" when you start the installer. After checking the
checksum, choose **More info** and then **Run anyway**. Signed releases are
planned through the SignPath Foundation; see the [code signing policy](docs/code-signing-policy.md).

## Getting started

The [quick start](docs/quick-start.md) walks through a first recording, the edit
and the export, using the bundled sample project. Further guides:

- Recording: [guided takes](docs/guided-takes.md), [recording diagnostics](docs/recording-diagnostics.md),
  [live drawings](docs/live-drawings.md), [screenshot tutorials](docs/screenshot-tutorials.md)
- Editing: [project reuse](docs/project-reuse.md), [custom color effects](docs/custom-color-effects.md),
  [SVG artwork](docs/svg-artwork.md), [Lottie artwork](docs/lottie-artwork.md),
  [proxy files](docs/proxy-resolutions.md), [proxy batches](docs/proxy-batch.md),
  [audio spectrum](docs/spectrum-band-count.md)
- Captions and transcripts: [caption generation setup](docs/caption-generation-setup.md),
  [long sources](docs/long-caption-generation.md), [typewriter captions](docs/caption-typewriter.md),
  [source transcripts](docs/source-transcripts.md)
- Export: [CLI export ranges](docs/cli-export-ranges.md), [HTML training](docs/html-training.md),
  [SCORM 1.2](docs/scorm-export.md)
- Scene packages and shot lists: [scene recording packages](docs/scene-recording-package.md),
  [shot list guide](docs/shotlist-guide.md)
- Automation: [local automation API and MCP](docs/local-automation.md)

## Privacy

Cinetake does not transfer any information to other networked systems unless
specifically requested by the user. Network access happens only in two cases:

- the optional download of caption models from Hugging Face, started by you in
  the caption setup
- the update check: **Help → Check for Updates**, or once at startup if you turn
  on **Preferences → General → Automatically check for updates at startup**
  (off by default). It downloads a small version file from the release feed and
  sends no personal data: no version, system details, cookies or identifiers.
  Like any web request, it reveals your IP address to the feed's server.
  Builds without a configured feed never connect.

Links to other websites open in your browser only when you click them.

## Building from source (Windows)

Requirements:

- Rust stable (`rustup`) and the MSVC build tools (Visual Studio 2022,
  "Desktop development with C++")
- LLVM/Clang for the FFmpeg bindings: `winget install LLVM.LLVM`
- FFmpeg 8.1 shared SDK (GPL build) unpacked to `.deps/`, from
  <https://github.com/BtbN/FFmpeg-Builds/releases>

```powershell
powershell -ExecutionPolicy Bypass -File tools/cargo.ps1 run -p ct-app --release
```

The wrapper runs Cargo with `.cargo/windows.toml`, which selects the local FFmpeg
SDK; an existing `FFMPEG_DIR` takes precedence. The portable package and the
installer are built by `tools/package.ps1` and `tools/installer.ps1`; the release
workflow in `.github/workflows` shows the complete sequence.

The update check reads the feed URL passed to `tools/package.ps1 -UpdateFeedUrl`
(in the release workflow: the repository variable `CINETAKE_UPDATE_FEED_URL`).
Serve it over HTTPS as a direct HTTP 200 response (no redirect) of at most 8 KiB,
once the download page is live:

```json
{ "version": "1.0.1", "release_url": "https://example.org/cinetake/releases/1.0.1" }
```

`version` is a semantic version without a leading `v`; `release_url` is HTTPS
without port or credentials. Stable builds are only offered stable versions.

Tests and checks:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check licenses bans sources
```

macOS and Linux share the editor and rendering core but need their own capture
backends; they are not supported releases yet.

## Translations

Messages live in `crates/ct-i18n/locales/<language>/*.ftl`
([Fluent](https://projectfluent.org/) syntax); English is the reference. Most
translations other than English, German and Russian were produced with machine
assistance. Corrections by native speakers are welcome.

## License

Cinetake is free software under the [GNU General Public License v3.0 or later](LICENSE).
Third-party components and their licenses are listed in [NOTICE](NOTICE). Each
release also provides the corresponding source of the bundled third-party
binaries.

Video and audio formats such as H.264, HEVC and AAC may be covered by patents in
some countries. Cinetake ships FFmpeg as-is; you are responsible for any licensing
required where you live.

Cinetake is an independent project. It is not affiliated with or endorsed by the
makers of any commercial screen recording or video editing software.
