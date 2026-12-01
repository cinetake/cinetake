# Native speech worker: source and notices

The Cinetake `ct-speech` adapter is GPL-3.0-or-later (repository LICENSE).
Its VAD concatenation and nearest-edge mapping are adapted from OpenScreen's
MIT-licensed `electron/native/whisper-stt/src/main.cpp` at
`8ecc76b7735efcc17866929cdc05a7d877b17008`; retain `OpenScreen-LICENSE`.
The unpatched whisper.cpp/ggml source at
`f049fff95a089aa9969deb009cdd4892b3e74916` retains `whisper-LICENSE` and its
upstream copyright notices. Sources: https://github.com/getopenscreen/openscreen
and https://github.com/ggml-org/whisper.cpp at those exact revisions.

The adapter links stock CPU whisper/ggml, with no HTTP, JSON, CTC, patched DTW,
GPU backend or product Node/Electron runtime. The recipe and adapter source are
in `tools/transcription-helper`. Release provenance records exact source and
executable hashes separately from upstream CMake's generated Git/version labels.
The application accepts only its compiled helper identity beside its executable.
A developer's different build needs a new audited executable identity; the fixed
release identity is not a promise of reproducible MSVC binary bytes.

No model is bundled, installed or automatically downloaded. Users explicitly
select existing small-q8 and Silero files with the application's fixed hashes.
Each Generate copies and verifies those files in an owned temporary directory;
this requires about 265 MiB of temporary disk writes per request. The controlled
CPU recipe and inspected Windows imports do not establish clean-host, arbitrary
CPU, other-platform, memory or latency guarantees. Public pilot results are
limited test evidence, not broad language or word-boundary accuracy claims.

Model publisher MIT declarations are retained separately; the complete training
and conversion derivation was not reconstructed and models are not redistributed.
