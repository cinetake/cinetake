# Local automation (Windows)

`inspect` returns at most the requested `limit` rows per list. Rich clip metadata
can shorten a page to fit the unchanged 1 MiB service reply bound. Continue clips
and markers using their own returned next offsets (or their totals once complete).
Only whole rows are deferred: saved key/text projections and explicit truncation
flags stay intact, with no stored data change. At least one row from each nonempty
requested list is retained if it fits; an individually oversized row/envelope
returns `resource_limit`. Existing exact retries reuse the original page.

Open **Local automation** from the toolbar or command palette, then explicitly
share the current project. This enables one authenticated local session. Closing
the window only hides it; **Disable** revokes the session. Nothing is enabled or
stored in preferences on the next launch.

The shared session stays available while the main window is minimized or
occluded. A disconnect still revokes the session. Starting a recording
requires a visible editor.

Unapplied stored-transcript text, including in a hidden viewer, or an open
document-leave question makes mutation commands and project Open Busy. Resolve
the correction in the editor first. Inspect/grants/status remain readable; owned
recording Stop and job cancellation/retirement keep their cleanup authority.
The API cannot discard this human draft.

The window supplies a named-pipe endpoint and a secret that must be explicitly
revealed or copied. Give these to a trusted local client as `CT_AUTOMATION_PIPE`
and `CT_AUTOMATION_TOKEN` in that client's environment. Run `cinetake-cli --mcp`
for the MCP stdio adapter (protocol compatibility version `2025-11-25`). Keep its
stdout reserved for protocol messages. Do not put the secret in command arguments
or logs. No HTTP listener, shell endpoint or executable picker is involved.

The parameterless `capabilities`, `grants`, `undo` and `redo` requests accept
only their command tag; additional command members refuse. Valid wire objects
are unchanged. In particular, adding an unused clip/path field must never silently
turn a malformed request into an Undo/Redo. MCP typed argument parsing rejects
those malformed requests before exchange; no history action or ledger entry is
consumed. Direct framing retains the same shared strict request DTO.

The adapter exposes `automation_command` on the same typed service as direct
pipe clients. Start with `capabilities` and `inspect`. Requests contain API version
`1`, a decimal-string sequence starting at `"1"`, an optional document reference,
and a tagged command object. `inspect` returns the reference needed for mutations:
document owner, epoch, revision and focused composition must still match. IDs and
ticks are canonical decimal strings, including values beyond JSON's exact number
range. Root-to-focused ClipIds identify the composition; marker edits address its
timeline marker lane.

Available commands are `capabilities`, `inspect`, `inspect_captions`,
`inspect_tracks`, `inspect_clip_keys`, `inspect_media`, `inspect_media_streams`, `select_clips`, `focus_root`, `focus_group`,
`choose_audio_stream`, `edit_batch`,
`undo`, `redo`,
`grants`, `project_open`, `media_import`, `place_media`, `place_media_with_audio`, `place_media_in_focus`, `save_as`, `export_start`, `job_status`
and `job_cancel`. Windows also offers `record_start`, `record_set_paused`,
`record_stop` and `record_status`. Atomic batches allow clip renaming, movement,
splitting, ordinary deletion, timeline-marker addition/update/removal and caption
creation/text/timing/fade/Typewriter/color updates/removal, at most64 operations. They respect locks and human edits and create one Undo entry.

Clip rows from `inspect` include optional `media_binding`. New replies always
return `{"state":"not_media"}` or, for example,
`{"state":"media","media":"9007199254740993","video_stream":"3","audio_stream":null}`.
Both stream keys are required; null means no saved stream of that kind. Present
indices are canonical decimal GLOBAL file indices, never filtered ordinals.
Media with both streams null remains media. Other kinds, including groups, are
not_media without child traversal. Missing older summaries are unavailable.
This reads only stored clip fields after the existing page bound; it neither
opens/probes files nor validates availability, changes binding, exposes paths or
reads source clocks/speed. Existing reference/busy/lock/read/retry rules stay.

`inspect` also includes optional `source_clock` per requested clip: exact
`source_in` and required nullable `source_len` signed decimal tick strings, with
`speed_ppm` as a decimal U64 string. Null length is unknown; "0" is explicit zero.
PPM0 is still,1000000 normal,2000000 double. Other/group/still clips report their
own stored values without child/source traversal, derived clocks or metadata.
An older missing summary is unavailable, not zero or default normal speed.

`choose_audio_stream` takes `clip` and `audio_stream` as canonical unsigned
decimal strings, with a fresh DocumentRef. The clip must be the single actual
selection; selection/focus are never changed implicitly. Its existing global
audio binding may switch to a valid unique mono/stereo stream through the same
Properties/Generate choice path. There is no attach/detach, still/group or hidden
recognition override, and no recognition-duration cap on source editing.
The normal idle/ref/owner/lock checks and cached metadata/file observations apply.
The current admitted value returns `changed:false` without history/cancellation;
changed success returns audio_stream_chosen with the fresh document/clip/index,
one Undo and immediate old-recognition revocation. Playback/export/later generation
share the saved binding. Metadata identity assumes stable bytes, not content hashes.
The command captures metadata now; the earlier inspect response does not pin it.

`inspect_captions` adds optional `alignment`: the stored `left`, `center` or `right`.
New replies always include it; older missing fields are unavailable, never guessed
center. `set_caption_alignment` inside `edit_batch` takes `caption` and `alignment`
and changes only existing horizontal text alignment. Equal values are true no-ops.
All other style/vertical/font/color fields, text/timing/identity/import data, fade
and Typewriter stay unchanged under normal atomic rollback/Undo/retry guards.

Update an existing manual timeline marker using the ID returned by `inspect`:

```json
{"command":"edit_batch","operations":[
  {"edit":"update_marker","marker":"42","time":"352800000","label":"Reviewed chapter"}
]}
```

The time is an exact focused-timeline local tick (here0.5seconds), nonnegative
and canonical; labels are literal, at most4096 UTF8 bytes and without NUL.
Only time/label and normal marker order change. This operation does not address
clip/source/recorded markers or convert source clocks. Equal time+label is a true
admitted no-op: no setter, sorting, history or notification. Changed success uses
the ordinary scoped owner/lock/idle guards, atomic batch, retry and one Undo.
Other fields, captions and sources remain unchanged. A batch containing this
operation refuses any later reuse of a manual-marker ID removed in that batch;
this is batch-local, not a new durable allocator policy. Legacy add/remove-only
batches keep their behavior. Actual MCP/pipe inspect/update/retry/no-op/Undo and
save/reopen checks pass, as do the retained real console subprocess checks.

Read accepted captions with a current DocumentRef obtained from `inspect`, using
this command object in the normal version1 request:

```json
{"command":"inspect_captions","offset":"0","limit":64}
```

The `caption_inspection` result returns `document`, decimal-string `count`,
`scope_locked`, `captions` and `next_offset`. Each stored-order page has at most64
cues with decimal-string `id/start/end`, focused-timeline local ticks, `text`,
`text_truncated`, `has_fade` and `has_typewriter`. Text is cut only at a UTF8
boundary within1024 bytes and explicitly flagged; it is not the full original
text when truncated. No drafts, stored source transcripts or file paths are read.

New replies also include optional `fade` and `typewriter` summaries. Each
has `state` equal to `none`, `canonical` or `custom`. A canonical fade has exact
decimal-string cue-local duration ticks `entry`/`exit`; canonical Typewriter has
`duration`. An explicit constant/instant zero effect remains canonical, distinct
from absence. Custom or trim-preserved curves return only their state, without
guessed durations, raw keys or normalization. Missing fields in an older reply
are unavailable; do not infer `none` from their absence or the old booleans.

For example, explicit0/0fade and instant Typewriter appear as:

```json
{"fade":{"state":"canonical","entry":"0","exit":"0"},"typewriter":{"state":"canonical","duration":"0"}}
```

The same page/reference/UTF8/message/retry bounds remain. Classification reads
only the requested cues with the existing exact model recognizers and checked
positive cue spans. It does not alter curves, history or workers and does not
read drafts, stored sources or word times. An exact retry returns its old page.

Color inspection is optional for backward reading as well: new replies include
`colors` with the actual four-byte `foreground` and required `background` (null
or four-byte RGBA). A missing outer field from an older reply is unavailable;
never infer default colors. Missing nested background is malformed. An alpha0
array retains its original RGB bytes and is distinct from a null background.

```json
{"colors":{"foreground":[255,0,0,255],"background":null}}
```

To change only one color, preserve the other from the same fresh page and use
that page's current DocumentRef with `set_caption_colors`. An intervening edit
makes the old reference stale and refuses the write. Readback copies only the
two small style values from the requested cues; it does not change styles,
history or jobs or expose fonts/layout/source data. All old effect and cue fields
and the reference/page/text/message/retry limits remain.

This first read profile requires an idle UI and unlocked focused composition.
Busy/live typing and stale/missing references refuse without committing edits,
unlocking or cancelling other work. CaptionTrack has no independent lock;
`scope_locked` uses actual ancestor/focus state and is false on a successful
guarded read. Ordinary `inspect` still reports locks/busy without this restriction.
Project/history/selection/playhead/range stay unchanged; normal status/retry
receipts are retained. An exact retry returns its original page, not a fresh read.

Update existing accepted caption text through the same atomic batch:

```json
{"command":"edit_batch","operations":[
  {"edit":"update_caption_text","caption":"42","text":"Reviewed caption text"}
]}
```

The caption ID belongs to the focused lane. Text is literal, at most4096 UTF8
bytes and without NUL; empty text/newlines follow ordinary caption editing.
This operation changes only text, retaining identity/order/ticks, styles, fade,
Typewriter and import metadata. Ordinary current-reference/idle/lock guards apply;
it does not commit a human live edit or cancel a busy worker to gain admission.
Same text is a true no-op with no history/notification. Changed success revokes
old recognition, even if Undo restores the previous text before another frame.
Existing owned preview-range restoration through the notification still applies.
Mixed-batch failures roll back all operations; exact retries reuse the receipt.
Caption style and stored-transcript edits are outside this text operation; explicit
timing has its own operation below.

Update the exact timing of an existing accepted cue explicitly:

```json
{"command":"edit_batch","operations":[
  {"edit":"update_caption_timing","caption":"42","start":"352800000","end":"1764000000"}
]}
```

These are focused-local ticks: here0.5..2.5seconds. The ID must exist; canonical
signed-decimal values require nonnegative start and at least1ms duration under
wide checked arithmetic. Accepted values are exact, with no clamp, widening,
implicit clip binding, speech timing or duration cap. Existing scoped-group and
model validation still apply. For example, moving a cue so its preserved fade/
Typewriter key's absolute time overflows refuses even if start/end alone fit.
No general guarantee for extreme-time edits is introduced.

Only start/end and normal `(start,id)` ordering change. Identity, text, style,
import data and authored cue-local effects stay unchanged. Ordinary overlaps
are allowed. Equal admitted times do not sort, finish a live edit, create history
or notify/cancel recognition. Changed success uses the same owner/focus/lock/idle,
atomic rollback/receipt/one-Undo path; Undo cannot revive stale recognition.
Existing owned preview restoration remains, rather than universal range retention.
Actual authenticated MCP inspect/retime/retry/no-op/Undo, generated save/reopen
and held/Ready/stale-owner guards pass. No new native inference is claimed.

Set or clear an existing accepted caption's whole opacity fade explicitly:

```json
{"command":"edit_batch","operations":[
  {"edit":"set_caption_fade","caption":"42","entry":"211680000","exit":"70560000"}
]}
{"command":"edit_batch","operations":[{"edit":"clear_caption_fade","caption":"42"}]}
```

The example sets300ms entry/100ms exit. These are canonical nonnegative signed
cue-local duration ticks, not absolute/source times. Their sum must fit the
complete cue duration under wide checks; invalid values refuse without clamping.
Set explicitly replaces any authored or trim-preserved fade with the ordinary
canonical `CaptionFade::with_durations` curve. Entry/exit0/0 stores a constant
opacity1 fade; Clear removes the fade. Equal curves and clearing None are admitted
no-ops. Timing, text, identity/order, styles, import metadata and Typewriter stay.
Normal scope/idle/lock authority, batch rollback/retry, one Undo, absolute-key
validation and changed-result recognition revocation apply. There is no generic
curve/word/source-transcript API. Actual MCP/pipe, history and save/reopen checks
pass; no new fade-specific native inference or held-worker test is claimed.

Set or clear an existing accepted caption's visual Typewriter reveal:

```json
{"command":"edit_batch","operations":[
  {"edit":"set_caption_typewriter","caption":"42","duration":"211680007"}
]}
{"command":"edit_batch","operations":[{"edit":"clear_caption_typewriter","caption":"42"}]}
```

Here the duration is300ms plus7ticks. It is an exact canonical nonnegative
signed-decimal cue-local duration, at most the complete cue duration under wide
checks; invalid values refuse without clamping. Explicit Set replaces the whole
authored or trim-preserved reveal through `CaptionTypewriter::with_reveal_duration`.
Zero stores instant full text as an effect; Clear removes only Typewriter.
Equal complete effects and clearing None are true admitted no-ops. Fade, text,
timing, identity/order, styles and import data remain. Existing scoped/idle/lock,
absolute-key, atomic rollback/retry/one-Undo and notification rules apply. Actual
MCP/pipe/history/save-reopen and retained real console-entry checks pass. This
is visual text reveal, with no word/speech alignment or source-transcript editing.

Set both accepted caption colors explicitly:

```json
{"command":"edit_batch","operations":[
  {"edit":"set_caption_colors","caption":"42","foreground":[255,0,0,255],"background":[0,255,0,255]}
]}
```

Foreground and background arrays contain exactly four integer bytes0..255.
Background is required: `null` removes it; an alpha-zero array remains a present
fill. Omitting it refuses instead of silently clearing it. Equal foreground and
background are an admitted no-op. Only `style.text.color` and `style.background`
change; fonts, size, paragraph layout, all other style fields, text/ticks/id/order,
import metadata, fade and Typewriter remain. The same owner/lock/idle, atomic
rollback/retry/one-Undo and changed-notification rules apply. Actual MCP/pipe,
history/save-reopen and one literal raw frame pass, including green background
and red text. This adds no font/file or generic style/source/word editing.

Create a new caption or remove an existing one explicitly:

```json
{"command":"edit_batch","operations":[
  {"edit":"add_caption","start":"0","end":"1411200000","text":"New caption"}
]}
```

The start/end strings are focused-timeline local ticks. Start must be nonnegative,
end at least1ms later; wide checks run before CaptionTrack can clamp/widen values.
No extra duration cap or clip binding is inferred. Exact accepted times/text and
ordinary default manual style are stored. The operation result returns `caption`,
the newly assigned decimal-string ID; use that actual ID for later operations.

```json
{"command":"edit_batch","operations":[{"edit":"remove_caption","caption":"42"}]}
```

This example removes cue42 from the focused lane. Missing IDs refuse the entire
mixed batch. Both commands reuse the text, batch, document/idle/lock and receipt
limits above. New caption batches retain all initial/new IDs for that transaction;
if an intervening model operation would reuse a removed ID, the whole batch refuses
without remapping it. Batches without these new operations keep their prior policy.
Reservations are not durable or history-wide. Only an actually removed selected
caption clears that selection through normal UI cleanup; surviving caption/clip
selection and clocks remain, with existing owned-preview restoration on changes.
Undo/Redo and save/reopen use the normal project. Source files are not rewritten.

Timeline edits address the currently focused composition and reuse its normal
edit-link, saved synchronization, magnetic-track and caption behavior:

```json
{"command":"edit_batch","operations":[
  {"edit":"move_clips","clips":["10"],"delta":"352800000"},
  {"edit":"split_clip","clip":"10","time":"1058400000"},
  {"edit":"delete_clips","clips":["10"]}
]}
```

Times are signed decimal tick strings at 705,600,000 ticks per second. Here a
clip moves by 0.5 seconds and splits at focused time 1.5 seconds; deletion removes
its original left-hand ID. Split results return `created` right-hand IDs, including
cut partners. Move/delete results return their affected edit-group IDs. Lists
contain 1â€“64 unique clip IDs; an expanded edit group is also limited to 64 clips.
Movement stays on the existing tracks. Ordinary deletion leaves gaps except where
magnetic tracks normally close them; there is no extra ripple mode.

The requested split must leave both sides of that clip long enough. Missing clips,
locked tracks or ancestors, locked saved partners, overlaps and unrepresentable
clocks refuse the whole batch, including earlier operations. No destination is
silently clamped. A zero move creates no Undo step. Successful deletion removes
missing IDs from the UI selection while retaining surviving selected clips.
Retry receipts return the original created IDs without repeating the edit.

Input access also starts in the application. **Choose project to open** or
**Choose media to import** prepares a review, not an Open/Import operation. Review
the project and every listed resource, then explicitly **Approve all listed
files**, or cancel. The client receives opaque `project` and `media` IDs from
`grants`; it cannot send a filesystem path. A project approval covers its media,
recorded-pointer data, LUTs, custom cursor images and watermark resources. Missing
or refused files prevent approval. No resource decoding occurs before approval.

`project_open` requires the current document to be clean and its captured owner,
epoch/revision/focus to match. Save or discard changes through normal UI controls
first; the client cannot discard changes. Pending recording or narration adoption
also refuses automation mutations; the client cannot abandon a pending take. A document change may require approving
the input again. Open adopts the exact parsed, approved candidate rather than
rereading unchecked JSON. It replaces the document and history, sends a terminal
`opened` acknowledgement and ends the old session. Explicitly share the new
document and reconnect before further commands. If that acknowledgement is lost,
inspect the UI; do not blindly replay Open in a new session.

`media_import` starts a background job for 1â€“32 explicitly approved files. Poll
`job_status`; a queued request is not completed adoption. Its `import` result
contains per-file indexes, adopted MediaIds or errors. Each successful file adds
one Undo entry to the media bin; there is no automatic timeline placement or
multi-file rollback. Partial errors are reported as `completed_with_errors`.
Re-inspect after adoption to obtain the new revision before subsequent commands.
`job_cancel` revokes pending adoption and reports cancellation separately from
actual worker retirement. Already adopted files remain; native calls cannot be
interrupted. Retry receipts identify the same job, not a duplicate import.
Companion files are never discovered implicitly by this import route.

Project JSON is limited to 8 MiB and each approval to 128 resource files. The
runtime resource budget and the native registry are bounded at 256, with the
registry counting unique accepted paths per process. Approved resource files stay
read-only pinned until Cinetake closes, including after Disable or document
replacement; restart the app to release them. The project JSON pin is released
after Open so normal saving remains possible.

Registered media use a file-backed primary input, a refusal callback for secondary
I/O and an empty native protocol whitelist. Formats requiring secondary files or
network requests are refused. This is not an OS sandbox. Ordinary opening remains
unchanged unless that path has already been registered during this process;
pre-existing native contexts are not retroactively restricted. Filesystem and
native work still have no interruptible deadline.

Two examples below show typed `command` objects, not complete requests. Wrap each
in the version/sequence envelope described above; mutations and job commands need
the latest `document` returned by `inspect`. Replace the illustrative grant/job
IDs with the actual decimal strings from responses.

Open an explicitly approved project:

```json
{"command":"grants"}
{"command":"project_open","grant":"7"}
```

Here `"7"` is the returned `project` grant. After `opened`, the old connection
closes; sharing the replacement is a new human approval.

Import explicitly approved media, then inspect or cancel its job:

```json
{"command":"grants"}
{"command":"media_import","grant":"8"}
{"command":"job_status","job":"9"}
{"command":"job_cancel","job":"9"}
```

Here `"8"` is the returned `media` grant and `"9"` is the returned import job.
Cancel is optional, not a required step after successful completion.

File destinations are chosen in the application, never supplied by a client.
**Grant Save As** selects one new `.ctproj`; **Grant export** selects one new
`.mp4`; **Choose HTML destination** and **Choose SCORM Preview destination**
select one new `.zip` for their distinct profiles. The client receives opaque IDs
from `grants`. Its optional `export_profile` is `software_mp4`, `offline_html` or
`scorm12_preview`; an older missing profile means unavailable. All three share one
export slot: choosing a new target replaces the unused old ID. A refused choice
retains the previous target. `export_start` still takes only the grant, with no
client path, format, codec, range or caption options.

All three export profiles use the entire root/current canvas and frame rate, original
media and the shared software H.264/AAC exporter. MP4 retains its default caption
policy. HTML creates the existing offline player ZIP with TOC, accepted quizzes/
hotspots and Soft captions embedded as literal cue metadata installed in native
TextTrack/VTTCue by the player. It adds no SCORM/XML or external JS/URL input.
The UI range does not crop this fixed profile. Invalid training/caption content
refuses through normal delivery validation; a grant does not promise readiness.

Publication never overwrites an existing entry and protects project/resources,
including ordinary versus extended Windows spelling of missing paths. New-file
Save As refuses managed recovery folders; use normal Save there. Same owner/ref,
busy/live/pending, one-use/retry/status and destination pin rules remain. Cancel
retains actual worker custody through retirement; native/FS calls are not hard
deadlines. A completed file may already exist when late cancel arrives. Job status
distinguishes completed/running/cancelling/cancelled/failed; only the latest job
is retained. No document/history/selection/playhead change follows from export.

## One approved region take

In **Local automation**, choose a physical screen region and a managed output
folder, review the display, pixel rectangle and folder, then select **Approve
once**. Approval alone creates no capture. It authorizes one fixed 30 fps take
with a countdown and recorded cursor data. Microphone, system audio, webcam
and keystrokes are off. The approved region must still match the display
geometry when capture starts. Cancel the approval or disable sharing to revoke it.

```json
{"command":"grants"}
{"command":"record_start","grant":"12"}
{"command":"record_status","recording":"13"}
{"command":"record_set_paused","recording":"13","paused":true}
{"command":"record_set_paused","recording":"13","paused":false}
{"command":"record_stop","recording":"13"}
```

`record_start` consumes the returned `recording` grant and requires the latest
document reference. Use the returned take ID for the other recording commands.
Pause and resume request a desired state. Stop remains safe to repeat during
finalization and after completion. Use a new sequence for each status poll.
Disconnect, Disable and closing the recording bar stop only the session's own
take. Startup can still be retiring after revocation. If capture output arrives
after a startup stop, the managed recovery path retains it. A completed take is
placed and checkpointed through the ordinary recorder path, with one Undo.

Focused Windows checks use generated media and a device-free recorder. Native
region capture, the folder picker and external MCP hosts need separate acceptance.

Each new request advances the sequence by exactly one. An identical retry returns
its existing receipt; a conflicting payload or expired receipt is refused. Busy
and other accepted errors also consume their sequence. The ledger retains at most
128 receipts and 8 MiB of serialized payload, not a crash-durable transaction log.
Requests/replies are capped at 1 MiB, inspection pages at 64 entries. Reconnect is
deliberate: after a successful client disconnect or document replacement, enable
a new session and obtain new credentials. Do not automatically retry mutations in
a new session.

The pipe rejects remote clients and uses the current Windows logon SID plus a
fresh random secret. This is local authorization, not a sandbox against programs
already running as the same user. The current project and its already-open
resources are explicitly shared; additional input files require the approvals
above. Approved destination directories are pinned during use. No broader
filesystem permission is granted. Other platforms, external MCP applications and
adversarial same-user processes remain outside this increment's acceptance.

## Focused track metadata and edits

`inspect_tracks` takes a fresh current DocumentRef, canonical decimal-string offset
and limit1..64. It pages the raw focused timeline in saved order, without probing
files, validating sources or expanding child compositions. Each row returns saved
TrackId `id`, positional `track_index`, stored nullable `name`, `name_truncated`,
raw `locked`/`hidden`/`muted` flags and `clip_count`. Names are UTF8-safely bounded
to1024 bytes; a truncated observation must not be mistaken for a complete name.
Null/default is distinct from an explicit empty name. Metadata reads remain inert
during busy/locked/live-edit states; raw row locks do not imply ancestor permission.

`rename_track`, `set_track_muted` and `set_track_hidden` are normal `edit_batch`
operations targeting a unique saved TrackId, never `track_index`. Name is required
and explicitly null or a literal string<=4096UTF8 bytes without NUL; null resets
the default, while empty/whitespace strings remain literal. Each flag requires its
named boolean. Writes refuse duplicate/missing/locked targets and stale/busy
contexts, with normal rollback, retry and one Undo. Same-value admitted edits add
no history or cancellation. Only the requested fields change; no automatic unlink,
track reorder or other-field normalization occurs. Later recording-kind heuristics
naturally observe the saved track name, as in ordinary naming. InspectTracks
requires prior bootstrap through existing `inspect`; it never changes selection.

## Checked clip speed

`set_clip_speed` is an ordinary atomic `edit_batch` operation requiring `clip`
and `speed_ppm` as canonical unsigned decimal strings. PPM must be100000 through
10000000 (0.1x through10x);0/still, floats and clamped values refuse. The exact
saved ClipId must identify ordinary moving Media with a known source length in
the focused composition. Every existing edit/saved-sync partner must qualify,
at most64; locked or unsupported partners are never silently omitted.

The shared model owns frame-grid fitting, duration, keys, captions and normal
magnetic/ripple consequences. A read-only checked admission refuses uncertain
time/grid/source/key support or sync re-placement before publishing a private
copy. This does not promise every valid near-limit clock, change the ordinary UI
speed policy or impose recognition's duration cap. No file is probed or decoded.

The result returns the named `clip`, exact `speed_ppm` and `speed_clips`: the speed
target closure, rather than every ripple follower. An equal qualified choice is
a real no-op; a locked equal choice refuses. Other batches retain normal stale,
scope, pending-work, rollback/retry, old-result revocation and one-Undo guards.
Stored source trim and stream bindings remain. Generated declared-media checks
exercise actual MCP, readback, Undo and save/reopen; they do not claim decoding
or an additional audio/video quality measurement.

## Whole-track gain

`set_track_gain` inside `edit_batch` requires the saved `track` ID and
`gain_millidb`, a canonical signed decimal string from-60000 through12000. The
minimum stores linear0 (silence); all other values use the ordinary timeline
conversion from milli-decibels to linear gain. For example,"-6000" is-6dB and
"0" is unity. It changes only whole-track volume, preserving the separate muted
flag, ducking, clip envelopes and source clocks. Unique focused IDs, locks even
on equal values, current-reference/idle guards, rollback, retry and one Undo apply.
Equal resulting gain is a true no-op without history or old-result cancellation.

New `inspect_tracks` rows also contain `gain`: `{"state":"finite",
"linear_gain":"0.5"}` or `{"state":"invalid"}`. The string is the exact saved
finite f32 display, including distinct"-0" and unusual finite negative values.
It is linear gain, not dB/milli-decibels, and is never rounded to the edit grid.
Invalid reports only a raw nonfinite value; it is no permission or validity
decision. An older missing gain is unavailable, never default unity or zero.
Reads do not normalize, touch sources or alter history, including busy/locked
metadata reads. An exact sequence retry retains its original page. The actual
authenticated MCP edit, readback, one Undo/Redo and normal save/reopen are checked;
this adds no hearing or new audio-render measurement claim.

## Track camera follow and explicit clip names

`set_track_camera_exempt` is an ordinary atomic edit with required saved `track`
and boolean `camera_exempt`. It changes only the existing whole-track camera flag:
true excludes the track from the composition camera, false follows the normal
camera. Existing renderer/layout rules still determine the actual picture; this
does not create an absolute screen pin or rewrite placements, keys or recipes.
Unique focused IDs, local/ancestor locks including equality, current-reference/
busy/live-edit guards, changed-only notification, rollback/retry and one Undo apply.

New `inspect_tracks` rows include `camera_exempt` as the exact saved boolean.
A missing older field is unavailable, never default false. It is raw metadata,
not permission or a guarantee of visible effect. Bounded busy/locked reads stay
inert, without expanding child/source data or finishing human gestures.

`rename_clip` requires `name` to be present: use an explicit literal string or
null to clear the saved name. Omission, wrong types and unknown edit members
refuse. Valid Rust Option<String> calls and serialized null/string payloads stay
the same; project Clip.name remains optional on disk. MCP argument refusal does
not consume the service sequence or history. The actual authenticated path checks
malformed requests followed by explicit-null clear/retry/no-op and one Undo.

## Exact inspection context

New `inspect` replies include three optional backward-reading summaries. Missing
fields in older replies are unavailable, never default30FPS/zero/no selection.
All use the existing focused document reference and ordinary inert metadata read.

- `frame_rate` contains required canonical unsigned-string `num` and `den`, copied
  once from the current editor rate. For example,"30000"/"1001" is not rounded
  to29.97 and"60000"/"2002" is not reduced. This is not source-media FPS, a new
  frame-rate edit or validation of raw zero metadata. Existing canvas is unchanged.
- `view` contains exact signed-string `playhead` and required nullable `range`.
  A present range has required `start`/`end` local focused-timeline tick strings.
  These are the actual UI state, including a currently owned preview range;
  no source/container clock, shown preview time or audible player position is
  inferred. Raw reversed/extreme metadata stays literal, without normalization.
- `timeline_end` is `{"state":"known","time":"..."}` or
  `{"state":"invalid"}`. It follows the existing focused Timeline::end policy:
  each track's last clip end (empty0), max across tracks (none0), then max of
  accepted caption end. Markers, view/playhead, range, child/source duration and
  an arbitrary max-all-clips policy do not enter it. Every evaluated last-clip
  addition is checked; an unrepresentable tail is invalid even if another track
  dominates. Known is an observation of that policy, not project-validity proof.

Reads add no history, workers, source access or human-gesture completion. UI view
changes need not revise the model. An identical sequence retry intentionally
returns its original context; use a new sequence for a current observation.
Actual authenticated MCP and retained CLI subprocess checks cover the connected
reader, focus, busy/locks, current references and preserved project/history.

## Constant picture opacity and saved sync identity

New Inspect clip rows have optional `opacity`, always present in new replies.
`{"state":"constant","value":"0.5"}` contains the exact saved finite f32
string, including distinct `-0` and finite raw out-of-range values. `invalid`
reports a nonfinite constant. `custom` means authored keys are present; no keys,
curve validity or playhead/center sample is inferred. Older omission is unavailable.
Each row also includes optional `sync_identity:{"sync_group":null}` or a canonical
unsigned ID string. Nested `sync_group` is required. Explicit null, stored0 and
large IDs remain distinct. This raw field is not a partner closure, durable external
identity, source equality, project validity or permission. Edit links, locks and
command context can change actual partner behavior; null does not prove no partners.
Both reads observe only requested containing clips with existing page/retry bounds.

`set_clip_opacity` is an atomic edit with required `clip` and `opacity_ppm` strings,
where PPM0..1000000 maps to ordinary f32(ppm)/1000000. It addresses one unique
focused picture ClipId using the existing Properties `has_video` eligibility,
including annotation region effects. Audio-only/streamless media and any authored
opacity keys (even one equal key) refuse before equality. Local/ancestor locks,
current owner/reference/focus, busy/live/pending and batch rollback rules remain.
Only constant opacity.value changes; no curve/partner/timing/source/selection edit.
Equal resulting f32 is a true no-op, retaining negative zero/history/workers.
A changed batch is one Undo with ordinary notification. The new authenticated
write/Undo/Redo/readback and normal save/reopen checks pass. These operations do
not add a renderer policy, source-alpha conversion, raw curve API or native access.

## Constant picture pose and caption emphasis

`set_clip_position` requires a saved `clip` and both signed canonical integer
`x_millipixels`/`y_millipixels` strings, each within-100000000..100000000. The
pair stores authored canvas-pixel offsets using ordinary f32(integer)/1000.
`set_clip_scale` requires unsigned `scale_ppm`10000..20000000, storing a uniform
factor0.01..20. `set_clip_rotation` requires signed `millidegrees` within
-3600000..3600000, storing degrees using f32(integer)/1000. These match the current
Properties ranges. Integers remain exact on the wire; stored f32 values can alias
near large magnitudes, so different inputs may produce a real no-op.

Each operation addresses one unique current-focused picture ClipId with the
existing `has_video` profile. Authored keys in that operation's channel refuse
before equality, even one equal key; other channels may remain animated. Locks,
stale/owner/live/pending guards, atomic rollback/oneUndo/retry remain. Only the
addressed constant base value changes, with no curve, source, partner or time edit.
Equal resulting f32 values retain existing signed-zero bits and add no history.

New `inspect` clip rows include optional `pose`, always present in new replies,
with required `position`, `scale` and `rotation`. Each is independently `constant`,
`custom` (keys exist) or `invalid` (nonfinite keyless base). Constant `value` is
one exact finite f32 string, or exactly two strings for position. Scale is a factor;
rotation is degrees. Raw finite unusual values and-0 stay literal. No key scans,
curve-validity check, center/playhead evaluation or effective world/camera pose is
inferred. Older missing pose is unavailable; raw observations do not grant edits.

`set_caption_emphasis` requires the saved `caption` plus explicit boolean `bold`
and `italic`. It changes only those accepted-cue font flags on one unique ID.
Same flags are a true no-op; normal scope/owner/ref/live/lock/rollback/Undo rules
remain. `inspect_captions` includes optional `emphasis` with both required flags.
New rows copy saved requests; old missing data remain unavailable, not false.
No font lookup or available-face guarantee, family/size/alignment/text/timing/
fade/Typewriter/import-data change is introduced. Actual authenticated mixed pose
batch/readback/Undo and caption set/read/retry/rollback/save-reopen pass.

## Approved imported media catalogue and root placement

`inspect_media` requires a current document reference, canonical unsigned `offset`
and limit1..64. It pages the root project's saved media in stored order, including
while a child is focused. Rows contain IDs, UTF8-bounded names, raw duration and
kind/still metadata, first saved GLOBAL video/audio summaries and stream counts.
No filesystem/codec probe, source path, cursor path or whole stream list is exposed.
First-video dimensions/rotation/FPS are declared metadata, not a decoded picture
or a normalized display size. Empty/unknown members are explicit null; omission
does not silently mean an absent stream. All current-reference/retry bounds remain.

`ready` only observes runtime cache status. `current_import` means a matching
successful approved G8 import snapshot in this enabled session, not destination,
codec or general placement permission. Model/history changes can leave these
observations changed without invalidating every old receipt: use a new sequence
for a new page. Only successful adoption records source authority; failed, stale
and cancelled imports do not. The runtime ledger is bounded to256 entries across
batches and is not saved. Disable/new session loses this source-use ledger; the
existing process-lifetime file pins remain. Merely listed/loaded media metadata
and a bare project-open grant cannot manufacture this import authority.

`place_media` requires explicit `media`, existing saved `track` and nonnegative
root local tick `at`, all canonical decimal strings. This first profile needs
root focus, a unique unlocked nonmagnetic track and a free checked span. It never
adds a track, repacks followers or silently changes captions/partners. It uses the
ordinary fresh media-clip builder: source_in0, first declared GLOBAL bindings,
known positive audio/video duration or ordinary5s still duration. No speech
600/60-second cap is borrowed. First audio is mono/stereo; malformed/cross-kind
indices, unsupported recording/cursor/drawing metadata and mismatched/nonReady
cache observations refuse. Existing timeline validation and checked source/end
conditions apply; this does not establish complete decode/EOF or every-codec
support. Selected-stream/container clock conventions remain the ordinary path.

Current owner/reference/live/pending/import/export guards remain. Success inserts
one editable clip in one ordinary Undo and returns its fresh reference/IDs/times,
preserving existing media and old timeline content. No explicit selection/seek/
range action is added; ordinary owned-preview teardown may restore its prior range.
The model insert runs privately; incidental caption-follow/normalization/partner
changes refuse before publication. Normal structural-ID bookkeeping advances;
it is not a durable exactly-once or no-allocation-on-refusal guarantee. Exact
retry reuses its receipt. Source files are not rewritten. Ordinary UI placement
and its broader behavior stay unchanged; generated tests do not establish native
picker/capture/hearing, arbitrary project-media reuse or platform acceptance.

## Explicit current-view selection and root navigation

`select_clips` takes required `clips`:0..64 unique canonical decimal-string IDs,
each uniquely existing in the current focused timeline. Supplied order is kept;
empty clears. It clears caption selection through ordinary UI helpers, never
expands links/groups or edits model/history. Local locked content remains selectable
for inspection; no edit permission follows. Existing scope locks, current refs,
live/pending/job/keyboard guards apply even to equality. An identical ordered clip
vector with no selected caption is a true no-op. Changed selection runs the existing
sticky ownership hooks; ordinary preview teardown may restore its previous range.
It performs no explicit seek/range edit. `selection_changed` returns document/changed.

Inspect's existing `selected_clips`/`selection_truncated` stay the bounded raw ID
list, including malformed stored UI observations. Optional `selection` adds only
canonical decimal `clip_count` and required nullable `caption`. Null is no selected
caption; stored0 is distinct, and missing older summary is unknown. This does not
resolve or grant authority for IDs. UI selection can change without model revision:
use a fresh sequence to observe it; exact retries retain their original observation.

`focus_root` takes no other command members. Ordinary GroupTabs navigation restores
the root local view, pauses playback and retires owned previews/source actions.
It changes actual navigation revision/focus, never model/history/dirty. It does not
copy child-local times/selection into root. Root equality is a guarded no-op with no
pause/hooks. Locked child scopes refuse conservatively. An unrepresentable evaluated
root end refuses before navigation. `focus_changed` returns document/changed.
Fresh refs are required after navigation; exact retry never navigates again.
Both commands extend the same authenticated `automation_command` tool; no arbitrary
focus path/action, source permission, playback start or device access is provided.

## Seek a paused focused timeline

`seek` requires the current document reference and canonical nonnegative signed
decimal-string `time` ticks. Time is local to the current focused timeline,
from0 through its checked end inclusive. The command does not infer frames,
snap, round, clamp or reinterpret source-media clocks. Invalid/unrepresentable
timeline ends refuse before any seek.

Only a paused timeline without media preview, owned editing/audition or another
busy operation qualifies. The ordinary current owner/ref/focus and admission
guards remain. A real change updates the actual timeline player and UI playhead;
it does not start playback, edit selection/range, alter project/settings, finish
an edit or add history. `seeked` returns the actual document, exact time and
`changed`. Admitted same-position requests are no-ops. Exact retries return the
original receipt without seeking again, even after a later successful seek.
Fresh Inspect `view.playhead` observes the current raw UI time; older inspection
receipts retain their original snapshot. No new decoder, output or device grant
is provided.

```json
{"command":"seek","time":"352800007"}
```

## One-level group focus and ordinary empty tracks

`focus_group` takes required canonical unsigned `clip`, resolving exactly one
saved Group in the CURRENT focused timeline. The existing path must itself be
unique Group ancestry; local/ancestor locks, the existing depth bound, unsupported
destinations and an unrepresentable evaluated child end refuse. Normal GroupTabs
opening runs once, restoring that child's local view and pausing/retiring previews
as usual. `group_focused` returns clip and the actual fresh document. No arbitrary
path, row/global search, implicit climb or source approval is introduced. Fresh
refs interpret even a repeated numeric ID locally one level deeper; exact retry
keeps its old receipt without entering again. Existing owner/UI/job guards apply.

`add_track` inside edit_batch has no other members. It appends one ordinary new
empty track to the focused composition and returns `{"edit":"add_track", "track":"ID"}`.
Use inspect_tracks for its saved order/default metadata; existing rename_track can
name it in later work. Normal scoped atomic rollback/oneUndo, change notification,
locks/current refs/live/pending/job/keyboard and retry rules remain. No index/name
argument, removal/reorder, selection or automatic media placement is implied.
Default flags and loaded/pending-ID handling are exactly the ordinary model path,
not a durable/global/external identity or no-allocation-on-refusal guarantee.
Media placement retains its separate root-only approved-import profile.

## Raw source streams and explicit fresh-clip audio choice

`inspect_media_streams` requires a current document, unique saved root `media`,
canonical unsigned `offset` and limit1..64. It returns media_streams_info with
document/media/stream_count/streams/next_offset. Rows are stored videos then audios,
never sorted/renumbered filtered ordinals: `kind` is video/audio and `index` is the
saved GLOBAL file index. Video rows retain width/height/rotation and required
nullable frame_rate; audio rows retain rate/channels. Both expose required nullable
literal title and title_truncated, UTF8-bounded to1024bytes. Null and empty differ.
It reads only metadata, also under busy/locks; no path/source open/probe/validation
or source permission is granted. Malformed/duplicate stream metadata can be read
without becoming placement permission; ambiguous media IDs refuse lookup.

`place_media_with_audio` requires media/track/at plus `audio_stream`, all canonical
decimal strings; at is nonnegative signed64 local ROOT ticks. Same approved-success
import/Ready/cache/source/free nonmagnetic root-track/owner/ref/live/jobs/locks and
oneUndo/retry rules as place_media. It creates an ordinary fresh moving Audio/Video
clip, choosing one existing GLOBAL mono/stereo stream (positive rate/channels),
keeping first video and ordinary source clocks/duration. Other unsupported audio
layouts may remain declared; invalid/duplicate/cross-kind indices still refuse.
No still/None/attach/detach/fallback or speech duration limit. The saved binding is
shared by playback/export/later recognition, not a recognition-only override.
Existing media_placed returns the new clip; fresh Inspect reads its saved binding.
Default place_media keeps its exact first-stream behavior. Existing notifications
remain: no explicit UI seek/range action, while owned previews may restore ranges.

## Bounded placement inside an existing composition

New Clip rows include optional `group`: state not_group, or group with direct
track_count/clip_count, required nullable raw canvas_override and checked old-policy
timeline_end. Older missing summaries are unknown. This expands no nested IDs or
files, inherits no canvas/permission/validity and never changes the document.

`place_media_in_focus` requires media/track/at and an explicit audio object:
`{"mode":"first"}` or `{"mode":"global","index":"2"}`. No other members/nulls.
Focus must already be a saved non-root Group; track and at refer to that CURRENT
composition, never Root rows/source clocks. First retains ordinary default/still
rules; Global retains moving mono/stereo choice. Existing media_placed carries
local start and the actual focused reference. Current successful-session source
authority, Ready/cache, owner/ref/path, locks/live/pending/jobs/keyboard and exact
retry rules remain. One normal scoped edit/Undo, no implicit focus/track creation.

The incoming end must stay within the existing checked composition end. The whole
Root must already be a safe fixed point of normal Group-length refresh. Stale or
unrepresentable wrapper/source/sibling clocks refuse before unchecked old helpers;
no repair/resize/normalization is performed. Local insertion preserves old captions,
camera, clips and partners; the unchanged merge then preserves parent wrappers.
This bounded profile can refuse an unrelated stale Group and cannot grow an empty
composition. No global Time/Speed policy, arbitrary path, source approval, ASR cap,
cached old Clip writeback or broader extreme-edit guarantee is introduced.
Old Root placement commands retain their exact scope/refusals. There is no explicit
seek/range action; ordinary owned-preview teardown may restore its earlier range.

## Remove an empty saved track

`remove_track` inside edit_batch takes exactly one canonical saved `track` ID in
the current focused timeline. Only a unique unlocked empty track is removable.
The ordinary model removal must leave exactly the old track vector minus that
row; any remap or normalization side effect refuses atomically. Nonempty content
is never recursively deleted, and no replacement track, selection or navigation
is implicit. Non-root removal also requires the whole Root to be a safe checked
Group-refresh fixed point; stale or unrepresentable wrappers refuse unchanged.
The existing owner/ref/idle/live/locks/rollback/oneUndo/retry rules apply. The result
returns the removed TrackId; InspectTracks observes remaining IDs and positions.
This compares input-sized private candidates; it is not a constant-cost edit.

## Insert a track above or below an existing track

`insert_track` inside edit_batch requires only canonical saved `anchor` and strict
string `side`: `above` or `below`. Above inserts at that anchor's current index+1;
Below at its current index. The anchor must be unique in the CURRENT composition.
Like the existing UI commands, a locked anchor is valid because it is unchanged;
scope and ancestor locks still refuse. Ordinary add_track supplies IDs and default
settings, without inheriting the anchor's name, flags, audio, camera or contents.
The result returns the new saved `track` ID. InspectTracks shows its actual order.
Non-root batches require the existing checked Root Group-refresh fixed point.
Owner/ref/idle/live/rollback/oneUndo/retry guards and normal change hooks remain.
No raw index, custom label, arbitrary focus or selection/navigation command is
introduced. The existing append-only add_track command retains its exact behavior.

## Move an existing track above or below another track

`move_track` in `edit_batch` requires canonical saved `track` and `anchor` IDs
plus strict `side`: `above` or `below`. Both must identify different unique tracks
in the CURRENT focused timeline, whether Root or an already focused Group.
Above places the existing track immediately after the anchor in saved order;
Below places it immediately before. The source, anchor and every crossed track
must be unlocked, even when the requested order is already present. The affected
span is limited to64 tracks. No row index, implicit focus, new track or clip move
is introduced. Saved track contents and flags travel with the existing ID.

The existing owner/ref/idle/live/ancestor-lock, checked non-root merge, atomic
batch and retry rules apply. An admitted unchanged order is a true no-op. A real
reorder uses ordinary `Timeline::move_track` and one Undo for its batch; it can
change visible compositing order. The result returns the moved saved TrackId;
`inspect_tracks` shows the resulting raw order. Exact retries retain their
original receipt without moving again. The command makes no explicit selection,
playhead, range or clipboard change; normal owned-preview restoration still
applies when existing change hooks retire a preview.

## Group ordinary clips and ungroup a neutral wrapper

`group_clips` in `edit_batch` requires explicit unique canonical `clips` IDs in
the CURRENT focused timeline,1..64 ordinary Media/Color leaves. Supply complete
edit/saved-sync partners; the service neither expands the list nor includes
unselected interleaving content. This first profile requires at most64 focused
tracks and no existing local Group. The existing model's grouping boundaries,
camera/audio ownership and lock checks remain. Static overlapping caption parts
move into the child clock normally; parent timeline markers stay on the parent
clock. Animated caption Fade/Typewriter state is outside this first profile.
The result returns the new saved `group` ID. Grouping does not select or enter it.

`ungroup_clip` requires one unique canonical `clip` ID for an existing neutral,
full-window Group: source-in0, normal speed, duration/source length equal to child
end, no composite style/audio/transition/cursor processing or alternate canvas.
Its parent track must be visible, unmuted, volume1, nonmagnetic and without ducking;
all child tracks must be unlocked. The local timeline admits at most65 tracks
and no sibling Group; the nonempty child admits at most64 tracks/64 ordinary
Media/Color leaves. Wrapper markers or timed layouts refuse. Unsupported
nesting/retiming/flattening refuses. The normal
model returns fresh created leaf IDs, not an original-ID restoration guarantee.
Caption/event clocks follow the existing model; `inspect` reads the resulting IDs.

Both operations retain fresh owner/ref/idle/live/pending/local-and-ancestor-lock,
checked non-root merge, atomic rollback, one Undo per changed batch and exact retry.
Removed current clip/marker/caption selections are pruned through normal cleanup;
there is no automatic replacement selection, focus/navigation or clipboard write.
No explicit playhead/range edit is made; ordinary owned-preview restoration can
still run through existing change hooks. This exposes a conservative existing
Group workflow, not general transformed/retimed composition flattening or new
source/decoder/rendering behavior.

## Read and set a static picture crop

New clip rows add optional `crop`: state constant with four canonical finite f32
strings in `value` (left/top/right/bottom), custom when keys exist, or invalid for
nonfinite static data. Older absence is unknown. Finite legacy out-of-range and
signed-zero values remain literal observations, not validity or edit permission.
No source lookup, key scan or time sampling is performed for this field.

`set_clip_crop` inside edit_batch requires `clip`, `left_ppm`, `top_ppm`,
`right_ppm`, `bottom_ppm`, all canonical unsigned strings. Each edge is0..950000;
opposing sums must be<=990000. The existing fraction representation is written
once, without clamping. The current clip must be unique, unlocked and a picture
other than Annotation. Any authored crop keys refuse, even for apparently equal
values. Explicit four-edge replacement can repair an invalid legacy static crop.
True f32 equality keeps the original bits and creates no history/cancellation.
Normal owner/ref/idle/live/locks/rollback/oneUndo/retry and change hooks apply;
non-root batches also require the existing checked Group-refresh fixed point.
There is no explicit seek/range/selection action; real changes can retire an owned
preview and restore its earlier range through the ordinary application hooks.

## Read and set static clip volume

New clip rows add optional `audio_gain`: constant with a required canonical finite
f32 `linear_gain` string, custom if any volume keys exist, or invalid for nonfinite
static data. Older absence is unknown. Signed zero and finite legacy values are
raw observations, without source lookup, curve sampling or edit permission.

`set_clip_gain` inside edit_batch requires canonical unsigned string `clip` and
`gain_ppm`0..4000000. Gain1000000 is unity;500000 is half linear amplitude.
The value is integer cast divided by1000000 as f32; no clamping or floating wire
arguments. It resolves one unique current unlocked audio-capable clip. Authored
volume keys refuse, even for apparently equal values. Only `audio.volume.value`
changes, preserving fades/effects/pitch/keep_pitch and all source/time fields.
True f32 equality preserves bits/history/async ownership; explicit valid input
can repair legacy static values. Existing atomic batch, fresh owner/reference,
busy/live/pending, local/ancestor locks, focused-Group fixed point, one Undo and
exact retry rules apply. Changes use ordinary preview retirement hooks. Original
source speech recognition remains before clip effects. No new output grant exists.

## Read and set saved clip fades

New clip rows add optional `audio_fades` with required `fade_in` and `fade_out`
canonical signed tick strings. These are raw saved values, including negative or
oversized legacy data; older absence is unknown. This is not effective DSP length,
source availability or edit permission. Inspection performs no key/source scan.

`set_clip_fades` inside edit_batch requires `clip`, `fade_in` and `fade_out`.
The current clip must be uniquely identified, unlocked, audio-capable and have a
positive duration. Each requested tick count must be0..that duration. Both values
are stored together, without conversion/clamping; their sum may exceed duration
as in Properties, with the unchanged mixer fitting them proportionally. Volume
keys do not block these distinct fields and remain exact. Only the two fades
change. True equality is a no-op. Existing current-owner/ref/live/locks/pending,
atomic rollback, one Undo, exact retry and focused-Group fixed-point rules apply.
Undo/Redo remain ordinary UI history actions, including linked-selection sync.
No new DSP curve, output grant, partner edit or source-ASR transformation exists.

## Read and set clip pitch

New clip rows add optional `audio_pitch`: finite with required canonical finite
f32 `semitones` string, or invalid for nonfinite saved data. Older absence is
unknown. Raw signed zero/out-of-range legacy values remain observations without
source lookup, normalization or edit permission. Pitch has no animation keys.

`set_clip_pitch` inside edit_batch requires canonical unsigned `clip` and signed
`millisemitones` strings in -12000..12000. The saved f32 is integer cast divided
by1000, without clamping. It resolves one unique unlocked current audio-capable
clip. Only `audio.pitch` changes. Volume keys are allowed and preserved, along
with fades/effects/keep_pitch, speed, source/stream/time/sync and all other fields.
True equality retains bits/history/async ownership; valid explicit replacement
can repair a legacy scalar. Normal fresh owner/ref/live/locks/pending, rollback,
one Undo, retry and focused-Group fixed-point guards apply. This does not change
keep_pitch, DSP policy, original-source recognition or output-path permissions.

## Read and set the existing clip limiter

New clip rows add optional `audio_limiter`: `none`, `finite` with canonical raw
finite f32 strings `ceiling_db` and `release_ms`, or `invalid` for nonfinite saved
settings. Older missing is unavailable. Raw finite legacy values are observations,
not a validation, source-readiness or editing-permission promise.

`set_clip_limiter` in `edit_batch` requires canonical `clip`, signed
`ceiling_millidb` in -24000..0 and unsigned `release_ms` in1..1000. It replaces only
the existing limiter settings with ceiling f32(integer)/1000 dB and release
f32(integer) milliseconds, without clamping. `clear_clip_limiter` requires only
the clip and stores None. A unique unlocked current audio-capable clip and normal
owner/ref/idle/live/pending/ancestor/focused-Group guards are required even for
equality. Equal admitted settings or clearing None is a no-op; changed batches
use ordinary notification, atomic rollback, one Undo and exact retry.

Volume envelopes, fades, other effects, pitch/keep_pitch, source streams/clocks,
partners and all other saved fields remain. The existing mixer limiter supplies
its existing look-ahead/compensation behavior; no new DSP algorithm, hearing or
general audio-quality claim, original-source ASR change or output grant is added.

## Read and set the existing clip compressor

New clip rows add optional `audio_compressor`: `none`, `finite` with canonical raw
finite f32 strings `threshold_db`, `ratio`, `attack_ms`, `release_ms`, `makeup_db`
and `knee_db`, or `invalid` if any saved value is nonfinite. Older absence is
unavailable. Raw finite legacy settings do not imply validated ranges, source
readiness or permission to edit.

`set_clip_compressor` in `edit_batch` requires canonical `clip` and all six
settings: signed `threshold_millidb` in -60000..0, unsigned `ratio_milli` in
1000..20000, `attack_micros` in100..200000, `release_ms` in10..2000, and
`makeup_millidb`/`knee_millidb` in0..24000. Threshold, ratio, attack, makeup and
knee store f32(integer)/1000 in their existing model units; release stores
f32(integer) milliseconds. No clamp or partial/default update is performed.
`clear_clip_compressor` requires only the clip and stores None. Only that effect
slot changes; the limiter, envelopes, fades, other effects, pitch/keep_pitch and
source/stream/time fields remain.

The unique current audio-capable clip must pass the existing owner/ref/idle/live/
pending/local-and-ancestor-lock and focused-Group guards, including equality.
Equal admitted settings or clearing None is a true no-op. Changed batches use
ordinary notification, atomic rollback, one Undo and exact retry. This exposes
the existing compressor and its existing mixer behavior; it introduces no DSP
algorithm, hearing/general quality claim, original-source ASR change, device
access or output grant. Existing limiter and ducking controls are unchanged.

## Read and set existing clip noise removal

New clip rows add optional `audio_noise_removal`: `none`, `finite` with the
canonical raw finite f32 string `amount`, or `invalid` for nonfinite saved data.
Older absence is unavailable. Raw finite legacy values do not imply supported
ranges, source readiness or editing permission.

`set_clip_noise_removal` in `edit_batch` requires canonical `clip` and unsigned
`amount_ppm` in0..1000000. It stores f32(integer)/1000000 in the existing amount,
without clamping. Explicit0 stores Some(0), which remains a finite read state
and differs from None even though the existing processor bypasses it.
`clear_clip_noise_removal` requires only the clip and stores None. Only this slot
changes; compressor/limiter and other effects, volume envelopes, fades, pitch,
keep_pitch and source/stream/time fields remain.

The unique current audio-capable clip must pass the ordinary owner/ref/idle/live/
pending/local-and-ancestor-lock and focused-Group guards, including equality.
Admitted equal settings or clearing None are true no-ops. Changed batches use
ordinary notification, atomic rollback, one Undo and exact retry. This exposes
the existing denoiser and its existing processing-rate/compensation path; it adds
no model acquisition, DSP algorithm, quality/hearing or raw-delay guarantee,
original-source ASR change, device access or output grant.

## Read and set existing clip Leveling and Normalize targets

New clip rows add optional `audio_levels`, containing independent saved `leveling`
and `normalize` states: `none`, `finite` with a canonical raw f32 string `value`,
or `invalid` for nonfinite saved data. Older absence is unavailable. These are
stored targets, including any legacy coexistence; inspection performs no source
measurement, loudness analysis, validation or permission inference.

`set_clip_leveling` in `edit_batch` requires canonical `clip` and signed
`target_millilufs` in -36000..-6000; `set_clip_normalize` requires `clip` and signed
`peak_millidb` in -24000..0. Both store f32(integer)/1000 without clamping. Like
Properties, setting Leveling clears Normalize and setting Normalize clears
Leveling. `clear_clip_leveling` and `clear_clip_normalize` require only the clip
and clear only the named slot, preserving the other one. All other audio effects,
envelopes, fades, pitch/keep_pitch, source streams/clocks and saved fields remain.

A unique current audio-capable clip and normal owner/ref/idle/live/pending/local-
and-ancestor-lock and focused-Group guards are required even for equality. An
equal target is a true no-op only when the opposite slot is already None;
clearing an absent named slot is a no-op. Changed batches retain ordinary
notification, atomic rollback, one Undo and exact retry. Actual playback/export
uses the existing measurement/cache/mixer path; the setter itself performs no
source I/O or analysis. No DSP, loudness/hearing-quality, acquisition, device,
original-source ASR or output-permission policy changes are introduced.

## Read and set existing picture transitions

New clip rows add optional `transitions` with required nullable `start` and `end`.
Each present value contains `kind`, raw canonical signed tick `duration` and
required nullable `easing`. Older missing outer state is unavailable; raw legacy
durations are not fitted or validated by inspection.

`set_clip_transition` in `edit_batch` requires canonical `clip`, strict `edge`
(`start`/`end`) and a complete `transition`. Its `kind` is a tagged object, for
example `{"kind":"fade"}`. Families are `fade`, `fade_through_black`,
`fade_through_white`, `slide`, `push`, `wipe`, `zoom`, `iris`, `blur`, `cube` and
`page_flip`. Slide/Push/Wipe/Cube/PageFlip additionally require `direction`:
`left`, `right`, `up` or `down`; other families accept no direction. `easing` must
be explicit null for the existing historical easing or one of `linear`, `ease_in`,
`ease_out`, `ease_in_out`, `hold`. Write duration is an exact positive focused-
timeline tick string, at most7056000000 ticks and at least the existing1ms model
minimum. No duration clamp or silent fit is accepted; insufficient room beside
another transition refuses atomically.

The unique unlocked current picture clip follows the existing model pairing
rules: setting an edge touching an adjacent visual clip updates the opposite
edge too. `clear_clip_transition` takes only clip/edge and clears the paired
opposite edge when applicable. Other edges, timing, sources, captions and all
unrelated fields remain under ordinary model semantics. Equal admitted single/
paired state or clearing absent state is a true no-op. Local/ancestor/focus,
fresh owner/ref, idle/live/pending and checked non-root guards remain, including
equality. Changed batches retain ordinary notification, rollback, one Undo and
exact retry. Existing render/effect compatibility remains; no new transition
renderer, source-time decode, selection/seek, output grant or encoded-pixel claim
is introduced.

## Read and set the built-in picture color adjustment

New clip rows add optional `color_adjust`, separate from the custom-shader
`color_effect`: `none`, `finite` with required canonical raw f32 strings
`brightness`, `contrast`, `saturation`, `temperature`, `gamma`, or `invalid` if
any saved value is nonfinite. Older missing is unavailable. Finite legacy values
retain signed zero and out-of-UI-range values; inspection does not validate,
sample/render, look up sources or imply editing permission.

`set_clip_color_adjust` in `edit_batch` requires canonical `clip` and all five
integer STRING fields: signed `brightness_milli`, `contrast_milli`,
`saturation_milli`, `temperature_milli` each -1000..1000, and unsigned
`gamma_milli`200..3000. Each saved f32 is the integer cast divided by1000. There
is no default, partial update or clamp. Only the built-in ColorAdjust slot is
replaced. `clear_clip_color_adjust` takes only the clip and stores None; an
explicit neutral Some adjustment remains different from an absent slot.

Only sources with the existing visual-effect style path are admitted;
annotations and procedural backgrounds retain their own styles and refuse.
The existing unique current picture/owner/ref/focus/local-and-ancestor-lock,
idle/live/pending/E22 correction and checked non-root guards remain, including
equality. Admitted equal settings or clearing None is a true no-op; changed
batches retain ordinary notification, rollback, one Undo and exact retry. Custom
shader enabled/parameters/package, LUT/chroma/masks/styles, audio, source/timing
and unrelated fields are unchanged. No new renderer/GPU job, resource or source
authority, shader authoring, settings, device access or output grant is introduced.

## Read and set the existing chroma key

New clip rows add optional `chroma_key`: `none`, `finite` with required RGB
`color` (three integer bytes) and canonical raw f32 strings `tolerance`, `softness`,
`despill`, or `invalid` if any scalar is nonfinite. Older missing is unavailable.
Finite legacy values retain signed zero and out-of-UI-range values. This raw
inspection performs no source lookup, rendering or effect validation and does
not establish editing permission.

`set_clip_chroma_key` in `edit_batch` requires canonical `clip`, `color` as
exactly three integer bytes0..255, and unsigned STRING `tolerance_ppm`,
`softness_ppm`, `despill_ppm` each0..1000000. The wire name is exactly `color`,
without alpha or a `key_color` alias. The three saved scalars are f32(integer)
divided by1000000, with no defaults, partial update or clamp.
`clear_clip_chroma_key` requires only the clip and removes only this effect.

Both require a unique current clip on the existing rendered visual-effects
path: picture sources excluding Annotation and Background. Those two source
kinds do not render these effects and refuse even an equal or Clear request.
Source-independent raw readback does not imply eligibility. Existing owner/ref/
focus/local-and-ancestor-lock, idle/live/pending/E22 correction and checked
non-root guards remain. Admitted equal settings or clearing None is a true
no-op; changed batches retain ordinary notification, rollback, one Undo and exact
retry. ColorAdjust, custom shader/LUT/mask/style/audio/source/time fields and
bounds remain. No picker/image sampler, rendering policy, shader/model/package,
source/file/device/resource authority or output grant is added.

## Read and set existing picture corners and border

New clip rows add optional `picture_frame` with required independent `corners`
and `border` states. Corners is `none`, `finite` with a canonical raw f32 `radius`,
or `invalid`; Border is `none`, `finite` with four-byte RGBA `color` and raw f32
`width`, or `invalid`. Older missing is unavailable. Finite legacy/out-of-UI
values, signed zero and present transparent borders remain observations, without
rendering, geometry/source validation or editing-permission inference.

`set_clip_corners` in `edit_batch` requires canonical `clip` and unsigned STRING
`radius_millipixels`0..400000. `set_clip_border` requires `clip`, `color` as exactly
four integer bytes0..255 including alpha, and unsigned STRING `width_millipixels`
0..100000. Sizes store f32(integer)/1000 canvas pixels at clip scale1, with no
defaults or clamp. Each Clear command requires only the clip and removes only
the named slot. Explicit Some(0) sizes and a present alpha0 border differ from
None. The shared global MCP `color` field allows RGB3/RGBA4; closed per-operation
rules remain exact: ChromaKey takes RGB3, Border takes RGBA4.

The existing rendered visual-effects source guard excludes Annotation and
Background even for equal or Clear requests. Normal unique current clip,
owner/ref/focus/local-and-ancestor-lock, idle/live/pending/E22 correction and
checked non-root guards remain. Admitted equality/absent Clear is a true no-op;
changed batches retain notification, rollback, one Undo and exact retry. Other
styles, ChromaKey/ColorAdjust/custom shader/LUT, audio and source/time fields and
bounds remain. No renderer, picker/resource/file/device/output or source authority
is introduced.

## Read and set existing picture shadow and glow

New clip rows add optional `shadow_glow` with required independent `shadow` and
`glow` states: `none`, `finite` or `invalid` per slot. Finite shadow contains RGBA
`color` and canonical raw f32 `offset_x`, `offset_y`, `blur`; finite glow contains
RGBA `color`, `radius`, `intensity`. Older missing is unavailable. Legacy finite
out-of-UI values, signed zero and alpha0 remain raw observations, without source,
rendering, geometry validation or editing-permission inference.

`set_clip_shadow` in `edit_batch` requires canonical `clip`, exactly four integer
RGBA bytes0..255, signed STRING `offset_x_millipixels`/`offset_y_millipixels` each
-400000..400000, and unsigned STRING `blur_millipixels`0..150000.
`set_clip_glow` requires `clip`, RGBA4 `color`, unsigned STRING
`radius_millipixels`0..150000 and `intensity_ppm`0..2000000. Offsets/sizes store
f32(integer)/1000 canvas pixels; intensity stores f32(integer)/1000000. All fields
are explicit, without defaults or clamp. Each Clear takes only the clip and
removes only its named slot; present zero size/intensity/alpha differs from None.

The global MCP color union stays RGB3/RGBA4 and global radius stays0..400000 for
Corners. Local Chroma remains RGB3, local Shadow/Glow RGBA4, local Glow radius
0..150000. Existing rendered-style source eligibility excludes Annotation and
Background even equal/Clear. Unique current target, owner/ref/focus/locks,
idle/live/pending/E22 correction, checked non-root merge, atomic rollback, one
Undo, exact retry and admitted true no-op rules remain. Other visual/audio/source/
timing fields and old bounds stay unchanged. No renderer, model/schema, resource,
file/device/output or source authority is added.

## Read and set an existing generic device frame

New clip rows add optional `device_frame`: `none`, or `saved` with required
`kind` and `light`. Kind is exactly one lowercase string: `laptop`, `monitor`,
`phone`, `tablet`, `browser`; light is an actual Boolean. There is no numeric
Invalid state. Older missing is unavailable. These are raw saved settings for
generic shapes drawn by Cinetake, not a real device/browser or permission claim.

`set_clip_device_frame` in `edit_batch` requires canonical `clip`, the complete
`kind` string and `light` Boolean, with no defaults, aliases, coercion or partial
update. `clear_clip_device_frame` takes only the clip and removes only this slot.
The edit-level `kind` is independent of the transition's nested tagged kind;
all transition family/direction/easing rules remain unchanged.

Existing rendered-style eligibility excludes Annotation and Background even
equal/Clear. Unique current target, owner/ref/focus/locks, idle/live/pending/E22
correction, checked non-root merge, atomic rollback, one Undo, exact retry and
admitted true no-op rules remain. Other styles, audio, source/timing fields and
shared bounds stay. No real device access, browser launch, source/template/path
lookup, renderer/resource/model/settings change or file/output grant is added.

## Read and set the existing picture mask

New clip rows add optional `mask`: `none`, `finite` with required `shape`, raw
canonical f32 `left`, `top`, `width`, `height`, `radius`, `feather` and Boolean
`invert`, or `invalid` if any scalar is nonfinite. Shape is exactly `rectangle`
or `ellipse`; older missing is unavailable. Finite legacy/out-of-UI geometry and
signed zero remain raw observations, without source/render/geometry validation
or editing-permission inference.

`set_clip_mask` in `edit_batch` requires canonical `clip` and the complete shape,
geometry and invert fields. Signed STRING `left_ppm`/`top_ppm` are -1000000..2000000;
unsigned STRING `width_ppm`/`height_ppm`10000..3000000,
`radius_millipixels`0..400000 and `feather_millipixels`0..200000. Shape is a strict
string, invert an actual Boolean. PPM geometry stores f32(integer)/1000000 as
fractions of the uncropped picture; radius/feather use f32(integer)/1000 canvas
pixels. No defaults, partial updates, normalization or clamp.
`clear_clip_mask` takes only the clip and removes only this slot.

Global MCP left/top admit the Mask range, but Crop's closed local unsigned
0..950000 edge and opposing-sum rules stay exact; right/bottom and global
radius400000/color union/other local style bounds remain unchanged. Existing
rendered-style eligibility excludes Annotation/Background even equal/Clear.
Normal unique current target, owner/ref/focus/locks, idle/live/pending/E22
correction, checked non-root merge, admitted no-op, atomic rollback, one Undo and
exact retry remain. Other styles/audio/source/time and rendering/model/resource/
file/device/output authority stay. No new geometry editor or source access is added.

## Read and set transform motion blur

Clip inspection adds optional `motion_blur`: `none` or `saved` with both required
`exposure` (canonical signed-i64 tick string) and `include_camera` (Boolean).
Older missing summaries are unavailable. Raw saved negative/out-of-policy tick
values remain observable; this is not a sampling, validity or admission promise.

`set_clip_motion_blur` in `edit_batch` requires saved `clip`, canonical signed-i64
`exposure` string0..705600000 (one second) and explicit Boolean `include_camera`.
The ticks use the clip's owning composition clock, not its media source clock.
The complete slot replaces the previous slot without defaults, partial updates
or clamping. Explicit saved zero exposure is distinct from an absent effect.
`clear_clip_motion_blur` takes only `clip` and clears only this slot. Existing
`MotionBlur::supports` admission is video-bound Media, Color or Group, including
equal/Clear requests; it does not cover every generic picture-style source.

Equal admitted slots and an admitted absent Clear are true no-ops. Ordinary
unique-target/owner/ref/focus/locks/Busy/live/pending/E22 and non-root fixed-point
checks, atomic rollback, one Undo, retry and changed notification remain. Other
clip/style/audio/source/time fields remain. Existing nine-sample exposure,
center-frozen content, owning-camera inclusion and render refusals are unchanged.
This is no new camera policy, video motion estimation, source temporal decoding,
resource/file/device/output grant, renderer/model change or settings authority.

## Read and change an assigned LUT

Clip inspection adds optional `lut`: `none`, `finite` with required raw
`strength` (canonical finite-f32 string), or `invalid` for a nonfinite saved
strength. Older missing summaries are unavailable. Finite out-of-UI values and
`-0` remain raw. This summary deliberately exposes no LUT path or name and
provides no resource validity, availability, discovery or file-read authority.

`set_clip_lut_strength` in `edit_batch` requires saved `clip` plus canonical
unsigned decimal-string `strength_ppm`0..1000000. A LUT must already be assigned;
only its strength changes, using ordinary f32(integer)/1000000 quantization.
There is no clamp, default, partial update, attach action or path input. The
existing assigned path remains exact. `clear_clip_lut` takes only `clip` and
clears only this slot; an admitted absent slot is a true no-op. Equal admitted
resulting strength preserves stored bits, history and async authority.

Existing rendered-style source eligibility and unique-target/owner/ref/focus/
locks/Busy/live/pending/E22/non-root fixed-point rules remain, including equality
and Clear. Normal atomic rollback, one Undo, retry and changed notifications
apply. Other clip/style/audio/source/time fields remain. The command and read
projection add no file I/O/probe/load, LUT attach/discovery/read grant, shader,
renderer/model/settings change or output/device authority. Existing rendering
of an assigned LUT follows its established resource and failure policies.
## Read and replace a freeze region

Clip inspection adds optional `freeze_region`: `none`, `finite` with required
`shape`, four-element `rect` (left/top/width/height), `radius`, `feather` and
`frame`, or `invalid` only for nonfinite saved floats. Geometry scalars are raw
canonical finite-f32 strings; frame is a canonical signed-i64 tick string.
Older missing summaries are unavailable. Finite out-of-domain geometry, `-0`
and negative legacy frame times remain raw observations, without geometry,
source availability or setter-admission promises. No source path is exposed.

`set_clip_freeze_region` in `edit_batch` requires the complete saved `clip`,
`shape` string (`rectangle` or `ellipse`), canonical unsigned-string `left_ppm`,
`top_ppm`, `width_ppm`, `height_ppm`, `radius_millipixels`, `feather_millipixels`
and signed-string `frame`. Left/top are0..990000, width/height10000..1000000;
left+width and top+height must each be at most1000000. Radius is0..400000 and
feather0..200000. Conversion uses ordinary f32(integer)/1000000 picture fractions
or /1000 canvas pixels; integer bounds/sums precede conversion, without clamping.
Frame is a nonnegative absolute media-source tick time, not a frame ordinal,
composition time or trim-relative offset; current saved-source metadata also
bounds it. No default, inference, partial update or source modification occurs.

`clear_clip_freeze_region` takes only `clip` and removes only this slot. Existing
video-source eligibility and unique-target/owner/ref/focus/locks/Busy/live/
pending/E22/non-root fixed-point guards apply, including equal/Clear requests.
True admitted equality/absence preserves bits/history/async authority. Normal
atomic rollback, one Undo, retry and changed notifications remain. The existing
Crop/Mask schema unions and strict command-local bounds stay unchanged. Other
clip/source/style/audio/time data and existing decoder/render ordering remain;
no path, media acquisition, extra file/device/output grant or model/schema/
settings change is introduced.
## Read and update existing annotation text

Clip inspection adds optional `annotation_text`: `none` when the clip is not an
Annotation with an existing text block, otherwise `stored` with required `text`
and `text_truncated`. Older missing summaries are unavailable. Stored text is
bounded to1024UTF8bytes at a character boundary, with explicit truncation. This
is saved text only, without source transcripts, drafts, font lookup or paths.

`update_annotation_text` in `edit_batch` requires a canonical saved `clip` ID and
literal `text` string. It accepts empty, multiline, Unicode and markup-looking
text without trimming, normalization or interpretation. The same shared Caption
text guard applies: at most4096UTF8bytes, without NUL. MCP `maxLength` is only a
character hint; the typed service enforces the byte limit. The operation requires
one unique current-focus Shape annotation with an already existing TextBlock.
Only that block's `text` changes; it cannot create an annotation/text block,
change its kind, font, style, size, transform, source or timing.

Exact literal equality is a true admitted no-op preserving history and async
authority. Normal owner/ref/focus/locks/Busy/live/pending/E22 and non-root
fixed-point checks, atomic rollback, one Undo, retry and changed notifications
remain. No file/resource/font availability or HTML execution promise, path
input, source mutation, renderer/model/schema/settings change or extra file/
device/output authority is introduced.

## Read and replace existing annotation text appearance

Clip inspection adds optional `annotation_style`: `none` when an Annotation has
no text block (or the source is not an Annotation), otherwise `stored` with all
required `font`, `font_truncated`, `size`, `color`, `bold`, `italic`, `align` and
`valign`. Older missing summaries are unavailable. Font is the raw UTF8-safe
prefix of at most1024bytes with explicit truncation. Required nullable `size`
is the exact canonical saved finite-f32 string, including `-0` or out-of-UI
values; null means a nonfinite size without hiding the other fields. Color is
RGBA, flags are Booleans, horizontal alignment is left/center/right and vertical
alignment top/middle/bottom. No font availability or effective-layout claim follows.

`set_annotation_text_style` in `edit_batch` requires saved `clip` and the complete
seven-member appearance: literal `font`, unsigned canonical decimal-string
`size_millipixels`6000..600000, four-byte RGBA `color`, actual Boolean `bold` and
`italic`, exact string `align` and `valign`. Empty font is allowed; the unchanged
Caption font guard requires at most256UTF8bytes and no control characters.
No trimming, normalization, lookup, file loading or font installation occurs.
Size uses ordinary f32(integer)/1000 pixels without clamp, default or partial update.

The target must be one unique current-focus unlocked Shape annotation with an
already present TextBlock. Only those seven text-appearance fields change;
text, outline, padding, line_height, shape styling, box size, transform, source
and timing remain. Admitted equality preserves stored bits/history/async authority.
Normal owner/ref/focus/locks/Busy/live/pending/E22/non-root fixed-point guards,
atomic rollback, one Undo, retry and changed notifications remain. The global
size schema includes the annotation range; the closed Caption size branch stays
8000..300000 and old font/color/custom/Chroma/Border branches remain exact.
No annotation/text-block creation, new font/resource/file/device/output grant,
renderer/model/schema/locale/settings change or source access is introduced.
## Read and replace an existing annotation text outline

Clip inspection adds optional `annotation_text_outline`. Older missing summaries
are unavailable. Non-Shape sources or shapes without a TextBlock report `none`;
otherwise `stored` contains required nullable `outline`. Null means absent.
A present outline has required RGBA `color`, nullable `width` and Boolean
`dashed`: finite saved width is an exact canonical f32 string, including `-0`
and values outside UI bounds, while null reports nonfinite width. This raw
metadata does not promise font availability, rendering validity or permission.

`set_annotation_text_outline` in `edit_batch` requires saved `clip`, explicit
four-byte RGBA `color` and unsigned canonical decimal-string `width_millipixels`
500..100000. It replaces only an existing Shape TextBlock's outline with that
color, ordinary f32(integer)/1000 width and `dashed:false`, matching the existing
text-outline control. It does not change `annotation.style.stroke`, text, font,
layout, box geometry, fill or other styles. `clear_annotation_text_outline`
takes only `clip` and removes only the text-outline slot. Both require a unique
current-focus unlocked Shape annotation with an existing TextBlock.

Equal admitted resulting outline or absent Clear is a true no-op. Existing
owner/ref/focus/Busy/live/pending/locks, nonroot fixed-point, atomic rollback,
one Undo and exact retry remain. No annotation/text-block creation, new curve,
font/file/resource grant, renderer/model/schema/locale/settings change is added.

```json
{"edit":"set_annotation_text_outline","clip":"12","color":[30,210,90,255],"width_millipixels":"3000"}
```

## Read and change existing annotation fill and stroke

Clip inspection adds optional `annotation_paint`: `none` for nonannotation
sources, otherwise `stored` with both required `fill` and `stroke`. Fill is
explicit null or four integer RGBA bytes; transparent RGBA remains present.
Stroke is `none` or `stored` with required `color`RGBA, `width` and `dashed`.
Width is a raw canonical finite-f32 string, including `-0` and out-of-UI values,
or explicit null for nonfinite width without hiding color or dashed state.
Missing nullable width is invalid. Older missing summaries are unavailable;
these saved observations do not infer shape eligibility or effective rendering.

`set_annotation_fill` in `edit_batch` requires saved `clip` and explicit `fill`
RGBA4 or null. It changes only an existing Shape annotation's fill. Null removes
fill; an alpha-zero array stays present. `set_annotation_stroke` requires saved
`clip`, four-byte RGBA `color`, canonical unsigned decimal-string
`width_millipixels`500..100000 and actual Boolean `dashed`. It replaces only an
existing Shape or Line annotation's stroke, using ordinary f32(integer)/1000
pixel quantization. `clear_annotation_stroke` takes only `clip` and clears only
that slot. Effects/audio annotations refuse; no shape/text-block creation,
default, partial update, clamping or kind conversion occurs.

Admitted equality or absent Clear is a true no-op preserving stored bits,
history and async authority. Normal unique-target/owner/ref/focus/locks/Busy/
live/pending/E22/non-root fixed-point guards, atomic rollback, one Undo, retry
and changed notifications remain. Global Border0..100000 width and RGB/RGBA
color unions and all existing closed local branches stay exact. Text, outline,
geometry, corners, shadow, other styles/source/time remain. No font lookup,
path, file/resource/device/output grant, renderer/model/schema/locale/settings
change or source modification is introduced.

## Read and set existing annotation box geometry

Clip inspection adds optional `annotation_geometry`: `none` for nonannotation
sources, otherwise `stored` with required `size` (exactly two nullable members)
and required nullable `corner_radius`. Each finite saved scalar is an exact
canonical f32 string, including `-0` or out-of-UI values; each explicit null
means only that member is nonfinite, without hiding other members. Older missing
summaries are unavailable. These are saved annotation dimensions and corner
radius, not video/window/source dimensions, clip scale or effective world geometry.

`set_annotation_size` in `edit_batch` requires saved `clip` plus canonical
unsigned decimal-string `width_millipixels` and `height_millipixels`, each
4000..16384000 (4..16384 pixels). It changes only the box size of an existing
Annotation, including effects and audio annotations. `set_annotation_corner_radius`
requires `clip` and canonical unsigned-string `radius_millipixels`0..1000000,
only for existing RoundedRectangle or SpeechBubble annotations. Each value uses
ordinary f32(integer)/1000 quantization without clamp/default/partial dimensions.
Neither command creates or converts shapes, changes clip transform scale, or
rewrites freehand geometry, keys, text, other styles, source or timing.

Admitted equality is a true no-op preserving stored bits, history and async
authority. Normal owner/ref/focus/locks/Busy/live/pending/E22/non-root fixed-point
checks, atomic rollback, one Undo, retry and changed notifications remain.
Global width expands to0..16384000 and radius to0..1000000 as shared schema
unions; closed Border/Stroke/Mask/Corners/Glow/Freeze branches retain their exact
old bounds. No source probing/acquisition, paths, extra file/device/output
grant, renderer/model/schema/locale/settings change is introduced.

## Read and set existing annotation line ends

Clip inspection adds optional `annotation_line_ends`: `none` for non-Line
sources, otherwise `stored` with all required `start`, `end` and `freehand`.
Nested start/end are exact strings `none`, `arrow` or `dot`; freehand is the
actual saved Boolean observation. A Line with both ends `none` still returns
`stored`, distinct from a non-Line. Freehand Lines remain readable, without
claiming edit eligibility or effective path rendering. Older missing summaries
are unavailable.

`set_annotation_line_ends` in `edit_batch` requires saved `clip` plus explicit
`start_end` and `end_end`, each the exact string `none`, `arrow` or `dot`.
These new argument names leave existing global/local `start`/`end` timeline-tick
schemas untouched. Rust edit fields remain start/end; the wire names are distinct.
All fields are required, with no default, coercion, object alias or type conversion.
The result identifies the clip. The target must be an existing unique current-focus
unlocked Line annotation with no freehand path. Existing sketch animation is
allowed and unchanged. Only the two line ends change; stroke, sketch, geometry,
keys, text, other styles/source/time remain. No line/shape/path creation occurs.

Admitted equality is a true no-op preserving history and async authority. Normal
owner/ref/focus/locks/Busy/live/pending/E22/non-root fixed-point checks, atomic
rollback, one Undo, retry and changed notifications remain. No resource/path/
file/device/output grant or renderer/model/schema/locale/settings change is added.

## Read and replace an existing annotation shadow

Clip inspection adds optional `annotation_shadow`: `none` for nonannotation
sources, otherwise `stored` with required `shadow`. That member is `none` for an
absent annotation shadow or `stored` with required four-byte RGBA `color`,
two-element nullable `offset` and required nullable `blur`. Each finite scalar
is its raw canonical f32 string, including `-0` and out-of-UI values; null marks
only a nonfinite member without hiding the other values. Older missing summaries
are unavailable. Every Annotation remains observable without source/shape
eligibility or effective-layout claims.

`set_annotation_shadow` in `edit_batch` requires saved `clip`, explicit RGBA4
`color`, canonical signed decimal-string `distance_millipixels`-200000..200000
and unsigned-string `blur_millipixels`0..100000. Only existing Shape or Line
annotations qualify. The complete slot follows existing UI math: y is
f32(distance)/1000 pixels, x is y*0.66, blur is f32(integer)/1000. This explicit
configuration may replace a prior independently authored offset pair; no clamp,
default, partial update or hidden conversion is added. `clear_annotation_shadow`
takes only `clip` and clears only this annotation-shadow slot.

Admitted equality or an admitted absent Clear is a true no-op preserving bits,
history and async authority. Normal owner/ref/focus/locks/Busy/live/pending/E22/
non-root fixed-point checks, atomic rollback, one Undo, retry and changed
notifications remain. Existing global ClipShadow blur0..150000, RGB/RGBA color
union and all old closed branches stay exact; annotation blur has its separate
0..100000 local bound. Text, paint, geometry, other styles/clip shadow/source/time
remain. No paths, file/resource/device/output grant, renderer/model/schema/
locale/settings change or source modification is introduced.

## Read and set existing annotation region controls

Clip inspection adds optional `annotation_region`: `none` for sources other
than region-effect Annotations, otherwise `stored` with required `kind`,
`amount`, `feather` and `ellipse`. Kind is blur/pixelate/highlight/spotlight.
Amount and feather are independently required nullable canonical finite-f32
strings; null means that saved scalar is nonfinite without hiding the rest.
Finite `-0` and out-of-UI values remain raw. Older missing summaries are
unavailable; the read adds no effective-rendering or setter-admission claim.

`set_annotation_region` in `edit_batch` requires saved `clip`, explicit `amount`,
`feather_millipixels` and Boolean `ellipse`. Amount is a closed tagged object:
`{"unit":"pixels","millipixels":"..."}` with canonical unsigned-string
1000..200000, or `{"unit":"ratio","ppm":"..."}` with0..1000000. The current
existing kind further narrows admission: Blur accepts pixels up to100000,
Pixelate requires at least2000, and only Highlight/Spotlight accept ratios.
No unit choice changes kind or creates an effect. Required feather is a
canonical unsigned string0..200000 millipixels. Pixel values use ordinary
f32(integer)/1000, ratios f32(integer)/1000000; no clamp/default/normalization
or partial update occurs.

Only existing amount/feather/ellipse change. Kind, shape, text, other styles,
source and timing remain. Admitted equality is a true no-op preserving history
and async authority. Normal unique-target/owner/ref/focus/locks/Busy/live/pending/
E22/non-root fixed-point checks, atomic rollback, one Undo, retry and changed
notifications remain. The old global feather schema and all existing closed
style branches remain exact. No paths, extra file/resource/device/output grant,
renderer/model/schema/locale/settings change or acquisition is introduced.

## Add an annotation to an explicit existing root track

`add_annotation` in `edit_batch` requires saved `track`, canonical signed-i64
`start` and `duration` tick strings, and the closed `annotation` object. These
are ROOT timeline ticks; start must be nonnegative, duration at least1ms and
the exact end representable. No arbitrary duration cap, implicit duration,
clamp or rounding is introduced. The destination must be one unique existing
unlocked nonmagnetic root track with a free span; no automatic track creation,
overlap, ripple, repacking or implicit navigation to root/child compositions.

The `annotation` object is one of:

- `{"kind":"text","text":"..."}`: required literal text, empty allowed,
  at most4096UTF8bytes without NUL, using the unchanged Caption text guard.
  Multiline, Unicode and markup-looking text is stored without interpretation.
- `{"kind":"shape","shape":"..."}`: exact string rectangle,
  rounded_rectangle, ellipse, triangle or speech_bubble.
- `{"kind":"line"}` with no additional members.
- `{"kind":"region","effect":"..."}`: exact string blur, pixelate,
  highlight or spotlight, using the existing region kind.
- `{"kind":"visualizer","visualizer":"..."}`: exact string levels,
  waveform or spectrum, using the existing audio-visualizer constructor and
  current project theme. Creation retains default Composition routing and32
  spectrum bands; no track source, band override, path or measured data is
  accepted inside this creation object.

Every member is required as listed, with no arbitrary style/font/source/path
configuration. Existing UI/model constructors use the current theme at insertion.
The result returns the actual new saved `clip` ID. Normal owner/ref/Busy/live/
pending/E22/locks, atomic rollback, one Undo, retry and changed notifications
remain. Existing global start/duration and top-level kind schemas and all old
branches stay unchanged. No source cloning/acquisition, new project schema,
font/resource/file/device/output grant, renderer/model/dependency/locale/settings
change is introduced.

Visualizer creation declares existing runtime signal rendering, not a new audio
input or device grant. It adds no source acquisition, capture, hearing/recognition
quality promise or alternate player/export behavior. Read the returned saved
clip ID and use ordinary separate edits for any subsequent configuration.

## Read and change annotation sketch animation

Clip inspection adds optional `annotation_sketch`. An older missing summary is
unavailable. Nonannotation clips report `none`; annotations report `stored` with
required nullable `sketch`: null when absent, `canonical` with exact positive
duration ticks when the saved curve is bit-exactly `Sketch::new(duration)`, or
`custom` for every other authored/baked/trimmed curve. This does not expose keys,
sample progress or infer drawing support, rendering validity or edit permission.

`set_annotation_sketch` in `edit_batch` requires saved `clip` and canonical
decimal-string signed-i64 `duration` ticks from35280000 through42336000000
(50ms..60s;705600000ticks/s). It accepts only one existing unlocked Line or
Ellipse annotation without a freehand path. An absent sketch becomes the existing
linear0-to1 constructor from local time0; an exact canonical sketch is replaced
at the requested duration. Equal admitted canonical state is a true no-op.
Custom, baked or trimmed curves refuse Set rather than being overwritten.
`clear_annotation_sketch` takes only `clip` and removes the slot, including custom
curves, on the same eligible kinds; absent is an admitted no-op.

Only the sketch slot changes. Unlike the UI's style-preparing toggle, these edits
do not add a stroke or remove fill. Callers must explicitly configure the desired
paint through the existing fill/stroke operations; a visible outline needs a
stroke. Geometry, line heads, text, paint, saved source clocks, speed and all other
fields stay unchanged. Normal current owner/ref/focus/Busy/live/pending/locks,
nonroot fixed-point, atomic rollback, one Undo and exact retry remain. No arbitrary
animation curve, annotation creation, schema, renderer or resource authority is
added.

```json
{"edit":"set_annotation_sketch","clip":"12","duration":"705600000"}
```

## Read and change existing audio visualizer settings

Clip inspection adds optional `annotation_audio`. Older missing summaries are
unavailable. Nonvisualizers report `none`; existing level-bars, waveform and
spectrum annotations report `stored` with both required `source` and actual
saved `bands`. These are raw local declarations, not measured signal, source
validity, rendering success or edit permission. The band observation is returned
even for the other two visualizer kinds.

`set_annotation_audio_source` in `edit_batch` requires saved `clip` and a complete
`source` selecting Composition, Unbound or Track with required saved `track` ID.
Only an existing audio visualizer qualifies. A Track ID must identify exactly one
track in the same focused timeline, including the visualizer's own track; the
source track may be locked or muted because its metadata is read, not edited.
Composition retains the normal enclosing composition signal. Track uses the
existing local post-gain/ducking, pre-master bus without generated click sounds.
Unbound is explicit unavailable routing: normal visual exports refuse it, rather
than substituting composition audio or a fabricated silent signal. No track is
looked up by row, label, ancestor or child traversal.

`set_annotation_spectrum_bands` requires saved `clip` and actual JSON integer
`bands`8,16 or32. Only existing spectrum annotations qualify; the other visualizer
kinds refuse. It changes stored display grouping only, not the underlying32-band
analysis, source clock or DSP. Equality is an admitted no-op. Both edits preserve
geometry, paint, text and every other source/timing field. Current owner/ref,
focus/Busy/live/pending/locks, nonroot fixed-point, atomic rollback, one Undo and
exact retry remain. No new audio input, device, path/resource grant, measurement
quality claim, schema/model/renderer/locale/settings change is introduced.

```json
{"edit":"set_annotation_spectrum_bands","clip":"12","bands":8}
```

## Read and set Keep Pitch

New clip rows add optional `keep_pitch`, containing the raw saved Boolean even
for clips without audio. Older missing is unknown. No source lookup or effect/
permission claim follows. `set_clip_keep_pitch` inside edit_batch requires
canonical `clip` and actual JSON Boolean `enabled`. String or numeric coercion
is refused. The unique current unlocked audio-capable clip must play at a
non-normal speed, matching Properties' checkbox; normal speed refuses even an
equal value. Only `audio.keep_pitch` changes. Volume keys, fades, effects, pitch,
speed/source/time/sync remain. Admitted equality preserves history/async authority.
Normal current-owner/ref/live/pending/locks, atomic rollback, one Undo, exact retry
and non-root fixed-point rules apply. Existing DSP and output grants are unchanged.

## Read saved training and timed-layout summaries

`inspect_training` requires the current document reference, canonical decimal
`question_offset` and `hotspot_offset` strings, and integer `limit` in1..16.
It reads accepted ROOT training, independent of the current focused Group.
The response retains that current focus in its document reference. Questions
and hotspots page independently with raw counts and next offsets. Text fields
are UTF8-safe prefixes up to512 bytes with explicit truncation; at most8 choices
per question are returned with the raw choice count. IDs, indices and ticks are
decimal strings. Rectangle coordinates are canonical finite f64 strings in raw
contained-video x/y/width/height units, or an explicit invalid state. These are
authoring observations, not learner state, validity or HTML export admission.

New ordinary inspection clip rows include `timed_layout`: none, or a saved recipe
summary with screen/camera role, local_start, duration and segment_count strings.
Missing fields from older peers mean unknown. This constant-size projection does
not resolve sources, clone key channels, validate stale recipes or sample their
effective view. Training uses root time; recipes use containing-clip local time.
Neither read finishes a live edit or mutates history. Existing current-owner/ref,
bounded receipts, exact retry and session revocation rules apply. Locked/busy/live
states alone do not prohibit these reads; no edit permission follows from them.

## Author root training hotspots with explicit IDs

`upsert_training_hotspot` inside `edit_batch` requires a complete `hotspot`
object: canonical unsigned-string `id`, literal `label`, canonical signed-string
root `start`, `end` and `target` ticks, and exactly four canonical unsigned-string
`rect_ppm` values in left/top/width/height order. Start and target are nonnegative,
end is greater than start. The PPM rectangle must be wholly contained: positive
width/height and left+width/top+height at most1000000. The saved rectangle uses
ordinary f64(integer)/1000000; no clamp, frame snapping or source-clock mapping
occurs. Existing text/training and total transport bounds apply.

A positive ID unused across root questions and hotspots appends a hotspot; one
uniquely existing hotspot ID replaces it in place. Question collisions and
ambiguous IDs refuse. `remove_training_hotspot` requires canonical saved
`hotspot` ID and removes only a unique existing hotspot. Both results echo that
ID; there is no implicit allocation. Equal admitted Upsert is a true no-op.
Removed IDs retain the shared retirement rule within the same atomic batch.

Root focus and all root tracks unlocked are required. Existing owner/ref,
human-review/Busy/live/pending, atomic rollback, one Undo and exact retry remain.
Other hotspots/order, questions, pass percentage, timeline/media/settings,
selection and view stay unchanged. Labels remain literal Unicode/markup-looking
text. `inspect_training` reads accepted values; normal HTML publication validates
times and escapes labels. No learner score, browser/LMS acceptance, schema or
path/device/output authority is added.

```json
{"edit":"upsert_training_hotspot","hotspot":{"id":"91","label":"Jump <literal>","start":"352800000","end":"1234800000","target":"1058400000","rect_ppm":["250000","125000","500000","250000"]}}
```

## Set the saved training pass percentage

`set_training_pass_percent` inside `edit_batch` requires an actual JSON integer
`percent` from0 to100; strings, floating-point tokens, missing/extra fields and
out-of-range values refuse. It targets accepted root training, so child focus
refuses even equality. Every root track must be unlocked, including empty tracks.
Only `training.pass_percent` changes; questions/hotspots, item IDs/order/text,
root times/rectangles and all media/timeline/settings fields remain unchanged.
The result echoes `percent`. Admitted equality is a true no-op. Normal current
owner/ref, Busy/live/pending, atomic rollback, one Undo, exact retry and changed
notifications apply. This does not validate or retime unrelated saved training;
out-of-content metadata keeps its existing saveable/export-refusal policy. No
learner attempt, protected score, HTML admission or path permission is added.

## Author root training questions with explicit IDs

`upsert_training_question` inside `edit_batch` requires a complete `question`
object: canonical unsigned-string `id`, canonical signed-string root `time`
ticks, literal `prompt`, ordered `choices`, zero-based JSON integer `correct`,
and both `correct_feedback` and `incorrect_feedback` strings. Every field is
required. Existing training limits and validation apply, including2..8 choices
and a correct index inside that vector. Feedback may be empty. Text stays literal,
including Unicode, newlines and markup-looking content; no trimming, HTML
interpretation, generated choice or feedback is introduced.

A positive ID unused across root training questions and hotspots appends a new
question. One uniquely existing question ID replaces that question in place;
hotspot collisions or ambiguous IDs refuse. IDs are supplied by the client,
never allocated implicitly. `remove_training_question` requires canonical saved
`question` ID and removes only one uniquely existing question. Results echo that
ID. Upsert equality is a true no-op; missing removal is not an implicit creation
or an admitted absent-slot operation.

Upsert writes single-choice questions worth 1 point only. An existing
multiple-answer or true/false question, or one worth other than 1 point (format
49), refuses replacement with InvalidEdit and stays unchanged, so its type,
answer key and points are never dropped silently. Edit such a question in the
Training editor, or remove it explicitly. `inspect_training` reports its first
correct choice as `correct` and does not report type or points.

Both operations require root focus and every root track unlocked, including
empty tracks. Ordinary current owner/ref, hidden human-review/Busy/live/pending,
atomic rollback, one Undo and exact retry remain. Hotspots, pass percentage,
other questions/order, timeline/media/settings, selection and view stay exact.
Read accepted values through `inspect_training`. Root time is not a clip/source
clock; existing HTML validation and literal escaping still run at publication.
No learner state, score, schema, path/output grant or LMS acceptance is added.

## Reorder saved root training lists

`move_training_item` inside `edit_batch` requires canonical saved `item` and
`anchor` IDs plus exact `placement` string `before` or `after`. Both IDs must
resolve uniquely to different entries in the same root questions vector or the
same root hotspots vector. No row/index or cross-kind target is accepted. The
item moves relative to the anchor after accounting for its removal; an already
matching order is an admitted true no-op. Results echo item, anchor and placement.
Existing retired-ID rules within an atomic batch still apply.

Only saved authoring-list order changes. Complete entries, IDs, text, choices,
rectangles, times, pass percentage, other list/model fields and UI view/selection
stay exact. `inspect_training` returns that saved order and its current indexes.
This does not change the existing HTML publisher's separate `(time,id)` or
`(start,id)` sorting, including equal-time tie order.

Root focus and every root track unlocked are required. Current owner/ref,
human-review/Busy/live/pending, atomic rollback, one Undo and exact retry remain.
An old retry returns its receipt without reordering again after Undo. No new
learner/scoring policy, schema, ID allocation, path/device or output grant is
introduced.

```json
{"edit":"move_training_item","item":"13","anchor":"11","placement":"before"}
```

## Read and set existing track ducking

New track rows add optional `ducking`: none, finite with raw `depth_db`,
`threshold_db`, `attack_ms` and `release_ms` canonical finite f32 strings, or
invalid if any saved member is nonfinite. Older omission means unknown. Raw
negative zero/out-of-domain values remain observations, not DSP/permission claims.

`set_track_ducking` in `edit_batch` requires saved local `track`, `depth_millidb`,
`threshold_millidb`, `attack_ms` and `release_ms` as canonical decimal strings.
Depth is0..40000, threshold-70000..-10000, attack5..1000 and release50..5000.
The dB fields convert to f32 divided by1000; times cast exactly to f32. All four
values are explicit, within existing UI ranges, without default/clamp. The target
must be unique and unlocked in the current focus. `clear_track_ducking` requires
only the track and stores None. Both return the track and change only its saved
ducking option. Admitted equality retains existing bits/history/async authority.
Normal current owner/ref/Busy/live/pending/locks, atomic rollback, one Undo, exact
retry and conservative non-root wrapper fixed-point rules apply.

The existing mixer detector/attack/hold/release and sidechain membership remain
unchanged: nondriven tracks feed the key, so changing ducking can change the mix.
No other track fields, clip effects, source/stream/time or ASR input are rewritten.
This is a source edit without the recognition duration cap, no new DSP or output
grant, hearing/quality or general timing guarantee. Normal mixer/float-WAV checks
use generated source files and fixed steady windows, not microphone/device input.

## Read and set existing custom-color values

New clip rows add optional `color_effect`: none, or parameters with raw enabled,
declaration/value counts, at most4 items and explicit items_truncated. Missing
older fields mean unknown. Item IDs/labels are UTF8-safe32/128-byte prefixes with
truncation flags, plus raw index, finite min/default/max or invalid, and finite
current value/invalid/missing. Floats use unchanged canonical finite f32 strings.
This bounded saved projection performs no package validation, shader compilation,
source lookup or permission/render-readiness inference, even on unsupported data.

`set_clip_color_parameter` inside `edit_batch` requires canonical saved `clip`,
exact ASCII declaration `parameter` ID and canonical finite f32 `value` STRING.
IDs use the package's1..32-byte syntax; values must be-2..2 and inside the CURRENT
declared min/max. Unknown/missing/duplicate targets, unsupported picture sources,
invalid/missing slots/declarations, extra fields and range violations refuse.
The entire existing effect must validate; source eligibility uses the existing
model supports predicate even when disabled. Only that one existing values entry
changes. Package/expression/identity/metadata/license/profile/enabled and all
other clip/project/source data remain. No clamp/default/enable/code import occurs.
The result echoes clip and parameter. Admitted equality retains existing bits,
history and async authority. Normal strong owner/ref/Busy/live/pending/locks,
atomic rollback, one Undo, retry and non-root fixed-point guards apply. Values
feed the existing uniforms/renderer-owned cache; no new compilation job, file
grant, shader capability, encoded-color or native/platform guarantee is added.

## Enable, disable or remove an existing custom-color effect

`set_clip_color_enabled` in `edit_batch` takes a canonical saved `clip` ID and an
actual JSON boolean `enabled`. It requires a unique unlocked current-focus clip,
a supported Color/video-bound Media source and an existing entire model-valid
effect, even when requesting the already saved value. It changes only `enabled`;
package/code/identity/license/profile/declarations and parameter values remain.
This adds no shader import, compilation or rendering-readiness guarantee.

`remove_clip_color_effect` takes only `clip` and clears only `effects.custom_color`
on a unique unlocked supported target. An absent slot is a true admitted no-op.
The old effect is deliberately not validated: this is also the recovery action
for invalid saved slots. Ordinary Undo restores the exact prior payload/bits;
restoring invalid data retains the existing save refusal. No replacement/default
effect is synthesized. Both operations preserve all other clip/source/time data,
use normal owner/ref/focus/Busy/live/pending/ancestor locks, atomic rollback,
one Undo, retry and nonroot fixed-point guards. Admitted equality or absence
creates no history, notification or cancellation. No path/output/device or code
authority follows from these lifecycle operations.

## Explicit SCORM 1.2 Preview export grant

The Preview grant reuses the installed X10 one-SCO ZIP32 delivery and player.
It has the same fixed full-root/current-canvas/FPS/software H.264/AAC/TOC/Soft
profile as HTML, plus the existing manifest, launch and bounded LMS adapter.
Training, post-render resume fingerprint and all delivery refusals remain shared.
The grant does not select a format on the wire or authorize extra resource paths.
It is explicitly Preview: supporting XML provenance/redistribution and actual LMS
acceptance remain pending. No schemas are acquired/bundled or conformance implied.
The normal one-use/replacement/retry/cancel/retirement/no-clobber and source/history
rules apply unchanged. Native picker, browser/LMS and packaged GUI are separate.

`inspect_captions` adds optional `typography` with both required nullable `size`
and `margin` keys. New rows always include it; an older missing summary is
unavailable. Finite saved f32 values are exact canonical strings, including
values outside UI ranges and margin `-0`; explicit null means that stored member
is nonfinite. This observes only two saved scalars, without normalization, model
validity/setter permission, effective pixels or font lookup/supply. Caption reads
retain their existing fresh-reference, idle/Busy and lock arbitration.
`set_caption_size`/`set_caption_margin` in `edit_batch` require canonical saved
`caption` plus unsigned decimal-string `size_millipixels`8000..300000 or
`margin_millipixels`0..1000000. Each changes only that scalar using ordinary
f32(integer)/1000: decimal values round to f32, not exact rational millipixel
precision. Equal admitted resulting values preserve bits/history/async authority;
ordinary owner/ref/locks/live/pending/E22-draft Busy, atomic Undo/rollback/retry
rules stay. Text/timing/IDs/import data, font, other styles, fade and Typewriter
stay unchanged. No new font/files/source/render/HTML/schema/locale authority.

`inspect_captions` separately adds optional `font` with both required `name` and
`name_truncated` fields; older missing means unavailable, not a default or a
font-availability diagnosis. New rows include the raw saved name, UTF8-safe and
bounded to1024bytes with explicit truncation. Empty and escaped controls remain
literal. The strict `typography` object is unchanged. No font catalog/lookup,
file/source access, normalization or rendering is performed by this projection;
existing caption paging, current-reference, Busy and lock arbitration remain.
`set_caption_font` in `edit_batch` requires canonical `caption` and an explicit
literal `font` string of at most256UTF8bytes, empty allowed, without control
characters. MCP's character-count `maxLength` is approximate; Rust byte/control
validation is authoritative. Only that saved string changes, with no trim,
casefold, normalization or lookup. Exact literal equality is a true no-op;
distinct empty/default names may render alike. Ordinary owner/ref/locks/live/
pending/E22 correction-Busy, atomic rollback/one Undo/retry rules remain. Names
are font-family metadata, not file/path/shell/external-URL resolution or new font
supply, resource authority or availability guarantees.

## Exact clip trimming

`trim_clip` is an `edit_batch` operation with required `clip`, `edge`
(`start` or `end`) and canonical nonnegative signed-i64 `time` ticks.
Time is the desired focused-timeline edge, not a source time or delta.
Current admission requires ordinary normal-speed Media with known source
lengths and aligned complete edit/sync partners (at most64). All must be
unlocked. Changed requests refuse magnetic local tracks and animated
local caption Fade/Typewriter curves. Static captions and clip keys follow
the existing model. Source-clamped, partial or unrepresentable requests
refuse atomically. Exact admitted equality leaves history unchanged.
One successful batch is one Undo; fresh owner/revision/focus, human-draft
Busy, retry and source preservation remain. No source files are edited.

## Duplicate existing clips

`duplicate_clips` in `edit_batch` takes1..64 unique saved `clips` IDs and returns
`created` IDs in timeline order. The existing Duplicate operation places copies
after the latest selected/expanded edge, preserving its neutral-track fallback.
Initial admission supports ordinary Media/Color, bounded complete partners and
no local Groups. Locks, source/clock bounds, owner/focus/Busy and one atomic Undo
remain. Originals and user clipboard/selection stay unchanged; no arbitrary
paste time or clipboard access is provided. Failed batches publish no copies.

## Set or clear the focused timeline range

`set_range` requires the current document reference and canonical signed-i64
decimal-string `start` and `end` ticks, with0<=start<end<=the checked focused
timeline end. The end may equal the content end. Values stay exact without frame
snapping, rounding, source-clock conversion or clamping. `clear_range` has no
other command members and explicitly removes the range; an old invalid raw UI
range can be cleared when the command otherwise qualifies.

These are guarded timeline view operations. The normal current owner,
reference/focus, preview/editing/audition/Busy checks remain, including equal
requests. Only the range changes: project, history/dirty, player/playhead,
selection and settings remain unchanged. `range_changed` returns the current
document, nullable range and `changed`. Equal admitted Set and absent
Clear are true no-ops. Exact retries retain the original receipt without
reapplying it, so retrying an older Set never revives a subsequently cleared
range. A fresh Inspect `view.range` observes the current raw range.

Existing export profiles and range-export rules remain unchanged. No playback,
device, file/resource or output authority is added.

```json
{"command":"set_range","start":"352800007","end":"1411200000"}
```

## Select a saved caption without seeking

`select_caption` requires the current document reference and a required nullable
`caption`: a canonical unsigned decimal-string saved caption ID, or explicit
`null` to clear selection. A non-null target must resolve uniquely in the current
focused caption track. Changed selections use the ordinary caption-list reveal;
no tool is activated and no seek, playback or settings write occurs. Clip
selection, range, project, history/dirty and all caption content stay unchanged.

`caption_selected` returns `document`, the nullable `caption` and `changed`.
Admitted equality is a true no-op. Clear can remove an old dangling selection
when otherwise admitted. Exact retries return their original receipt without
reapplying it; an older Select retry never revives a subsequently cleared caption.
Fresh Inspect `selection.caption` observes the current raw selection. Existing
owner/reference/focus, locks, Busy and hidden human-review guards remain; this
command adds no caption creation/editing or resource authority.

```json
{"command":"select_caption","caption":"1"}
{"command":"select_caption","caption":null}
```

## Explicit PNG frame destination approval

The local automation window also offers **Choose PNG frame destination**. The
user explicitly chooses one exact new `.png` file; a successful approval replaces
the single unused export grant, while rejected validation retains the old grant.
The `frame_png` profile is displayed in the window and Grants. The existing
`export_start` still accepts only its opaque grant ID, never a path or arbitrary
render options.

This profile captures the full root composition at the current paused ROOT
playhead, within the checked inclusive0..root-end range, using the current root
canvas size. It does not select a focused child frame, change the playhead or
provide a movie range/FPS selector. The existing current-reference/owner/Busy,
one-use job/status/cancel/retirement, exact-retry and no-clobber publication guards
remain. Approval alone writes no PNG and adds no source/device authority.

## Clip-local source markers

`inspect_clip_markers` requires current `document`, a unique current-focus saved
`clip`, canonical unsigned `offset` and `limit`1..64. `clip_markers_info` returns
`document`, `clip`, `marker_count`, stored-order `markers` and nullable
`next_offset`. Rows contain `id`, raw signed-tick `source_time`, literal `label`
(UTF8-bounded to1024bytes) and `label_truncated`. Reads include trim-hidden points
and observe old raw values without sorting, validation, source I/O or visibility
claims. Source time is not a timeline position or an implicit seek.

`add_clip_marker` and `update_clip_marker` in `edit_batch` require `clip`, an
explicit positive clip-local `marker` ID, nonnegative signed-tick `source_time`
and literal `label` (at most4096UTF8bytes, no NUL). Known positive source length
bounds the supplied time strictly below its end; no clamp/trim expansion occurs.
Add requires an unused local ID, Update a unique existing one. `remove_clip_marker`
requires `clip` and an existing unique `marker`. Added/updated rows sort by source
time and ID. A removed pair cannot be reused later in the same batch; IDs are
not global reservations. Exact admitted Update equality is a no-op. Ordinary
locks/owner/focus/Busy, atomic rollback/one Undo and exact receipt retry remain.
Removing the exactly selected local marker clears its UI selection; Undo does
not reselect it. Other clip data and lane markers remain unchanged.

The existing chapter resolver handles trim/speed: a clip at timeline0 with
source-in1s and2x speed maps source3s to timeline1s. A source7s point beyond its
played trim stays stored/readable without becoming a resolved chapter. No new
export or source-clock conversion policy is introduced.

## Saved track display height

`set_track_height` in an ordinary `edit_batch` changes only one uniquely saved
track in the current focused timeline. Required `height` is either `null` to
restore default storage or a canonical unsigned decimal string from `58` to
`240`. The existing display setter stores `58` as `null`; requests are validated
before that setter, so out-of-range values refuse rather than clamp. Track IDs
are saved identities, never row indices. Existing owner/reference/Busy, track
and scope locks, atomic rollback, one Undo and exact retry guards remain.
Admitted equal storage is a true no-op. No clips, volume, source, geometry,
user settings or other track fields change.

Fresh `inspect_tracks` replies include `height` for every row: raw saved nullable
u16 metadata, including older out-of-range values. A missing field in an older
reply means unavailable, distinct from explicit `null` default storage. This is
stored display metadata, not a rendering or source-availability promise.

```json
{"edit":"set_track_height","track":"1","height":"96"}
{"edit":"set_track_height","track":"1","height":null}
```

## Link and unlink existing clips for editing

`link_clips` in `edit_batch` takes2..64 unique positive saved `clips` IDs;
`unlink_clips` takes1..64. IDs resolve only in the current focused timeline.
Existing explicit edit-link partners join the affected closure (at most64),
including their lock checks. This first profile refuses affected saved recording
`sync_group` members rather than silently changing their recording relationship.
No caller-supplied link identity or implicit source/time conversion is accepted.

The ordinary model link operation allocates a link ID and makes the closure
follow normal linked edits; its result includes `link` and complete affected
`clips`. Unlink clears the explicit edit relationship and sets saved
`auto_sync_disabled:true`; its result includes affected `clips`. Results keep
requested IDs first, then existing partners in timeline order. Source recording
identity, clocks, positions and all other clip content remain unchanged by these
two operations. Equal admitted state is a true no-op. Existing locks/strong
owner/focus/Busy, fixed-point admission, atomic rollback/one Undo and exact retry
rules remain. An old retry returns its original receipt without reapplying it.

Inspect `sync_identity` retains its existing `sync_group` and adds optional
`edit_link` and `auto_sync_disabled`. Older omissions are unavailable; new
responses include both, with explicit null meaning no saved edit link. These
are raw containing-clip fields, not a read-time partner expansion or permission
claim. No new schema, settings or source/device authority is introduced.

## Track magnetic packing

`set_track_magnetic` in `edit_batch` requires one positive saved `track` ID and
an explicit boolean `magnetic`. The first write profile requires root focus,
unique identities, an unlocked target and unlocked complete saved-sync/edit-link
partners, with at most64 affected clips. It uses the existing model packing,
transition fitting and caption/recording following; related timeline positions
can change. It never silently detaches a saved group. Collision, ambiguous or
locked partners, unsafe time arithmetic and collateral metadata changes refuse
the whole batch. Checked admission conservatively bounds packing sums and every
potential follower end; uncertain extreme clocks may refuse unchanged.

Admitted equal state is a true no-op and retains existing gaps without invoking
normalization. Turning packing off retains the current positions; it does not
restore earlier gaps. Changed state is one ordinary atomic Undo, with existing
current-reference/owner/Busy/live-edit/retry guards. No explicit selection,
seek/range, settings, source/file or output authority is added; owned-preview
teardown retains its ordinary ownership/restoration rules.

New `inspect_tracks` replies include raw saved `magnetic` for every requested
row, including busy or locked observations. Older omission means unavailable,
distinct from a known stored `false`; readback does not grant edit permission.

```json
{"edit":"set_track_magnetic","track":"1","magnetic":true}
```

## Detach existing bound clip audio

`detach_audio` in an ordinary `edit_batch` takes only one positive canonical
saved `clip` ID. This first profile requires root focus, a uniquely resolved
moving Media clip with both valid already-bound GLOBAL video/audio indices and
one uniquely saved library item. It checks saved metadata without probing or
opening the source. Known positive source length, mono/stereo audio and valid
checked clocks are required. Recording link/sync membership refuses. Existing
explicit edit-link partners must all resolve uniquely and be unlocked; the
complete affected set including the new sound is bounded to64.

The ordinary model chooses an already existing free unlocked nonmagnetic track,
using its normal order below then above the picture. If none exists this API
refuses; it does not use the UI's automatic track-creation fallback. No caller
track/stream override, acquisition, path, playback or device permission is added.
The result identifies `clip`, new `audio` ClipId and saved destination `track` ID;
fresh Inspect exposes their normal saved bindings. Trim, speed and audio effects
stay on the normal sound copy. Ordinary detachment clears the sound copy's source
markers, picture transitions and motion blur; the original picture keeps them.
Unrelated metadata and manual captions must remain unchanged or the candidate
refuses. Other normal UI detach cases remain outside this initial API profile.

Existing current document/owner, locks, Busy/live-edit/pending/human-draft,
atomic rollback and one Undo rules apply. A fresh repeated detach after the
source audio binding is gone refuses unchanged. An exact retry returns its
original new IDs without reinserting a sound. Selection/playhead/settings and
source file bytes stay unchanged. This metadata edit does not claim decoding,
hearing or media-file validation beyond the saved descriptors.

```json
{"edit":"detach_audio","clip":"1"}
```

## Insert freeze frames and hold first or last frames

`freeze_frame` in `edit_batch` requires explicit nonnegative root-timeline `time`
and `length` ticks. `hold_frames` requires1..64 unique positive saved `clips`
IDs, `edge` start/end, and `length`. Length is at least1ms (705600ticks); no FPS,
implicit selection, default duration or source-time inference is accepted on the
wire. Results contain `created` still IDs in the ordinary model ordering.

Both operations are ROOT-only, including mixed batches, and reuse the existing
Freeze Frame/Hold First/Last model operations that insert timeline time and
update ordinary captions/markers. Hold edges use the current project frame grid,
not a media FPS. First admission bounds the root to64clips, refuses nested
Groups and unsupported pictures (including Lottie), requires saved known-length
video bindings, refuses any nonempty locked root track, and checks clocks before
insertion.
Normal source/document/owner/Busy/live/pending/locks, atomic rollback/one Undo and
exact receipt retry remain. A stale request refuses; an exact old retry does not
reinsert time after Undo. No arbitrary extreme-clock support is promised.

These commands do not invoke the UI speed tool, choose duration preferences,
select created clips, seek or rewrite range/settings. Use `select_clips`
explicitly to select results. The stills are normal silent saved media clips;
this is separate from `set_clip_freeze_region`, which freezes part of a picture.
No source acquisition, capture, optical flow or new decoder/pixel/quality claim.

## Resize an existing freeze or held frame

`set_still_length` in `edit_batch` requires one positive saved `clip` ID and
explicit `length` ticks of at least1ms (705600ticks), with no FPS/default. The
ROOT-only bounded profile reuses ordinary `set_still_length`: the chosen still
and normal aligned stills (starts less than1ms apart, same old length) resize
together. Results include `clip` and `stills`, chosen first then timeline order.
Equal admitted length is a true no-op after locks/identity/clock guards, without
a model resize, history entry or cancellation.

Changed length inserts/removes time through the ordinary model; source frames
stay fixed while later media, markers and captions follow. Shrinking may remove
static content/cues. Only vanished selected clip IDs and missing caption/marker
addresses are cleared; restored content is not auto-selected by Undo. Root
inventory<=64clips, nonempty track locks, Group/Lottie refusal, known saved video
bindings and checked clocks retain the initial conservative profile. A new
stale request refuses; exact old retries return receipts without resizing again.
Atomic rollback/one Undo and ordinary source/owner/Busy/live/pending guards stay.
Seek, range, speed-duration preference, settings and clipboard are not edited.
No source acquisition, decode/quality/hearing claim or visual freeze-region edit.

## Explicit root range tempo

`speed_range` in `edit_batch` requires canonical tick strings `start`/`end`
(`0 <= start < end <= current root content`) and `factor_ppm` from `100000` to
`10000000`. It uses the existing Timeline speed-of-range operation with the
current project frame rate and all tracks; no caller FPS, tracks, source path,
selection or UI range is accepted. The result returns the normal snapped
`start`/`end`. Frame snapping can change the effective factor; the requested PPM
is not an exact effective-speed guarantee.

The first root-only profile retains the checked frame-hold inventory: at most64
root clips, positive unique clip/track IDs, no Group/Lottie and no nonempty locked
tracks. Every affected moving Media clip must lie wholly inside the changed
range: use explicit Split first for a boundary crossing. The candidate must keep
the complete clip-ID set and every original moving Media source binding, source
in/known length and exact source-end interval. Normal frame/PPM quantization or
short-clip deletion that cannot meet these checks refuses atomically; no material
is silently dropped and no comparison tolerance is added. Conservative numeric
headroom is a representability guard, not an ASR-duration limit.

After common owner/reference/locks/Busy/inventory/clock and range admission,
`factor_ppm:"1000000"` is a true no-op returning the original unsnapped interval;
it does not perform timing surgery even when media crosses its boundaries.
Changed results use normal marker/caption/key/sync rules, one Undo, batch rollback
and exact retry receipts. Caption lifetime/cleanup remains ordinary. Host range,
clip selection, playhead, settings and source file bytes are not changed; use the
separate explicit SetRange command when desired. This adds no decoder, source,
output/device authority or clock-drift/alignment algorithm.

```json
{"edit":"speed_range","start":"0","end":"1411200000","factor_ppm":"2000000"}
```
## Duplicate clips at an explicit destination

`duplicate_clips_at` in `edit_batch` requires `clips` (1..64 unique positive
saved ID strings), `time` (nonnegative root tick string) and `track` (positive
saved destination base-track ID string). This is same-document private Copy/Paste,
not a host/system clipboard operation or cross-project import. The ordinary model
expands complete saved edit/sync partners; every source and partner must resolve
uniquely and be unlocked. Output `created` follows normal timeline/copy order,
not request order. Use `select_clips` explicitly to select returned IDs.

The first profile requires root focus, at most64 existing root clips, no Group/
Lottie or nonempty locked track. Sources are existing saved-bound Media, including
ordinary captured stills, Color and static Annotation Shape/Line without Sketch.
For every occupied relative copied row, the matching destination row must already
exist, be unlocked and nonmagnetic, with the exact translated interval free.
Missing rows/collision refuse; no next-track fallback, new track or repacking.

Checked clocks/source capacity precede normal copy/paste. A private candidate
must retain all original clips, track metadata, manual captions, markers and
camera after copies are removed, with fresh unique IDs and exact destination/
source spans. Normal model group and sidechain remapping remains authoritative.
One atomic Undo, exact retry, stale/owner/Busy/live guards and rollback remain.
The existing automatic `duplicate_clips` behavior is unchanged. No clipboard,
implicit selection/seek/range, settings, source-file/resource or output grant
changes are introduced.

```json
{"edit":"duplicate_clips_at","clips":["7","2"],"time":"4233600000","track":"3"}
```

## Delete an exact root range or stitch it closed

`delete_range` in `edit_batch` requires canonical signed-i64 tick strings
`start`, `end` and a real JSON boolean `ripple`. Require0<=start<end<=the checked
root content end. `false` uses ordinary Delete Range and leaves the gap; `true`
uses ordinary Stitch, moving later material left. This is independent of the
UI range band and does not infer caption/word boundaries or source timestamps.

The ROOT-only first profile admits at most64input clips and refuses Group,
Lottie, nonempty locked tracks and unsafe source/key/clock metadata. Before
cutting it refuses any retained outside clip or cue fragment shorter than1ms,
so explicit bounds are never silently widened by the model's tiny-part rule.
The private candidate uses the existing all-track delete_range operation;
ordinary captions/markers/keys/sync/sidechain behavior remains authoritative.
In particular, lane markers inside the removed interval retain their normal
model treatment; the API does not invent extra marker deletion.

Results `removed` list original clip IDs now absent, in original timeline order;
`created` list only fresh surviving split clip IDs, in new timeline order.
Transient discarded split IDs, new caption IDs and shifted neighbors are not
this result's scope. An admitted empty nonripple gap may be a true no-op.
Existing strong owner/ref/Busy/live/pending/lock guards, atomic rollback, one
Undo and exact receipt retry remain. Changed missing selections are pruned,
without selecting split results; seek, UI range, settings and clipboard stay.
No files/source grants, acquisition, container-offset or new schema authority.

## Ripple-delete explicit root clips

`ripple_delete_clips` is a separate `edit_batch` operation taking1..64 unique
positive canonical saved clip IDs. The root-only first profile uses the existing
checked frame-hold inventory: at most64 root clips, unique clip/track identities,
valid saved source/curve clocks, no Group/Lottie and no nonempty locked track.
Normal explicit edit-link and saved-sync partners are resolved completely.
Checked per-track widths/retained starts and common representability headroom
precede the normal Timeline::ripple_delete_clips call on a private candidate.
No source file is opened, re-probed, inferred from an ordinal or acquired.

This is the normal selected-clip ripple operation, not global DeleteRange/Stitch.
It removes the selected/expanded clips and closes their gaps on their own tracks.
The `removed` result is the actual normal model order: tracks in order, selected
positions right-to-left within each track. Captions and resolved clip-source
markers follow retained clips normally; lane marker and composition-camera clocks
remain unchanged under the existing operation. Surviving source bindings/windows,
library, file bytes, clipboard, seek/settings and host UI range stay intact.
Only missing clip/caption/marker selections retire through ordinary cleanup.

Existing owner/current-reference/Busy/live-edit/human-draft/lock, atomic rollback,
one Undo and exact retry rules apply. An exact retry returns its original removed
IDs without deleting later/restored material. Empty/invalid/missing/stale requests
refuse unchanged. This adds no word-cut, phonetic, decoder, path/output or device
permission. Existing `delete_clips` keeps its non-ripple contract unchanged.

```json
{"edit":"ripple_delete_clips","clips":["1","3"]}
```
## Copy a clip range at an explicit destination

`copy_range_at` in `edit_batch` requires canonical signed-tick strings `start`,
`end`, `time` and a positive saved target base-track ID `track`. Require
`0 <= start < end <= root content end` and destination `time >= 0`. This copies
clip portions only, not the manual caption lane or timeline markers. It uses
private same-document normal `copy_range`/`paste`; no editor/system clipboard,
selection, seek, UI range, settings or source files are changed.

The relative row base is the **lowest globally nonempty root row**, including a
row outside the selected range. Every occupied relative destination must already
exist, be unlocked/nonmagnetic and exactly free. There is no fallback/new track.
The bounded root profile and supported sources match `duplicate_clips_at`,
including Media stills; Groups/Lottie/nonempty locked tracks refuse. Any positive
clip intersection shorter than1ms refuses the whole batch before the model can
silently skip it. Cut/key/source clocks, capacities and translated ends are
checked first. Normal model cuts remove boundary transitions/audio fades and
rebase animations; normal copied relationship/sidechain remapping is retained.

Fresh IDs follow normal copied order. Originals, track metadata, manual captions,
lane markers and camera must remain unchanged after copies are removed. Normal
reference/owner/Busy/live guards, one atomic Undo, exact retry/stale handling and
rollback remain. This is clip-range copying, not cross-project interchange.

## Read and set existing procedural-background colors

Inspect `background_palette` is optional: older missing is unavailable; new
rows always contain `state:none` for non-backgrounds or `state:saved` with
required literal `kind` and `colors`. Kind is raw existing model spelling
`Gradient`, `Radial`, `Flow`, `Waves`, `Stripes` or `Bokeh`. Colors are exactly
three arrays of four straight RGBA bytes, including transparent RGB values.
This O(1) saved-field observation performs no rendering/default inference or
edit-permission claim; existing page/ref/Busy/read policy remains.

`set_background_colors` in `edit_batch` requires a positive canonical saved
`clip` ID and exactly three RGBA arrays of four integer channels0..255. It
changes only `Background.colors` on one unique current-focus background, never
kind/speed/angle/scale, source/timing, effects/keys, captions or other clips.
There is no creation, default, clamp, premultiplication or palette reorder.
Unrelated saved float parameters are not repaired. Ancestor/track locks and
strong owner/ref/Busy/live/pending/fixed-point guards apply even to equality.
Equal admitted palettes are true no-ops; normal mixed-batch validation, rollback,
one Undo and exact receipt retry remain. No paths/images/shader/settings/source
authority is introduced. Raw kind spelling is the saved model representation,
not a promise that another command uses the same input enum spelling.

## Declared recorded-cursor scalar controls

Three `edit_batch` operations expose existing cursor controls on one uniquely
saved current-focused Media/video clip: `set_clip_cursor_hidden` takes strict
boolean `hidden`; `set_clip_cursor_scale` takes canonical unsigned PPM string
`scale_ppm`250000..4000000; `set_clip_cursor_smoothing` takes `smoothing_ppm`0..1000000.
PPM is stored using ordinary f32(integer)/1000000 conversion, not exact rational
arithmetic. Only the named scalar changes; cursor paths/effects, keys, source,
captions and other fields remain intact.

Eligibility follows the existing Project::cursor_path rule after unique saved
clip/media/global-video checks: the project must already declare a cursor for
that screen/primary video stream. This reads metadata only, never discovers,
canonicalizes, checks existence, opens or parses a cursor/source file. It adds no
cursor recording/acquisition/path exposure or data-readiness/rendering promise.
Both stored cursor scalars must be finite for mutation; otherwise the request
refuses. Finite legacy values outside UI bounds remain literal; an explicit named
setter may replace only its own field. Current owner/ref/focus/scope/track locks,
ancestor fixed-point, Busy/live/pending/human-draft, rollback/one Undo/retry rules
remain. Equality is guarded and retains bits/history/async ownership; smoothing
zero does not rewrite saved negative zero.

Inspect adds optional `cursor_controls` with required `hidden`, `scale` and
`smoothing` members. New replies always include it; an older missing block means
unavailable. Scale/smoothing are raw canonical finite-f32 strings, with explicit
`null` for nonfinite stored values. Null is not a synthesized default or edit
permission; the raw summary is available even for noneligible clips and contains
no path. No UI, project schema, settings, renderer/device or output grant changes.

```json
{"edit":"set_clip_cursor_hidden","clip":"1","hidden":true}
{"edit":"set_clip_cursor_scale","clip":"1","scale_ppm":"1600000"}
{"edit":"set_clip_cursor_smoothing","clip":"1","smoothing_ppm":"600000"}
```
## Create a model-default procedural background

`add_background` requires `track`, `start`, `duration` and strict lowercase `kind`:
`gradient`, `radial`, `flow`, `waves`, `stripes` or `bokeh`. Use a positive saved
root track ID and canonical signed-tick strings: nonnegative start, duration at
least1ms and a representable checked end. The existing destination must be unique,
unlocked, nonmagnetic and exactly free. There is no new track or gallery fallback.

Creation uses exactly `Background::new(kind)`: RGBA colors
`[[38,52,120,255],[112,64,160,255],[232,110,120,255]]`, background speed`1`,
scale`1`, angle`30`degrees. These are model defaults for all six kinds, with no
gallery preset or project-theme inference. `Clip::new` uses source-in`0`, no
source length and its ordinary clip defaults. Other clips/track metadata/manual
captions/lane markers/camera must remain exact; incidental model normalization
refuses atomically. The result returns the fresh clip ID without selecting it.

Normal current owner/reference/Busy/live/lock guards, one Undo, exact retry and
rollback apply. No selection/seek/UI-range/clipboard/settings, resource/path/file,
device or rendering-policy change is introduced. Input kind strings are strictly
lowercase; raw saved model kind observations, where available, retain their
existing model representation and are not creation admission.


### Existing procedural-background motion

`set_background_motion` is an atomic EditBatch operation with a positive saved
`clip` ID and all three required canonical unsigned decimal strings:
`motion_speed_ppm`0..3000000, `scale_ppm`250000..4000000 and
`angle_millidegrees`0..360000. It targets only an existing uniquely identified
Background in the current focus. Speed and scale divide by1000000; clockwise
angle degrees divide by1000, without defaults, clamping or angle wrapping.
Only these three stored scalars change. Kind, three straight RGBA colors,
geometry, authored keys, source clocks and all other clip/project data remain.
The model saves angle for every kind; Radial, Flow and Bokeh currently do not
use direction. The API does not infer a different kind or normalize that value.

Inspect clip rows optionally include `background_motion`: older omission is
unavailable; new replies contain `none` for another source or `saved` with all
required `speed`, `scale` and `angle` members. Each is the exact canonical finite
saved f32 string (including -0 or legacy values outside UI bounds), or explicit
null for a nonfinite saved scalar. This is metadata, not a frame sample, validity
or permission assertion. It is independent of any palette summary.

Existing owner/reference, Busy/live/pending, ancestor/track-lock, atomic rollback,
one Undo, exact-retry and focus guards remain. Guarded equal complete motion is a
true no-op and retains saved negative zero. Mixed batches still validate every
operation. Existing set_clip_speed/set_clip_scale bounds and all renderer,
model, schema, settings, file and resource authorities remain unchanged.


### Exact opacity keys on the current focused picture clip

`upsert_clip_opacity_key` takes required saved `clip`, clip-relative `time` and
`opacity_ppm`; `remove_clip_opacity_key` takes `clip` and `time`. IDs and values
are canonical decimal strings, with positive ClipId, exact ticks0..duration
inclusive and opacity0..1000000 PPM. No FPS snap, easing argument, source/partner
edit, selection, host range or playhead change occurs. PPM uses ordinary f32
integer division by1000000. Same picture-source eligibility as constant opacity,
unique focused identity, local/ancestor locks, current owner/ref/Busy/live/pending/
human-draft, fixed-point, atomic rollback, one Undo and exact retry rules apply.

The existing model is the timing authority: changing a key preserves its easing;
a new key uses EaseInOut. Removing a key preserves remaining easing, while final
key removal promotes its animated value to the constant. Stored mutation curves
must be sorted/distinct with finite values and clocks within the current clip;
unsafe/trimmed clocks refuse rather than normalize. New additions beyond64 keys
refuse without dropping old data; updates/removals of safely admitted larger
curves remain possible. Guarded equal upserts and absent-key removals preserve
bits/history/async custody, including unrelated legacy nonfinite metadata.

Inspect adds optional `opacity_keys` with required `key_count`, `keys` and
`keys_truncated`. New rows include it; old missing summaries are unavailable.
The first64 keys retain their original saved order, signed relative tick strings,
exact existing easing (`linear`, `ease_in`, `ease_out`, `ease_in_out`, `hold`) and
required nullable canonical-f32 `value`. Nonfinite is explicit null; finite raw
out-of-domain values and negative zero stay literal. Count/truncation does not
trim the saved curve. This observation does not validate or sample it and does
not imply edit permission, source access or renderer output.

```json
{"edit":"upsert_clip_opacity_key","clip":"1","time":"0","opacity_ppm":"250000"}
{"edit":"remove_clip_opacity_key","clip":"1","time":"705600000"}
```
### Existing procedural-background pattern

`set_background_kind` requires only positive saved `clip` and strict lowercase
`kind`: gradient, radial, flow, waves, stripes or bokeh. It reuses
BackgroundCreateKind and targets one existing unique Background in the current
focus, changing only the saved kind as the properties ComboBox does. It does
not apply a gallery preset, recreate the source or replace defaults. Existing
colors (including alpha-zero RGB), speed, scale, angle, timing, transforms,
curves, effects, links and other content stay exact. The existing optional
`background_palette` Saved.kind reads the result using literal Pascal-case
model spelling; no separate read field or enum is added.

Normal owner/reference, Busy/live/pending, ancestor/original-track locks,
nonroot fixed-point admission, atomic rollback/one Undo and exact retry remain.
An admitted equal kind is a true no-op even with unrelated legacy NaN metadata;
all later mixed-batch operations still validate. The global kind union and
DeviceFrame/AddBackground operation-local enums retain their existing bounds.
No renderer, model, schema, settings, source-path or acquisition policy changes.

## Recorded cursor highlight and spotlight

`set_clip_cursor_highlight` requires `clip`, literal four-byte RGBA `color` and
`cursor_radius_millipixels`8000..200000. `set_clip_cursor_spotlight` requires
`clip`, `cursor_radius_millipixels`20000..600000 and `dim_ppm`0..1000000. Integers
are canonical unsigned strings; radii convert with ordinary f32/1000 recorded
pixels, dim with f32/1000000 (quantization possible). No partial/default/clamp.
`clear_clip_cursor_highlight` and `clear_clip_cursor_spotlight` take only `clip`.

Each operation changes only its named optional slot through the existing saved
primary recorded-cursor guard; scale/smoothing must remain finite. No sidecar
discovery/existence/read/probe, cursor-data availability or new source grant is
inferred. Explicit Set may repair bad old values in that slot; other cursor
slots/scalars/path/curves and clip/source fields remain unchanged. Same values
and clearing absence are guarded no-ops, preserving raw zero signs/history and
async authority; cursor-only batch no-ops tolerate unrelated legacy NaN fields.
Existing owner/ref/focus/ancestor+track locks/live/pending/rollback/one Undo/retry
remain shared. No rendering/device/hearing/settings/file/output claim is added.

New `cursor_decorations` readback has required nullable `highlight` and `spotlight`.
Present highlight retains color and required nullable radius; spotlight retains
required nullable radius/dim. Each finite scalar is its exact canonical saved
f32 string, including negative zero/out-of-UI values; nonfinite is explicit null
without hiding other fields. Null slot means absent, outer older omission means
unavailable. Raw metadata is not edit qualification or source-data readiness.


### Existing cursor magnifier

`set_clip_cursor_magnify` requires only positive saved `clip`,
`cursor_radius_millipixels`20000..400000 and `zoom_ppm`1200000..6000000,
all canonical unsigned decimal strings. Radius becomes recorded pixels /1000;
zoom becomes /1000000 with the ordinary f32 conversions. It replaces only the
optional CursorMagnify slot. `clear_clip_cursor_magnify` takes only clip and
removes that slot, including malformed old named-slot values. It preserves all
other cursor styles, replacement/path edits, source clocks, curves and content.

The existing cursor-controls target predicate is unchanged: one uniquely saved,
unlocked current-focus Media clip bound to declared screen/primary video with
one saved cursor declaration and finite old cursor scale/smoothing. No path
lookup, existence/probe/read, cursor-data parsing, acquisition or permission is
added. Existing ancestor/owner/ref/Busy/live/pending/fixed-point guards and
atomic rollback/one Undo/exact retry remain. Equal magnifier values and absent
Clear are guarded true no-ops even with unrelated legacy NaN metadata.

Optional Inspect `cursor_magnify` is unavailable when absent in an older reply;
new rows always report `none` or `saved` with BOTH required nullable `radius`
and `zoom`: exact finite raw f32 strings including -0/out-of-UI values, or null
for nonfinite. This raw metadata is no source/render/readiness/edit assertion.
Cursor radius uses its separate shared union; magnify enforces its narrower
operation-local bounds without altering decoration or unrelated effect rules.
No model/schema, renderer, UI, settings, dependency or device policy changes.


## Recorded cursor visual click feedback

`set_clip_cursor_click_feedback` requires positive saved `clip`, strict string
`click_style` (`rings` or `target`), literal RGBA4 `left_color` and `right_color`,
and `cursor_radius_millipixels`10000..150000 as a canonical unsigned string.
Radius uses ordinary f32(integer)/1000 recorded pixels (quantization possible).
There is no duration argument. Existing feedback keeps its exact saved duration
only when finite and 0..10 seconds, including negative zero; absent feedback uses
`ClickRings::default()` duration0.45 seconds. Other old durations refuse Set
unchanged. The10s bound is only this setter's admission, not a global model rule,
a renderer repair or an extreme-clock guarantee. No value is clamped/rewritten.
`clear_clip_cursor_click_feedback` takes only `clip` and can remove malformed
feedback. Only the named `cursor.clicks` slot changes; click sound, other cursor
slots/scalars/path/curves, clip/source data and settings remain unchanged.

The existing saved-primary recorded-cursor/finite base scale+smoothing guard,
unique current target, owner/ref/focus/ancestor+track locks/live/pending,
rollback/one Undo/retry apply before equal or absent-clear no-ops. Cursor-only
No-op batches preserve bits/history/async custody despite unrelated legacy NaNs.
No cursor file existence/read/discovery/probe or new source grant is implied.
This is visual feedback only: no audio/device/renderer/output claim or change.

New inspect rows include `cursor_click_feedback`: `state:"none"` means absent;
`state:"saved"` has strict `style`, literal `left_color`/`right_color`, and required
nullable `radius`/`duration`. Each finite scalar is its exact saved f32 string,
including -0/out-of-UI/negative legacy durations; nonfinite is explicit null.
Older missing outer fields are unavailable, never inferred absent. Raw metadata
is independent of write admission, cursor-data readiness or render validity.


### Easing of one existing opacity key

`set_clip_opacity_key_easing` requires `clip`, `time` and `easing`. The saved
positive ClipId and clip-relative exact ticks are canonical decimal strings;
time must be0..duration inclusive and identify an existing key. Easing is exactly
`linear`, `ease_in`, `ease_out`, `ease_in_out` or `hold`, applied to the segment
starting at that key. The last key's saved easing can be edited even when no later
segment currently uses it. No key is created and no value, time, other key/channel,
source, partner, selection, playback or range is replaced.

The existing safe ordered/distinct finite in-cue opacity-curve admission and
picture-source qualification, current focus/owner/ref, local+ancestor locks and
fixed-point, Busy/live/pending/human-draft, atomic rollback/one Undo/retry rules
remain. Missing keys refuse; equal easing is a true guarded pure-key no-op with
history/async custody preserved, including unrelated legacy nonfinite metadata.
The existing optional bounded `opacity_keys` readback already reports raw easing;
older missing summaries remain unavailable. No renderer/UI/schema/resource grant.

```json
{"edit":"set_clip_opacity_key_easing","clip":"1","time":"0","easing":"ease_in"}
```

### Exact position keys on the current focused picture clip

`upsert_clip_position_key` requires `clip`, `time`, `x_millipixels` and
`y_millipixels`; `remove_clip_position_key` requires `clip` and `time`;
`set_clip_position_key_easing` requires `clip`, `time` and `easing`. These are
`edit_batch` operations with matching snake-case results identifying the clip.
IDs, times and coordinates are canonical decimal strings. The saved ClipId must
be positive and resolve uniquely in the current focus. Time is an exact
clip-relative tick from zero through the positive clip duration, inclusive;
there is no frame snap or source-clock conversion. Both signed coordinates use
the existing constant-position bounds, -100000000 through 100000000 inclusive,
and ordinary `f32(integer) / 1000` storage. Large nearby requests can quantize to
the same pair; no millipixel precision guarantee or clamp is added.

Picture eligibility is the existing Properties `has_video` rule. Any saved
`timed_layout` recipe refuses, including equal writes: explicitly Detach its
layout first. The base pair and every saved position key must be finite, and
keys must be strictly ordered, distinct and within the current clip duration.
Malformed or trim-preserved out-of-span curves refuse without normalization.
A new key uses the existing model `set_at(time, pair, true)` and ordinary
EaseInOut; updating an existing key retains its outgoing easing. New additions
at 64 keys refuse, while safe updates and removals on larger saved curves stay
available. Removal uses ordinary model removal: a missing key is an admitted
no-op and removing the final key promotes its animated pair to the base.
Explicit easing accepts only `linear`, `ease_in`, `ease_out`, `ease_in_out` or
`hold` and addresses an existing exact key; a missing key returns NotFound.

Every normal owner/current-reference, focused ancestor/local lock, group refresh
fixed-point, busy/live-edit/pending/human-draft, atomic rollback, one Undo, exact
retry and changed-notification guard remains. Admission precedes equality. A
separate complete pure-position-key batch guard compares only position-channel
bits; equal upserts, missing removals, equal easing and net-equal admitted
batches retain history and async custody even with unrelated legacy NaN. All
other fields, curves, source clocks, sources, partners, UI and settings remain.
The existing constant-position operation and its authored-key refusal stay as
before. This API edits the saved position channel, not sampled behavior, motion
path, camera, layout or effective render position.

Inspect clip rows add optional `position_keys` with required `key_count`, `keys`
and `keys_truncated`. New replies populate it; an older missing outer field is
unavailable. `keys` contains the first 64 entries in stored order, each with raw
signed decimal `time`, outgoing `easing` and a required exact two-entry `value`
array. Each component is independently a canonical finite-f32 string or null for
nonfinite saved data. Finite legacy out-of-range values and negative zero remain
exact; one invalid component does not hide the other. `key_count` is the full
stored count and `keys_truncated` reports omitted entries without deleting them.
This is raw observation, including locked/busy or malformed saved curves, with
no edit-admission, curve-validity, sample, permission or render assertion and no
source/file/child access.

### Saved picture scale keys

`upsert_clip_scale_key` takes required `clip`, `time`, `scale_ppm`;
`remove_clip_scale_key` takes `clip`, `time`; `set_clip_scale_key_easing` takes
`clip`, `time`, `easing`. The ClipId must be positive, saved and unique in the
current focused timeline. IDs, exact clip-relative ticks and PPM are canonical
decimal strings. Time is0..duration inclusive, with positive clip duration.
Scale uses exactly the constant setter's10000..20000000 PPM bounds and ordinary
f32(integer)/1000000 conversion;1000000 is1. Nearby large integers can quantize
to the same saved f32. No float, clamp, snap or default is accepted. Easing is
exactly `linear`, `ease_in`, `ease_out`, `ease_in_out` or `hold`.

Only the saved scale animation channel changes. Ordinary `set_at` preserves an
existing key's easing; new keys use EaseInOut. Explicit easing changes require an
existing key and affect its outgoing segment. Removing the last key promotes its
saved value to the constant exactly as ordinary UI. New additions beyond64 keys
refuse; safe updates/removals of larger saved curves remain available. Base and
all keys must be finite, with keys sorted, distinct and within the clip duration.
Finite legacy scale values outside the setter domain remain literal. A saved
`timed_layout` recipe refuses every scale-key operation, including equality;
explicit Detach is required first. Existing constant scale setters retain their
authored-key refusal.

Existing Properties picture eligibility, local/ancestor locks, fixed-point scope,
owner/current document reference, Busy/live/pending/human draft, atomic rollback,
one Undo, retry and change notifications apply. Target guards run before equality.
Complete pure-scale-key batches with equal resulting saved channels are true
no-ops preserving bits/history/async custody even with unrelated legacy NaN.
Other transform channels, source clocks/bytes, effects/audio, recipes, partners,
selection/playhead/range and settings remain unchanged.

Each new Inspect clip row has optional `scale_keys` with required `key_count`,
`keys`, `keys_truncated`. Older missing outer fields are unavailable. At most the
first64 keys in stored order are reported, retaining exact raw tick `time`,
`easing`, and required nullable `value`: canonical exact saved finite-f32
`ClipPoseValue`, including -0 and finite out-of-domain values, or explicit null
for nonfinite values. Counts/truncation never delete stored data. This is raw
metadata without curve qualification, sampling, renderer/source/permission proof
or child/file access.

```json
{"edit":"upsert_clip_scale_key","clip":"1","time":"0","scale_ppm":"1500000"}
{"edit":"set_clip_scale_key_easing","clip":"1","time":"0","easing":"ease_in"}
{"edit":"remove_clip_scale_key","clip":"1","time":"0"}
```


### Exact rotation keys on the current focused picture clip

`upsert_clip_rotation_key` takes required `clip`, `time`, `millidegrees`;
`remove_clip_rotation_key` takes `clip`, `time`; `set_clip_rotation_key_easing`
takes `clip`, `time`, `easing`. IDs are positive unique saved ClipIds in the
current focused timeline. Every number is a canonical decimal string: exact
clip-relative ticks `0..duration` inclusive with positive duration, and signed
millidegrees `-3600000..3600000`. Conversion is ordinary `f32 / 1000` degrees;
there is no wrap, clamp, default or frame snapping. Easing is exactly `linear`,
`ease_in`, `ease_out`, `ease_in_out` or `hold`, and requires an existing key.

New keys use ordinary EaseInOut; updating a value retains its easing. Equal
resulting values retain the exact old bits, including `-0`. Removal uses the
normal model operation, promoting the final animated value to constant when no
keys remain. Both the stored base and every key must be finite, with distinct
ordered in-duration times. Attached `timed_layout` refuses until explicit Detach.
New additions at 64 keys refuse; safe updates/removals above that cap remain.
Only the rotation channel changes; all other channels, keys, recipes, effects,
source clocks, audio and UI remain. Constant `set_clip_rotation` continues to
refuse every authored rotation key.

The existing owner/current-reference/local and ancestor locks/Busy/live/pending/
human-draft/fixed-point/atomic rollback/one Undo/retry/notification rules apply
before equality. Pure rotation-key batches compare stored rotation bits after
all guards, retaining history and asynchronous custody for true no-ops even
with unrelated legacy NaN.

Inspect adds optional `rotation_keys` with required `key_count`, `keys` and
`keys_truncated`. Older missing readback is unknown. The first 64 keys retain
stored order and exact raw `time`, required nullable `value`, and `easing`.
Finite values are exact canonical ClipPoseValue strings, including legacy
out-of-UI values and `-0`; nonfinite values are explicit null. Truncation never
deletes data. This read has no curve-validity, sampling, rendering, permission
or source-access meaning.

### Animated crop keys

`upsert_clip_crop_key` requires `clip`, `time`, `left_ppm`, `top_ppm`,
`right_ppm` and `bottom_ppm`. `remove_clip_crop_key` requires `clip` and `time`.
`set_clip_crop_key_easing` requires `clip`, `time` and `easing`, with the same
five strict lowercase values as opacity-key easing. Its key must already exist;
a missing key returns NotFound. All four crop edges share one saved model key.

Integer arguments are canonical decimal strings. The unique positive saved clip
ID resolves only in the current focused composition, with the existing constant
crop picture eligibility (annotations excluded). Duration must be positive and
time must be an exact local tick in `0..duration`, including both ends. Each PPM
edge must be `0..950000`, with left+right and top+bottom each at most `990000`.
The complete integer tuple is checked before ordinary `f32(ppm)/1000000`
conversion. There is no snapping, clamping or normalization.

Both the stored base rectangle and every stored key rectangle must satisfy the
existing model crop domain: finite edges `0..0.95`, opposed sums no greater than
`1 - MIN_VISIBLE + f32::EPSILON`. Key clocks must be strictly increasing,
distinct and within the current duration. Attached `timed_layout` recipes refuse
until the user explicitly Detaches them. These operations never detach or
regenerate a recipe, repair a legacy curve or change another channel.

Value updates preserve existing easing; new keys use the model's ordinary
EaseInOut. Removal preserves remaining keys and promotes the final removed key's
rectangle to the constant through the ordinary model helper. New additions cap
at64; safe updates, easing changes and removals of larger curves remain allowed.
Owner/reference, local+ancestor locks, enclosing Root fixed-point,
Busy/live/pending/human-draft, atomic rollback, one Undo, exact retry and changed
notification rules apply before equality. Pure crop-key batches compare the
complete crop channel bitwise. Equal upserts preserve saved zero signs, and
missing-key removals are true no-ops preserving history and asynchronous custody,
including when unrelated legacy metadata contains NaN.

Inspect adds optional `crop_keys` with `key_count`, `keys` and `keys_truncated`.
The first64 keys retain saved order, raw local `time` and `easing`. Every key has
a required `value` array of exactly four independently nullable canonical finite
f32 strings in left/top/right/bottom order. Finite legacy out-of-domain values
and `-0` remain raw; each nonfinite edge becomes explicit null. An older missing
outer summary is unavailable. This projection does not validate, sample, grant
edit permission or describe effective geometry/readiness. Truncation never
deletes stored keys. Source clocks, audio, other channels, partners and view stay
unchanged.

```json
{"edit":"upsert_clip_crop_key","clip":"1","time":"0","left_ppm":"250000","top_ppm":"125000","right_ppm":"0","bottom_ppm":"0"}
{"edit":"set_clip_crop_key_easing","clip":"1","time":"0","easing":"linear"}
{"edit":"remove_clip_crop_key","clip":"1","time":"0"}
```


## Clip volume-envelope keys

`upsert_clip_gain_key` in `edit_batch` requires `clip`, `time`, and `gain_ppm`.
`remove_clip_gain_key` requires `clip` and `time`. `set_clip_gain_key_easing`
requires `clip`, `time`, and `easing`. These are closed edit variants: no omitted
values, extra fields, floating arguments or defaults. `clip` is a positive saved
ClipId encoded as a canonical unsigned decimal string. `time` is an exact local
tick string within `0..duration`, inclusive, and duration must be positive. There
is no frame snapping or source-clock conversion. `gain_ppm` is a canonical
unsigned decimal string in `0..4000000`; `1000000` is unity. The service checks
bounds before ordinary `f32(ppm)/1000000` conversion, which can quantize. It does
not clamp, normalize or convert dB.

The edit resolves one unique clip in the current focus using the existing
Properties `source.has_audio()` eligibility. Missing/ambiguous IDs, local and
ancestor locks, stale owner/reference, Busy, open live edits and pending work
refuse before equality. A non-root edit also requires the existing unchanged
Root-wrapper fixed point. Volume base and every existing volume key value must
be finite, and saved keys must be strictly ordered, distinct and within the
current duration. Finite old negative or above-UI values remain unchanged unless
explicitly addressed; malformed curves are not repaired implicitly.

Upsert uses ordinary `set_at(time, gain, true)`: an existing key retains its easing,
and a new key uses `EaseInOut`. New additions are capped at64 volume keys; safe
updates and removals remain available for larger saved curves. Removal of an
absent key is an admitted no-op. Removal of the final key promotes its value to
the normal model constant. Explicit easing requires an existing key (otherwise
`NotFound`) and accepts exactly `linear`, `ease_in`, `ease_out`, `ease_in_out`,
or `hold`. It changes only that key's outgoing easing. Equal admitted values
retain old bits, including negative zero. Pure gain-key batches compare the
complete channel bitwise after guards, so unrelated legacy NaN cannot create
history or revoke asynchronous custody for a no-op.

Only `clip.audio.volume` changes. Fades, effects, pitch, keep-pitch, source/global
stream binding, clocks, partners, visual transforms, timed-layout recipes and
UI state remain. An existing `timed_layout` is compatible with these independent
audio edits. Existing `set_clip_gain` continues to refuse authored volume keys.
Atomic rollback, one Undo, exact sequence retry and ordinary change notifications
apply. No source read, decode, file permission or device access is added.

Inspect clip rows include optional `audio_gain_keys` with required `key_count`,
`keys` and `keys_truncated`. New rows include it; older outer omission means
unavailable. The first64 saved keys retain stored order, exact signed local tick
strings, easing, and a **required nullable** `value`. Finite values are exact
canonical `f32::to_string` text, including `-0`, negative and above-UI legacy
values; nonfinite values are explicit `null`. Truncation affects readback only.
This raw observation neither validates nor samples the curve and makes no
setter-permission, level, peak, clipping or effective-audio claim.

```json
{"edit":"upsert_clip_gain_key","clip":"1","time":"0","gain_ppm":"500000"}
{"edit":"set_clip_gain_key_easing","clip":"1","time":"0","easing":"linear"}
{"edit":"remove_clip_gain_key","clip":"1","time":"0"}
```

### Paged saved animation keys

`inspect_clip_keys` reads one saved animation channel without changing it. Supply
the latest `document` returned by Inspect or another current response, a positive
canonical decimal-string `clip`, `animation_channel`, canonical unsigned-string
`offset` and integer `limit` from1 through64. The channel is exactly `position`,
`scale`, `rotation`, `opacity`, `crop` or `audio_gain`; `channel` is not an alias.
The clip must occur uniquely in the CURRENT focused timeline. Missing clips
return NotFound and ambiguous saved identities return InvalidEdit. The query
does not search ancestors, child Groups or the global project.

```json
{"command":"inspect_clip_keys","clip":"1","animation_channel":"opacity","offset":"64","limit":64}
```

The `clip_keys_info` response contains a strict `inspection` with current
`document`, `clip`, `animation_channel`, complete raw `key_count`, exact saved
`base_value`, `keys` and required nullable `next_offset`. Base values are returned
even when keys exist. Each key contains raw signed clip-relative tick-string
`time`, `value` and saved `easing`. Rows retain the saved vector order, including
legacy negative/out-of-duration/duplicate/unsorted times. Nothing is sorted,
validated, normalized or sampled. Follow `next_offset` using the current reference
to retrieve every key beyond the first64; an offset beyond the vector, including
U64 maximum, returns no rows and null `next_offset`.

Values have a closed `kind` tag. Scalar channels use
`{"kind":"scalar","value":"-0"}`. The `value` member is required and may be
null. Position uses `{"kind":"position","value":["-0",null]}` with exactly
two independently nullable components. Crop uses, for example,
`{"kind":"crop","left":"0","top":null,"right":"-2","bottom":"3"}`;
all four independently nullable edge members are required. Each finite component
uses exact canonical `ClipPoseValue` f32 text, preserving negative zero and finite
out-of-domain data. Each nonfinite component becomes explicit null while other
components remain literal. Position is the saved offset from canvas center in
canvas pixels; scale is a factor, rotation clockwise degrees, opacity a fraction,
crop left/top/right/bottom fractions of source size, and audio gain a linear factor.

Current strong owner, token, instance, focus, epoch and revision checks still
apply. Read-only access remains available while locked, busy or live editing and
does not finish human edits. Exact retries retain their original page receipt.
Pages do not imply curve validity, source readiness, effective output or edit
permission. The query changes no preview, UI, history, selection, playhead, range,
source, job or file, and adds no source/device/output grant.

### Behavior presets and exact row removal

`add_clip_behavior` requires `clip`, `behavior_kind` and `behavior_phase`.
The strict lowercase kinds are `fade`, `pop`, `slide`, `typewriter`, `pulse`
and `shake`; phases are `entry`, `during` and `exit`. The distinct argument
names preserve existing global `kind` schemas. This appends the ordinary
`Behavior::new` default preset unchanged. Existing amount, cycles and progress
cannot be overwritten by this command, and it accepts no numeric parameter
overrides. Duplicate kind/phase rows are allowed. Appends stop at32 rows.

`remove_clip_behavior` requires `clip` and `index`. Index is the exact zero-based
stored row, never a kind/phase search. Each operation in an ordered batch sees
the candidate after earlier operations, so removal shifts later indices. Missing
indices return NotFound. Removal remains available beyond32 rows and can remove
invalid legacy parameters or progress without validating or repairing other rows.
Both results return `clip` and the added/removed `index` as decimal strings.

Clip and index arguments are canonical unsigned64 decimal strings; clip must be
a positive saved ID that resolves uniquely in the current focused composition.
Eligibility matches the existing behavior UI's `has_video`, including eligible
annotation/Group pictures. Both operations require positive duration, an unlocked
local track and unlocked ancestors, with the existing enclosing Root-wrapper
fixed-point guard. Current strong owner/reference, Busy/live/pending/human-draft,
atomic rollback, one Undo, exact retry and changed notification rules apply.
Only the behavior vector changes; other fields, clocks, recipes, audio, existing
progress, selection, view and settings remain. A pure behavior batch that leaves
the complete vector bitwise equal is a guarded true no-op, preserving history
and asynchronous custody even with legacy NaN in another field or retained row.

Inspect adds optional `behaviors` with `behavior_count`, `behaviors` and
`behaviors_truncated`. The first32 rows preserve stored order and include
`index`, lowercase `kind`/`phase`, required nullable `amount`/`cycles` and raw
`progress`. Finite parameters use canonical ClipPoseValue f32 strings, preserving
`-0` and out-of-domain legacy values; each nonfinite value is explicit null.
Progress contains required nullable base `value`, `key_count`, and required
nullable `first_key`/`last_key` tick strings. These are the first/last keys in
stored order, not minima/maxima or a curve sample; an empty curve has null ends.
This compact observation does not scan, validate, sample or expose every key.
Older missing outer metadata is unavailable. Truncation never deletes data, and
raw metadata grants no edit permission, readiness or rendering guarantee.

```json
{"edit":"add_clip_behavior","clip":"1","behavior_kind":"slide","behavior_phase":"exit"}
{"edit":"remove_clip_behavior","clip":"1","index":"0"}
```



## Whole clip motion paths

`set_clip_motion_path` in `edit_batch` requires a positive saved `clip`, `points`
and `easing`. `points` contains2..64 objects with both required
`x_millipixels` and `y_millipixels`. Coordinates are canonical signed64 decimal
strings within `-100000000..100000000`, exactly the existing position range.
The service checks bounds before ordinary `f32(millipixels)/1000` conversion;
values can quantize. These are saved canvas-center pixel offsets, not source,
world, sampled or rendered positions. No floating input, clamp or omitted axis
is accepted. Easing is exactly `linear`, `ease_in`, `ease_out`, `ease_in_out`
or `hold`. Extra fields refuse at both the edit and point levels.

Set explicitly **replaces the entire saved path**, including any custom or
trim-preserved progress curve/clocks, with ordinary
`MotionPath::new(points, clip.duration)` followed by `set_easing`. Duration must
be positive and clip-end arithmetic must be representable. This is not a
curve-preserving point update. `clear_clip_motion_path` requires only `clip` and
removes only the path, including malformed legacy points/progress. Clear does
not evaluate old path clocks or require a usable old duration.

Both operations resolve one unique current-focused picture clip using existing
`source.has_video()` eligibility. Missing/ambiguous IDs, local/ancestor locks,
owner/reference mismatch, Busy, open live edits and pending work refuse before
equality. A clip with `timed_layout` refuses: explicitly detach that ownership
first. Non-root edits retain the checked unchanged Root-wrapper fixed point.
Pure path batches compare the complete path/progress bitwise after admission,
so an equal replacement or already-clear path creates no history or async
revocation even with unrelated legacy NaN. Signed zero remains part of bitwise
path equality. Position and other transform channels, audio, source/global
streams/clocks, partners and UI state remain unchanged. Normal atomic rollback,
one Undo, stale references, exact retry receipts and change notifications apply.

Inspect clip rows include optional `motion_path`; new replies include it, and
older outer omission means unavailable. `state:"none"` means the path is absent.
`state:"saved"` contains `point_count`, `points`, `points_truncated`, and
`progress`. Points are the first64 in stored order, each exactly two entries;
each axis independently holds canonical finite-f32 text or explicit `null` for
nonfinite data. Progress contains its required nullable saved base `value`,
`key_count`, first64 saved-order `keys` with required `time`, nullable `value` and
`easing`, and `keys_truncated`. Saved key times are exact signed local ticks,
including malformed/custom clocks. Finite `-0` and out-of-UI values remain exact.
Readback never validates, samples, normalizes or deletes old paths and does not
promise setter admission or rendered placement. No child/source/file read,
decode, device access, canvas editing mode or renderer change is introduced.

```json
{"edit":"set_clip_motion_path","clip":"1","points":[{"x_millipixels":"0","y_millipixels":"0"},{"x_millipixels":"100000","y_millipixels":"50000"}],"easing":"linear"}
{"edit":"clear_clip_motion_path","clip":"1"}
```


### Static corner pins

`set_clip_corner_pin` is a batch edit with positive saved decimal-string `clip`
and required `corners`: exactly four closed objects, ordered top-left, top-right,
bottom-right, bottom-left. Each object requires `x_ppm` and `y_ppm` as canonical
signed decimal integer strings from -2000000 through 3000000. These are unit-square
corner coordinates stored using ordinary `f32(ppm)/1000000` conversion, matching
the editor's numeric range of -2 through 3. Floating arguments, omitted components,
extra points/members, noncanonical strings and out-of-range values refuse. The
`corners` argument is separate from the existing rounded-corner radius controls.

```json
{"edit":"set_clip_corner_pin","clip":"1","corners":[{"x_ppm":"0","y_ppm":"0"},{"x_ppm":"1000000","y_ppm":"0"},{"x_ppm":"1000000","y_ppm":"1000000"},{"x_ppm":"0","y_ppm":"1000000"}]}
```

Set creates an ordinary `CornerPin` with all four channels constant when absent.
An existing pin can be set only when EVERY corner has no stored keys. Even one
key refuses Set rather than deleting authored animation. Only the pin slot changes;
other transform channels, source/timing/sync/clip data and timed-layout metadata
remain intact. Both Set and Clear require a unique CURRENT-focused picture clip
using the existing `has_video` rule. An actual saved `timed_layout` recipe refuses
both commands until the user explicitly Detaches it in the editor. No automatic
Detach, child/global search, partner expansion or source inspection is performed.

`clear_clip_corner_pin` requires only `clip` and explicitly removes the complete
pin, including animated or malformed legacy pins. An admitted absent Clear is a
true no-op. An equal constant Set preserves saved zero signs. Complete pure-pin
batches compare saved pin bits after all guards, so unrelated legacy NaNs cannot
create history or cancellation for a no-op. Current owner/document/focus references,
local and ancestor locks, Busy/live/pending admission, atomic rollback, one Undo,
retry receipts and ordinary change notifications remain authoritative.

```json
{"edit":"clear_clip_corner_pin","clip":"1"}
```

There is no new geometric validity guarantee or quad reordering/clamping. A finite
bounded degenerate or nonconvex quad remains literal authored metadata, with the
existing editor warning and renderer refusal/invisibility behavior. No renderer,
model/schema, locale, settings or source/device/output grant changes are introduced.

New Inspect clip rows include optional `corner_pin`. An older missing outer field
is unavailable, never evidence of an absent pin. `state:"none"` means absent;
`state:"constant"` and `state:"custom"` contain exactly four ordered `corners`.
Any stored key on any corner makes the whole summary custom. Each corner reports
required `base_value` as exactly two independently nullable canonical
`ClipPoseValue` strings, complete raw `key_count` and required nullable
`first_key_time`/`last_key_time` signed clip-relative tick strings. Endpoints refer
to the first and last STORED vector rows, including negative/duplicate/unsorted or
out-of-duration legacy ticks. They are not minimum/maximum or sampled times. A
finite component retains exact raw f32 text, including -0 and out-of-domain values;
a nonfinite component is explicit null without hiding its other component. Base
values remain visible even for custom channels. Empty channels have count zero
and null endpoints. No corner curve contents, sampled values, curve/quad/render
validity, readiness or write-permission assertion is exposed. Readback changes no
UI, history, source, preview or job and retains the existing bounded focused-read
policy.


### Keys on an existing corner pin

`upsert_clip_corner_key` requires `clip`, `corner_index`, `time`, `x_ppm` and
`y_ppm`. `remove_clip_corner_key` requires `clip`, `corner_index` and `time`.
`set_clip_corner_key_easing` additionally requires `easing`, with exactly
`linear`, `ease_in`, `ease_out`, `ease_in_out` or `hold`. It changes only the
outgoing easing of an existing key; a missing key returns NotFound.

All integer arguments are canonical decimal strings. Clip is a positive unique
saved picture ID in the current focused composition. `corner_index` is `0..3`
in top-left, top-right, bottom-right, bottom-left order. Time is an exact local
tick from zero through the positive clip duration, inclusive. Both signed
coordinates are `-2000000..3000000` PPM, matching the existing UI's unit-square
range. Input bounds precede ordinary `f32(ppm)/1000000` conversion; there is no
snapping, clamping, coordinate normalization or quad-validity promise.

The pin must already exist. Missing pins return NotFound rather than creating
a pin. Only the chosen point's Animatable channel is admitted: its base must be
finite, and existing keys must be finite, strictly increasing, distinct and
inside the clip duration. Finite legacy out-of-UI values remain literal; unsafe
curves refuse without sorting or repair. Other three point channels are neither
validated nor changed by a chosen-point edit. Actual `timed_layout` must be None
after explicit editor Detach; these requests never detach or regenerate it.

Updates preserve existing easing, new keys use ordinary EaseInOut, and removal
uses the normal model's last-key promotion to that point's constant. A missing
key removal is an admitted no-op; removing the final key never removes the pin.
Additions cap at64 per point. Safe updates, removals and easing changes on larger
curves remain available. Other fields, sources, partners, recipes and audio stay
exact. The existing degenerate/nonconvex quad warnings and renderer refusal or
invisibility policy remain unchanged.

Current strong owner/reference, local and ancestor locks, enclosing Root-wrapper
fixed point, Busy/live/pending/human-draft, atomic rollback, one Undo, exact retry
and changed-notification guards apply before equality. A complete pure corner-key
batch compares the full saved pin slot bitwise after all guards. True no-ops
preserve signed zeros, history and asynchronous custody even with legacy NaN in
another point or unrelated metadata.

The existing optional raw `corner_pin` readback remains unchanged: four saved
bases, key counts and first/last stored ticks. It does not expose complete keys,
sample a curve, validate a quad, indicate readiness or grant edit permission.

```json
{"edit":"upsert_clip_corner_key","clip":"1","corner_index":"0","time":"0","x_ppm":"250000","y_ppm":"125000"}
{"edit":"set_clip_corner_key_easing","clip":"1","corner_index":"0","time":"0","easing":"linear"}
{"edit":"remove_clip_corner_key","clip":"1","corner_index":"0","time":"0"}
```


## Complete per-corner key pages

`inspect_clip_corner_keys` is the read companion for one saved corner-pin curve.
It requires a fresh nonnull current `DocumentRef` and all four command members:
`clip`, `corner_index`, `offset` and `limit`. Clip is a positive saved ClipId
encoded as a canonical unsigned decimal string. Corner index is a distinct
canonical unsigned string: `"0"` top-left, `"1"` top-right, `"2"` bottom-right,
`"3"` bottom-left. Offset is a canonical unsigned decimal string and limit is an
integer in1..64. Numeric clip/index/offset values, missing fields, extra fields
and noncanonical strings refuse. The existing six `AnimationChannel` choices
and the bounded corner-pin slot summary remain unchanged.

The service resolves exactly one containing clip in the current focused
timeline. Missing clips or absent corner pins return `NotFound`; duplicate
saved IDs refuse as ambiguous. It never searches children, parents or the whole
project. Busy state, local/ancestor locks, open live edits and pending UI work do
not block these reads. Strong editor ownership and current token, instance,
epoch, revision and focus still apply. Exact sequence retries retain their
original receipt, including after focus changes; use a new sequence and fresh
reference for a current snapshot.

The `clip_corner_keys_info` outcome contains typed `inspection` with required
`document`, `clip`, `corner_index`, complete `key_count`, `base_value`, `keys`
and nullable `next_offset`. Base and each key value are required exact two-entry
arrays of independently nullable canonical finite `ClipPoseValue` strings.
Finite `-0` and out-of-domain values remain exact; nonfinite components are
explicit null while the other component stays visible. Keys retain saved vector
order, exact signed clip-local tick strings and easing, including negative,
duplicate or unusual times. There is no sorting, sampling, curve/quad/source
validation or normalization. Follow `next_offset` with fresh current references
to read every key beyond64. A huge offset returns an empty page and explicit
null next offset, with checked arithmetic.

This raw read changes no history, selection, view, playback, live edit, source,
file, worker or job state. It makes no render-position, source-availability,
curve-validity or setter-permission claim.

```json
{"command":"inspect_clip_corner_keys","clip":"701","corner_index":"2","offset":"64","limit":64}
```


### Parameters of one existing behavior row

`set_clip_behavior_parameters` is a batch edit requiring ALL `clip`, `index`,
`behavior_amount_ppm` and `behavior_cycles_ppm`. The clip is a positive canonical
saved U64 decimal string. Index is the exact zero-based STORED behavior row as a
canonical unsigned U64 string, resolved against the current candidate after prior
operations in the ordered batch. Existing rows beyond index31 can be updated;
the append/read-summary limit of32 does not cap parameter updates. A missing
clip or row returns NotFound; duplicate focused clip IDs refuse as ambiguous.

```json
{"edit":"set_clip_behavior_parameters","clip":"1","index":"0","behavior_amount_ppm":"375000","behavior_cycles_ppm":"2500000"}
```

Both parameters are explicit canonical unsigned integer strings. Amount accepts
0..1000000000 PPM, corresponding to the Properties amount range0..1000. Cycles
accepts100000..100000000 PPM, corresponding to0.1..100 cycles. Each stored value
uses ordinary `f32(integer)/1000000` conversion with normal quantization. Numeric
JSON, floating strings, omitted members, aliases, extra fields and values outside
the bounds refuse; no value is clamped. The distinct prefixed argument names do
not widen any existing global amount/cycles schema or old edit branch.

The command changes ONLY the selected row's `amount` and `cycles`. Kind, phase,
progress base, every progress key/value/time/easing, other rows and their order,
clip/source clocks, captions and all unrelated fields remain exact. No curve is
sampled, validated, regenerated, reset, retimed or given a new easing policy. A
saved timed-layout recipe may remain attached and is preserved exactly, as for
behavior Add/Remove: these parameters are not owned layout channels. This command
never adds a row or changes the existing append limit.

The target is one unique picture clip in the CURRENT focused timeline, using the
existing `has_video` rule and requiring positive duration. Existing local and
ancestor locks, strong shared owner/current document/focus, Busy/live/pending and
human-draft admission, unchanged Root-wrapper fixed point, atomic rollback, one
Undo and retry receipts remain. There is no child/global/kind search, partner
expansion or source lookup. Equal resulting f32 values retain old zero signs.
Ordered pure parameter batches compare the complete saved behavior-vector bits
after every normal guard, so a net unchanged batch creates no history or async
invalidation even with unrelated legacy NaNs. A changed result uses the ordinary
notification path. The result identifies the selected clip and index.

Existing raw `behaviors` summaries already report independently nullable exact
saved amount/cycles values and raw progress metadata. This block adds no read DTO,
new timing policy, source/device/output grant, model/schema, renderer, UI, locale
or settings change. Read metadata still gives no validity/readiness/edit-permission
promise, and read truncation never removes stored rows.


### Easing for an existing behavior row

`set_clip_behavior_easing` requires only `clip`, `index` and `easing`.
Clip and index are canonical unsigned64 decimal strings. Clip must be a positive
unique saved picture ID in the current focused composition. Index is the exact
zero-based stored behavior row, including indices above32. A missing row returns
NotFound. Easing is exactly `linear`, `ease_in`, `ease_out`, `ease_in_out` or `hold`.

This matches the existing behavior UI control: set every existing progress key's
outgoing easing in the chosen row. An existing row with no progress keys is a
true guarded no-op. No keys are generated and no progress timestamps or values
are evaluated, validated, sorted, normalized or remapped. Base value, key times
and values, kind, phase, amount, cycles, all other rows and every other clip field
remain exact. No numeric parameter or timing policy is introduced. An actual
layout recipe is independent of behavior easing and remains exactly stored;
there is no automatic Detach or regeneration.

Positive duration, local and ancestor locks, enclosing Root-wrapper fixed point,
current strong owner/reference, Busy/live/pending/human-draft, atomic rollback,
one Undo, exact retry and changed-notification admission apply before equality.
Complete pure behavior-family batches (Add, Remove and Easing) compare the whole
saved behavior vector bitwise after normal guards. Equal easings, empty-key rows
and net unchanged family batches preserve signed zeros, history and asynchronous
custody even with retained or unrelated legacy NaN. Results return clip and index.

The existing optional bounded raw `behaviors` summary remains unchanged. It does
not expose each key's easing or grant curve-validity, sampling, rendering,
readiness or edit permission.

```json
{"edit":"set_clip_behavior_easing","clip":"1","index":"0","easing":"ease_in"}
```


## Indexed motion-path points

`set_clip_motion_point` and `insert_clip_motion_point` in `edit_batch` require
`clip`, `index`, `x_millipixels` and `y_millipixels`.
`remove_clip_motion_point` requires only `clip` and `index`. Clip is a positive
saved ClipId and index is zero-based; both are canonical unsigned decimal
strings. Coordinates are required canonical signed64 strings within
`-100000000..100000000`, checked before ordinary `f32(millipixels)/1000` pixel
conversion. There is no floating argument, default, omitted axis or clamp.
Each result identifies the addressed clip and index.

Every operation requires an existing path on one unique current-focused picture
clip. There is no path creation. Actual `timed_layout` ownership must be absent;
local/ancestor locks, shared owner/current reference, Busy, live/pending work and
non-root wrapper fixed-point guards apply before equality. Missing paths or
out-of-bounds indices return `NotFound`; duplicate identities refuse. No child
or global lookup or partner expansion occurs.

Set requires `index < point_count` and changes only the addressed axes. Each
equal axis preserves its old bits, including a negative-zero sign even when the
other axis changes. Insert requires `index <= point_count`, inserts at that exact
position and caps additions at64 points. Existing larger paths still permit safe
updates and removals. Remove requires `index < point_count`; removing the final
point retains a present empty path, exactly as ordinary point removal. It never
implicitly clears the path. Empty and one-point paths remain supported.

These geometry edits preserve the complete progress base and every progress
key/time/value/easing exactly, including custom clocks and nonfinite legacy
bits. They perform no progress sampling, timestamp arithmetic, reset, sorting
or unrelated point rewrite. Other transforms, audio, source/streams/clocks,
partners, captions and UI state stay unchanged. Pure point-family batches use
complete-path bitwise equality after guards, retaining history and asynchronous
custody for equal sets and net insert/remove no-ops even with unrelated NaN.
Normal atomic rollback, one Undo, stale refs, exact retry receipts and change
notifications remain. Existing bounded raw `motion_path` readback is unchanged;
no source/file/decode/device/renderer access is introduced.

```json
{"edit":"set_clip_motion_point","clip":"1","index":"0","x_millipixels":"0","y_millipixels":"10000"}
{"edit":"insert_clip_motion_point","clip":"1","index":"1","x_millipixels":"100000","y_millipixels":"20000"}
{"edit":"remove_clip_motion_point","clip":"1","index":"2"}
```


### Complete saved behavior pages

`inspect_clip_behaviors` reads every saved behavior row of one containing clip,
including rows beyond the unchanged first32 `ClipInfo.behaviors` summary. Supply
the latest nonnull current `document`, a positive canonical decimal-string `clip`,
canonical unsigned-string `offset` and integer `limit` from1 through64. The clip
must exist uniquely in the CURRENT focused timeline. Missing clips return NotFound;
ambiguous saved identities return InvalidEdit. The query never searches children,
ancestors, the global project or a behavior kind.

```json
{"command":"inspect_clip_behaviors","clip":"1","offset":"64","limit":64}
```

The `clip_behaviors_info` outcome contains strict `inspection` with current
`document`, `clip`, complete raw `total_count`, `rows` and required nullable
`next_offset`. Follow `next_offset` with the current reference to retrieve all
remaining rows. No behaviors means an empty page. An offset beyond the saved
vector, including U64 maximum, returns no rows and null `next_offset`; the next
offset uses checked arithmetic. No stored row is removed or truncated by paging.

Each row reuses the exact existing raw `ClipBehaviorInfo` representation: absolute
zero-based STORED `index`, strict lowercase `kind` and `phase`, required nullable
`amount` and `cycles`, and required `progress`. Progress contains required nullable
saved base `value`, complete `key_count`, and required nullable `first_key` and
`last_key` signed clip-relative tick strings. Endpoints are the first/last SAVED
vector rows, including negative/unsorted/duplicate/out-of-duration legacy ticks;
they are not extrema. A finite scalar retains its canonical saved f32 text,
including -0 or out-of-domain values; each nonfinite scalar is explicit null.
The query does not expose progress key contents, sample a curve or traverse a
complete progress vector. It projects at most64 requested rows in saved order,
without sorting, normalization or added curve validation.

The current strong shared owner, token, instance, focus, epoch and revision checks
and existing sequence/retry policy remain. Busy, locked, live-edit and pending
states remain readable without finishing human work. Exact retries retain their
original page receipt even after a later focus change. The read changes no model,
history, selection, playhead/range, preview, source, file, job or device state and
makes no picture/duration/source readiness, curve validity or edit-permission
assertion. Existing first32 summaries and behavior edit policies remain unchanged.


## Root canvas background color

`set_canvas_background` inside `edit_batch` requires only `rgba`, an exact
four-entry array of integer bytes0..255. There is no clip ID, omitted component,
float, clamp or default. This exposes the existing Project Properties canvas
color (`Project.settings.background`); it is independent of procedural
Background clip palettes edited by `set_background_colors`.

The edit requires ROOT focus and every root track unlocked, including empty or
unrelated tracks. Child focus refuses without implicit navigation or a global
edit. Existing strong editor ownership/current reference, Busy, live-edit,
pending-work and scope checks precede equality. The transaction rechecks root
track locks. Only saved root canvas RGBA changes: all other project settings,
watermark, clips/captions, source/streams/clocks, app preferences and UI remain.
It adds no file/device/audio/resource/grant or watermark authority.

Pure canvas-background batches compare their final RGBA after every guard and
before whole-Project equality. Equal and net-no-op batches preserve history and
asynchronous custody even with unrelated legacy NaN. Normal atomic rollback,
one Undo, stale references, exact retry receipts and change notifications apply.
The typed `SetCanvasBackground` result has no parameters.

Inspect includes optional `canvas_background`, an exact saved four-byte ROOT
color even when a child is focused. New replies always include it; older omission
means unavailable. Busy and locked inspection remains read-only. Stored RGB is
retained even with zero alpha; no normalization, effective rendered color or
compositing inference is made.

```json
{"edit":"set_canvas_background","rgba":[32,64,96,255]}
```


### Checked behavior and motion progress timing

`set_clip_behavior_timing` requires only `clip`, `index`, `start` and `duration`.
`set_clip_motion_path_duration` requires only `clip` and `duration`. All integer
arguments are canonical decimal strings. Clip is one positive unique saved
picture ID in the current focus; index is the exact stored zero-based behavior
row, including indices above32. Missing rows or paths return NotFound.

Behavior start is within +/-3600 seconds (`-2540160000000..2540160000000` ticks).
Both durations are 1ms through3600s (`705600..2540160000000` ticks). Behavior takes
that explicit new start. Motion duration keeps the exact existing first local
progress key tick and changes the span only. Existing progress must have2..64
strictly increasing distinct keys, a finite base and finite values in every key.
Constant, one-key, oversized or malformed curves refuse even a nominal no-op,
without dropping, sorting, normalizing or generating keys.

Each key maps using checked i128 arithmetic:
`new_start + round_nearest_nonnegative((old_time-old_first)*new_duration/(old_last-old_first))`.
Half-tick ties round upward on the nonnegative offset. First and last map exactly
to the requested endpoints. Every candidate tick is checked before any write;
representability overflow or any rounded duplicate/nonincreasing time refuses
the whole batch. Base, all values and easings are retained bit-for-bit. No float,
FPS, source-clock or word-time conversion occurs. Progress may remain outside
the clip span, preserving existing UI phase semantics rather than clamping it.

Behavior timing is independent of an actual saved layout recipe, which stays
exactly stored. Motion path duration requires actual `timed_layout` None after
explicit editor Detach. Existing path points, other behavior rows, every other
clip/source/partner/audio field, view and settings stay unchanged. Positive clip
duration, local/ancestor locks, Root-wrapper fixed point, strong owner/reference,
Busy/live/pending/human-draft, atomic rollback, one Undo, exact retry and changed
notification remain authoritative before equality.

Complete pure behavior and path families use the existing bitwise saved-slot
comparisons after all guards; a batch containing both new timing operations
compares both complete slots. Guarded true no-ops preserve signed zeros, history
and asynchronous custody even with unrelated legacy NaN. Behavior results return
clip/index; motion duration results return clip. Existing bounded raw metadata
is unchanged and grants no curve validity, sampling, rendering, readiness or
edit permission. These commands do not establish source or word timing.

```json
{"edit":"set_clip_behavior_timing","clip":"1","index":"0","start":"-705600000","duration":"2822400000"}
{"edit":"set_clip_motion_path_duration","clip":"2","duration":"2822400000"}
```


## Explicit project format

`set_project_format` inside `edit_batch` requires `canvas`, `frame_rate_num`
and `frame_rate_den`, with no other fields. Canvas is exactly two JSON integers
`[width,height]`; numerator and denominator are explicit JSON integers. Strings,
floats, omitted values, presets and monitor discovery are not accepted.

The operation calls the existing pure `FormatDraft` validation/apply used by
Project Format: each dimension2..8192, total area at most33554432 pixels, rate
components1..1000000, numerator at least denominator, and rate at most240fps.
Invalid values refuse without clamping. The exact saved rational is retained:
`60000/2002` stays distinct from `30000/1001`; there is no automatic reduction,
default or floating FPS conversion.

ROOT focus and every root track unlocked, including empty tracks, are required.
Child focus refuses without navigation. Existing strong owner/current-reference,
Busy, live/pending and human-draft arbitration precedes equality; an open Project
Format draft explicitly blocks this edit and remains owned by the human.
The transaction rechecks root track locks and uses ordinary atomic one-Undo
application. Equal/net-no-op pure format batches compare only their admitted
final canvas and exact rate fields, preserving history/asynchronous custody even
with unrelated legacy NaN. Stale refs, exact retry receipts, rollback and normal
change notifications remain authoritative. The result is parameterless typed
`SetProjectFormat` acknowledgment.

Only root `settings.canvas` and `settings.frame_rate` change. All clip/caption
and source clocks, key times/values/easing, explicit group canvases, selection,
view/range/playhead, background, watermark and app preferences remain unchanged.
There is no scaling, retiming, source access, file/window/picker/device/capture
or watermark/grant authority. Existing Inspect `canvas` and `frame_rate` retain
their focused-editor meaning, including explicit child canvas overrides.

```json
{"edit":"set_project_format","canvas":[96,64],"frame_rate_num":60000,"frame_rate_den":2002}
```

Batch order is literal: a subsequent speed or frame operation uses the rational
frame grid already saved by preceding format operations in that transaction.
A later format change does not retroactively retime an earlier operation.
Mixed canvas-color/format batches compare both complete final setting slots;
guarded net no-ops retain history and asynchronous custody with unrelated NaN.


### Complete behavior and path progress keys

`inspect_clip_progress_keys` reads one explicitly addressed saved scalar progress
channel. Supply the latest nonnull current `document`, positive canonical saved
`clip` decimal string, `target`, canonical unsigned-string `offset` and integer
`limit` from1 through64. Target is a closed tagged object: `{"kind":"behavior",
"index":"33"}` addresses an exact stored behavior row (including beyond32), and
`{"kind":"motion_path"}` addresses the existing path's progress. The motion-path
target has no index or other fields. Missing/extra target members, unknown tags,
noncanonical strings and numeric JSON IDs/offsets refuse.

```json
{"command":"inspect_clip_progress_keys","clip":"1","target":{"kind":"behavior","index":"33"},"offset":"64","limit":64}
```

```json
{"command":"inspect_clip_progress_keys","clip":"1","target":{"kind":"motion_path"},"offset":"0","limit":64}
```

The service resolves one unique containing clip only in the CURRENT focused
timeline. It never searches children, ancestors or the global project. A missing
clip, behavior index or absent path returns NotFound; duplicate focused clip IDs
return InvalidEdit. A saved `Some` path with empty points still has readable
progress. Picture eligibility, positive duration, source readiness and curve/path
validity are not read-admission requirements or claims.

The `clip_progress_keys_info` outcome contains strict `inspection` with current
`document`, `clip`, exact echoed `target`, raw complete `total_count`, required
nullable `base_value`, `keys` and required nullable `next_offset`. Each key has an
absolute zero-based saved vector `index`, raw signed clip-relative `time` tick
string, required nullable `value`, and saved `easing`. Finite base/key scalars use
exact canonical `ClipPoseValue` f32 text, including -0 and out-of-domain values.
Each nonfinite scalar is explicit null. Saved order, duplicate/negative/unsorted
or out-of-duration times and easing remain literal; nothing is sampled, sorted,
clamped, normalized or asserted valid/renderable.

Only the addressed channel is borrowed, and only up to64 requested rows are
projected. No whole progress curve, behavior vector or path-point vector is
cloned/traversed. Absolute row-index and next-offset additions are checked.
Empty curves return their saved base with no keys and null next offset; huge
offsets return empty keys and null next offset. Follow `next_offset` with the
current reference to retrieve every key beyond the old summary's bound. Existing
legacy behavior/path/corner/six-channel summaries and edit policies stay unchanged.

Busy, locked, pending and live-edit reads remain allowed under the existing strong
owner/ref/focus/epoch/revision and sequence/retry policy. Reads do not finish work
or change model/history, selection/playhead/range, views/previews, ownership,
sources/files, jobs or devices, and grant no edit/output/source permission. Exact
retries retain their original target/page receipt after later focus changes.
Replacing the approved editor revokes authority; restoring old model/editor state
cannot restore the revoked session.


### Easing on an existing motion path

`set_clip_motion_path_easing` requires only `clip` and `easing`. Clip is a
canonical unsigned64 decimal string for one positive unique saved picture ID in
the current focused composition. Easing is exactly lowercase `linear`, `ease_in`,
`ease_out`, `ease_in_out` or `hold`. The result returns clip.

The existing path is required; a missing path returns NotFound. This follows the
existing motion-canvas `MotionPath::set_easing` control and sets the outgoing
easing of every stored progress key, including the final key. It never creates,
clears or resets a path. A path with zero progress keys is a guarded true no-op,
including Some(empty path). Points, progress base, key clocks and values, other
clip/source/partner/audio fields and untouched signed-zero/nonfinite bits remain
exact. Easing alone does not evaluate or validate progress, impose key-count or
timestamp policy, remap clocks, generate keys, sort or normalize legacy data.

The clip must have positive duration, unlocked local and ancestor tracks, and
actual `timed_layout` None after explicit editor Detach. A recipe is never
implicitly detached or rewritten. Current strong owner/reference, Busy/live/
pending/human-draft, Root-wrapper fixed point, atomic rollback, one Undo, exact
retry and changed notification remain authoritative before equality.

Complete pure path-family batches include whole-path, indexed point, duration and
easing operations. They compare the complete saved path bitwise after all guards, so
mixed point/easing net no-ops preserve history, signed zeros and asynchronous
custody even with retained or unrelated legacy NaN. Existing bounded raw path
metadata is unchanged; it gives no new curve-validity, rendering, sampling,
readiness or edit-permission promise. No source/file/device access is added.

Mixed behavior/path authoring compares both complete saved slots after every
operation's ordinary admission, including timing and indexed point operations.

```json
{"edit":"set_clip_motion_path_easing","clip":"1","easing":"ease_in"}
```


## Existing watermark scalar style

`set_watermark_style` inside `edit_batch` requires all three canonical unsigned
decimal-string fields: `size_ppm`, `opacity_ppm`, `margin_millipixels`.
The existing Project Properties ranges apply: size20000..600000 means2..60% of
canvas width; opacity0..1000000 means0..100%; margin0..1000000 means0..1000 canvas
pixels. Bounds precede ordinary `f32(ppm)/1000000` or `f32(margin)/1000`
conversion. There is no float input, omitted field, default or clamp.

A saved watermark must already exist, otherwise `NotFound`; a disabled or
unavailable image still has editable saved style. This operation neither creates
nor selects an image and accepts no path, anchor, enabled state, removal or read
request. It performs no file read/probe/decode, source lookup or acquisition.
Only the three stored style numbers change. Equal scalar values retain their
old bits independently, including opacity/margin negative zero; path, anchor,
enabled flag and all other project/clip/caption/source/UI/preference fields stay.

ROOT focus, every root track unlocked (including empty tracks), strong shared
owner/current reference, Busy/live/pending and an open human Project Format draft
are checked before equality. The transaction rechecks locks. Child focus refuses
without implicit root navigation. Pure style batches compare their final complete
admitted watermark slot bitwise before whole-Project equality, so equal/net-no-op
requests preserve history/asynchronous custody despite unrelated legacy NaN.
Atomic rollback, one Undo, stale refs, exact retry receipts and ordinary change
notifications remain. No file/device/grant, watermark image, anchor/state or app
preference authority is added.

```json
{"edit":"set_watermark_style","size_ppm":"200000","opacity_ppm":"500000","margin_millipixels":"4000"}
```


### Existing watermark state, anchor and removal

`set_watermark_enabled` requires only `enabled` as a real Boolean.
`set_watermark_anchor` requires only `watermark_anchor`, exactly one of
`top_left`, `top_right`, `bottom_left`, `bottom_right` or `center`.
`clear_watermark` has no parameters. All three results are parameterless.
The distinct `watermark_anchor` input retains existing numeric track/training
`anchor` schemas. The shared public `WatermarkAnchor` DTO uses these exact strict
snake_case labels and ordinary conversions to/from the existing model anchors.

These commands expose the existing saved watermark show/hide/anchor/remove
controls. Both Set operations require an existing saved watermark; missing state
returns NotFound. They never create a watermark, choose or replace its path, or
open, probe or read a file. Clear removes only the saved watermark Option;
clearing None is an admitted no-op. No size/opacity/margin parameter policy or
normalization is introduced. Untouched path bytes, float NaN payloads and signed
zeros, plus all other project/source/view/preferences state remain exact.

Only root focus qualifies. Every root track, including empty/hidden tracks, must
be unlocked before equality, and locks are checked again in the transaction.
An open human project-format draft refuses Busy without closing or replacing the
draft. Existing strong owner/current reference, Busy/live/pending/human-draft,
atomic rollback, one Undo, exact retry and changed-notification guards remain.
A pure watermark-family batch compares the full saved Option presence and slot
bits after all guards, so equal and net unchanged requests preserve history and
asynchronous custody even with retained or unrelated legacy NaN. Clear remains
explicit removal of the entire slot, including any legacy-invalid parameters.

This block adds no path argument, resource grant, acquisition/picker/device
operation, rendering-policy change or application preference. Existing watermark
rendering continues to use the already saved image through the ordinary renderer.

```json
{"edit":"set_watermark_enabled","enabled":false}
{"edit":"set_watermark_anchor","watermark_anchor":"top_left"}
{"edit":"clear_watermark"}
```


### Raw saved root watermark metadata

New `inspect` responses always include optional outer `watermark`, describing ONLY
the saved ROOT project watermark, even while focused inside a child Group. An
older missing outer field is unavailable; it must not be inferred absent,
disabled or default. `{"kind":"none"}` explicitly means no saved watermark slot.
A disabled saved watermark remains `kind:"saved"` with `enabled:false`.

```json
{"kind":"saved","enabled":false,"anchor":"top_left","size":"-0","opacity":null,"margin":"-7.25","path_present":true}
```

The closed saved object requires `enabled`, strict `anchor`, `size`, `opacity`,
`margin` and `path_present`. Anchor is exactly `top_left`, `top_right`,
`bottom_left`, `bottom_right` or `center`, using the shared `WatermarkAnchor`
enum. Every scalar member is required and independently nullable. Finite scalars
use exact canonical `ClipPoseValue` f32 text, including negative zero and finite
out-of-domain legacy values; a nonfinite scalar is explicit null. No scalar is
normalized, clamped, rounded for display or replaced with a default. Size is the
saved fraction of canvas width, opacity the saved fraction and margin saved
canvas pixels; these are not effective rendered dimensions or placement.

`path_present` reports ONLY whether the saved path string is nonempty. Empty is
false; whitespace and nonexistent/unreadable paths still count as present. It
performs no existence/access/hash/decode/readiness check. No path, filename, name,
resource identifier or other source detail is returned or read. Saved metadata
and the anchor do not assert renderability, source readiness or edit permission.

The existing Inspect route, strong shared owner/reference/focus and sequence/retry
policy remain. Root watermark metadata stays readable while busy, locked, live
editing or pending, without finishing human work. Equal/new reads change no
model/history, selection/playhead/range, views/previews, ownership, files, jobs,
settings or devices and add no resource/source/output grant. Exact retries keep
the original metadata snapshot. Canvas dimensions keep their existing focused
meaning; canvas background and frame-rate meanings remain unchanged.


### Atomic watermark state/style batches

Mixed existing-watermark state and style operations retain normal ordered
admission and compare the complete final saved watermark slot bit-for-bit.
A guarded net no-op preserves history and asynchronous custody, including with
retained or unrelated legacy NaN. No image is created, selected or read by edits.


## Watermark image from a successful approved import

`watermark_from_media` is a separate top-level command with required `media`, a
positive canonical unsigned decimal-string MediaId, and a fresh nonnull current
`DocumentRef`. It accepts no path, stream override, grant, image picker or batch
operation. Use the existing user route: Choose Media, review and approve those
files, run the owned `media_import` job, then use a successful returned MediaId.
No new acquisition or file-grant purpose is introduced.

Only `Inputs::current_import` authority qualifies: the current session must hold
an actual successful native import/adoption snapshot for the same strong editor
owner, document instance and source-identity epoch. One unique current root
source must still match its original path, complete media info and cursor field.
Display-name changes alone do not replace source identity. Saved catalogue
metadata, runtime-ready/probed-only items, fabricated IDs and arbitrary library
fallback are insufficient. Changed or duplicate sources refuse.

The imported metadata must be a still image with exactly one valid nonzero-size
GLOBAL video descriptor, no audio and no cursor. The original path and descriptor
remain unchanged, without proxy, stream or source reinterpretation. The command
performs no file read, probe or decode and does not promise every imported codec
can be drawn as a watermark. Existing approved resource pins and their lifetimes
remain unchanged.

Current reference, root focus, every root track unlocked, idle file/import jobs,
Busy/live/pending/keyboard/open-human-format-draft and strong source ownership
checks precede path equality. Ownership/source checks repeat immediately before
the synchronous transaction; root locks and the complete unique source snapshot
are checked again inside it. There is no wait, automatic live-edit finish or
navigation. If a watermark exists, only its path changes; enabled, anchor and
all stored float bits remain exact, including disabled/custom styles. If absent,
the same ordinary `Watermark::default()` plus the approved path is created.

An equal admitted saved path is a true no-op preserving history and asynchronous
custody, even with unrelated legacy NaN. Otherwise one atomic Undo/Redo and normal
change notifications apply. The typed `watermark_set` result contains only fresh
`document` and `changed`, without a path. Exact sequence retries reuse their old
receipt even after Undo. Undo advances source-identity epoch: a fresh subsequent
command requires current import authority again, rather than resurrecting an old
source permission from equal restored metadata. Clips/captions/media descriptors,
style, selection, playhead/range, preferences and other saved fields remain.

```json
{"command":"watermark_from_media","media":"7"}
```


### Saved track matte editing

`edit_batch` adds two closed edits for the existing saved matte slot:

```json
{"edit":"set_clip_track_matte","clip":"17","matte_track":"901","matte_mode":"luma"}
{"edit":"clear_clip_matte","clip":"17"}
```

`clip` and `matte_track` are required positive canonical unsigned64 decimal
STRINGs. They identify saved IDs in the CURRENT focused timeline, never track
row ordinals, global IDs or a fallback search inside child Groups. Set requires
exactly `clip`, `matte_track` and `matte_mode`; clear requires only `clip`.
`matte_mode` is strictly `alpha`, `alpha_inverted`, `luma` or `luma_inverted`.
The shared exported `ClipMatteMode` DTO converts directly to and from the four
existing model modes; readers reuse this same enum. Both results return only
`clip`, alongside the ordinary result `edit` tag.

The target must be one unique focused `has_video` clip with its local and
ancestor tracks unlocked, matching the existing Matte UI. Set resolves exactly
one local source TrackId and refuses the target's own containing track. A source
track may be hidden, locked or empty: it is read-only, unchanged and does not
need source readiness. No global/media lookup, file/path access, source choice,
partner expansion or automatic matte creation from another source is performed.
Set changes only the target's `effects.matte` to the requested Track reference
and mode. Clear removes an existing Track OR Media matte, including dangling
source IDs, without resolving that source. A missing slot is a guarded no-op.

Actual saved `timed_layout` recipes are independent of this effect and stay
exactly stored. Existing renderer semantics for nesting, cycles, absent source
coverage and inversion remain unchanged; the edits add no graph validity or
renderability promise. Other FX, source clocks, audio, partners, selection,
playhead/range, settings and source tracks stay exact.

Strong shared owner/document-reference admission, Busy/live/pending guards,
focused-wrapper fixed points, atomic rollback, one Undo/Redo, exact retry receipts
and changed notification rules remain. These checks run before equality. Pure
set/clear matte batches compare the complete final saved Option<Matte> enum slot;
equal and net no-ops preserve history and asynchronous custody despite unrelated
legacy NaN or signed zero. No model, renderer, media/resource or device authority
is added. Raw metadata does not itself confer edit permission or readiness.


### Raw saved clip matte metadata

New `inspect` clip rows always include optional outer `matte`, describing only
that containing clip's saved `effects.matte` in the CURRENT focus. An older
missing outer field is unavailable, never inferred absent. `{"kind":"none"}`
explicitly means no saved matte slot. A track source is a closed object with
required `track` and `mode`; a media source requires `media` and `mode`.

```json
{"kind":"track","track":"0","mode":"alpha_inverted"}
```

```json
{"kind":"media","media":"18446744073709551615","mode":"luma_inverted"}
```

Mode is exactly `alpha`, `alpha_inverted`, `luma` or `luma_inverted`, using the
shared strict `ClipMatteMode` enum. Saved TrackId/MediaId values are copied as
canonical U64 decimal strings, including zero, maximum and dangling identities.
They are literal saved IDs, not row positions or evidence that a reference exists.
No ID is normalized, replaced or validated against the project or library.

The O(1) projection copies the existing saved Copy slot only for each included
clip. It does not follow a track/media reference, traverse a matte graph, inspect
children/files, resolve source data, sample/clamp anything or assert renderability,
readiness or edit permission. A Group row reports its own containing-clip matte,
not a child's; child focus reports that focused timeline's included clip rows.
Audio-only sources and legacy negative clocks remain raw metadata observations.

Existing strong owner/current-reference/focus and sequence/retry behavior remain.
Busy, locked, pending and live-edit metadata stays readable without finishing
human work or changing model/history, UI/views/selection/playhead/range/previews,
ownership or jobs. Exact retries keep their original containing-row snapshot.
Owner replacement still revokes the actual pipe before an old receipt can replay.
No command, permission/grant, source/file/device/output access, UI/model/renderer,
schema, dependency, locale or settings policy is added. Existing clip summaries,
paging meanings, adaptive complete-row limits and framed reply budgets stay
unchanged.


### Approved imported media as a clip matte (root focus)

`matte_from_media` is a separate command, with the current nonnull `document`,
positive canonical decimal-string `clip` and `media` IDs, and required `matte_mode`:
`alpha`, `alpha_inverted`, `luma` or `luma_inverted` (the same `ClipMatteMode` used
for track mattes). For example:

```json
{"command":"matte_from_media","clip":"1","media":"7","matte_mode":"luma"}
```

Use the existing app Choose Media → Review/Approve flow and `media_import` first.
The media ID must come from a successful native import in this same shared
editor session and still identify exactly one matching source. Saved catalogue,
probed-only, Ready-library and arbitrary path records provide no authority.
Exactly one valid positive-dimension GLOBAL video descriptor is required, without
cursor data: an ordinary still image or a positive-duration video qualifies;
audio may exist and is unused. There is no stream guess, source/path override,
new grant, picker, probe or decode in this command. Eligibility uses imported
metadata and does not promise every imported codec can be decoded as a matte.

This first increment requires root focus and one unique positive-duration picture
clip on an unlocked root track. It never navigates from a child composition or
searches children for the target. Current owner/ref, idle, live-edit, pending,
keyboard, open project-format draft and source-stamp checks run before equality;
source/target admission repeats in the ordinary atomic transaction. Only the
target's complete matte slot becomes `Some(Media(approved_id), mode)`.
Timed-layout recipes, partners, other effects, geometry, source/audio clocks,
clips, captions, view, preferences and original source bytes remain unchanged.

The existing renderer samples media mattes on the RECEIVING clip's original
source clock, including `source_in` and speed, with its existing source-duration
clamp. The command neither resets that clock nor reimplements sampling.
`clip_matte_set` returns only `document`, `clip` and `changed`. Exact admitted
matte equality is a true no-op, including when unrelated saved floats contain
NaN: no history or asynchronous-review cancellation. Changes use one normal
Undo/Redo and atomic rollback. Exact sequence retries retain their old receipt
after Undo; a fresh command requires current successful-import authority, which
expires when Undo changes the editor identity epoch. Existing import-resource
pins and lifetimes remain unchanged.


### Changing an existing saved matte mode

`edit_batch` adds the closed mode-only edit for the existing Matte UI control:

```json
{"edit":"set_clip_matte_mode","clip":"17","matte_mode":"luma_inverted"}
```

Only `clip` and `matte_mode` are accepted. `clip` is a required positive canonical
unsigned64 decimal STRING identifying one unique saved `has_video` clip in the
CURRENT focused timeline. `matte_mode` is strictly `alpha`, `alpha_inverted`,
`luma` or `luma_inverted`, using the shared `ClipMatteMode` DTO. The result returns
only `clip`, alongside the ordinary result `edit` tag.

A saved matte must already exist: `None` returns `NotFound`, even for `alpha`.
This operation changes only its saved mode and never creates a matte, supplies a
default, chooses a source or replaces its source. Both the source enum and saved
ID remain exact for Track OR Media mattes, including zero, maximum, dangling,
own-track and unavailable references. Media import authority need not be renewed
just to change this existing mode. No source/track/media/file/path lookup,
opening, probing, readiness check or new grant is involved. This does not widen
source-choice authority or change the renderer's existing graph semantics.

The target's local and ancestor tracks must be unlocked. Shared owner/document
reference, Busy/live/pending, focused-wrapper fixed-point, atomic rollback, one
Undo/Redo, exact retry receipt and changed-notification checks precede equality.
Mode-only batches compare the complete saved matte slot: equal and net no-ops
preserve history and asynchronous custody despite unrelated legacy NaN or signed
zero. Actual saved `timed_layout`, all source clocks, other effects/audio,
partners, selection/playhead/range, views and settings stay exactly stored.
Existing raw inspection remains observation, without an edit/readiness promise.


### Complete saved motion-path point pages

`inspect_clip_motion_points` reads all saved geometry points beyond the unchanged
first64 `ClipInfo.motion_path` summary. Supply the latest nonnull current
`document`, positive canonical saved `clip` U64 string, canonical unsigned-string
`offset` and integer `limit` from1 through64. The clip must occur uniquely in the
CURRENT focused timeline. Missing clip or path returns NotFound; duplicate focused
clip IDs return InvalidEdit. No global/child/ancestor fallback is performed. A
saved `Some` path with empty points is a valid empty page, distinct from no path.

```json
{"command":"inspect_clip_motion_points","clip":"1","offset":"64","limit":64}
```

The `clip_motion_points_info` outcome contains strict `inspection` with current
`document`, `clip`, complete raw `total_count`, `points` and required nullable
`next_offset`. Each closed row requires absolute saved-vector `index` as a U64
string and `point` as exactly two x/y entries. Each entry is independently null
for a nonfinite scalar or an exact canonical `ClipPoseValue` finite-f32 string.
Negative zero, zero and finite out-of-domain coordinates remain literal. This is
the same saved pair representation used by the existing summary, with an explicit
absolute index; it is not a millipixel/PPM argument or sampled world/render point.

Only up to64 requested stored-order points are borrowed and projected. Absolute
index and next-offset additions use checked arithmetic. Follow `next_offset`
with current references to read every point; offsets beyond the vector, including
U64 maximum, return no points and null next offset. No full point-vector clone or
traversal occurs. Progress is neither cloned, validated nor output; its existing
progress-key query remains separate. No sorting, clamp, sampling, normalization,
picture/duration/geometry/curve/readiness validation or renderability/edit-permission
promise is introduced. Audio-only and legacy negative-clock metadata stays readable.

Current strong-owner/ref/focus/epoch/revision and standard sequence/retry rules
remain. Busy, locked, pending and live-edit reads do not finish human work or alter
model/history, UI/views/selection/playhead/range/previews, ownership, files, jobs,
devices or grants. Exact retries retain the original child-page receipt after
later observed focus changes; an observed owner replacement revokes the actual
pipe before old receipt replay. No claim is made about unobserved replacement/
restoration transitions. Existing summaries, setters/source helpers, adaptive
complete-row limits and framed reply budgets remain unchanged.


## Raw saved artwork shape pages

`inspect_artwork_shapes` reads existing embedded SVG/Lottie paint slots through
that same authenticated local service and MCP tool. It requires the latest
nonnull current `DocumentRef`, positive canonical saved `clip` string, canonical
unsigned `layer_index` and `offset` strings, and integer `limit` from 1 through 64.
SVG has one addressed layer, index `"0"`; Lottie uses the exact saved layer index.
Only one unique containing clip in the current focus is considered. Missing clip,
non-artwork source or missing layer returns `NotFound`; duplicate focused clip
IDs return `InvalidEdit`. It never falls back to parent, child or global search.

The strict `artwork_shapes_info` outcome wraps
`inspection { document, clip, layer_count, layer_index, shape_count, shapes,
next_offset }`. Counts refer to saved vectors, and `next_offset` is always present,
with null for the final page. Rows retain saved order and absolute `shape_index`.
Every row has required nullable `fill` and `stroke`; null means there is no saved
paint in that slot, while omission is a wire error. Each present paint contains
`original: [u8; 4]`, required nullable `override_color: [u8; 4]` and required
`has_gradient: bool`. The flag reports only literal saved gradient-index presence,
including dangling indices, without inspecting its target. Original and override
bytes are retained exactly, including transparent RGBA and overrides equal to the
original. These are **raw stored defaults/overrides**, not sampled animated colors,
final paint opacity, validity, renderability, readiness or edit permission. Lottie
RGB/opacity animation tracks are not sampled or returned.

At most 64 shapes are projected from the selected slice; layer/shape counts use
constant-time vector lengths and layer lookup. Geometry, source text, private
names, gradient tables and animation tracks are not cloned, traversed or exposed.
Empty saved layers are valid empty pages; offsets at or beyond the end, including
`u64::MAX`, return empty rows and null next offset. Absolute row indices and next
offsets use checked arithmetic. Existing summaries, source helpers, the adaptive
inspection budget, message size and retry-ledger limits retain their meanings.

Locked, busy, pending and live-edit reads use the usual strong editor owner,
current focus/epoch/revision references and exact retry receipts. They do not
finish edits or change model/history, UI/selection/playback, previews, ownership,
sources, files, jobs or devices. Observed editor replacement revokes the service;
no claim is made about an unobserved replacement/restoration transition. The
read grants no path, file, native or import access and does not parse artwork.


### Embedded artwork solid paint overrides

The existing embedded-artwork solid fill/stroke controls are available in
`edit_batch` using explicit saved addresses:

```json
{"edit":"set_artwork_paint","clip":"17","layer_index":"0","shape_index":"2","stroke":false,"color":[10,80,220,128]}
{"edit":"reset_artwork_paint","clip":"17","layer_index":"0","shape_index":"2","stroke":false}
```

`clip` is a required positive canonical unsigned64 decimal STRING. `layer_index`
and `shape_index` are required canonical unsigned64 decimal STRINGs describing
zero-based SAVED arrays, never flattened UI ordinals. SVG requires `layer_index`
`"0"` and uses its `shapes` array. Lottie uses its explicit saved `layers` array
and the chosen layer's `shapes` array. `stroke` is a required Boolean: false
addresses fill and true addresses stroke. Set requires exactly these fields plus
`color`, an exact four-element integer RGBA byte array, including alpha0..255.
Reset requires the same address without `color`. Both results return only
`clip`, alongside the ordinary result `edit` tag. Existing shared RGB/RGBA color
rules and all previous closed operation schemas are unchanged.

The target must be one unique existing SVG/Lottie clip in the CURRENT focus,
with local and ancestor tracks unlocked. Missing layer, shape or fill/stroke is
`NotFound`; wrong source, nonzero SVG layer and gradient-owned paints refuse.
SVG gradient slots use separate gradient-stop UI and cannot be authored or reset
through these solid-paint operations. No paint, stroke, shape, layer or gradient
is created and no missing address is redirected to another slot.

Only the addressed `SvgPaint.override_color` changes. Like the existing
`PaintTarget` UI, choosing the saved `original` color normalizes the override to
`None`; reset also stores `None`. Comparison uses the saved original, never the
currently sampled Lottie color. Lottie RGB overrides take precedence until reset;
reset resumes the existing authored RGB animation. RGB/opacity keys, layer/group
transforms and opacity, paint opacity, geometry, source clocks, clip transforms,
other paints/styles/audio, linked partners, captions, markers and paths stay exact.
No import, source parsing/replacement, file/path access or animation controls are
introduced, and existing actual `timed_layout` data is unaffected.

Shared strong owner/document reference, Busy/live/pending, focused-wrapper
fixed-point, atomic rollback, one Undo/Redo, exact retry receipt and changed
notification admission apply before equality. Pure set/reset batches compare the
complete owned override slots and source/clip identity, without whole artwork
float equality. Equal and net no-ops preserve history, source identity and
asynchronous custody even with unrelated legacy geometry/animation NaN or signed
zero. No model, renderer, project schema, dependency or resource/device authority
changes are added.


### Detach saved timed-layout recipes

`detach_timed_layout` is an `edit_batch` operation with explicit, distinct,
positive canonical decimal-string saved clip IDs in the **current focus**:

```json
{"edit":"detach_timed_layout","screen":"5","camera":"6"}
```

This exposes the existing E21 recovery operation, `timed_layout::detach`.
It takes only the two clips' saved `timed_layout` options. All currently baked
and manual keys, key times/easing, shape, mask, other effects, geometry, source,
audio, timing, captions, partners and links remain exactly stored. It never
rebakes, synthesizes a layout, pairs/unlinks clips or follows a sync/edit closure.
`screen` and `camera` name the explicit recovery targets; they do not infer roles
from metadata or change the selection. The result contains the same two IDs.

Existing recovery deliberately does not require a matching source, saved role,
layer order, overlap or valid recipe. The UI controller's `FileCheck::Detach`
skips source/Ready/file qualification before calling the same helper, allowing
stale or missing-source recovery. Either or both recipe slots may already be
absent. No recipe validation, regeneration, file/probe/decode or new authority
is introduced. Changed publication retains the normal merged-root structural
validation and atomic rollback.

Both IDs must resolve uniquely in the current timeline; no child/global search
or implicit navigation occurs. Local and enclosing track locks, strong editor
owner/current DocumentRef, Busy/live-edit/pending/keyboard and open human format
draft guards refuse before equality, including when both slots are absent.
Nested edits also require all root wrappers to be a safe unchanged merge fixed
point, preserving current parent geometry and clocks. Pure detach batches compare
only recipe presence plus stored track/clip identity after every guard, because
this operation can only remove options. Unrelated recipe/Project NaN floats
therefore cannot create spurious history or asynchronous-review cancellation.
Ordinary changes use one atomic Undo/Redo and retain exact sequence-retry and
stale-reference behavior. No settings, source bytes or media acquisition changes.


## Saved SVG gradient stop colors

`inspect_svg_gradient_stops` addresses a positive saved `clip`, canonical unsigned
`shape_index` string and actual `stroke` Boolean (`false` selects fill, `true`
selects stroke). It requires the latest nonnull current `DocumentRef`, canonical
unsigned `offset` string and integer `limit` from 1 through 64. Only one unique
containing clip in the current focus is resolved, without parent/child/global
fallback. The source must be existing embedded SVG. The selected existing paint
must reference an existing saved gradient table entry. Missing clip, non-SVG
source, shape, paint or gradient returns `NotFound`; duplicate focused clip IDs
return `InvalidEdit`. No artwork parsing, files or native access is involved.

The strict `svg_gradient_stops_info` outcome wraps
`inspection { document, clip, shape_index, stroke, total_count, stops,
next_offset }`. Required nullable `next_offset` is null on the final page. Every
stored-order row contains absolute `stop_index`, exact `original: [u8; 4]` and
required nullable `override_color: [u8; 4]`; omission is a wire error. These are raw
stored byte defaults/overrides, including legacy nonopaque values. No stop offset,
opacity, sampled color, geometry, validity, readiness, renderability or edit
permission is asserted. The handler projects only the requested slice, at most64
rows, without cloning/traversing the full stop vector or source. Counts and direct
gradient lookup are constant-time. Empty saved gradients and huge offsets produce
empty pages and null next offset; absolute indices/next use checked arithmetic.

`set_svg_gradient_stop_color` and `reset_svg_gradient_stop_color` are ordinary
atomic batch edits. Both require the same clip/shape/stroke address and canonical
unsigned `stop_index` string. Set additionally requires exactly four integer RGBA
bytes with alpha **255**, matching the existing gradient UI. Set equal to the
saved original color normalizes to no override; Reset only clears the override,
including a legacy nonopaque override. Neither creates a paint, gradient or stop.
Missing stops return `NotFound`. The existing stop offset and authored opacity,
gradient kind/spread/axes/focus, paint values, other stops and every unrelated
source/clip/timeline field remain unchanged. The SVG's saved gradient TABLE entry
is edited: multiple paint references to that same entry remain coupled exactly
like the existing UI. No independent gradient clone per paint is invented.
Ordinary source Arc copy-on-write still isolates a different clip sharing the
original embedded source.

Strong current owner/ref/focus/epoch/revision, local and ancestor locks, Busy,
live/pending human work and unchanged Root-wrapper fixed-point guards precede edit
equality. Ordered pure set/reset batches simulate only addressed override slots
and source identities, preserving true equal/net no-op history and asynchronous
custody even with unrelated legacy NaN geometry. Atomic rollback, one Undo,
changed notifications and exact retry receipts use the established service.
Read pages remain allowed while locked/busy/live/pending without model/history,
UI, playback, ownership, preview, files or jobs changes. Observed owner replacement
revokes the service; no unobserved replacement/restoration claim is made. Existing
summary/page/message/ledger bounds and all other source/edit/read policies remain.


### Explicit approved LUT attachment

The app's **Choose LUT** control reviews one exact local `.cube` file, up to
16 MiB. It reuses existing canonical file/ancestor pins, regular local-disk and
non-network/non-reparse admission. **Approve** authorizes preparation in an owned
worker: a bounded UTF-8 read and the existing finite 3D cube parser (edge2..65).
The panel shows **Preparing**, **Failed** or **Ready**, with Cancel while preparing.
No opaque LUT grant exists until the worker successfully joins and the strong
owner/document/epoch/revision/focus and stable file observations still match.
Cancel, picker dismissal, panel closure, stale state or Disable revokes unused
adoption. Actual worker Join and registered Approved pins remain owned through
retirement, errors and the existing application/process retention policy and
256-resource budget; no deadline or operating-system sandbox is promised.

When ready, `grants` includes optional `lut` with an opaque one-shot grant ID.
Absence means no published ready LUT authority. Older omission alone does not
prove support: check the `lut_from_grant` capability. Reading grants does not
replace fresh command admission. A caller uses the current nonnull `document`
and positive canonical decimal-string IDs:

```json
{"command":"lut_from_grant","clip":"2","grant":"7"}
```

The command performs no file/metadata/read/parse work. It accepts only that
retained validated candidate for one unique supported visual clip in the current
focus, with local/enclosing locks and normal owner/ref/Busy/live/pending/job/
keyboard/human-format-draft guards before equality. Nested merges must already
preserve root wrappers as a safe fixed point. No wire path, arbitrary file/shell
endpoint, sidecar, media/project grant fallback or source acquisition is added.

Only the clip's `effects.lut` slot changes: the approved canonical path with the
old strength preserved exactly, or ordinary1.0 if no LUT existed. There is no new
clamp or unrelated style qualification. Source bytes, all other fields, baked
recipes, partners, manual lanes, clocks, view and preferences stay unchanged.
The exact saved path is a guarded true no-op even with legacy NaN and consumes
the one-shot grant without history/review cancellation. Changed publication uses
one normal atomic Undo/Redo; errors leave model, path, history and candidate
unchanged. An exact receipt retry after Undo reuses the old result; a new sequence
cannot reuse a consumed grant. `clip_lut_set` returns `document`, `clip`, `changed`
only. Existing LUT strength/removal and renderer/parser behavior stay unchanged.


### Approved custom-color package review input

**Choose color package** selects exactly one local regular, non-network,
non-reparse `.ctfx` file, at most16KiB. The explicit choice authorizes only a
bounded UTF-8 preparation with the existing `CustomColorPackage` parser, in one
owned worker over the existing canonical file/ancestor pins. No native input
registration or ready grant occurs during preparation. The panel shows
**Preparing**, then **Review** with the exact parsed name, author and license.
These fields are declarations, not verification of publication/redistribution
rights. Final **Approve package review** checks the strong document/focus stamp
and file observations, then registers the same approved resource policy and
publishes an opaque one-shot **Ready** grant. Cancel, picker/panel dismissal,
stale state or Disable prevents unused adoption; candidate pins and the actual
worker Join remain owned through retirement. Unregistered preparation/review is
bounded to one candidate; registered ready/retained resources share the existing
256-resource budget and lifetime. No hard deadline or OS sandbox is promised.

The connected service advertises `review_color_effect_from_grant` and exposes
ready authority as optional `grants.color_effect`. The command takes the current
nonnull `document` plus positive canonical decimal-string IDs:

```json
{"command":"review_color_effect_from_grant","clip":"2","grant":"7"}
```

It accepts only a retained approved in-memory package for the exact single
currently selected ordinary moving Media picture clip. It never selects,
navigates, seeks, probes a source, reads a file, parses code or renders GPU work.
Missing/ambiguous IDs, local/enclosing locks, stale owner/ref, Busy/live/pending/
keyboard/jobs and existing human work refuse unchanged. It opens the ordinary
human custom-color Draft with package defaults, without model/history changes.
It does not automatically enable an applied effect. The existing real paused
picture/GPU **Preview** and explicit local **Apply** remain required unchanged.
No wire path, raw expression or generic code endpoint is added; media/project
approval meanings and renderer/model/schema/settings remain unchanged.

The one-shot grant is consumed only after the retained package opens review.
Exact retries reuse their receipt; they do not reopen a closed or later draft.
Disconnect/Disable/replacement revokes only the exact still-owned API-origin
review, never an unrelated or later manual review. Normal Close/stale/Apply keeps
its original safety. Only the human's successful local Apply performs the normal
single Undo/save/reopen effect edit. Source bytes and all other project/UI data
are preserved by opening review. Preparation/approval and the command provide
no shader acceptance, visual accuracy or publication-rights claim.


### Recorded cursor built-in replacement and Original

`edit_batch` exposes the existing Arrow/Ring/Crosshair and Original controls:

```json
{"edit":"set_clip_cursor_builtin","clip":"17","cursor_shape":"ring"}
{"edit":"clear_clip_cursor_replacement","clip":"17"}
```

`clip` is a required positive canonical unsigned64 decimal STRING. Set requires
only `clip` and `cursor_shape`, strictly `arrow`, `ring` or `crosshair`. Clear
requires only `clip` and stores no replacement, restoring the recorded Original.
The wire field is `cursor_shape`, not `shape`; all existing global/local shape
schemas remain exact. Both results return only `clip` with the ordinary edit tag.
No custom image path, hotspot, import or asset-setting input is accepted.

One unique CURRENT-focused Media clip must have one unique positive saved media
identity, a valid declared bound GLOBAL video index, unique video/audio indices,
and its already-declared nonempty cursor path under `Project::cursor_path`'s
screen/primary-video rule. Recorded cursor samples, files, sidecars and readiness
are not opened, parsed, probed or discovered by either edit. Local and ancestor
tracks must be unlocked. Source qualification stays metadata-only; unrelated
cursor scale/smoothing values gain no new finite/domain restriction. Clear may
repair an invalid old Custom path/hotspot without reading or validating it.

Only `clip.cursor.replacement` changes. All other cursor properties and source-time
path edits, source bindings/clocks, transforms, effects/audio, linked partners,
manual captions/markers, selection/focus/playhead/range and settings stay exact.
Shared strong owner/document reference, Busy/live/pending/keyboard/human-draft,
focused-wrapper fixed-point, atomic rollback, one Undo/Redo, exact retry receipt
and changed notification guards precede equality. Complete pure set/clear slot
comparison retains custom path equality and hotspot bits without I/O. Equal and
net no-ops preserve history and asynchronous custody even with unrelated NaN or
signed zero. Existing cursor UI/model/renderer and source authority are unchanged.

New Inspect clip rows populate optional outer `cursor_replacement`. Older missing
outer metadata remains unknown, never inferred as Original. Its closed values are:

```json
{"kind":"none"}
{"kind":"builtin","shape":"crosshair"}
{"kind":"custom","hotspot":[null,"-0"]}
```

Custom `hotspot` is REQUIRED with exactly two independently nullable canonical
finite-f32 strings: nonfinite values become explicit null, while finite legacy
out-of-domain values and negative zero remain raw. The inner builtin `shape` has
the same strict three choices. No path, filename or custom source label is
returned. Reading is source-independent and reports stored data without granting
edit permission, cursor readiness, renderability or filesystem authority.


## Existing custom cursor hotspot coordinates

`set_clip_cursor_hotspot` is an ordinary atomic batch edit taking ONLY a positive
canonical saved `clip` string and both required `cursor_hotspot_x_ppm` and
`cursor_hotspot_y_ppm` canonical unsigned integer strings from `"0"` through
`"1000000"`. The tuple converts by ordinary `f32(ppm) / 1000000`, matching the
existing Custom cursor Hotspot X/Y controls' normalized0..1 range. There is no
missing-axis default, clamp, custom cursor creation, path/image wire field,
picker/import/resource approval or acquisition. Original/None and built-in
replacements refuse; only an already saved Custom replacement pair is changed.

Source qualification is exactly shared with built-in/Original cursor edits: one
unique containing clip in current focus, Media source, positive unique media
identity, valid declared bound GLOBAL video index, unique audio/video indices,
and nonempty declared `Project::cursor_path` under the existing screen/primary
stream rule. No parent/child/global fallback, file read, path canonicalization,
existence check, sidecar parsing, decode/probe or readiness assertion is added.
The exact Custom image path remains unchanged, as do other cursor scalars/path
edits, source clocks, links/partners, audio/FX, layout recipes, view and settings.

Every normal strong owner/current document/focus/epoch/revision, local+ancestor
lock, Busy/live/pending/keyboard/human-draft and unchanged Root-wrapper fixed-point
guard runs before equality. Each equal axis preserves its saved float bits,
including negative zero, even when the other axis changes. An explicit finite
pair can replace legacy nonfinite hotspot components while retaining the path;
ordinary Root publication can still refuse unrelated invalid saved data. This is
not an asset-readiness or broad project-repair promise.

Built-in, Clear and Hotspot belong to one ordered replacement family. Its pure
batch guard compares the COMPLETE saved replacement option, built-in kind or
Custom exact path/hotspot bits, after all operations and guards. True equal/net
no-ops preserve history and asynchronous custody despite unrelated NaNs. Clearing
or switching Custom to a builtin before a hotspot operation makes the atomic
batch refuse; hotspot changes before a later Clear/builtin remain ordinary
ordered edits. One Undo, rollback, changed notifications, exact retry receipts
and save/reopen use the existing route. Result identifies clip only. Existing
path-free `cursor_replacement` readback already carries both independently
nullable canonical raw hotspot values; no duplicate DTO or path disclosure is
added. No renderer/model/project schema/dependency/locale/device grant changes.


### Cursor image from an already approved still import

`cursor_image_from_media` exposes the existing cursor **Choose Image** choice
through a successful current-session approved Media Import. Use the ordinary app
Choose Media → Review/Approve → `media_import` route first, then a fresh nonnull
`document` with positive canonical decimal-string saved clip and returned media IDs:

```json
{"command":"cursor_image_from_media","clip":"2","media":"7"}
```

The handler does no file/metadata/probe/decode/GPU work and creates no picker,
grant or worker. Only exact retained `Inputs::current_import` provenance and one
unique unchanged root MediaItem qualify; loaded/probed-only/library/Ready records,
forged IDs and stale sources cannot substitute. Metadata must describe a still
image, exactly one valid video descriptor, no audio/cursor, file_size1..32MiB,
positive dimensions with product<=16*1024*1024 and a valid optional rate. The saved
path suffix must be png/webp/bmp/jpg/jpeg/tif/tiff, matching the normal UI filter.
Eligibility does not promise decode or image readiness; the existing bounded
renderer load and normal fallback remain unchanged.

The target is one unique saved clip in the current focus, using exactly the
existing cursor_builtin metadata qualification: ordinary Media with a declared
valid GLOBAL video binding, unique audio/video indices, one matching media ID
and an already-declared nonempty cursor path for that screen stream. No implicit
selection, focus navigation, partner expansion, stream change or sidecar discovery
occurs. Current owner/ref, local/enclosing locks, Busy/live/pending/keyboard/human
format/custom-review and safe unchanged-root-wrapper guards run before equality.
Retained import/source authority is checked again before the normal transaction.

Only `cursor.replacement` becomes `Custom { path: approved_media.path, hotspot:
[0,0] }`, the ordinary Choose Image initial hotspot. Each existing custom axis
that is already numerically zero retains its stored -0 bit. Exact same path with
both zero axes is a guarded no-op despite unrelated NaN, without history or async
review cancellation. Other cursor effects/manual points, geometry/recipe, source
bytes/audio/streams/clocks, partners, UI and settings stay stored. Changed success
uses one normal atomic Undo/root-validation rollback and notifications; exact
retry after Undo reuses the old receipt, while fresh import authority expires.
`clip_cursor_image_set` returns document,clip,changed only. Existing raw custom
replacement readback stays path-free and unchanged. Existing Original/Clear can
restore the recorded cursor without acquiring or reading a new image.


### UI-granted whole-root audio WAV export

The visible automation panel adds **Choose WAV audio destination**. The user
chooses one exact new `.wav` file; the profile description states PCM16, 48 kHz,
stereo, the entire root timeline from original media, and the bounded RIFF size.
Approval alone writes no output. A successful new grant replaces the single
unused export grant and ID; an invalid or occupied choice retains the earlier
unused grant. Existing source/destination alias checks and directory pins remain.

`grants` reports `export_profile:"audio_wav"` for that host-selected destination.
Older missing profile remains unavailable. The wire command stays unchanged:

```json
{"command":"export_start","grant":"17"}
```

No client path, profile, codec, sample rate, range, selection or export options
are accepted. Start captures the CURRENT whole ROOT project and original-media
mix, from tick0 through its checked positive timeline end. Current focus,
selection, playhead and UI range do not choose a subset. A positive visual timeline
may export silence; no audio detection or source-readiness promise is made.

The fixed output is signed little-endian PCM16, stereo, 48000 Hz WAV. It reuses
the shared audio-only exporter and OfflineMixer without video rendering, GPU,
playback/recording devices or changes to captured Project/settings. Existing
codec, source protection and model rules remain; no P4/E20 analysis cap is added.
The ordinary audio clock is preserved: emitted sample frames are
`floor(rootEndTicks * 48000 / TICKS_PER_SECOND)`, independent of video FPS.
At least one emitted frame is required. A nonsample-aligned final tick does not
cause an extra sample or video-frame rounding.

Before launching a worker or publishing, wide checked math requires
`ceil(rootEndTicks * 48000 / TICKS_PER_SECOND) * 4 + 1048576 < u32::MAX`.
The ceil count is only a conservative PCM-size bound; the extra 1 MiB reserves
RIFF headers/metadata. Invalid/overflowing root end, zero emitted frames and
oversized output refuse without consuming the unused grant. This profile is
bounded classic RIFF, with no RF64 or unlimited-long-WAV claim.

Start uses the existing owned ExportRun, shared staging and atomic no-clobber
publication. Status/cancel/retry, current owner/document refs, Busy/live/pending/
keyboard/human work, source protection and one-use grant rules remain. Once
reported for audio_wav, `completed_frames`/`total_frames` count shared audio blocks
of up to4096 sample frames, including a final short block; they are not video or
individual sample-frame counts and may be absent before first progress. Cancel
is cooperative and retains the actual worker and destination until joined.
Failed/cancelled output is not published, and a late destination occupant is not
overwritten. Export changes no document/history/settings/selection/focus/view.
Existing MP4, offline HTML, SCORM Preview and PNG profiles remain unchanged.


### Host-approved whole-root FLAC export

The app's visible **Approve new FLAC destination…** control approves one exact
new `.flac` destination. It creates no output until ExportStart. `grants` reports
its opaque `export` ID and `export_profile: "audio_flac"`; older omission alone
cannot establish profile support. The existing wire request is unchanged:

```json
{"command":"export_start","grant":"7"}
```

Use the current nonnull document reference. Clients cannot supply a path, profile,
format, selection, range, codec, sample rate or encoding options. This exposes the
existing ordinary `Format::AudioFlac`: native FLAC, 48 kHz stereo, shared original-
media `OfflineMixer`, whole checked ROOT timeline from zero, no video rendering or
GPU/playback/recording device. The shared encoder chooses its ordinary supported
sample format (currently packed signed16); there is no new bit-depth control or
all-version depth guarantee. Silent positive visual timelines are allowed without
an audio-detection or readiness claim.

The root end must be positive and representable, with at least one whole emitted
sample frame. The existing audio clock emits `floor(endTicks*48000/TPS)` sample
frames independently of video FPS. Before consuming the destination or launching
a worker, checked wide arithmetic conservatively requires
`ceil(endTicks*48000/TPS) <= 68719476735`. This keeps FLAC's 36-bit STREAMINFO total
sample count representable; unknown-length streams are outside this fixed profile.
It adds no RIFF byte bound or unrelated P4/E20 duration cap. FLAC format evidence:
[RFC 9639 section 8.2](https://www.rfc-editor.org/rfc/rfc9639.html#section-8.2).

Normal project/source validation, current owner/ref, Busy/live/pending/keyboard
and human-work guards remain. Audio-only planning uses inert video size/rate
without changing the saved canvas/FPS or any audio clock. The shared immutable
root capture, pinned destination, source-alias checks, staged no-clobber publication
and rollback are unchanged. `job_status` / `job_cancel` use the existing owned
ExportRun; cooperative cancellation retains its worker and destination until
actual Join. Exact retry reuses its receipt and never starts a second writer.
When present, `completed_frames` / `total_frames` count shared 4096-sample audio
blocks, including a final short block, not individual samples or video frames.
Export changes no Project, source bytes, settings, history, selection, focus,
playhead or timeline range. Ordinary UI export Drop remains nonblocking.


## Fixed host-approved animated GIF export

The local user's **Choose animated GIF destination** button approves one exact
new `.gif` path in the existing export grant slot. `Grants` reports the opaque
`export` ID and strict `export_profile: "animated_gif"`. Approval creates no output.
Existing `export_start` still takes ONLY that grant and the current strong
`DocumentRef`; no wire path, profile, option, frame, time, range or codec may be
supplied. Wrong extensions, existing files, late occupants and project/source
resource conflicts retain the existing refusal/no-clobber policy. A failed new
approval leaves the earlier unused grant intact.

The fixed plan uses existing `Format::Gif` and software delivery through the
shared renderer/exporter, from zero to the positive checked ROOT timeline end,
using original media, current ROOT canvas and project FPS. Selection, child focus,
playhead, UI range and export-dialog settings do not choose a different output.
Captions are explicitly BurnIn, matching fixed software MP4's default; chapters
are off and GIF has no audio. Ordinary preset validation remains: even dimensions
2..16384, valid input FPS1..240 and the existing GIF25fps cap. Invalid span/preset
refuses before worker launch or grant consumption. No speech/audio length policy
is imported into this visual export.

GIF's existing palette filter buffers frame inputs until finish. This automation
profile therefore checks a **256 MiB planned RGBA-equivalent input budget** before
launch: planned frames multiplied by width, height and four, with checked wide
arithmetic. Planned frames follow the existing clock exactly: floor frames plus
one only when that floor frame's rounded tick is before the end. For example,
10fps over one second plans10 inputs. This is an input-count limit, not a bound on
RSS, native filter/histogram/stride, renderer/decoder allocations or latency.
The shared writer uses full-frame global palette statistics, so colors introduced
by a final scene change are included. An otherwise unknown packet duration gets
one nominal writer-frame tick before centisecond rescaling, retaining a known
positive duration. This also preserves the nominal final dwell at exact10/25fps.
Fractional/sub-centisecond timing and arbitrary encoded frame/tail/loop behavior
are not guaranteed; native GIF quantization and representation remain.

The existing owned job/status/cancel/retry route, source/destination protections
and retained pins, staging with `persist_noclobber`, strong owner/current refs,
Busy/human conflict checks and actual worker Join remain shared. Exact receipt
retries never start a second worker. Cancellation/Disable/replacement retain
custody until actual retirement, without making ordinary UI `ExportRun` Drop
blocking. Export changes no model/history, selection, seek/range, project source
or settings. No new codec/model/schema/dependency/renderer/device/acquisition
feature is added. The two narrow shared GIF writer repairs are independent of
grant authority. Native picker and packaged acceptance remain separate; authored
source cases alone are not execution evidence.


## Host-approved whole-root M4A and MP3 audio export

The visible sharing panel offers **Choose M4A audio destination** and **Choose
MP3 audio destination**, each approving one exact new `.m4a` or `.mp3` file.
`grants` reports `export_profile:"audio_m4a"` or `"audio_mp3"`. The client still
uses only `export_start {grant:"…"}`. There is no wire path, profile selection,
codec/bitrate/sample-rate option, range, selection export, or metadata-tag input.

Both profiles reuse the ordinary software exporter and original-media OfflineMixer,
48 kHz stereo, from zero through the checked current ROOT timeline end, including
leading gaps and a silent visual-only timeline. `audio_m4a` uses ordinary AAC in
MP4/M4A at 256000 b/s; `audio_mp3` uses ordinary libmp3lame MP3 at 256000 b/s.
These are lossy exports. Native encoder priming, delay, tail padding, container
metadata and normal decoder presentation apply. Neither lossless PCM nor an exact
decoded frame count or native container duration equal to ROOT end is promised.
No playback/recording device or video/GPU authority is granted.

Shared requested audio frames remain `floor(rootEndTicks * 48000 / TPS)`, independent
of video FPS. A positive representable ROOT end and at least one whole requested
frame are required. Before launching a worker or publishing output, wide checked
arithmetic requires `ceil(rootEndTicks * 48000 / TPS) + 4608 <= u32::MAX`. For MP3,
`(ceil((ceilFrames + 4608) / 1152) + 1) * 769 < i32::MAX` also bounds the ordinary
Xing metadata byte accumulator. These are conservative limits of these fixed
profiles, not universal encoder guarantees. No speech, RIFF or FLAC cap is inherited.
The 4608-frame reserve is an admission margin; it does not change the requested
sample clock or normalize the native encoder's output.

The ordinary shared worker captures an immutable root project and retains the exact
destination and parent pins until it has actually joined. Source-alias protection,
new-file staging, no-clobber publication, rollback, one-use grant, strong owner and
fresh reference checks, Busy/live/pending/keyboard/human work admission, exact retry,
status and cancellation remain shared. Cancellation is cooperative, with no new hard
native deadline. Normal human ExportRun Drop remains nonblocking. Once reported,
`completed_frames`/`total_frames` count shared 4096-sample audio blocks including the
short last block; they are not video, requested sample, or decoded frame counts.
Export does not alter project, history, settings, selection, focus, playhead or range.
Existing MP4/HTML/SCORM Preview/PNG/WAV profiles retain their behavior.


## Fixed host-approved software WebM export

The local **Choose software WebM destination** button approves one exact new
`.webm` file. `Grants` reports its opaque `export` ID and strict profile
`"software_webm"`. Existing `export_start` takes ONLY that grant and a fresh strong
`DocumentRef`; clients cannot choose a path/profile/options/codec/range. Invalid
new approval preserves the previous unused grant. Existing files, late occupants
and project/source resource conflicts retain the shared refusal/no-clobber policy.

The immutable ROOT snapshot uses original media, zero to the checked positive
ROOT end, current ROOT canvas and project FPS. Child focus, selected clips,
playhead, timeline range and export-dialog options do not alter the fixed plan.
Existing `Format::WebmVp9` with hardware disabled selects `libvpx-vp9`, ordinary
High quality (currently quality value26), and Opus's existing160000bit/s target,
48k stereo. This preserves the software preset rather than introducing codec or
quality/size controls or guarantees. Captions are BurnIn and chapters are off.
Ordinary preset/source/destination validation remains, including even dimensions
2..16384 and valid FPS1..240; no GIF25fps cap is applied.

Clock admission first checks the existing ROOT last-per-track/caption end before
the builder's eager `timeline.end` fallback. After ordinary FPS/dimension checks,
wide checked arithmetic reproduces planned frame count: floor frames plus one
only if that floor frame's rounded tick is before the end. It also qualifies the
FINAL nominal frame edge at index `planned`, because shared audio scheduling
computes `time_of_frame(i+1)` before clipping it to the requested end. Counts and
scheduled endpoints must fit signed clock/index representation before existing
narrow conversions/additions or worker launch. Invalid clocks preserve the unused
grant. No wrapping/clamping, arbitrary duration, speech, RIFF, FLAC or buffered-GIF
budget is imported into WebM.

The shared renderer/exporter, resource checks, retained source/destination pins,
owned job/status/cancel/retry/actual Join, staging `persist_noclobber` and strong
owner/current-reference/human-conflict checks remain unchanged. Exact receipt
retry does not start another worker; ordinary UI `ExportRun` Drop stays
nonblocking. Existing native/decoder/renderer resource limits and possible
failures remain; no total-memory/sandbox/hard-latency promise is added. Lossy
pixels, audio padding/counts, stream starts and container PTS are ordinary codec
behavior; no universal zero-origin or exact output-count claim, and no guessed
container offset is applied. Model/history, UI, project settings and source files
stay unchanged. No engine/media/model/schema/dependency/device/acquisition change.

The authored tiny native witness uses ten sequential decoded frames with reported
100ms adjacency within1ms, fixed red/blue tolerance12, VP9/WebM plus Opus48k stereo,
and middle-window reported-stream-relative audio coverage/RMS/phase-independent
440Hz-left and880Hz-right amplitudes. Those fixture-specific criteria precede
execution and do not constitute a broader quality/format guarantee. Root owns
execution; this source-only candidate is excluded from the current repair package.


### Host-approved software H.264/AAC MKV export

The visible **Approve new MKV destination…** control approves one exact new `.mkv`
file. `grants` exposes only its opaque `export` ID and `export_profile:
"software_mkv"`. Approval creates no output. Use the existing ExportStart command
with the fresh current nonnull document reference:

```json
{"command":"export_start","grant":"7"}
```

The wire accepts no path/profile/options/codec/range/selection overrides. This
exposes ordinary `Format::MkvH264`: software libx264 High quality20/medium/single
pass with ordinary two-second nominal keyframe interval, AAC192000bps target,
48000Hz stereo, Matroska. Full ROOT/original media is captured even with a child
focused; selection, focus, playback and UI range do not choose the export span.
The exact current ROOT canvas/FPS are retained, with ordinary dimension/rate
validation, no rescaling, FPS cap or project-setting changes. Captions explicitly
use BurnIn; enabled ordinary MKV chapters resolve timeline/source markers, clip
them to the half-open range and coalesce equal-time labels. No soft subtitle
stream, alternate chapter policy or client encoding settings are added.

A checked positive representable ROOT end is required before the ordinary builder
can evaluate the old end fallback. After normal plan validation, wide checked
arithmetic matches the existing frame clock: `N=num`, `D=den*TPS`,
`F=floor(end*N/D)`, `R=round(F*D/N)`, `P=F+(R<end)`, `E=round(P*D/N)`.
F/R/P/E must fit signed64 before worker/grant consumption, including the nominal
final boundary that the engine evaluates before `min(end)` for per-frame audio.
No wrap, clamp, input padding or retiming is introduced. There is no unrelated
speech/GIF/RIFF/FLAC duration/resource cap, nor a universal memory, decoded-count,
lossless, zero-container-PTS or exact native duration guarantee. Shared codec
priming, tail padding, time-base rounding and stream-start behavior remain.

Existing source validation, captured immutable ROOT, strong owner/ref and
Busy/live/pending/keyboard/human-work guards apply. The one-use pinned destination,
source-alias checks, staged no-clobber publication/rollback and owned ExportRun
are shared. Exact retry reuses the receipt; status/cancel and actual joined
retirement keep worker/destination custody. Ordinary UI export Drop remains
nonblocking. Export does not edit Project, source bytes, history, settings,
selection, focus, playhead or timeline range. Native tests use reported relative
stream clocks and predeclared lossy picture/audio criteria, without a hearing or
all-source codec/readiness claim.

## Host-approved software HEVC, AV1 and ProRes exports

Choose a codec-specific destination in the local Share window. Approval reserves
one exact new file for the current session. A valid choice replaces the unused
export slot, and a refused choice keeps the previous grant.

| Reported `export_profile` | Destination | Ordinary software preset |
| --- | --- | --- |
| `software_hevc` | `.mp4` | HEVC (libx265, High quality 22, medium) and AAC |
| `software_av1` | `.mp4` | AV1 (libsvtav1, High quality 30, preset 8) and AAC |
| `software_prores` | `.mov` | ProRes (prores_ks) and signed 16-bit PCM |

Each preset uses 48 kHz stereo audio, with a 192 kbps target for AAC. Start the
export using `export_start` with the opaque grant ID and a fresh current
document reference. The request accepts no path, codec, range or options.

The worker captures the full root timeline from zero to its positive checked
end, including when a child is focused. It uses the original media, the exact
current canvas and frame rate, burned-in captions and ordinary marker chapters.
Ordinary source, dimension, rate and encoder limits still apply. Checked frame
arithmetic includes the nominal final per-frame audio boundary before launch.
The presets retain ordinary codec padding, timing and publication behavior.

Exact retries reuse the original receipt. Status and cancellation use the
existing owned export job, and publication refuses to overwrite a destination
that has appeared since approval.
