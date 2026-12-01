# Optional long-caption profile

## Sources longer than 10 minutes (RC.9)

**Large v3 Turbo Q8** now also accepts a complete source, and a selected source
portion, of up to two hours. The engine admits such a source under its explicit
`Long7200` budget: it still decodes the complete original stream, checks timing
continuity, drain and stable EOF, and retains the selected portion (at most
115,200,000 samples at 16 kHz, about 230 MB). The worker then splits the retained
audio into contiguous windows of at most 600 seconds. Each window but the last
ends in the middle of the quietest 100 ms of its final 60 seconds, so a cut falls
in a pause where there is one. Every window runs through the unchanged Turbo
helper with its own VAD; its segment samples are shifted by the window start and
admitted together under the existing all-or-none mapper. The window shows
"part n of m" while it recognizes, and Cancel stops between and within windows.

Limits: a long source yields reviewed captions only. Its analysis is not offered
as a saved source transcript, because the project format stores transcripts of at
most 600 source seconds. Small Q8 and the word-position profile keep their limits.
A word spoken across a window boundary without any pause in the final minute can
still be split or lost. Evidence: the window, admission and profile tests in
`crates/ct-app/src/transcription_review/worker/long_window_tests.rs` and
`identity/profile_tests.rs`, the engine budget tests in
`crates/ct-engine/src/transcription/tests/long_limit.rs`, and the native
11-minute run in `worker/native_long_window_tests.rs` (ignored by default).

Native run, 2026-11-29 (Windows, RC.8 Turbo helper, verified model and VAD):
an 11-minute source with 100 s of English speech at 0 s and 75 s at 560 s
recognized in two windows (parts 1 and 2 of 2). The first window's cues equal
the separately recognized first speech in text and times. The second window's
words match the separately recognized second speech completely (overlap 1.000),
with the first cue within one second of its shifted time. No cue fell in
silence. 830 s on a host that was building in parallel. This is generated
placement of public utterances, not a hearing review of a real long recording.


Generate captions now offers explicit **Small Q8** (default, 60-second source
portion) and **Large v3 Turbo Q8** (600-second portion) profiles. Both require a
complete original selected-global-stream source of at most 600 seconds, observe
EOF/drain and validate all samples before recognition. Model choice is session
only; Turbo uses explicitly chosen existing files and its fixed adjacent helper.
See [setup and exact model identities](caption-generation-setup.md).

Turbo recognizes disjoint default-VAD speech areas with fixed 500 ms of actual
source context, merging overlaps. One child and model live for the whole job;
output/text bounds cover all areas and publication is all-or-none. Raw native
times must fit each actual input before its source offset is added. Existing
ceil/ceil sample cropping, 44,100 ticks per sample and inverse-speed mapping stay.
No artificial silence, distant-span concatenation, interval clamp or text filter
is used. R4/Small and its original behavior remain separate.

Profile changes revoke pending/ready generation immediately; restart waits for
actual worker retirement. A true same-profile choice does nothing. Small-only
setup cannot silently select a completed download after a profile change. Review
remains draft-only until one append/Undo transaction, preserving manual cues,
fades/import metadata, source bytes and ordinary save/reopen behavior.

## Actually checked

- D095's focused 100-second DE admission passes 0 word / 0 character errors.
  Its separate complete eleven-request comparison passes: four controls, two
  earlier endpoint inputs, four DE/EN compositions and 600 seconds of silence.
  DE compositions are 0/0; EN quiet is 4/5 and EN crossing 3/4 under the unchanged
  budgets and owner-approved numeric-duration-range view. Literal scores remain.
  All native children exit naturally and retire; old failed candidates stay failed.
- Focused engine 44 and app 75 cases pass, with six native opt-ins ignored by
  default. All 14 locales, affected all-target Clippy and workspace fmt pass.
- The explicitly run new native app case passes: full 100-second source, nonzero
  placement/2x mapping, Cancel/retirement/restart, editable Review, Apply, one
  Undo/Redo and save/reopen. Two retained Small/R4 native app cases also pass.
  Component UI checks exercise the profile choice and guarded manual setup.

These are four previously acquired all-male FLEURS utterances (48.42 seconds),
their generated compositions and synthetic silence, with retained partial-archive
provenance. They do not establish broad speech quality, 600 seconds of speech,
independently measured word boundaries, native picker/window/IME/hearing or other
platform acceptance. VAD misses/context changes/refusals and runtime limits remain
possible. E22 word cuts and persistent source transcripts are separate work.

No new workspace/release gate or portable accompanies this feature. Models stay
unbundled. Receipts: `target/phase13-p4-vad-islands-live` and
`target/phase13-p4-vad-islands-app-live`; earlier packages/evidence are preserved.
