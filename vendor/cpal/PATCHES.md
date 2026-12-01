# Local WASAPI capture packet correction

Status: generated regression, independent review and complete workspace gate pass.
Committed in `86c3340`; the fresh `phase12.silent-packet-fixes` portable package
passes release build, locale completeness and generated CLI acceptance.
This corrects packet semantics, not a proven diagnosis of a particular microphone.

## Provenance

- Crate: CPAL 0.18.2, copied from the local crates.io registry source.
- Upstream commit: `e1612d5d98152f8dc2a62e1b51ef7cbf4f7f26b7` (retained
  `.cargo_vcs_info.json`).
- Original registry archive checksum from the workspace lockfile:
  `6f02e8d0327b42d3e2e4ab2119af397344eb9fc54a34bf0ddeaa1277af8681f1`.
- Original `src/host/wasapi/stream.rs` SHA256:
  `B7AC0295E968DAD15C095E8AB71A06004545E1BE555CA69660FE2AF9B2FD930D`.
- Apache-2.0 `LICENSE`, manifests, upstream lockfile and unrelated source are
  retained. Cargo's local `.cargo-ok` cache marker is not vendored. The registry
  itself is unchanged. Before commit, all 80 original files were compared by hash;
  only the two existing WASAPI source files below differ. Git normalizes text to LF.
- The root workspace excludes this crate as a member and selects it through
  `[patch.crates-io]`. The root lockfile removes only the old registry source/hash.
  `tools/gen_notice.py` was run; NOTICE still lists the same 264 crates/26 license
  expressions because this changes no version, dependency or license.

## Changes and rationale

- `src/host/wasapi/input_packet.rs` (new): prepares data for the real synchronous
  input callback. SILENT packets use an owned, eight-byte-aligned equilibrium
  buffer allocated once per stream. Their native pointer/payload is never read;
  frame counts and callback metadata are preserved. U8 silence is 128; other
  reachable signed/float formats use zero. The supported format set is unchanged.
  Normal I24 retains the signed upper-24-bit conversion in separate scratch memory.
  Checked packet sizes and alignment precede native typed views. No scratch pointer
  outlives its callback, and no packet causes scratch growth or allocation.
- `src/host/wasapi/stream.rs`: uses the packet preparer in the existing capture
  thread. A small closure wrapper releases a nonempty acquired packet after
  preparation, including timestamp/validation errors. A successful zero-frame
  GetBuffer result does not inspect unspecified outputs or emit a callback; the
  drain returns to its existing event wait. Discontinuity/Xrun reporting is retained.
- `src/host/wasapi/mod.rs`: includes the private Windows-only module.
- `src/host/wasapi/input_packet/tests.rs` (new): device-free packet/lifecycle tests.

Microsoft requires ignoring the payload of a
[SILENT-marked packet](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/ne-audioclient-_audclnt_bufferflags).
[GetBuffer](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudiocaptureclient-getbuffer)
also returns a successful HRESULT for an empty packet; its zero frame count must
be checked before reading packet metadata. Releasing that empty result is optional.
Actual acquired packets must be released on the same thread before another read.

## Evidence and limits

- Extraction preserving the old payload behavior produced a real runtime failure:
  F32 sentinel samples reached the SILENT callback instead of zeros. Its ordinary
  packet control passed (`target/phase12-cpal-silent-red.log`).
- Ten packet tests pass for all seven reachable formats, mono/stereo/six channels,
  U8 midpoint, I24 extremes, alternating lengths, immutable native payloads, fixed
  scratch addresses, metadata, null silent pointers, invalid inputs, zero-frame
  results, release/error order and rounded allocation bounds. Fifteen original
  crate tests also pass. Review found the rounded-size edge on 32-bit hosts; a
  failing arithmetic-only test preceded its correction without a large allocation.
- An intentionally wrong zero-byte U8 fill fails the midpoint test; the correct
  implementation was restored before the full library tests passed. Final total:
  25 passing tests. Logs: `phase12-cpal-silent-{green,u8-counter-red,capacity-red,final-unit}.log`.
- A separate Cinetake transport control passes generated explicit zero packets
  through capture-clock mapping, muxing and exact PCM decode at 44.1/48/96 kHz
  with two origin phases. It does not exercise native flags and was not a RED.
- No microphone, loopback, webcam, COM endpoint or user recording was accessed.
  Native driver behavior, long-session drift and subjective quality remain untested.
  TIMESTAMP_ERROR policy and user-callback panic behavior are outside this patch.
  Other platform backends remain byte-identical; native macOS/Linux builds are open.
- The dependency's standalone test build has an existing `frames_to_duration`
  dead-code warning, also seen before the repair and in the path-dependency build;
  it is not suppressed or changed. The full workspace fmt/Clippy/test/license gate
  passes (1841 workspace tests, 0 failures, 25 ignored; 30 UI groups in 260.42 s).
  Upstream `.gitignore` and `SECURITY.md` whitespace is deliberately preserved.

Run from the repository root on Windows:

```text
cargo test --manifest-path vendor/cpal/Cargo.toml --lib --locked --target-dir target/cpal-unit-tests
cargo test -p ct-capture explicit_zero_packets_preserve_duration_and_following_sample_positions
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python tools/gen_notice.py
cargo deny check licenses bans sources
```

Workspace tests do not run an excluded dependency's unit tests. Format changed
vendored Rust files with its own Rust 2021 rustfmt configuration as well.
