# Private recording Scene Packages

Windows **Export → Recording Scene Package** is the first technical B1 writer
for the private format1.0 `recording-basic-1` contract. It is separate from a
packed project, SCORM, and the Cineplot shot/take interchange. It is the
intended vehicle for returning a finished video to Cineplot (first extension
after INT-01). Cineplot has no `recording` import yet; the open receiver,
conflict and size questions are in the coordination message
`20261204T150825Z-claude-CT-SP-01-rueckweg-q4m8`.

## User route

1. Open the root composition, with no pending capture adoption or live edit.
2. Choose a durable render-store folder. Check Initialize only for a new empty
   folder; otherwise choose an existing recognized store. Choose the whole root
   timeline or its marked half-open range, then **Prepare recording**.
3. Review the retained output using its isolated, initially silent player.
   Sound requires its explicit button. Review the exact inventory, title,
   optional spoken-language code, rights/license text and declarations.
4. Choose a new `.scenepkg` destination, acknowledge the outgoing review, then
   **Confirm and create package**. An existing file is always refused.

The package contains `manifest.json`, one rendered `media/recording.mp4`, and
`licenses/recording.txt` only when that exact UTF8 text is explicitly attached.
It contains no project, original media, unused inputs, cursor logs or transcript.
Manual captions are burned into the picture; interactive HTML training is not
carried by this flattened recording profile.

## Captured output and reuse

The writer uses original media, the current canvas/frame rate, software H264
and 48 kHz stereo AAC. Project points in `[start,end)` become exact rebased
manifest chapters, with the normal distinct-label coalescing and captured
localized fallback. No start-zero point is inserted. Chapters stay in the
manifest rather than adding a millisecond MP4 chapter track. Ordinary exports'
chapter behavior is unchanged.

The closed output is decoded through drain and its MP4 edit/sample clocks are
reconciled before review. AAC priming/padding are separate from presented
samples. A partial final video frame can extend the medium duration beyond the
requested range. Ambiguous clocks refuse; no endpoint clamp is applied.

An explicit render store retains the MP4, metadata, checksum and a separate
known-content journal. The versioned key covers the captured project/options,
original resource bytes, loaded executable/FFmpeg/GPU identity and actual loaded
font database/data. It conservatively includes unused resources. It describes
this renderer environment, not universal visual equivalence or source authenticity.
An unchanged captured state reuses the exact MP4 after Undo or project reopening;
outgoing title/rights/disclosure changes alone do not re-encode it.

Known missing, changed, partial or conflicting entries refuse without replacement.
Do not edit the store. Removing its entire history is an explicit reset boundary;
the store is an integrity mechanism, not authenticated storage against its owner.
Cancel can leave a completed reusable artifact. If initialization completed before
cancellation, use the existing-store mode on retry. Close/cancel revoke adoption;
workers and preview file custody retire without a blocking UI Join.

Project contents, history, saved bytes, selection, settings and source files are
unchanged. Document/owner/revision/focus/selection/range changes invalidate review.
Windows read pins and a scoped primary-file native input mode protect the captured
resources; they are not an OS sandbox. Native/FS calls have no interruptible deadline.

## Bounds and checked coverage

This initial route requires local regular resources, even 2..8192 picture edges,
at most 40 million pixels, 1..120 FPS on the supported integral-flick frame grid,
and a complete presented duration of at most 24 hours. Capture is bounded to
64 MiB project JSON and 4096 resources. Packages use a 20 GiB uncompressed budget,
16 MiB manifest budget and at most 1 MiB license text. These are not RSS or latency
guarantees. Unknown provenance and unreviewed disclosure are defaults; declarations
are explicit user statements. When the recording evaluates imported synthetic
media (an imported Scene Package's statements, project format 50), the medium is
`synthetic` with the reasons the MP4 is marked for. `segments` give the picture
by presented frame and the sound by played samples, both on the recording's
clock. A segment can reach into the last partial frame, and `segmentsComplete`
stays absent. `assertedBy` is the person who confirms the outgoing review, as
`user`. Cinetake never asserts as a generator. The review asks for that name
and keeps Confirm disabled until it is given. A sound clip whose medium names
segments of its own, and a nested group, count over all their played samples.
A segment may then be longer than the synthetic sound in it, never shorter.
If the segments do not account for every marked reason or do not fit the file,
the statement covers the whole recording. Separate-file redistribution is not a source license
or permission to edit, render or publish.

Focused Windows checks cover package/store/capture/async ownership, native
H264/AAC clocks, actual Prepare/Review/TextEdit/acknowledgement/Confirm controls,
redaction, muting, no-clobber, exact cache reuse through Undo/reopen, and unchanged
project/source bytes. The external profile validator and literal B1
`point-at-range-start` comparison pass. The validator's unimplemented native,
sandbox and streaming-reader groups are not conformance evidence.
Physical sound output/hearing, native pickers, real Cineplot, large-file ZIP64,
clean-host and other-platform acceptance remain separate. No new portable package
or full workspace gate is claimed for this block.
