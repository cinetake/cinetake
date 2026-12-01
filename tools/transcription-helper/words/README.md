# Estimated word-point helper

The separate20-second profile is qualified for bounded estimated-word navigation.
Root built ct-speech-words.exe (1703424bytes), SHA256
`d9d70336076836c5d7b2911c141f6aea248e05505bc982d75787bbe2253fa6ca`.
The actual owned app path passes Generate/Cancel/restart/Save/Undo/Redo/reopen,
model-free source verification, checked word seek and .ctpack round-trip.
Receipt: target/phase13-e22-word-live/native-app-r2/summary.json.
No model is included. Public distribution and word-cut accuracy are not implied.
The frozen preparation copy and build recipe retain their historical source-only
labels; the canonical build identity is unchanged. release.json records actual
qualification separately from that original preparation identity.

Derived from frozen dtw-supported-v1: remove only the diagnostic observer, keep
DTW Turbo preset with heuristic token_timestamps=false, cap requests at20s, add
bounded native text-token data to the separate CTP4WRD1 result, and name the
binary ct-speech-words. All original VAD/island/context/segment/time/text/options/
all-or-none publication guards remain. The physical-PCM support extension is
exactly the previously observed one-term predicate change; see both engine
patches. Existing Small/R4 and Turbo helpers and private protocols are untouched.

The unchanged stock source revision is f049fff95a089aa9969deb009cdd4892b3e74916,
except the supplied src/whisper.cpp replacement with the two declared patches.
Start from a fresh owned copy of the exact1882 files in stock-tree-manifest.json;
verify the pristine source a884ff3eb3bbf7558958c4d06a299cd8d97d87a7d5c7aac9138b8ff6a2ef04d7,
then install the supplied complete whisper.cpp in that fresh copy only.
Use explicit CMake CT_WHISPER_SOURCE and fresh build/output paths. Set
CT_SPEECH_BUILD_ID to build-id.txt, SHA256 of exact compact sorted
build-identity-input.json including LF. CMake never fetches sources/models.
Its historical "unpatched" comment does not describe this declared replacement.

The original DTW-support observations establish bounded feasibility on four
controls, not a build or app acceptance of this product candidate. Root owns
helper hashing, compilation, source clocks, model custody, cancellation,
natural exit/EOF/reap and connected save/reopen/seek acceptance. DTW points are
estimated moments, not word starts/ends, accuracy guarantees or cutting ranges.
Model/VAD files are the existing selected Turbo Q8/Silero pair. CPU4, real500ms
island context, mandatory VAD and no fallback stay fixed. See PROTOCOL.md.
