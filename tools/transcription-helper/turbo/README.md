# Turbo VAD-island helper source

This separate Windows helper supports the explicitly selected Turbo profile.
D095's critical DE case and full eleven-request comparison pass the frozen
criteria. Focused engine/app/locales/Clippy/fmt and the real native app
Cancel/restart/Review/Apply/Undo/save-reopen case pass, alongside two retained
Small/R4 native cases. These are bounded checks, not broad speech or word-time
accuracy. No binary or model is included in this source directory; no new
portable is claimed. The earlier failed candidates and parent R4 stay unchanged.

`handoff-manifest.json` is the immutable initial preparation record, including
its historical pending status and README hash. Current files/verification are
listed in `release.json`. The canonical build recipe's historical
`source_only:true` is part of its byte identity, not a current runtime option.

## Exact source and semantics

The retained pristine source is whisper.cpp/ggml
`f049fff95a089aa9969deb009cdd4892b3e74916`; `stock-tree-manifest.json` records
all 1,882 files. Only `src/whisper.cpp` differs, via the unchanged D094
`01-decode-time-pcm-support.patch`: pristine SHA256
`a884ff3eb3bbf7558958c4d06a299cd8d97d87a7d5c7aac9138b8ff6a2ef04d7`
becomes supplied `whisper.cpp` SHA256
`759e0e60afb358a813c52bf85be9cf2b12120457825e91fd40f45d339f5113db`.
The actual D095 `main.cpp` is
`8dc22aa4d6566d72bfc5416b19bfcaca0c1ad47fbedba8c3b8ce3746dcaf7077`;
CMake remains `32db129886408a5513532953ed012f35f8ca2bc965c36c20d68bb25c1fd0b9d3`.

Mandatory Silero validates all spans before recognition. Each valid span gains
8,000 existing source samples (500 ms) on both sides, bounded by the actual
request, and overlapping/touching expanded spans merge. These are real context
samples, not synthetic padding. The fixed context is a heuristic, not speech or
word-boundary truth. A single loaded model context recognizes each resulting
island sequentially with the unchanged `no_context` policy. Gaps between separate
islands are not concatenated or recognized. Zero VAD spans return an empty result
without an ASR call.

Raw ASR intervals must fit their own island before adding its checked original
request-sample offset. Native endpoints are not clamped. The clock remains
request-relative; this does not redefine the application's source/container
clock. One result is emitted only after all islands succeed, with whole-job bounds
of 4,096 segments, 1 MiB UTF8 text and 65,536 bytes per segment. Up to 512 validated
islands cover no more than the original 9,600,000 input samples. The unchanged
whisper patch restricts timestamp support before normalization/selection;
unchanged output guards still refuse invalid endpoints. Neither proves semantic
speech support. Missed speech, context loss, duplicate text and hallucinations
remain possible. There is no added retry, alternate model or text filtering.

`build-identity-input.json` is copied byte-for-byte: canonical compact sorted-key
UTF8 JSON **including its final LF**. Its SHA256 and explicit build ID are
`237320112dfe3ee12e1a188f302ed0b13fb5a36101d01ba6e3cfabebda38bc1a`.
The historical `source_only:true` field and 8,000-sample policy are identity
inputs and remain exact; actual build facts are separate in `release.json`.
The observed executable is 1,701,888 bytes, SHA256
`d2ec401aa10185ae065558c0d9c405b754d8b4d7705d65c1d2fb432e52534439`.

## Manual reproduction from existing local files

No downloader or build script is included. Supply explicit local paths:

1. Verify this directory against `handoff-manifest.json`, the recipe hash above,
   and every pristine file's size/SHA256 plus exact inventory membership against
   `stock-tree-manifest.json`. Its old absolute root is provenance only. Do not
   use a dirty checkout or newer revision.
2. Refuse existing staging/build destinations. Create a fresh staging tree from
   the verified files, selecting the supplied `whisper.cpp` when initially
   creating `src/whisper.cpp`. Never overwrite an original or already-created
   file. Recheck all 1,882 staged files with exactly that one declared delta.
   The included support patch documents it. CMake's inherited "unpatched" comment
   predates this modification; the actual build explicitly uses the patched copy.
3. Use CMake 4.1.2, VS17/MSVC 19.44.35228.0 and Windows SDK 10.0.26100.0 for
   the recorded configuration. Set the absolute paths below only after those
   source checks; check each exit code before continuing.

```powershell
$helper = 'D:/explicit/local/source/tools/transcription-helper/turbo'
$stage = 'D:/explicit/owned/fresh/whisper'
$build = 'D:/explicit/owned/fresh/build'
$cmake = 'D:/explicit/local/cmake-4.1.2/bin/cmake.exe'
if (Test-Path -LiteralPath $build) { throw 'Build destination already exists' }
$id = '237320112dfe3ee12e1a188f302ed0b13fb5a36101d01ba6e3cfabebda38bc1a'
& $cmake -S $helper -B $build -G 'Visual Studio 17 2022' -A x64 `
  '-DCMAKE_GENERATOR_INSTANCE:PATH=C:/Program Files/Microsoft Visual Studio/2022/Community' `
  '-DCMAKE_POLICY_VERSION_MINIMUM=3.5' "-DCT_WHISPER_SOURCE:PATH=$stage" `
  "-DCT_SPEECH_BUILD_ID:STRING=$id"
if ($LASTEXITCODE -ne 0) { throw 'Configure failed' }
& $cmake --build $build --config Release --target ct-speech --parallel 4
if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
Get-FileHash -Algorithm SHA256 -LiteralPath "$build/Release/ct-speech.exe"
```

CMake still produces `ct-speech.exe`. Any separately approved Turbo installation
must use its own adjacent `ct-speech-turbo.exe`, never replace R4. Verify actual
output size/hash before such use; a different binary needs a separately reviewed
identity. The recipe is not a bit-identical MSVC guarantee. CMake reported ggml
0.15.1 and inherited Git label `25107b0`, not the pinned upstream source revision.

Models are unnecessary for compilation. Later native use requires the exact
Turbo Q8 and Silero pins in `release.json`; neither model is bundled or downloaded.
CPU4, 16 kHz PCM16, private framed transport and the 600-second input cap remain
fixed. No HTTP/Node runtime, DTW, new platform guarantee, latency/RSS claim or
independent word-time truth is introduced. All original PCM remains held while
islands are processed; logical sample/model sizes are not measured RSS.
