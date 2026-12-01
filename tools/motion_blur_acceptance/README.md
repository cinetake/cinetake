# Generated transform motion blur browser acceptance

This harness checks a newly compiled/published generated HTML package. It uses
an owned headless Chrome profile under `target`, the existing bounded CDP helpers
and the existing PNG decoder. It never controls a user browser, sends OS input,
captures the desktop, fetches media from a network, or changes browser-origin
security flags. Cleanup verifies the profile's resolved target path and owner
token before removing only that child process/profile.

Generate a fresh fixture with the ignored application integration test:

```powershell
$env:CARGO_INCREMENTAL = '0'
cargo test -p ct-app --test motion_blur_exports delivery::generate_motion_html_acceptance_fixture -- --exact --ignored --nocapture
node tools/motion_blur_acceptance/browser.mjs '<absolute MOTION_HTML_FIXTURE directory>'
```

`CT_TEST_BROWSER` may explicitly choose another installed Chrome executable. The
default is the existing Windows Chrome path. This does not install a browser or
establish other-browser/platform support.

The generated directory must be below this checkout's actual `target` and have
the `generated-motion-html-v1` manifest, `caption_text`, independently encoded
`literal.mp4`, and the extracted four-asset `player` package. The small fixture
contains two frames over0.2seconds at10fps, from root1.0/1.1seconds of a
30000/1001fps project. A real Soft caption spans exactly0..0.2 after rebasing.

The checks cover:

- Actual file:// video metadata, canonical chapter bounds and escaped text;
  native VTTCue bounds/literal text, accessible controls and no invented language.
- Paused chapter click/Enter; caption Enter/Space/native/custom synchronization;
  immediate playing-state preservation inside one browser task, appropriate for
  this0.2second fixture; native ended keeps the final chapter active.
- Native caption overlay pixels using the existing screenshot comparison, with
  the moving picture underneath. This is a real visible overlay check.
- Actual decoded video pictures at0.05/0.15/back0.05seconds. The harness temporarily
  displays the real media element and independent literal reference at identical
  144×72CSS pixels/DPR1, without native controls/captions over the measured crop.
  A bounded recorded`requestVideoFrameCallback` check requires the expected
  paused presentation timestamp before each capture. It never waits for pixels
  to match and never retries a failed pixel assertion. CDP clips screenshots of
  both elements; PNG channels must match exactly. The
  literal nine8×4rectangles occupy exactly288pixels at the specified positions.
  The red/background classification handles established codec color conversion;
  there is no tolerance in the full actual/reference screenshot comparison.
  Product styles/controls are restored before the final whole-page screenshot.
- Product traffic is confined to the package. Only the subsequent test-only
  literal-reference video may read that one additional generated local file.

Each run retains a fresh `motion-browser-report-*` directory with screenshots
and report.json. The original HTML/JS/CSS/ZIP/video files are not modified. A
successful report records browser version and exact pixel hashes. Each frame's
actual/literal PNGs, a bounded diagnostic recheck and presentation/element/diff
metadata are retained before the first pixel assertion. The recheck cannot make
an earlier failure pass. Also retain the console log.

The first experimental adapter tried canvas `getImageData`, which Chrome
correctly refused for local-video origin taint. That is a fixture instrumentation
error, not a product regression. This durable adapter observes screenshots and
retains normal file-origin restrictions. The earlier adapter/log remain in
the owned target evidence directory.

The first screenshot adapter observed a strict0-versus2 channel mismatch at
byte13884 for0.05seconds; it did not preserve those failing images. Generated
actual/reference H264 stream hashes and native RGBA matched. The diagnostic
adapter later passed twice without any pixel tolerance change. This does not
establish the original mismatch's cause. The explicit presentation condition is
a harness precondition, not a demonstrated product repair. This observation is
separate from the older November2native HTML export parity observation.

This does not establish audible AAC output, screen-reader/native-window
acceptance, broad motion quality, GPU throughput, latency/RSS bounds, or behavior
of other browsers/platforms. Run the ordinary portable export/HTML/freehand
checks separately and preserve older packages.
