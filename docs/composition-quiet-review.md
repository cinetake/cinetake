# Review quiet sections in the current composition

Open the quiet-section panel and expand **Quiet composition mix**, or use
**Analyze composition mix** in the command palette. This separate mode observes
the displayed composition from local time zero to its authored content end.
It uses the normal post-master48kHz stereo mix, including track mute/gain,
supported clip effects, fades, nested audio and ducking. Existing selected-source
analysis and its reviewed batches remain separate.

Analyze does not edit the project. Cancel immediately revokes the result, while
the owned worker retains native resources until it retires. Review one section,
optionally move its cut boundaries inward, and choose **Apply one composition
cut**. The explicit ripple transaction affects the displayed composition's
pictures, audio and captions and produces one Undo step. Quiet audio does not
mean that the pictures are inactive. All occupied tracks and containing groups
must be unlocked; the existing outside-fragment/synchronization rules still apply.
Alternatively, explicitly include up to64 reviewed inward ranges under **Included
composition cuts**. Include/update, Remove and Clear change only the draft.
**Apply reviewed mix cuts** processes their original coordinates from last to
first in one transaction and one Undo. Existing metadata/work limits and evolving
outside-fragment/lock rules can refuse the whole batch; rejected edits retain the
marks until ordinary review invalidation. No range is automatically included.
After successful Apply, analyze again before another transaction. No automatic
cuts, filler recognition or word-boundary accuracy are implied.

The first mode accepts at most600s of authored content and declared used source
windows,512 recursive clips,128 distinct input files (including configured cursor
logs) and16 group levels. All unmuted moving group subtrees are inventoried, even
sources outside a parent trim. Unreferenced media-table entries do not count. At
least one supported unmuted media-audio or explicit click-video binding must be
ready. MEDIA-clip leveling/normalization is included,
also for leaves inside groups. Group-wrapper leveling/normalization is included
too. Group dependencies are measured from the inside out on their original cold
pre-master source windows; full clip paths distinguish repeated local IDs. Before
mixing, exact source-range/noise measurements are prepared in a job-private plan
of at most512 combined MEDIA/Group tasks, using the existing gain math.
Measurement and rendering share the460800000 native decoded-frame budget. Group
prepasses separately share at most460800000 actual synthetic output frames,
including nested/silent work. Valid zero-frame group windows retain zero/None.
Raw decoded prefixes/full fetched chunks, measured/post-noise samples and flushes
are checked; a decoder, DSP or meter failure refuses the whole result. Legitimate
gated silence/short unavailable LUFS is distinct from a meter error.

Configured generated clicks use the exact saved global video index and its
explicit cursor log, with no sidecar discovery. They follow the normal output
clock, gains, fades, mute and split continuations, bypass source pitch/effects and
enter before the master limiter. Group loudness prepasses exclude those clicks,
as in normal playback/export. Video-only click inputs need no audio binding or
native video decoding for this observation. Parsed clicks are retained privately
for the job; actual UTF-8 JSONL reads share8MiB,65536 click downs and65536 expanded
output occurrences. Unknown non-click record kinds are ignored after bounded JSON
syntax validation without decoding cursor images. Missing/malformed/truncated logs,
invalid clocks/numerics or work limits refuse the entire result; valid empty logs
are known silence. Log metadata is checked with the other explicit source files.
Other unsupported/numerically invalid settings or nonfinite samples refuse the
whole result. No full mixed PCM buffer or audio spool is retained.

Analysis uses the saved global audio indices and original sources. The checked
reader starts at source origin and validates discarded prefix chunks; this is
not whole-source EOF or every-codec completeness proof. A needed read window
with no actual PCM refuses; a positive-origin lead-in or declared-only empty
tail can therefore refuse rather than be labeled quiet. Source metadata is
checked before/after analysis and on result adoption and Apply. Stable source
bytes between observations remain an assumption, not a content hash, strong
Windows file-ID check, filesystem lock or sandbox. Secondary native opens refuse;
formats needing companion files may therefore refuse. Cancellation cannot impose
an interruptible deadline on native or filesystem calls. No device access,
hearing, performance/RSS or other-platform acceptance is claimed.
