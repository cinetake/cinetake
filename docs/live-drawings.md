# Editable recording drawings

The recording bar's pencil button opens a freehand felt-tip pen, arrows, rectangle outlines, highlight
regions and rectangular pixelation. Drag over the captured area, then release to
complete an object. Colors, stroke width and pixel block size affect the next
object. Mouse mode, Escape or a right click restores normal interaction with the
recorded application. Pausing cancels an unfinished drag and disables drawing.
Closing the tools keeps completed objects visible. Hide all ends their visible
intervals; Undo removes the most recently created object from the entire take,
including an object that was hidden earlier.

Choose Felt-tip pen (Filzstift in German), hold the left mouse button and draw
freely. Every release completes one editable stroke, including dots and closed
loops. Playback follows the captured point timing. The object's Animate drawing
checkbox and drawing duration control can disable or retime that animation while
retaining the geometry. Editing currently changes the whole stroke; individual
vertices and partial-stroke erasing are not exposed.

After Stop, select the screen recording and choose Open group. The source picture
and each drawing occupy separate tracks. Use the normal canvas, properties and
timeline controls to move, resize, recolor, change pixelation strength, adjust
visibility times or delete a drawing. Existing Undo/Redo and project save/load
apply. A source-sized nested composition keeps objects aligned when the whole
recording is laid out, cropped, transformed, sped up or split. Camera and audio
remain separate synchronized recording parts.

The video source retains its original pixels. Pixelation appears in project
preview and exported video. Sharing the raw recording also shares the unpixelated
picture. Keep the project when further edits are needed; exported video contains
the rendered result.

## Storage and failure handling

Completed drawing commands are JSONL records in the existing recording input log.
They use the recorder's pause-aware source clock and are flushed before the UI
confirms them. This is process-crash recovery, not a power-loss durability promise.
A log write or flush error remains sticky: a partially written line cannot lead
to a later drawing being falsely acknowledged. The recording error is shown in
the tool panel. Original video capture is unaffected by drawing composition.

Import resolves each object's interval and converts it to an ordinary annotation
clip. Freehand paths are optional normalized vertices separate from animation;
projects containing them require schema 16, including inside groups. Projects
without paths retain their existing version and omit the new field. Unclosed intervals end with the available
recording, and a truncated final log record is ignored. Explicit metadata read
errors prevent automatic or manual placement rather than silently omitting masks.
Importing the recording and its objects is one undo step. Subsequent edits change
the project, not the original input log.

## Native preview and scope

The UI owns a transparent layered Win32 window. Capture exclusion is checked
before presentation. Windows 10 version 2004 (build 19041) or later is required;
older systems do not correctly implement the exclusion flag. Mouse mode makes
the overlay transparent to input. Drawing mode leaves a transparent hole for
the recorder bar. The surface uses the recorder's existing latest frame for
pixelation/highlight preview and never modifies that captured frame or starts a
second capture source. A failed overlay is hidden and its error is visible.

The tools include freehand strokes, fixed rectangular masks and drag-created shapes. They do not
provide automatic object tracking or selecting and moving a
completed object during the take. Live preview uses the latest available frame;
export uses the normal composition renderer. Surfaces are bounded to 256 MiB.
Freehand paths retain up to 16,384 points; exceeding that limit cancels the current
stroke with an error instead of saving a truncated path. A saturated native input
queue also cancels the current gesture. The growing stroke uses one transient
raster; completed shapes share a bounded preview cache.

Automated checks cover event timing, pauses, interrupted logs, partial writes,
import/group geometry, layout/splits, undo/save/load, preview buffer isolation,
and a generated-video GPU workflow. Screenshots in `target/ui-screens/` use the
`phase13-live-drawings-` and `phase13-freehand-pen-` prefixes. Freehand checks include
intermediate turns, dots, animation timing, style edits, geometry retention,
deletion/Undo, schema validation and original video/log preservation.
An explicit native check creates only owned
offscreen windows and verifies capture affinity, hit-test pixels, pointer messages
and cleanup. No user desktop, microphone or webcam was captured for these checks.
End-to-end live recording, mixed-DPI displays, moving/resized targets and extended
recording performance remain native acceptance work.
