# Persistent reviewed source transcripts

After Generate and Review, **Save reviewed source transcript** stores every row,
including rows excluded only from caption Apply. Save consumes that generation
once and adds one Undo step without changing audio, clips or manual captions.
Replacing a record for the same media/global stream requires explicit confirmation,
including replacement of a larger analyzed range by a smaller crop.

**Stored source transcripts** in the command palette opens the model-free viewer.
It shows source/global index, analyzed coverage, raw and reviewed text, decoder
precision, provenance and complete-original-file SHA256. Search matches either
text. Missing sources and missing models do not erase records or prevent reading.

**Previous segment** and **Next segment**, also available in the palette, browse
only this record's current search matches. The selected segment must be a match;
ends do not wrap and a filtered-out selection never picks the first result. These
buttons do not seek or require source verification. Changed rows get one checked
scroll reveal; later manual scroll is preserved. Unapplied text uses the same
Keep/Discard question below. Existing row-change rules still retire owned preview
and verification state, including restoration of a still-owned preview range.

Choose a matching ordinary audio-bearing clip occurrence and **Verify source**
before seeking or correcting. Verification hashes original file bytes on an owned
cancellable worker and retains a read pin. A changed/missing source stays read-only.
Closing, changing selection/document/source or editing the project revokes this
authority; restart waits for worker retirement. File I/O is input-sized and a
blocking OS call is not interruptible by an application deadline. Windows pins deny
ordinary source writes/delete; this is not a general filesystem sandbox.

Seek maps the intersecting segment to the selected clip's trim and constant speed,
changes only playhead/view state, and refuses out-of-trim ranges. Text correction
is a separate one-Undo commit. Raw text, source sample anchors and provenance stay
unchanged; existing captions are not regenerated. IDs are opaque, source times are
not timeline times, and records remain independent of repeated clip occurrences.

Changing a source or segment row with an unapplied correction asks **Keep editing**
or **Discard draft and switch**. New, Open, template replacement, Quit and native
Close also ask before leaving such text, even with the viewer hidden. **Keep editing**
preserves text, history and current authority. **Discard correction and continue**
rechecks the exact question, then continues the original action; the ordinary
project Save/Don't Save/Cancel question still applies. Stale owner/selection/text
cannot authorize discarding a newer correction. G8 mutations and project Open
refuse until human resolution; generic Inspect, grants and owned status/cancellation
retain their existing admission rules.
Nothing auto-applies or persists an unaccepted correction. Crash/disk draft
recovery and arbitrary direct external model writes remain outside this safeguard.
**Commit reviewed text** remains a separate Undo.

While the stored transcript viewer is open, **Discard unapplied text** beside
**Commit reviewed text**, or the same command in the palette, asks for explicit
confirmation. **Keep editing** retains the local correction. Confirming restores
only that row's saved reviewed text, rather than its original recognition text;
it does not leave the project, change history or revoke current source authority.
This cleanup also works when the source or models are unavailable, provided the
same saved row and local correction are still owned. Hidden viewers and unchanged
text disable the command. A stale question cannot discard newer text.

Project format25 is used only when records exist. Normal .ctproj and .ctpack retain
them. Limits:64records,4096segments,4MiB combined original/reviewed text,65536bytes
per text. One record per media/global stream is replaced explicitly; missing-media
records remain readable and reserve their media IDs. Transcript metadata does not
invalidate B1 authored/render identities or force re-encoding identical take media.
Reusable composition/effects/template assets deliberately omit source transcripts;
using an existing template also omits its analysis. The original projects, asset
files and receiving project's existing records are preserved.

Stored segments provide navigation clocks. Optional estimated word moments and
explicit manual cuts are described below; phonetic word-end accuracy, filler
removal and automatic caption linkage remain separate. Broader nested/visual/platform matrices and native
pickers remain stabilization work. Focused checks:790 model passes,85 caption/
transcript app passes,6 capture-identity cases,3 palette cases,14 locales, affected
all-target Clippy/fmt and both normal binaries. Actual native Small recognition
then Save/reopen with no configured models, Verify/Seek/TextEdit/correction/Undo/
Redo/.ctpack passes in14.39s; retained R4 caption Apply and Turbo100s-source
Cancel/restart/Review/Apply/Undo/reopen pass in14.09/222.77s. These are host/fixture
observations, not performance or word-accuracy guarantees. New widget focus/role
fixture corrections and two test-only Clippy style corrections are retained under
target/phase13-e22-stagea-live. The bundled Windows gate passes3892/0/59 across231groups; UI199/0/4 in863.71s.
Workspace Clippy/fmt/licenses and all14locales pass. New portable is pending;
models remain unbundled. The checked package source includes preserved foreign
UI/remote work, not a clean feature-only tree.

## Review a segment range

After verifying a source and selecting its ordinary unlocked root-timeline clip,
select a segment and choose **Set range start**, then select the last segment and
choose **Set range end**. **Preview range** highlights its visible timeline span.
The source envelope includes intervals between selected segments; the panel marks
unknown gaps and trim clipping explicitly. These are segment clocks, not words.

**Audition timeline mix** includes every audible root-timeline track and its
effects. It adds250ms context per side within the selected occurrence, with a
10-second total limit including context. Longer spans can still preview. The
action alone may open output; no speech model or recognition is involved. Stop,
close or stale authority stops only this audition and retains pending rendering
until retirement. Source reads/native calls retain their blocking limitations.

**Clear preview** restores the previous range only if this preview still owns the
same document/focus and exact highlighted range. A later user range is preserved.
Project/captions/source data and Undo remain unchanged. Segment preview itself
does not cut; the separate manual review below requires explicit boundaries.
The focused actual widget and generated manual-output PCM/tail checks pass;
physical hearing and broader hardware acceptance remain separate. This extension
follows the verified source-transcripts portable and is not in that archive.

## Remove a saved transcript

Select a saved record, choose **Remove saved transcript**, review its source,
global stream, record ID/revision and analyzed coverage, then confirm or cancel.
Only that project-local analysis and its reviewed text are removed; original
files, clips, manual captions and other records remain. Missing sources or models
do not block cleanup. One Undo restores the exact record; Redo removes it again.
Changing document, record, selection or editing state invalidates confirmation.
Successful removal revokes old verification, audition and recognition authority;
pending workers remain owned until retirement. Undo requires fresh verification
for later source navigation/correction. No file is deleted or written by cleanup.
The focused actual confirmation/cancel/stale-record widget route and model/
controller Undo, persistence and held-worker checks pass. No new portable was made.

## Estimated original-word navigation

Choose **Turbo · estimated word positions (20 s)** in Generate captions and the
existing matching Turbo/Silero files. The selected source portion is at most20s,
with the complete original source still at most600s and validated through EOF.
Generate/Review then **Save reviewed source transcript** stores original UTF8
word spans, opaque word IDs and estimated native moments with one Undo. Caption
Apply remains a separate consuming action. Small60s and Turbo600s modes remain.

In the stored viewer, select and verify the matching clip occurrence, then click
an original word. The checked moment maps once through source trim and constant
speed; words outside the visible half-open source portion refuse. Navigation only
pauses/moves the playhead. Reviewed text corrections do not retokenize or move the
original-word anchors. Source/model/editor changes revoke authority as before.

Used-only format26 stores up to512anchors per request/4096per project, within the
existing transcript bounds. No anchors means no extra format bump. Normal .ctproj
and .ctpack preserve them; reusable assets/templates and B1 content identities
omit all private analysis. Whole source bytes, manual captions and audio stay.

These are first-lexical-token DTW moments, not word starts, ends, inferred intervals
or safe cut boundaries. Whitespace chunks with alphanumeric edge trimming are the
bounded labeling rule; broader linguistic segmentation (including decomposed
combining-mark edges), connected-speech accuracy and hearing/cuts remain open.
Actual public EN Generate/Cancel/restart/Save/Undo/Redo/reopen/Verify/word-widget
seek and .ctpack checks pass in71.75s. Two public controls plus six literal-gap
synthetic words support point feasibility only. No packaged GUI, platform, device,
word-end or broad speech-quality claim follows. The verified private word-navigation
portable includes the word helper, with models unbundled. Manual cuts and the
following text-selection controls were implemented after that archive.

The original-word view marks possible filler tokens when the saved recognition
language is English (`uh`, `um`) or German (`äh`, `ähm`). It checks the original
text and uses the same verified-source seek as other words. Hear the audio and
set both boundaries in the separate manual cut review. A missing or incorrect
recognition token can be missed or marked incorrectly. The marks do not use
acoustic filler classification or choose a deletion interval.

## Manually reviewed range cuts

Select and verify one unlocked ordinary root-timeline clip, then choose **Review
manual cut** in the source viewer or command palette. Set both timeline boundaries
explicitly with the playhead buttons or millisecond fields. Opening the review
does not adopt defaults or estimated word moments. The checked source span must
remain inside the selected occurrence and analyzed coverage; the cut is at most10s.

**Before** and **After** audition an isolated copy of the root-timeline mix, with
0..1000ms context per side (250ms initially), at most10s including context. Context
never pads the deletion. Stop/close/stale state stops this output, while pending
rendering and the verified source stay owned until retirement. Audition makes no
document/history change; another preview/playback cannot reuse the output.

Explicitly confirm the boundaries and global ripple scope before **Apply cut**.
The existing root ripple transaction updates affected clips, markers, captions,
camera and automation timing, recording partners and edit links. One Undo restores
the exact project; Redo reapplies it. Original files and stored source transcript
text/ticks remain intact, and old recognition/verification authority is revoked.
Locked affected content or partners, affected group wrappers, stale edits/owners,
unsupported mappings, overflow and sub-millisecond surviving fragments refuse
atomically. Only ordinary root selections are admitted; no nested/group/still
selection or automatic phonetic word boundary is claimed.

Actual boundary/confirmation/Apply/Undo/Redo/save-reopen widgets and Before/After
manual-output literal PCM pass among18 focused cases. The126-case transcription
and24-case alignment suites, palette, all14locales, affected Clippy/fmt and both
binaries pass. Physical hearing and wider encoded-cut acceptance remain for
stabilization. No new portable was made; the verified word-navigation archive
contains the preceding navigation milestone, without these manual cuts.

## Contiguous original-word selection

Navigate an original word, choose **Mark current word as first**, then navigate
the last word (including another segment) and choose **Mark current word as last**.
The selected original words are highlighted; exact inner punctuation/spacing and
separate original segment chunks remain visible. Reviewed spelling stays separate.
Every selected moment must belong to this verified clip occurrence; unknown,
reversed or out-of-trim selections do not authorize a cut. **Clear word selection**
removes these runtime marks without project/history changes.

**Review manual cut** carries the exact selected original text as a reading aid.
Opening it still leaves both times unset: estimated token moments provide neither
word starts nor ends. Explicit time choices, Before/After audition and confirmation
follow the manual-cut workflow above. Changing or clearing the selected words
retires any old cut/audition; marking the same endpoint is a true no-op. Source,
editor, selection, trim or transcript changes revoke the marks. Apply/Undo never
revive stale runtime authority, while stored original/reviewed text and clocks stay.

The actual word/mark/dialog/boundary/confirmation/Apply widgets and Undo pass within
134 focused transcription cases (8 native opt-ins remain ignored). All14locales,
affected all-target Clippy/fmt and both normal binaries pass. The new UI fixture
uses the actual windows and waits for ScrollIntoView animation before pointer
input; earlier failed click observations remain in target/phase13-e22-stagea-live.
No full gate or portable was created for these additions. Automatic phonetic cut
quality and physical hearing require separate acceptance.

## Visual range review and Shift selection

After setting valid manual cut boundaries, **Show manual cut range** highlights
those exact times in the timeline. It changes no project/history or playhead.
**Clear cut range preview**, Close or a changed boundary restores the prior range
only while the same editor/scope and exact displayed range are still owned. A
later user range is preserved. Segment previews and manual cut previews retire
each other's restoration before taking custody. Apply deliberately clears the
range in the edited timeline; Undo never revives a runtime preview.

Original words also support **Shift+click**: click an anchor word normally, then
Shift+click another word to extend in original text order. Reverse and cross-
segment extension keep that anchor. With no prior anchor, Shift starts one word.
Existing first/last marker buttons remain. Plain seek retains visible text marks;
a changed Shift span closes its old cut/audition, while an identical span keeps
the confirmation and owned range intact. All selected moments must still belong
to the verified occurrence. Neither gesture chooses a manual cut start or end.

The actual preview/clear/Apply/Undo and Shift pointer routes, range-owner handoff,
stale/lock and no-op checks pass within139 focused transcription cases. No new
native inference, physical hearing, timeline-pixel or automatic word-end truth
claim follows from this UI slice. Bundled stabilization/package work follows.

## Silent manual-cut picture comparison

After choosing both manual times, **Preview cut pictures** shows the original
timeline and planned ripple result at the identical cut-start tick. Both views
are silent, keep the project aspect and leave editor playback/history/range alone.
Close, changed bounds or stale ownership retire both decoder sets before another
comparison can start. Same-value choices preserve the pair. Audio-reactive
projects currently refuse this preview; native decoder I/O has no new deadline.
Generated lossless-video source ticks, literal decoded/display pixels, unchanged
project/source bytes and actual controls/retirement pass. This is visual review,
not recognition of word ends or a guarantee of phonetic cut accuracy.

The private phase13.manual-transcript-editing package contains manual cut editing,
word selection and timeline-range review. This later picture preview is verified
in source and the normal development binaries, and is not in that package.

## Fine adjustment of explicit cut times

The small Previous/Next Frame buttons beside each manual time move that chosen
boundary by one project-frame duration, retaining its subframe offset. They do
not snap or seek the editor and never supply an unset time. A negative target,
overflow or stale owner refuses unchanged. Each real step clears confirmation
and owned range/picture/audio previews; confirm again before the existing single
Apply/Undo transaction. These controls do not infer phonetic word boundaries.
The last private portable predates this later source addition.

## Append reviewed segments as captions

Select a matching ordinary root clip and **Verify source**. **Review as captions**
uses the current saved segment, or the explicitly marked contiguous segment range
(at most64). Commit or discard an unsaved source-text correction first. Each row
uses the stored corrected text and its separately checked source/trim/speed times;
trim-clipped rows are labeled. Review text/inclusion, optionally preview the silent
composition at a row's start, then **Append included captions**. One Undo restores
the entire prior project. Existing manual cues/styles/fades/import metadata and
the saved transcript stay unchanged. This is explicit append, with no automatic
linkage or replacement; repeated copies require another explicit review.

The review retains at most4096UTF8 bytes per row and65536total. Empty included
text, invalid/outside/sub-millisecond intervals or oversized input refuses rather
than dropping, truncating or widening. Close discards this session draft. Source,
owner, selection, segment marks, revision or lock changes revoke it. The preview
uses a separate paused player and no audio output; close/edit/stale retirement
retains actual decoder custody. Audio-reactive pictures refuse. Native/FS calls
have no new hard deadline; a decoder failing before readiness can stay Waiting
until Stop. No inference/model configuration or word-end accuracy is implied.
