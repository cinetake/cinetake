# Portable Windows ZIP acceptance

This tool consumes an existing local package ZIP. It does not build or package
the application, publish files, open the GUI, capture the desktop, access recording
devices, or play sound. All media and projects are generated inside one fresh
private directory and removed after the run. Retain the console output as evidence.

Run from the repository root, selecting the package and independent validators:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/portable_acceptance/accept-portable.ps1 -ArchivePath "D:/local/Cinetake-package.zip" -FfmpegPath "D:/validators/ffmpeg.exe" -FfprobePath "D:/validators/ffprobe.exe"
```

PowerShell 7 is also supported: replace `powershell` with `pwsh`. The example paths
are placeholders, not download instructions. `-WorkParent` selects the parent of
the newly owned temporary tree; it defaults to the current temporary directory.
`-TimeoutSeconds` selects a 10–180 second invocation budget, default 90 seconds.
The selected archive and validators must be trusted local artifacts. The package
hash, executable hash, validator versions, host, exit codes and timings are printed.

## Checks

- Validates every ZIP name before extraction: no traversal, rooted paths, duplicate
  names, links, invalid Windows names or reparse entries. Limits are 512 members,
  512 MiB per member and 2 GiB total. Writes use CreateNew and check actual lengths.
- Checks AMD64 PE headers, both executables, all seven FFmpeg DLL families and
  license/source-note files. Runs packaged `--help`; the current CLI has no
  `inspect` command.
- Generates a 64×48 two-color BMP, 24,000 stereo PCM samples and a version-1 project
  with relative Unicode paths. No fixture needs an SDK or font.
- Exports a half-second H.264/AAC MP4 and a lossless PCM WAV. Caller-selected
  ffprobe/ffmpeg executables independently check codec, geometry, fifteen frames,
  duration, both color regions in every frame, every PCM sample and non-silent AAC
  channels with bounded codec padding. Validator paths never enter the packaged
  CLI environment.
- Checks refusal to overwrite an existing output, source media or project (exit
  code 2 and unchanged SHA256), no export staging files **or directories**, and an
  unchanged input ZIP.
- Removes only the newly owned tree after absolute containment and reparse checks.
  Cleanup failure fails the run. No generated or decoded media is retained.

## Process ownership and limits

The Windows-only C# helper creates each process suspended with explicit standard
handles and environment, assigns a fresh kill-on-close Job Object, then resumes it.
The process handle is retained from creation. The same deadline covers the parent,
all descendants and output reads. Private file captures avoid an indefinite pipe
drain after parent exit. A failure terminates the owned job and allows at most five
additional seconds to confirm teardown. No unrelated process ID is terminated.
Output reads are limited to 4 MiB; sizes are polled during execution, so this is
not a hard limit on instantaneous write bursts. No retry is performed.

The packaged CLI receives only Windows directories on PATH, no inherited FFmpeg
or Cargo settings, and private profile/AppData/temp environment variables. The
parent environment is untouched. Environment variables do not override every
Windows KnownFolder API and are not a sandbox. The selected current CLI help/export
paths do not load GUI user settings. Windows system, driver and runtime components
remain available, so this is not a clean-VM dependency inventory.

These checks do not establish GUI/DPI behavior, every encoder/container, installer
or signing behavior, native Linux/macOS support, physical recording, or perceptual
AAC quality. MP4 export exercises the headless GPU renderer; a native GPU failure
remains a failure. Packaging safety/publication tests and native packaged GUI UI
Automation are separate evidence.

## Synthetic helper controls

These commands run only small owned PowerShell children; no package or media
validator is executed:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/portable_acceptance/helper-controls.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File tools/portable_acceptance/timeout-control.ps1
pwsh -NoProfile -File tools/portable_acceptance/helper-controls.ps1
pwsh -NoProfile -File tools/portable_acceptance/timeout-control.ps1
```

The first checks file/directory staging detection, short-process exit code 7,
stdout/stderr, exact space/quote/backslash/Unicode argument forwarding and the
sanitized child PATH. Its child is explicitly Windows PowerShell under either
host because pwsh prepends its own runtime directory after startup.

The second reproduces an exited parent whose descendant retains its output
handles. An independent outer owned job enforces a twelve-second watchdog and
five-second teardown limit even if the tested four-second helper deadline fails.
It verifies that the parent exited while the descendant remained owned. A passing
run requires the inner helper to time out and close the tree without outer
intervention. The historical pipe implementation failed this control; its central
red log is `target/phase11-package-timeout-red-confirmed.log`.


## Optional stereo level-bars acceptance (schema 11)

Add `-AudioLevelBars` when testing a package that includes stereo level-bars
annotations. The normal legacy acceptance remains unchanged without that switch.
This adds a generated two-second 48-kHz PCM WAV with distinct stereo peaks that
swap after one second and a relative-path schema-11 project. The packaged CLI
exports H.264 with `--audio none`. Independent ffprobe must find sixty 160x120
frames and no audio stream. Independent FFmpeg picture decode verifies no bars
before the first complete analysis bucket and opposite bar-height ordering at
0.2 and 1.2 seconds. Decoded green pixel counts are printed as evidence.

All new files use CreateNew under the same owned temporary tree; raw RGBA reads
are exactly bounded to sixty small frames. Existing process ownership, deadlines,
isolated environment and absolute/reparse cleanup checks apply. The extension
also verifies unchanged source/project hashes and refusal to overwrite its
generated source, project and output. It neither changes an existing package nor
touches user destinations. It does not prove GUI/frame-export behavior, every
audio effect, exact pixel parity across codecs or recording quality.

## Optional stereo waveform acceptance (schema 12)

Add `-AudioWaveform` for a package containing waveform annotations; it can be
combined with `-AudioLevelBars`. A generated stereo PCM source contains opposite
one-sided DC signals of magnitude 0.5, with signs exchanged after one second.
The schema-12 project exports silent H.264. Independent decoded pictures must
show two zero traces initially, opposite signed traces at 0.2 seconds and their
reversal at 1.2 seconds. Checks at the older end of the window distinguish padding
before origin from retained history. Mirrored absolute peaks cannot pass these
checks. Thin-trace color thresholds allow H.264 chroma/antialiasing differences;
this is a geometric oracle rather than an exact codec pixel comparison.

Only sixty 240x140 frames are read after an exact byte-count check. The same
ownership, timeout, no-overwrite, source/project hash and cleanup rules apply.
This does not establish actual microphone quality, native GUI behavior or every
effect. Engine tests separately exercise canonical history and GIF/frame exports.

## Optional caption fade acceptance (schema 13)

Add `-CaptionFade` for a package containing the caption fade preset, shared
renderer and static-subtitle explanation. The fixture uses no source media: a
generated black color clip and one styled caption with a 200-ms entry/exit run
for two seconds. The packaged CLI exports silent H.264 with burned captions,
MP4 mov_text and MKV ASS. Independent validators check forty 200x120 pictures,
subtitle codec/text/timing, rising/plateau/falling caption image energy and black
soft-subtitle video. Soft/ASS exports must each emit exactly one shared English
explanation; burn-in emits none. Lossy pixel margins test temporal routing, not
exact alpha or font rasterization. The decoded RGBA read is bounded to 3.84 MB
per export after an exact byte-count check.

The existing owned-process, timeout, no-overwrite, project hash, staging and
cleanup rules apply. No PNG CLI, native window, user media, recording device or
external subtitle player is exercised. Engine/UI tests separately cover nested
clocks, frame output, overlap layout and Undo. A schema-12 package rejecting the
fixture is only a compatibility baseline, not a functional fade regression.

## Optional stereo spectrum acceptance (schema 14)

Add `-AudioSpectrum` for a package containing the stereo spectrum annotation.
It can be combined with the previous switches. A generated two-second 48-kHz
stereo PCM source changes distinct channel frequencies after one second, while
keeping their amplitudes constant. The schema-14 project exports silent H.264;
independent validators check sixty 360x240 frames, no audio stream, blank startup
before the first complete FFT, the two expected early frequency columns and their
later replacements. Off-band checks in both lanes reject duplicated mono spectra.
The pixel oracle tolerates codec edge differences and is not exact codec parity.

The decoded RGBA buffer is read only after its exact 20,736,000-byte length is
checked. The same generated-file ownership, protected destinations, source/project
hashes, process deadlines, isolated child environment and cleanup rules apply.
No microphone, webcam, user media, native GUI or audio playback is involved.
Engine/UI tests separately cover exact shared raster routing, GIF and PNG.


## Optional local-track visualizer acceptance (schema 15)

Add `-AudioTrackSources` for a package containing visible local-track source
selection. Two audio tracks share one generated two-second stereo PCM source,
with gains 0.5 and 0.25 and aligned clocks. Their binary sample magnitudes are
0.5/0.125 before one second and 0.125/0.5 afterward. Three separated level-bars
annotations observe Composition, track 1 and track 2. The silent H.264 export
must contain sixty 520x160 video frames and no audio stream.

Independent FFmpeg picture decoding checks blank startup and both stereo bar
heights at 0.2 and 1.2 seconds. Expected heights come directly from those known
sample magnitudes, track gains and the documented -60..0 dBFS scale, without
calling a production mixer or analysis helper. Every region/channel must match
within 2.5 pixels; explicit ordering checks reject reuse of Composition or the
other track. The exact 19,968,000-byte decoded buffer length is checked before
reading it. Codec edge tolerance is not exact renderer/codec pixel parity.

Separate generated Missing and Unbound projects must fail with exit code 1,
without output or staging. Source and all three project hashes must remain
unchanged. Existing CreateNew, owned-process/deadline, isolated child environment,
ZIP hash and cleanup checks apply unchanged. There is no recording, playback or
user media. This bounded check does not establish nested sources, waveform or
spectrum routing, GUI behavior, effects, every platform or source-limit handling;
engine and UI tests provide separate evidence. A historical package refusing the
valid schema-15 binding is a compatibility baseline, not proof of a particular
routing defect.
