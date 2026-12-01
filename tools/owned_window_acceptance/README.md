# Owned-window Windows capture acceptance

This opt-in runner executes exactly one already-built ignored test. It does not
build the workspace or select a display, user window, microphone, webcam, system
audio device or input hook. The test creates one visible, nonactivating 320x240
window containing only generated opaque rectangles and a two-bit pattern ID.
No desktop screenshot is taken. Do not run the broad ignored capture-test suite.

Use trusted local absolute paths and an interactive Windows desktop session:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/owned_window_acceptance/accept-owned-window.ps1 -TestBinary "D:/repo/target/debug/deps/owned_window_capture-HASH.exe" -FFmpegBin "D:/ffmpeg/bin"
```

PowerShell 7 is also supported by replacing `powershell` with `pwsh`.
Add `-Occluded` only to select the separate controlled-occlusion case:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/owned_window_acceptance/accept-owned-window.ps1 -TestBinary "D:/repo/target/debug/deps/owned_window_capture-HASH.exe" -FFmpegBin "D:/ffmpeg/bin" -Occluded
```

The default test remains unchanged. The switch selects one different hard-coded
exact ignored test and its distinct PASS marker, never a broad ignored suite.
It adds a second generated magenta window, fully covering the original target
through all four ID updates. Both windows are opaque, nonactivating, separate
top-level windows belonging to the child. The cover is topmost, the target is not;
physical rectangle, visibility, ownership and style checks precede capture and
each accepted frame. The target HWND remains the only capture source. Both GDI
and DWM acknowledge cover painting before capture begins. Window bounds are
compared under per-monitor-v2 awareness without reading desktop pixels.
Both retained own HWNDs must also report uncloaked compositor state through DWM;
query failure or any cloak bit fails the case rather than assuming visibility.

The cover closes after native capture, then the original target closes. Only
fully validated target buffers are encoded afterward. The four changing IDs
prevent a pre-cover frozen picture from satisfying the test. This is evidence of
controlled generated 320x240 occlusion only, not minimized-window behavior,
foreign application popups, a mixed-DPI matrix or native capture timestamps.
The runner gives only this mode the `CT_OWNED_WINDOW_OCCLUDED=1` opt-in.

The paths
above are placeholders. `TestBinary` must be the current compiled
`ct-capture/tests/owned_window_capture.rs` integration test; its SHA256 is printed.
`FFmpegBin` supplies exactly one DLL from each of the seven FFmpeg families.
`-WorkParent` optionally selects an existing parent for the temporary fixture;
the default is the process temporary directory. No executable is discovered or
built automatically. Inputs and their ancestors must not be reparse points.

## What is checked

- The test validates its unique window class, owning process, root identity,
  absence of children, opaque style and exact physical dimensions. Window changes
  run only on the window's owning thread. An external close request fails the
  fixture while retaining the HWND until the capture consumer has stopped.
- The existing `ScreenGrabber` window path captures that exact HWND, with cursor
  excluded. It does not call `Recorder`, whose mouse logging would be outside this
  fixture's scope. Four complete known patterns must pass every pixel and alpha
  check in memory before any encoder or output file exists. A completely recognized
  older frame may arrive during the bounded handshake; unknown content fails
  immediately and is never printed or saved.
- After capture and window teardown, the four immutable accepted buffers are
  encoded to FFV1 Matroska with RGBA preservation. Exact decoded pixels, IDs, frame
  count, one video/no audio streams, and raw plus decoded PTS are checked. The four
  encoder PTS are explicit fixture times: 0, 250000, 500000 and 750000 microseconds.
  They are **not native WGC timestamps**; the captured frame API has no timestamp.
- The child must exit zero, print the exact PASS marker once, report exactly one
  passed test, and leave its media directory empty. Cleanup is checked again by
  the parent. Keep the scalar console log as evidence; generated recordings and
  private stdout/stderr files are removed even after a failing test.

## Ownership and bounds

The runner reuses `../portable_acceptance/owned_process.cs` unchanged. That helper
starts the child suspended, assigns a fresh kill-on-close Job Object, and resumes
it only after ownership is established. No process name, unrelated PID or foreign
window is controlled. The helper console stays hidden; the generated test window
is intentionally visible without a foreground or activation request.

The total child/descendant/output-read budget is 30 seconds. Failure terminates
only the owned Job, with at most five additional seconds to confirm both parent
exit and zero active processes. No retry or adjustable timeout is offered. Private
file output avoids inherited-pipe hangs. Combined stdout/stderr must stay within
4 MiB; sizes are polled, so this is not a hard bound on instantaneous bursts.
Displayed diagnostic excerpts are scalar, stripped of control characters and
limited to 12,000 characters per stream. A failure remains a failure even if the
parent subsequently removes all generated files.

The stage is created atomically with a fresh GUID name and an exclusive ownership
marker. All input/parent ancestors are checked for reparse points. Cleanup verifies
the exact stage parent/name/token, checks descendants without following links,
then uses literal paths to remove only that owned tree. Cleanup errors fail the
run. An unexpected link, ownership change or excessive file count is refused
rather than traversed. No pre-existing recording or destination is overwritten.
If child termination cannot be confirmed, cleanup is also refused and the owned
stage path is reported as a failure; the script never claims a stopped process or
clean directory without observing it.

The child's PATH contains only the explicit FFmpeg directory and Windows system
directories; SDK/Cargo/developer environment variables are not inherited. Profile,
AppData and temporary variables point to a private state directory. The selected
test does not load application/user settings. Environment redirection is not a
sandbox and does not replace every Windows KnownFolder API; ordinary Windows,
driver and runtime behavior remains available. DLLs adjacent to the trusted test
executable remain subject to normal Windows loader precedence.

This verifies only the narrow generated-window capture/content/encode path. It
does not establish desktop/display capture, native cadence, A/V sync, Recorder
pause/input/audio behavior, physical 4K performance, HDR,
native Unix capture or clean-machine dependency completeness. The public
`ScreenGrabber::stop` joins its worker but logs stop errors rather than returning
them, so Recorder stop-error reporting is not proved by this test. Unsupported
sessions, unexpected pixels or native failures produce a failed run, not a skip
or fallback to another capture target.

## Synthetic runner fault controls

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools/owned_window_acceptance/fault-controls.ps1
pwsh -NoProfile -File tools/owned_window_acceptance/fault-controls.ps1
```

These controls create no window and perform no capture. They compile the small
local `fault_child.cs` once with Windows' installed .NET Framework C# compiler,
then invoke the **actual runner entry** with that owned console executable. Empty
private files named for the seven FFmpeg DLL families satisfy path preflight;
the synthetic child does not load them or any recording API. Windows PowerShell
5.1 is the explicitly selected child host under either outer shell.

The original positive control checks the default success path. Six negative controls require the
specific rejection of missing, incorrect or duplicate PASS markers, a zero-test
summary despite a PASS marker, exit code 7, and an owned text file left in the
media directory despite a success marker. Each
case verifies the exact synthetic mode reached the child and the runner removed
its entire private stage. The controls themselves use the existing owned-process
helper with a 45-second outer deadline, so a broken runner remains bounded. All
compiled fixtures and output are removed; no Cargo command, product executable or
native capture test runs. The existing
`tools/portable_acceptance/timeout-control.ps1` separately exercises descendant
termination and held-output timeout behavior without capture.

Three additional synthetic controls use `-Occluded`: its exact success path,
rejection of the original unoccluded PASS marker, and rejection of leftover media.
The child verifies the corresponding fixed test arguments and additional opt-in;
these controls never create a window or perform native capture.
