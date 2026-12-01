# Generated HTML training acceptance

From the repository root, run the ignored generated native fixture explicitly:

```text
cargo test -p ct-app --test training_exports -- --ignored --nocapture
```

It prints a retained `target/training-generated-*` directory with a primitive-only
project and actual EN/DE/RU HTML exports of range 1..7. An additional English
export puts the second question one project tick before the range end.
No user media is required.

Run `node tools/training_acceptance/browser.mjs <that-directory>` for an owned
headless Chrome session. It checks keyboard answers, immutable first submissions,
scoring/pass/completion, Restart, hotspots/TOC/captions, letterbox geometry, literal
text and local requests. It uses a fresh owned profile and reaps only its child.
This is Chrome page-mode acceptance, not native fullscreen or every browser.

For question types and points, run
`cargo test -p ct-app --test training_exports generate_quiz_type_browser_fixtures -- --ignored --nocapture`
and then `node tools/training_acceptance/quiz_types.mjs <printed directory>`. It
checks checkbox and true/false rendering, empty/partial/superset multiple answers,
weighted score/pass, the state interface and SCORM resume tokens in EN/DE/RU.

Run `python tools/training_acceptance/cli.py --cli <absolute-cinetake-cli.exe>
--project <that-directory>/generated.ctproj --evidence <fresh-target-directory>
--ffprobe <existing-ffprobe.exe>` with the FFmpeg DLL directory in PATH. This checks
the actual whole-project 0..8 CLI export, six exact ZIP assets, metadata/captions/
TOC, native H264 dimensions/frame count and no-clobber/source-byte preservation.
The CLI has no range flag; range acceptance belongs to the native/browser fixture.
All generated settings/cache/temp paths remain in the evidence directory.
