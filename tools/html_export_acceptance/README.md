# Local HTML player acceptance

Generate synthetic, silent H.264 packages with the real exporter:

```powershell
cargo test -p ct-app --test html_exports generate_html_browser_fixtures -- --ignored --exact --nocapture
node tools/html_export_acceptance/browser.mjs '<HTML_BROWSER_FIXTURES path printed above>'
```

Use the repository's FFmpeg build environment and Node.js 24 or later. The driver
defaults to the installed Windows Chrome executable. `CT_TEST_BROWSER` can select
another explicitly chosen Chromium executable; other browsers/platforms require
separate acceptance.

The driver creates its own headless profile under `target`, opens only generated
`file://` fixtures and controls that browser through its loopback debugging port.
It never attaches to a user browser, uses a user profile, changes desktop focus,
or injects operating-system input. The profile is removed only after the owned
process exits and its ownership token/path are checked. Failed launch/handshake
paths also retire only that owned process.

Checks cover actual video readiness/duration, exact canonical chapter addresses,
escaped labels, native controls, no autoplay, immediate paused/playing seeks,
Tab/Shift+Tab/Enter navigation and active chapter boundaries in EN/DE/RU.
Page requests must remain inside the generated package, except Chromium's own
inline `data:image/` video-control images. HTTP/HTTPS are blocked and any attempted
external/file request fails the assertion. This observes page traffic, not every
browser-internal network subsystem.

The retained fixture directory receives `browser-report.json`; screenshots of
the generated pages go to `target/ui-screens/phase13-html-player-*.png`. They are
not desktop screenshots. The small source image intentionally looks enlarged in
the browser. These tests do not establish AAC listening quality, screen-reader
behavior, arbitrary browser codec support or native macOS/Linux operation.
Decoded-frame parity against ordinary export is tested separately in Rust.

The browser also observes `aria-current` while the active chapter receives
repeated playback notifications. Focus and the selected chapter must remain
stable with no attribute mutations. Run the complementary deterministic test
with `node tools/html_export_acceptance/chapter_activity.mjs`. It exercises the
shipped script with 10,000 generated chapters, forward and backward seeks,
empty lists, gaps, half-open ends and the last chapter at playback completion.
Its counters measure chapter data reads and DOM calls.

## Static switchable captions

```powershell
cargo test -p ct-app --test html_exports captions::browser::generate_html_caption_browser_fixtures -- --ignored --exact --nocapture
node tools/html_export_acceptance/browser.mjs '<HTML_CAPTION_BROWSER_FIXTURES path>'
```

This variant uses the same real publisher, with nested/frozen/overlapping cues,
a nonzero export range and a different output FPS. It verifies exact stored cue
values, literal `getCueAsHTML().textContent`, keyboard Enter/Space, native mode
change synchronization, paused/playing state and a local-only unsupported-API
fallback. Two captures of the same paused video interior compare native captions
showing/disabled; a bounded PNG reader checks actual added caption pixels. This
is separate from DOM `activeCues`. Caption screenshots have distinct
`phase13-html-caption-*` / `phase13-html-captions-*` names.

A separate hidden video with directly constructed literal VTTCues measures native
end inclusion, independently of exported data/player code. Exact export values
and strict neighboring times remain asserted. Chrome156 retains a cue exactly
at its end; this browser behavior is documented, not repaired by shifting times.
See `docs/bug-reports/2026-11-02/native-browser-inclusive-caption-end.md`. The
reference accepts only consistent closed or half-open endpoints; arbitrary cue
sets fail. Reverse-seek behavior is also checked. All media remains generated,
silent and local; neither physical hearing nor browser/platform parity is claimed.
