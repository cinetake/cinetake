# Recording finalization and audio timing diagnostics

## Remote access and closing the recording window

Countdown and recording controls are excluded from screen capture by default.
Some remote desktop/screen-sharing tools therefore hide them too, although the
recording is running. Enable **Show recording bar during remote access** in
recording setup before Start or in Preferences → Recording. The setup choice is
remembered on Start. When enabled, the controls may also appear in the recording;
move the bar outside the captured area when that matters.

Taskbar Close and Alt+F4 use the same background Stop/finalization/import path as
the recording bar's Stop button. This also handles minimized windows. A paused
take is finalized rather than discarded, and the editor returns for saving.
Closing during countdown or source startup requests cancellation; native cleanup
still has to finish. Further Close requests during finalization do not discard or
restart it. Existing native-driver hangs are not force-terminated by this change.

## Stage events

The recorder emits fixed stage events on the log target
`ct_capture::recorder::finish`. They identify how far Stop, confirmed Discard or
fallback Drop cleanup reached without including paths, device names, media/input
content, or error/panic payloads in these events.

Each event contains exactly six fields:

```text
pid=1234 operation=1 kind=stop stage=encoder_join phase=begin elapsed_ms=2
pid=1234 operation=1 kind=stop stage=encoder_join phase=returned elapsed_ms=7
```

The PID and process-local operation number distinguish simultaneous instances and
successive recordings. Elapsed milliseconds use a monotonic clock starting when
that finalization operation creates its identity. Recording time freezes before
the first event; diagnostic output cannot extend its duration. Fallback cleanup
after an explicit operation keeps that operation's identity and kind.

Stages cover the outer operation, shutdown, input hooks, audio-health closing,
microphone, system audio, screen capture, encoder join, cursor join, webcam,
managed publication, and Discard's recycle/remove/registry operations. A fallback
Drop has its own `drop_shutdown` stage. Nested stages share their identity.

`begin` is emitted before entering a step. `returned` means control returned,
including an error result; it is **not** a success claim. `unwinding` reports
unwinding through that step without catching or formatting its panic payload.
A last `begin` without a matching return narrows an investigation but does not
prove a deadlock there: termination, disabled/incomplete logging, or an output
failure can also lose later events. Publication is currently one stage; probe,
copy and journal substeps are not separately timed. Startup before an established
Recorder is not covered. No native timeout or forced cancellation is introduced.

## Per-source audio timing summaries

After the recorder closes an existing microphone or system-audio source, it emits
one Info event on `ct_capture::recorder::audio_summary`. It shares the finish
identity above and contains exactly eleven fields in this order:

```text
pid=1234 operation=1 kind=stop source=microphone sample_rate=48000 callbacks=20 callback_frames=9600 queue_dropped_frames=480 provisional_origins=1 chain_starts=1 chain_restarts=2
```

The source role is `microphone` or `system_audio`; kind is `stop`, `discard` or
`drop`. Sample rate is the positive configured native rate. Counts describe the
**entire capture-stream lifetime**, including startup and paused callbacks:

| Field | Meaning |
| --- | --- |
| `callbacks` | Native data callbacks observed by the timestamp owner, including an empty callback. |
| `callback_frames` | Native frames per channel before stereo conversion or active-recording filtering. |
| `queue_dropped_frames` | Existing frame count rejected by a full capture queue; disconnection does not increment it. |
| `provisional_origins` | Actual creations of a provisional timestamp origin. |
| `chain_starts` | First sample-chain establishment, counted separately from correction. |
| `chain_restarts` | Replacements of an existing chain when continuation was rejected. |

Counts are observations, not a diagnosis of crackle. They do not identify mux
silence, overlap removal, final padding, recording duration or the cause of a
clock restart. Zero counts do not prove good audio. New timing counters saturate
at u64 maximum; the pre-existing queue-drop counter keeps its previous behavior.
No raw clock values, amplitudes, device names, media paths or error text are added.

The handle is retained before source close and sampled after it returns. On the
Windows recorder's owner thread, the patched WASAPI stream close joins its callback,
so a final in-flight update is included. A source absent at close produces no
summary. A close that panics or never returns produces no completed summary;
ordinary stage events still apply. Summaries already emitted survive a later
encoder/publication error and are not repeated by fallback cleanup. This introduces
no native close deadline, device access, timing/PCM change or automatic logging.
Microphone monitoring/narration outside Recorder has no close summary in this slice.
Future native macOS/Linux adapters require their own callback-quiescence contract.

## Optional bounded file

The GUI reads `CT_DIAGNOSTIC_LOG` once at startup. Set it to an absolute filename
in an existing directory. The file must not exist: no append, overwrite, automatic
directory creation or rotation is performed. Use a separate fresh path for each
instance. Windows device paths and alternate streams are rejected. If opening or
starting the writer fails, the ordinary logger remains usable and the GUI continues;
its fixed warning follows the normal stderr filter. CLI export does not enable this
sink. Without this variable, no diagnostic file is created.

For example, in PowerShell, replace the executable path with the new portable build:

```powershell
$previousDiagnosticLog = $env:CT_DIAGNOSTIC_LOG
try {
    $env:CT_DIAGNOSTIC_LOG = Join-Path ([IO.Path]::GetTempPath()) ("ct-finish-" + [guid]::NewGuid().ToString('N') + '.log')
    Start-Process -FilePath 'C:\path\to\cinetake.exe'
    Write-Output $env:CT_DIAGNOSTIC_LOG
} finally {
    $env:CT_DIAGNOSTIC_LOG = $previousDiagnosticLog
}
```

Only Info records on the exact finish or audio-summary target enter the file.
Each target must match its own fixed grammar above; the grammars are not
interchangeable. Numeric values use canonical unsigned decimal notation. Missing,
extra or reordered fields, invalid roles/kinds/rates, overflowing numbers and
control characters are rejected. A summary is at most 322 ASCII bytes plus one
newline, stored in a fixed 323-byte buffer. Unrelated targets and wrong levels are
rejected before formatting by the sink. It receives both event types even with
`RUST_LOG=warn` or `off`; ordinary stderr keeps its own filter. No project schema,
UI preference or dependency changes.

The file is capped at 1 MiB including fixed status lines. A 128-record queue uses
nonblocking offers; one worker owns file writes. Normal GUI exit closes acceptance
and waits at most 500 ms for that worker, without joining a blocked writer. Panic
cleanup only signals closure. A dropped-record counter, byte-limit marker and
completion marker are best effort; the independent exit report can warn even if
the file refuses further writes. After the sink closes, later events are ignored.

The unchanged version-1 header uses `scope=recorder_finish state=open`; that scope
now includes both finish-stage events and audio summaries emitted during source
shutdown. A normal footer says `status=closed`.
Missing completion, loss, `byte_limit` or `write_error` makes the trace incomplete.
Disk failure can leave a partial final line, and process termination or a blocked
writer can lose queued events. There is no durability/fsync guarantee. A last
stage without its return is therefore evidence to investigate, not proof of a hang.
Opening the requested path is synchronous startup work: prefer a local directory.
The pre-existing ordinary stderr logger also remains synchronous; only the new
file sink's producer and shutdown wait have the bounds described here.

## Ordinary output and limits

The existing GUI logger defaults to stderr. Its usual `RUST_LOG` filter can select
the two targets, for example
`warn,ct_capture::recorder::finish=info,ct_capture::recorder::audio_summary=info`. The controlled
native test launchers already redirect child stderr, but the generated-window
fixture bypasses Recorder and consequently does not exercise these finish events.
An ordinary Explorer double-click without the variable creates no diagnostic file.

Do not treat an entire redirected stderr stream as content-free: other existing
application warnings can include paths, and FFmpeg writes directly to stderr.
The dedicated optional file above excludes those unrelated records.

The trace helper and its tests are platform-neutral. Native recording currently
uses it on Windows; this does not establish macOS/Linux capture support.
