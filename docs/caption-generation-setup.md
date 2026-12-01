# Local caption generation

Local generation accepts one selected unlocked ordinary audio or video clip with
a bound mono or stereo audio stream. Choose an explicit session profile:

- **Small Q8** is the default and retains at most 60 seconds of selected source
  audio from a complete source of at most ten minutes.
- **Large v3 Turbo Q8** accepts a selected source portion and complete source of
  at most ten minutes. It needs its matching existing model and the separate
  adjacent `ct-speech-turbo.exe` helper. It has no automatic model download.
- **Turbo · estimated word positions (20 s)** uses the same selected Turbo Q8
  and Silero files, with separate adjacent `ct-speech-words.exe`. It retains at
  most20seconds of source audio and stores estimated original-word navigation
  moments when saved as a source transcript. It does not supply word ends or cuts.

Limits apply before playback speed: a 30-second clip at 2x speed requests
60 seconds of source audio. All profiles validate the complete original source
through EOF before recognition. Longer sources or spans remain outside this flow.

The window identifies the source and its global file stream index. Ordinary
imports keep their first audio stream until you explicitly choose another in
**Audio stream**, available in Properties and Generate captions. Each option
shows the global file index, channels and sample rate, with a source title when
available. The choice updates the clip for playback, export and future
recognition with one Undo, preserving existing captions. Choosing the current
stream makes no edit. Changing it revokes any held recognition/review; Undo does
not revive the old result.

The stream choice itself has no recognition-duration limit. Generation reads
the selected original stream once from its beginning through validated EOF,
retaining only the chosen crop. Audio before and after the crop must still pass
continuity, finite-sample and completion checks; a late error refuses the job
before recognition. Trimming does not bypass the ten-minute complete-source
limit. For the existing source-at-most-60-seconds route, a requested range that
extends beyond EOF still uses its nonempty in-source intersection. This does
not permit a request longer than 60 seconds from a longer source.

Longer selected ranges, automatic chunking and chunk-boundary reconciliation
are not delivered by this increment. Still-speed clips and still images are
not admitted. Recognition languages are German and English, independently of
the application's display language. Each profile binds its own helper/model
identity; no profile falls back to another model or disables VAD.

Recognition reads the clip's selected original audio stream before effects. Its
source-relative clock, trim and speed determine caption placement; no container
or video start offset is added. Existing playback and export use that same
selected-stream-relative contract.

Open **Generate captions**, choose the profile, select its existing speech model
and the shared Silero VAD file, choose the recognition language, and select
**Start recognition**. These choices belong to the current application session.
Changing the profile clears the selected speech model and generated draft while
retaining the VAD selection; it never changes already-applied captions.
Windows also offers the explicit Small-only download setup described below.
File selection is not a successful validation: the worker verifies the exact sizes
and SHA-256 values before starting recognition. Other model variants are refused.

| Existing file | Bytes | SHA-256 |
| --- | ---: | --- |
| `ggml-small-q8_0.bin` | 264464607 | `49c8fb02b65e6049d5fa6c04f81f53b867b5ec9540406812c643f177317f779f` |
| `ggml-large-v3-turbo-q8_0.bin` | 874188075 | `317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1` |
| `ggml-silero-v6.2.0.bin` | 885098 | `2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987` |

The exact publisher locations retained during evaluation are the
[small-q8 model at the pinned whisper.cpp model revision](https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q8_0.bin?download=true)
and the
[Silero model at the pinned whisper-vad revision](https://huggingface.co/ggml-org/whisper-vad/resolve/9ffd54a1e1ee413ddf265af9913beaf518d1639b/ggml-silero-v6.2.0.bin?download=true).
The separately evaluated
[Turbo model at its pinned publisher revision](https://huggingface.co/ggerganov/whisper.cpp/resolve/0b364b566045a405be7225ee1e415a073e04da77/ggml-large-v3-turbo-q8_0.bin)
is selected manually; the app's downloader does not acquire it.
Opening the application or setup window
does not contact them. Publisher-card links open only when explicitly selected.
The package contains neither model. Publisher model cards declare MIT licensing;
that retained declaration is not a complete model-conversion provenance audit.

## Optional download setup on Windows

Select **Small Q8**, then **Download supported models**, review the publishers, exact two filenames,
sizes and SHA-256 values, then choose a local parent folder. The destination is a
fresh `caption-models-small-q8` subfolder. Only **Download and select for this
session** starts the transfer; choosing a folder does not. Existing destinations
are refused. No global model directory or saved application setting is changed.

The worker streams the two exact pinned files into its own temporary directory,
checks every byte count and SHA-256, flushes them, and publishes the complete
directory with one same-volume no-replace rename. A collision preserves existing
files. Failure/cancellation cleans only owned file handles and removes an empty
staging directory; unexpected files are never recursively deleted. Windows
publication closes the child files while retaining the directory handle. Cleanup
after a failed rename rechecks file identity, creation, size and SHA before
deleting through matching handles. This is not a same-user filesystem sandbox.
A process interruption or cleanup error can leave owned staging files for manual
inspection. The real publisher TLS/CDN transfer remains outside the generated
loopback acceptance; no production model download is claimed from those tests.

Verified models are selected for the current session only if setup is still
open and the model choice has not changed, including a same-path reselection.
Cancel or closing setup immediately revokes adoption. A completed publication
remains available even when cancellation wins the UI race; its files can be
selected manually. Setup does not edit the project/history/captions, finish an
active edit, or start recognition. Recognition retains the existing snapshots,
private-pipe helper and source/range limits above.

Transfer uses synchronous worker-owned WinHTTP handles, TLS 1.2/1.3 with native
certificate/revocation checks, no cookies or authentication, and no ambient proxy
discovery. Up to five redirects are accepted, only over HTTPS on port 443 to
`huggingface.co`, its subdomains or the publisher's `*.hf.co` CDN. Response headers
and reads are bounded; oversize bodies are refused after at most one extra byte.
Native connection/read timeouts and a cooperative 30-minute transfer limit apply.
Cancel does not promise instantaneous native retirement; another download waits
until the sole worker has actually finished. Networks requiring an authenticated
proxy, new publisher/CDN hosts, macOS and Linux download backends are outside
this increment. Choosing existing local model files remains available.

The implementation follows Microsoft's [WinHTTP option contracts](https://learn.microsoft.com/en-us/windows/win32/winhttp/option-flags)
and [synchronous handle lifetime rules](https://learn.microsoft.com/en-us/windows/win32/api/winhttp/nf-winhttp-winhttpclosehandle).

Each Generate operation copies and hashes private snapshots before invoking its
fixed helper. Model files total 265,349,705 bytes for Small or 875,073,173 bytes
for Turbo, plus the selected helper. These are logical file sizes, not RSS or
latency guarantees. It sends only admitted cropped PCM over private pipes. The generation
worker does not write a temporary recording or transcript. Model snapshots are
removed after child retirement; disk/filesystem cleanup errors can still make a
job fail. This is not a strict latency, RSS or instantaneous disk-space guarantee.

Review the proposed text, exclude unwanted rows, and select **Apply reviewed
captions**. Apply appends ordinary editable cues and leaves existing captions
intact. The append is one Undo step. Recognition is a draft until Apply; changing
the selected source, editing the project, reloading the media, changing models or
language, or cancelling invalidates that draft. Source file identity uses path
and metadata; it assumes stable bytes and is not a source-content hash. The app
keeps original source audio and does not modify it during recognition.

Cancellation revokes the draft immediately. A fresh job waits for the old owned
worker and helper to retire. Windows uses a kill-on-close Job for its assigned
helper, with a small process-spawn-to-Job-assignment window; this is not a hostile
code sandbox or an interruptible-deadline promise. Native decoding and filesystem
operations have their own completion behavior. The portable package is Windows
first; no physical recording, screen-reader, macOS/Linux or broad speech-quality
acceptance follows from this bounded workflow.

Turbo validates all default Silero spans, adds a fixed 500 ms of genuine original
audio context at each edge, merges overlapping areas, and recognizes each
resulting area sequentially with one loaded model. It does not concatenate distant
speech or synthesize silence. Native timestamps must fit their own input before
the exact source offset is added. Every area must succeed before one Review is
published. Context and segment boundaries are heuristics, not measured word times;
see [the bounded long-caption checks](long-caption-generation.md). The child-job
watchdog is 30 minutes for Turbo versus ten for Small; native and filesystem calls
are not individually interruptible deadlines.

## Building and checking the private helper

`tools/transcription-helper/main.cpp` and `CMakeLists.txt` define `ct-speech`.
They use stock whisper.cpp/ggml at
`f049fff95a089aa9969deb009cdd4892b3e74916`, with VAD concatenation/sample mapping
adapted from the MIT source `electron/native/whisper-stt/src/main.cpp` at
OpenScreen `8ecc76b7735efcc17866929cdc05a7d877b17008`. This does not introduce its
Electron/Node product runtime. Preserve the adapter's GPL notice and both MIT
texts (`OpenScreen-LICENSE`, `whisper-LICENSE`).

The separate Turbo source, exact engine support patch, licenses and build recipe
are in [tools/transcription-helper/turbo](../tools/transcription-helper/turbo/README.md).
Its identity is distinct from R4. Never replace R4 with that binary or use an
unverified executable. Models are not included. The last take-workflows portable
predates this profile; no new portable is claimed by the focused feature check.

Use the pinned stock source; do not reuse the earlier experimental DTW tree.
The retained source archive is
[the exact whisper.cpp commit archive](https://codeload.github.com/ggml-org/whisper.cpp/tar.gz/f049fff95a089aa9969deb009cdd4892b3e74916),
9,016,232 bytes with locally retained SHA-256
`279af4ce60dbf397362868f3bacc75b56a4332ac2541cae155070093f6aaf0e3`.
That is an acquired-byte identity, not a claim of a separately published signed
checksum. The inspected extracted source files were checked independently.
An upstream version string can accidentally inherit the surrounding app checkout's
Git revision when source archives have no `.git`; it is not the source-pin oracle.

Configure a fresh owned build directory with an explicit CMake executable and
audited stock-source directory. The evaluated Windows toolchain used CMake 4.1.2,
Visual Studio 17 2022 x64, MSVC 19.44.35228.0 and Windows SDK 10.0.26100.0.
Supply the release manifest's current 64-hex build ID explicitly:

```
<cmake> -S tools/transcription-helper -B <fresh-owned-build> -G "Visual Studio 17 2022" -A x64 -DCT_WHISPER_SOURCE=<audited-stock-source> -DCT_SPEECH_BUILD_ID=<current-release-build-id> -DFETCHCONTENT_FULLY_DISCONNECTED=ON -DCMAKE_POLICY_VERSION_MINIMUM=3.5
<cmake> --build <fresh-owned-build> --config Release --target ct-speech
```

The recipe fixes static CPU libraries and CRT, disables OpenMP, native/AVX/SSE4.2
extensions and optional GPU/network backends, and never fetches source or models.
Audit actual resulting imports and source hashes; configuration alone does not
establish baseline CPU or clean-host portability. Preserve the exact source/build
manifest used to derive the Ready build ID, including its historical documentary
inputs. Do not silently rederive an old identity from updated documentation.

`crates/ct-app/src/transcription_review/release_identity.rs` records the current
verified helper byte size, SHA-256 and protocol build ID. A fresh helper must pass
actual protocol/native app acceptance before those constants change. Rebuilding
does not promise a byte-identical PE file. Package with the explicit verified file:

```
pwsh -NoProfile -File tools/package.ps1 -Version <fresh-version> -SpeechHelper <absolute-verified-ct-speech.exe>
```

The packager verifies the supplied file against the app's current identity, holds
its read handle while copying, verifies the staged bytes again, and includes
the helper, its source notice, MIT license texts and this setup guide. Missing or mismatching
helper bytes refuse before publication. The runtime independently verifies the
fixed adjacent `ct-speech.exe`; it has no arbitrary executable picker or PATH/env
discovery. Keep earlier packages and all build/evidence manifests separately.

## Separate estimated-word helper

The fixed `ct-speech-words.exe` is1703424bytes, SHA256
`d9d70336076836c5d7b2911c141f6aea248e05505bc982d75787bbe2253fa6ca`;
build `2d61275ce3d5b32bb06a1f24059901abc924ca2cb67b2e3d25acbc15b1bfb5a3`.
It uses the pinned engine with the declared physical-support/DTW predicate
patches, CPU4, mandatory VAD and original-audio500ms context. It is distinct from
both the default Small helper and the long-caption Turbo helper. No fallback,
extra model acquisition or model bundling is enabled by this profile. Its private
model snapshot remains875073173bytes plus the helper, excluding decoder/native
allocations; this is not an RSS or latency bound. A child deadline is300seconds;
blocking native/filesystem calls retain their existing retirement limitations.
See `tools/transcription-helper/words/` for source, build and MIT notices.
