# Generated SCORM Preview checks

Root owns Cargo/native execution. Use owned generated inputs only; the browser
driver launches and retires its own headless Chrome/profile and local fake LMS.
It does not attach to a user's browser, recording or LMS account.

```text
cargo test -p ct-app --test scorm_exports -- --ignored --nocapture
node tools/scorm_acceptance/browser.mjs ABSOLUTE_PRINTED_SCORM_FIXTURE_DIRECTORY
cargo test -p ct-app --test training_exports -- --ignored --nocapture
python tools/scorm_acceptance/cli.py --cli target/debug/cinetake-cli.exe --project target/training-generated-FRESH/generated.ctproj --evidence target/OWNED_FRESH_DIRECTORY --ffprobe PATH_TO_EXISTING_FFPROBE
```

Set the normal repository FFmpeg build/runtime environment and
`CARGO_INCREMENTAL=0`. `CT_TEST_BROWSER` may name an existing Chrome executable.
The browser suite checks actual exported media/pages, keyboard answers,
completion/grading, resume, failed/throwing saves, finish, local practice and
zero/256-question cases. It writes a report and EN/DE/RU screenshots beside the
generated fixtures. The CLI check validates ZIP32, manifest inventory, literal
metadata, video/HTML fingerprint, native video and no-clobber/source preservation.

Run the existing `tools/training_acceptance/browser.mjs` against fresh ordinary
HTML fixtures too because the training state interface is shared. These checks
do not establish XSD conformance, actual LMS interoperability/certification,
assistive-technology support, native fullscreen or a packaged GUI route.

## Offline manifest validation

`validate-controls.ps1` reads a generated archive with a separately approved
ADL 1.2 / IMS CP 1.1.2 / XML control set. Supply the three approved SHA-256
values explicitly. The tool validates the manifest against those exact archive
members and links their known dependencies in memory. It makes no network
requests and does not extract or edit the package.

```powershell
pwsh -NoProfile -File tools/scorm_acceptance/validate-controls.ps1 `
  -ArchivePath GENERATED.zip -CpSha256 CP_HASH -AdlSha256 ADL_HASH -XmlSha256 XML_HASH
```

Current Preview archives lack those required controls and are refused by this
check. Validate an actual export once the exact redistributable files are
available. The tool's generated fixture is a parser and validation control.
Its schemas establish neither SCORM conformance nor permission to ship anything.
Run `python tools/tests/scorm_controls.py pwsh` or use `powershell` to exercise
the check under Windows PowerShell. Existing inventory and runtime checks remain
separate.
