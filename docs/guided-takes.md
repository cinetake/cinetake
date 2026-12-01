# Guided take sessions (private Windows workflow)

Import a shotlist package from **File**, analyze it, inspect the report and confirm
its guide. Open **Guided takes**, choose **Create session** and explicitly select
an empty local folder. Reopen that folder later to keep the same take identities,
numbers, preferred choices and published content versions. Keep the whole folder,
including its editable projects, recordings, receipts and rendered-media store.
No additional project schema or persisted application setting is used.

Select a shot and create a take workspace. The current document must be saved and
idle before replacement. **Record setup** opens the ordinary visible recorder;
Start is a separate action. Microphone, system audio, camera and keystroke defaults
are off for a new guided take. Stopping imports and checkpoints the actual managed
recording, then saves its normal editable project. Further editing, Save, Undo and
reopening use the ordinary editor. Saving an internal take workspace does not add
it to recent projects; Save As to another path retains ordinary behavior.

A reservation consumes its number even if setup or capture is cancelled. A started
take keeps its original ID, shot revision, capture-start timestamp and captured
format. Capture timestamps describe observed worker submission, not instrumented
native first-frame time. The normal clock uses UTC; explicit format-valid offsets
are retained verbatim. **Discard** keeps the source files, **Restore** is explicit,
and choosing Preferred clears the previous preferred take for that shot atomically.

Prepare includes every completed kept take. Review assignments, versions, actual
formats, outgoing picture/sound and your declarations; sound starts off. Only the
manifest, rendered H264/AAC take media and declared license files leave. Confirm
publishes a new `.scenepkg` without replacing an existing destination. Unknown
provenance and no separate-file redistribution permission are the defaults;
editing, rendering and publication rights are separate declarations.

Unpublished edits consume no content version. Known unchanged content reuses its
exact stored media; a missing or changed known store entry refuses instead of
silently encoding replacement bytes. New published media gets the next version.
Returning to an old authored state can reuse its old version and exact bytes.
Guide updates keep older take bindings and formats. Edited/new content uses the
current guide format. **Rerender in the current canvas** makes one actual project
edit to canvas, FPS and sample rate; one Undo restores the previous authored state.
Mixed formats remain visible in outgoing Review.

For an interrupted take, choose **Recover take**, review and save its assigned
workspace, then **Confirm saved checkpoint**. Completion requires the durable link
to that managed recording and the exact saved current project; it cannot attach
an arbitrary project or infer a capture from an empty folder. Older/missing or
conflicting links refuse and retain the files. Ordinary recovery offers remain
available. An uncertain earlier publication blocks another export until explicitly
resolved conservatively; retained possibly published versions do not invent an
archive size, hash or observed success.

Operational limits include 256 reservations and 4096 journal events per session,
64 MiB per saved project, 256 MiB combined project snapshots, 16 MiB manifests and
20 GiB package payloads. Current take encoding accepts even 16..8192 pixel edges,
up to 40 megapixels, integral-flick reduced 1..120 FPS, 44.1/48 kHz stereo AAC and
positive full-root ranges up to 24 hours. Invalid inputs refuse without coercion.
Native/FS calls are not interruptible deadlines. Retained local file identity is
not a general filesystem or hostile-process sandbox.

Generated acceptance covers real B3/B4 controls, managed recording/adoption,
private recovery, versions/Undo, changed guide formats and actual codecs. Native
pickers, physical recording devices, hearing, clean-host and other-platform
acceptance remain separate. B5/INT01/Cineplot adoption, productive finished-video
return, persistent transcripts/word cuts and P4 full-range quality are not delivered
by this workflow. The bridge stays private under the existing owner decisions.
