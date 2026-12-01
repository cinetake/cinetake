# Source provenance

The Cinetake adapter/local changes are GPL-3.0-or-later (repository LICENSE).
Inherited VAD plumbing originates from OpenScreen's MIT-licensed
electron/native/whisper-stt/src/main.cpp at
8ecc76b7735efcc17866929cdc05a7d877b17008; retain OpenScreen-LICENSE.
https://github.com/getopenscreen/openscreen

whisper.cpp/ggml source is pinned to
f049fff95a089aa9969deb009cdd4892b3e74916 under MIT; retain whisper-LICENSE and
all upstream notices. https://github.com/ggml-org/whisper.cpp
Only src/whisper.cpp differs from stock: physical-PCM timestamp admission plus
the explicit DTW support-predicate extension. The post-decode experimental DTW
algorithm is unchanged. This is not an unmodified upstream binary.

The quiet helper uses fixed CPU inference, actual source VAD islands and a new
bounded token-result protocol. No HTTP/Node/Electron, acquisition, word-end
inference, clamp, padded audio, external resources or bundled model is added.
Model permission/provenance is separate from source licensing. No product or
distribution approval is implied by this source handoff. Parent notices and
release identities remain unchanged.
