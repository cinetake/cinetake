# Conditional Turbo VAD-island helper: source and notices

The Cinetake adapter and local adaptations use the repository's GPL-3.0-or-later
license. Inherited VAD plumbing originated in OpenScreen's MIT-licensed
`electron/native/whisper-stt/src/main.cpp` at
`8ecc76b7735efcc17866929cdc05a7d877b17008`:
https://github.com/getopenscreen/openscreen.
Retain `OpenScreen-LICENSE` and its copyright notices. The local D095 adaptation
uses validated VAD spans with fixed real-source context, sequential island calls
and checked request-relative offsets; it does not use the earlier artificial-gap
concatenation or D094's whole-request ASR call.

whisper.cpp and ggml originate from the MIT-licensed pinned source
`f049fff95a089aa9969deb009cdd4892b3e74916`:
https://github.com/ggml-org/whisper.cpp.
Retain `whisper-LICENSE` and all upstream notices. This is explicitly a modified
build: the included `01-decode-time-pcm-support.patch` changes only
`src/whisper.cpp` with the existing pre-normalization physical-input support
filter and failure propagation. All other retained upstream files stay exact.
`release.json` records the pristine and modified source identities.

The helper uses CPU whisper/ggml and private framed pipes, with no HTTP service,
Node/Electron runtime, DTW, model bundle or automatic acquisition. The fixed
500 ms source context is a heuristic, not word-boundary evidence. Model publisher
declarations and weight provenance remain separate from source licensing; no
complete training/conversion lineage or permission to ship models is inferred.

This handoff records conditional source and an observed native build. Critical
DE-quiet acceptance alone does not establish full comparison/application success,
product adoption or distribution authority. The parent Small/R4 sources and
notices remain unchanged.
