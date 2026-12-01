# Visual Typewriter captions

## Entrance motion: Pop, Grow, Bounce, Rise

**Entrance** in the caption properties chooses a whole-cue motion for the selected
cue. It is also in the action palette (Ctrl+K) as one command per style plus None.

- **Pop** scales the cue up from nothing with a small overshoot (about 10 %).
- **Grow** scales it smoothly from nothing to full size (shared ease-out curve).
- **Bounce** drops it in from one caption height above its slot and settles it
  with damped bounces; it fades in over the first fifth of the entrance.
- **Rise** slides it up from half a caption height below while fading in.

**Entrance duration** is 0.1 s to 2 s (defaults: Pop 0.3 s, Grow and Rise 0.4 s,
Bounce 0.8 s). **Also on exit** plays the same motion in reverse at the end of the
cue. Short cues shorten the motion to fit: the whole cue, or half of it each with
an exit. Switching between styles keeps the timing; None removes only the motion.
Each choice, the exit toggle and each duration drag is one Undo. Locked tracks and
groups on locked tracks keep the motion read-only.

The motion is a linear progress curve on the cue's own clock, like Fade and Slide
In, so split, trim, speed, ripple, freeze/hold and group clocks continue it instead
of restarting it. Switching the style and the exit toggle keep that phase: the exit
toggle changes only the end of the curve, every moment before the exit stays as it
was, and turning the exit off again gives the same curve back. On a continued curve
the exit is as long as the whole entrance, shortened to the time left after the
entrance settles. When the cue ends before its entrance settles (for example the
first part of a cue split inside its entrance), the toggle is unavailable. An exit
that an end trim moved past the cue's end no longer counts; turning the exit on
places a new one at the current end. The one exception to "only the end changes" is
an unedited cue shorter than twice its entrance, which shares its length between
both edges as described above; turning the exit off there keeps the shortened
entrance (Undo restores the longer one). Changing the duration is an explicit retime: it
starts a new entrance at the cue's start, and the panel says so while the curve
still continues an earlier edit.

Rendering only scales and moves the finished caption raster about its centre and
multiplies its opacity with Fade; Slide In stays horizontal. The cue keeps its
stack slot and every other cue stays in place. After the entrance the cue is drawn
exactly like a cue without motion. Preview, burned-in export and nested group
captions share this renderer. SRT, WebVTT, ASS and soft subtitles stay static and
the export shows the animation-omission notice.

Projects use format 47 only while a cue (also inside a group) has a motion; other
projects keep their older format and bytes. Older readers refuse format 47.

## Slide In and Typewriter

**Slide In** is a separate caption option. It moves the whole cue horizontally
inside the safe area for up to 250 ms or half the cue. Adjacent stacked cue
positions stay fixed. The option keeps Fade and Typewriter and is one Undo.
Format 43 is used only when Slide In is saved. Burned captions and preview
share the motion. Static subtitle formats keep the complete cue text.

Select a cue in the Captions drawer and enable **Typewriter**. The complete cue
text is revealed over 400 ms, shortened to half the cue for shorter captions.
Very short one-tick cues stay fully visible. This is a visual preset, not speech
alignment or a measurement of word starts/ends.

Typewriter and Fade are independent. Enabling or disabling Typewriter preserves
text, cue times, style, fade keys and imported subtitle metadata. Each changed
choice is one Undo; selecting the already-current state makes no history entry.
Locks, pending capture and stale editor/selection ownership refuse changes.

With Typewriter enabled, choose **Set reveal duration…** in Captions or search
for that command in the action palette (Ctrl+K). The command opens and reveals the
field from other tools, preserving a current edited draft. Adjust the reveal in
milliseconds, then **Apply reveal timing** or **Cancel timing**. Zero reveals the full
text immediately; positive values reveal linearly within the cue duration. This
is a draft until Apply, which changes only Typewriter and creates one Undo.
Canonical timing keeps its exact ticks. Trim-preserved or custom curves show a
notice and stay unchanged on opening, painting or cancellation; only explicit
Apply replaces them. Closing/hiding the drawer or changing the owning cue,
document, focus or history retires the draft. Fade and imported text/ticks stay.

The renderer shapes and wraps the complete displayed text first. It reveals whole
Unicode graphemes and complete shaped glyph clusters without re-centering or
reflowing a shortened string. A ligature can therefore appear as one cluster.
The full background and stacked-cue geometry stay in place, including at zero
reveal. At full progress the original complete-text raster path is used.

The cue-local curve follows existing caption timing rules through split, trim,
speed, ripple, freeze/hold and group clocks. Text corrections change the visible
text without rewriting source transcripts, audio or word-navigation points.

Projects use format 31 only when a Typewriter curve is present, including nested
groups. Without it, previous used-only versions and omitted-field bytes stay.
Normal project save/reopen and project packing retain this authored style.
Older readers refuse format 31.

Preview and burned-in/frame output share the same renderer. SRT, WebVTT, ASS and
soft subtitles keep the complete static text; export displays the existing
animation-omission notice. No karaoke timing, automatic word cuts, native hearing
or broad platform/font support is implied.

A generated four-character scene also passes normal Windows H.264 CLI export:
20 frames at10fps, exact stepwise glyph masks, fixed placement and full-frame
static-text parity after reveal. Captions Off, exact video clocks, no-clobber and
unchanged project bytes pass. This bounded CRF0 YUV420 check is not lossless RGB
or broad font/script/platform acceptance. Receipt:
`target/phase13-typewriter-cli-live/run-r1/report.json`.
