#!/usr/bin/env node
// Records what the Scene Package reference validator decides under the reader
// profile project-cut-1, for the Rust tests of this directory's parent module.
//
//   node reference.mjs <path to a Scene-Package-Spec checkout> [--copy]
//
// It reads the validator and the reference import from that checkout (Node 22+,
// with the checkout's own `npm ci` done) and writes, next to this file:
//
//   reference/examples.json  the verdict and SHA-256 of every example that is a project
//                            or fails before its kind is known, copied here or not
//   reference/corpus.json    mutated variants of examples/manifests/valid/project-cut.json
//                            with the verdict for each, and for the accepted ones the
//                            reference import and four reference markings
//
// --copy refreshes examples/ from the checkout first. Without it the copies must be
// byte-identical to the checkout's files, or the script stops. Every manifest is
// copied, and the few packages named below. The Rust tests run the other packages
// from a checkout that the environment variable CT_SCENE_PACKAGE_SPEC names.
//
// The checkout may be newer than the pinned commit as long as everything this script
// reads from it is unchanged since then. Otherwise the script stops: the pin, the
// copies and the Rust reader are then due for a review together.
//
// A corpus case is the example serialized without whitespace (`base` in the file)
// with `edits` applied: `[offset, length, insert]` replaces `length` bytes at byte
// `offset` of the base, in ascending order. The reference import of an accepted case
// is `baseImport`, the import of the example, with `importEdits` applied the same
// way. `markings` of "unchanged" are `baseMarkings`. A case whose `divergence` is set
// is one where the reader deliberately decides otherwise than the reference; the
// member says why and what the reader reports.

import { copyFileSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import assert from "node:assert/strict";

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const spec = args.find((a) => !a.startsWith("--"));
if (!spec) {
  console.error("usage: node reference.mjs <Scene-Package-Spec checkout> [--copy]");
  process.exit(3);
}
const load = (rel) => import(pathToFileURL(join(spec, rel)).href);
const { validateManifestBytes, validatePackageBytes, PROFILES } = await load("validator/src/index.mjs");
const { referenceImport, referenceMarking } = await load("tools/lib/a1-reference.mjs");
const PROFILE = PROFILES["project-cut-1"];
const PINNED = "745ab03"; // draft 0.4.10
const git = (...a) => execFileSync("git", ["-C", spec, ...a], { encoding: "utf8" }).trim();
try {
  git("diff", "--quiet", PINNED, "--", "validator", "schema", "tools/lib", "examples", "LICENSE");
} catch {
  console.error(`the checkout's validator, schema, reference tools or examples differ from ${PINNED}`);
  process.exit(1);
}
const checkout = git("rev-parse", "--short", "HEAD");

// ------------------------------------------------------------------ examples

// Recorded: every example of kind project, every example that fails before its kind
// is known, and one manifest per other kind plus one package of another kind
// (PRF-001). Copied: all of those manifests, and these packages.
const copiedPackages = new Set([
  "packages/project-cut.scenepkg", // the accepted example
  "packages/zip64-data-descriptor.scenepkg", // streaming ZIP64 placeholders: the two readers' dialects differ
  "packages/shotlist.scenepkg", // another kind
  "packages/zip-deflate-and-directories.scenepkg", // deflated media and directory entries
  "packages/bad-descriptor-mismatch.scenepkg", // an archive the directory stage rejects
]);
const expected = JSON.parse(readFileSync(join(spec, "examples/expected.json"), "utf8"));
const otherKinds = new Set(["manifests/valid/shotlist.json", "manifests/valid/takes.json", "manifests/valid/recording.json", "packages/shotlist.scenepkg"]);
const verdictOf = (rel, bytes) => {
  const run = rel.endsWith(".json") ? validateManifestBytes : validatePackageBytes;
  const { report, manifest } = run(bytes, { profile: PROFILE });
  return { kind: manifest?.kind ?? null, valid: report.valid, accepted: report.accepted, errors: report.codes("error"), warnings: report.codes("warning") };
};
const examples = [];
for (const rel of Object.keys(expected)) {
  const bytes = readFileSync(join(spec, "examples", rel));
  const verdict = verdictOf(rel, bytes);
  if (verdict.kind !== null && verdict.kind !== "project" && !otherKinds.has(rel)) continue;
  const copied = rel.endsWith(".json") || copiedPackages.has(rel);
  if (copied) {
    const copy = join(here, "examples", rel);
    if (args.includes("--copy")) {
      mkdirSync(dirname(copy), { recursive: true });
      copyFileSync(join(spec, "examples", rel), copy);
    }
    assert.ok(readFileSync(copy).equals(bytes), `${rel}: the copy differs from the checkout; run with --copy`);
  }
  examples.push({ file: rel, ...verdict, sha256: createHash("sha256").update(bytes).digest("hex"), copied });
}
// No copy stays behind that is not recorded as one.
for (const dir of ["packages", "manifests/valid", "manifests/invalid"]) {
  for (const name of readdirSync(join(here, "examples", dir))) {
    assert.ok(examples.some((e) => e.copied && e.file === `${dir}/${name}`), `examples/${dir}/${name} is no recorded copy`);
  }
}
for (const rel of ["examples/expected.json", "examples/contract/a1-import.json", "LICENSE"]) {
  if (args.includes("--copy")) {
    mkdirSync(dirname(join(here, rel)), { recursive: true });
    copyFileSync(join(spec, rel), join(here, rel));
  }
  assert.ok(readFileSync(join(here, rel)).equals(readFileSync(join(spec, rel))), `${rel}: the copy differs from the checkout`);
}

// -------------------------------------------------------------------- corpus

const baseText = readFileSync(join(here, "examples/manifests/valid/project-cut.json"), "utf8");
const FL = 705600000; // flicks per second
const FRAME = FL / 30; // the example's canvas runs at 30 fps
const SAMPLE = FL / 48000;
const DAY = 86400 * FL;
const MAX = 9007199254740991;
const HASH = "0".repeat(64);

const cases = [];
/**
 * mutate(m) changes the parsed example in place. It may return a function that
 * edits the serialized text, for what an object cannot express (number spelling,
 * duplicate names). options.outside: the result leaves the profile's subset
 * (overlays, stills, sequences, keyframes, playback, transcripts, a finished render).
 */
function add(name, about, mutate, options = {}) {
  assert.ok(!cases.some((c) => c.name === name), `duplicate case ${name}`);
  const m = JSON.parse(baseText);
  const edit = mutate(m);
  let text = JSON.stringify(m);
  if (typeof edit === "function") text = edit(text);
  cases.push({ name, about, outside: options.outside === true, divergence: options.divergence, text });
}
/** Replaces the one occurrence of `find` in the serialized manifest. */
const swap = (find, replace) => (text) => {
  assert.equal(text.split(find).length, 2, `"${find}" must occur exactly once`);
  return text.replace(find, () => replace);
};
const tl = (m) => m.timeline;
const base = (m) => m.timeline.tracks[0];
const items = (m) => base(m).items;
const audio = (m, i) => m.timeline.tracks[1 + i]; // narration, music, sounds
const cap = (m) => m.timeline.captionTracks[0];
const medium = (m, id) => m.media.find((x) => x.id === id);
const rights = () => ({ redistributable: true, license: "CC0-1.0", source: "generated" });
const unknown = () => ({ status: "unknown", reasons: [] });
const addFile = (m, path) => m.files.push({ path, bytes: 1, sha256: HASH });
const addImage = (m, id = "img_1") => {
  addFile(m, `media/${id}.png`);
  m.media.push({ id, kind: "image", path: `media/${id}.png`, width: 160, height: 90, hasAlpha: false, provenance: unknown(), rights: rights() });
};
const addFont = (m) => {
  addFile(m, "fonts/font.ttf");
  addFile(m, "licenses/font.txt");
  m.media.push({ id: "fnt_1", kind: "font", path: "fonts/font.ttf", family: "Example Sans", licensePath: "licenses/font.txt", provenance: unknown(), rights: rights() });
};
const addVideo = (m, id, more = {}) => {
  addFile(m, `media/${id}.mp4`);
  m.media.push({ id, kind: "video", path: `media/${id}.mp4`, width: 160, height: 90, duration: 2 * FL, frameRate: { num: 30, den: 1 }, audioStreams: [], provenance: unknown(), rights: rights(), ...more });
};

add("unchanged", "the example as it is, serialized without whitespace", () => {});

// Frame and sample grids (SEM-008).
add("grid-video-start", "a picture item starts one flick after a frame boundary", (m) => { items(m)[0].duration += 1; items(m)[1].start += 1; items(m)[1].duration -= 1; });
add("grid-video-end", "the last picture item ends one flick before a frame boundary", (m) => { items(m)[2].duration -= 1; });
add("grid-audio-start", "a sound item starts one flick after a sample boundary", (m) => { audio(m, 0).items[1].start += 1; audio(m, 0).items[1].duration -= 1; });
add("grid-audio-end", "a sound item ends seven flicks after a sample boundary", (m) => { audio(m, 2).items[0].duration -= SAMPLE - 7; });
add("grid-audio-one-sample", "a sound item starts one sample late: on the sample grid, off the frame grid", (m) => { audio(m, 2).items[0].start += SAMPLE; audio(m, 2).items[0].duration -= SAMPLE; });
add("grid-canvas-25", "canvas and clips at 25 fps: the items stay on the grid, the transition lengths leave it", (m) => { m.canvas.frameRate = { num: 25, den: 1 }; for (const x of m.media) if (x.kind === "video") x.frameRate = { num: 25, den: 1 }; });
add("grid-canvas-ntsc", "canvas and clips at 30000/1001: nothing is on the frame grid any more", (m) => { m.canvas.frameRate = { num: 30000, den: 1001 }; for (const x of m.media) if (x.kind === "video") x.frameRate = { num: 30000, den: 1001 }; });
add("canvas-rate-unlisted", "48 fps is no canvas rate", (m) => { m.canvas.frameRate = { num: 48, den: 1 }; });
add("canvas-rate-unreduced", "60/2 is 30 fps, but not as the schema lists it", (m) => { m.canvas.frameRate = { num: 60, den: 2 }; });

// Order and overlap of items (SEM-006) and of cues (SEM-016).
add("items-overlap", "the second picture item starts one frame before the first one ends", (m) => { items(m)[1].start -= FRAME; });
add("items-unsorted", "the second and third picture items change places in the list", (m) => { const it = items(m); [it[1], it[2]] = [it[2], it[1]]; });
add("items-same-start", "two sound items of one track start together", (m) => { audio(m, 0).items[1].start = 0; });
add("items-gap", "one frame of black between the second and third picture item, the fade removed", (m) => { items(m)[1].duration -= FRAME; base(m).transitions.pop(); });
add("items-gap-with-transition", "one frame of black between two items a fade still joins", (m) => { items(m)[1].duration -= FRAME; });
add("item-beyond-timeline", "the last picture item ends one frame after the timeline", (m) => { items(m)[2].duration += FRAME; medium(m, "vid_scene_3").duration += FRAME; });
add("sound-beyond-timeline", "the music ends one sample after the timeline", (m) => { audio(m, 1).items[0].duration += SAMPLE; medium(m, "aud_music").duration += SAMPLE; });
add("cues-overlap", "the second cue starts before the first one ends", (m) => { cap(m).cues[1].start = cap(m).cues[0].end - 1; cap(m).cues[1].words[0].start = cap(m).cues[1].start; });
add("cues-touch", "the second cue starts exactly where the first one ends", (m) => { cap(m).cues[0].end = cap(m).cues[1].start; });
add("cues-unsorted", "the first two cues change places in the list", (m) => { const c = cap(m).cues; [c[0], c[1]] = [c[1], c[0]]; });
add("cue-ends-at-start", "a cue of zero length", (m) => { delete cap(m).cues[2].words; cap(m).cues[2].end = cap(m).cues[2].start; });
add("cue-beyond-timeline", "the last cue ends one flick after the timeline", (m) => { delete cap(m).cues[2].words; cap(m).cues[2].end = tl(m).duration + 1; });
add("cue-at-timeline-end", "the last cue ends exactly with the timeline", (m) => { cap(m).cues[2].end = tl(m).duration; });

// Words: UTF-8 byte ranges on code point boundaries (SEM-016). The second cue is
// "Größe prüfen.": G r ö(2-3) ß(4-5) e, space, p r ü(10-11) f e n .
const word = (m, i) => cap(m).cues[1].words[i];
add("word-ends-in-code-point", "a range ends between the two bytes of ö", (m) => { word(m, 0).bytes = [0, 3]; delete word(m, 0).text; });
add("word-starts-in-code-point", "a range starts between the two bytes of ö", (m) => { word(m, 0).bytes = [3, 7]; delete word(m, 0).text; });
add("word-ends-in-code-point-with-text", "the same, with the text a lossy decoder would give", (m) => { word(m, 0).bytes = [0, 3]; word(m, 0).text = "Gr�"; });
add("word-on-code-points", "a shorter range that keeps to the boundaries", (m) => { word(m, 0).bytes = [0, 4]; word(m, 0).text = "Grö"; });
add("word-beyond-text", "a range ends after the last byte of the cue text", (m) => { word(m, 1).bytes = [8, 17]; delete word(m, 1).text; });
add("word-to-text-end", "a range ends with the last byte of the cue text", (m) => { word(m, 1).bytes = [8, 16]; });
add("word-far-beyond-text", "a range the schema still allows, far outside the text", (m) => { word(m, 1).bytes = [65535, 65536]; delete word(m, 1).text; });
add("word-ranges-descend", "the two ranges of a cue change places", (m) => { const w = cap(m).cues[1].words; [w[0], w[1]] = [w[1], w[0]]; });
add("word-ranges-overlap", "the second range starts inside the first", (m) => { word(m, 1).bytes = [6, 16]; delete word(m, 1).text; });
add("word-ranges-touch", "the second range starts where the first ends", (m) => { word(m, 1).bytes = [7, 16]; word(m, 1).text = " prüfen."; });
add("word-range-empty", "from equals to", (m) => { word(m, 0).bytes = [5, 5]; delete word(m, 0).text; });
add("word-range-reversed", "from is greater than to", (m) => { word(m, 0).bytes = [7, 1]; delete word(m, 0).text; });
add("word-text-differs", "the text of a unit is not the addressed bytes", (m) => { word(m, 0).text = "Grösse"; });
add("word-four-byte", "a unit that is one four-byte code point", (m) => { const c = cap(m).cues[2]; c.text = "A\u{1F600}B"; c.words = [{ bytes: [1, 5], text: "\u{1F600}", start: c.start, end: c.end }]; });
add("word-inside-four-byte", "a range that splits a four-byte code point", (m) => { const c = cap(m).cues[2]; c.text = "A\u{1F600}B"; c.words = [{ bytes: [1, 3], start: c.start, end: c.end }]; });
add("word-interval-outside-cue", "a word ends one flick after its cue", (m) => { word(m, 1).end += 1; });
add("word-interval-empty", "a timed word of zero length", (m) => { word(m, 0).end = word(m, 0).start; });
add("word-point", "a point instead of an interval: the cue has one timed unit left", (m) => { const w = word(m, 0); w.at = w.start; delete w.start; delete w.end; });
add("word-points-only", "only points: the emphasis has nothing to follow in that cue", (m) => { for (const w of cap(m).cues[1].words) { w.at = w.start; delete w.start; delete w.end; } });
add("word-point-at-cue-end", "a point at the end of the half-open cue", (m) => { const w = word(m, 1); w.at = cap(m).cues[1].end; delete w.start; delete w.end; });
add("word-untimed", "units without any timing", (m) => { for (const w of cap(m).cues[0].words) { delete w.start; delete w.end; } });
add("word-start-without-end", "an interval with one end", (m) => { delete word(m, 0).end; });
add("word-point-and-interval", "a point and an interval on one unit", (m) => { word(m, 0).at = word(m, 0).start; });
add("word-range-three", "a byte range of three numbers", (m) => { word(m, 0).bytes = [0, 7, 9]; });
add("word-range-one", "a byte range of one number", (m) => { word(m, 0).bytes = [3]; });
add("word-list-empty", "an empty words list", (m) => { cap(m).cues[0].words = []; });
add("words-absent", "no cue carries words", (m) => { for (const c of cap(m).cues) delete c.words; });

// Ids: required, well formed, unique per namespace (SCH-001, SEM-001), resolvable (SEM-004).
add("id-item-missing", "a picture item without id", (m) => { delete items(m)[2].id; });
add("id-item-malformed", "an id with a space", (m) => { items(m)[2].id = "s 3"; });
add("id-items-twice-one-track", "two picture items share an id; the transitions name it", (m) => { items(m)[2].id = "s2"; });
add("id-items-twice-two-tracks", "a sound item takes the id of a picture item", (m) => { audio(m, 2).items[0].id = "s1"; });
add("id-media-twice", "a sound medium takes the id of a clip; the later medium answers every reference", (m) => { medium(m, "aud_fx").id = "vid_scene_1"; audio(m, 2).items[0].mediaId = "vid_scene_1"; });
add("id-tracks-twice", "two tracks share an id", (m) => { audio(m, 1).id = "trk_narration"; });
add("id-transitions-twice", "two transitions share an id", (m) => { base(m).transitions[1].id = "tr_1"; });
add("id-chapters-twice", "two chapters share an id", (m) => { tl(m).chapters[1].id = "chp_1"; });
add("id-scenes-twice", "two scenes share an id", (m) => { tl(m).scenes[1].id = "scn_1"; });
add("id-shots-twice", "two shots share an id", (m) => { tl(m).shots[1].id = "sht_1"; });
add("id-cues-twice", "two cues share an id", (m) => { cap(m).cues[0].id = "cue_1"; cap(m).cues[1].id = "cue_1"; });
add("id-words-twice", "two words of different cues share an id", (m) => { cap(m).cues[0].words[0].id = "w_1"; cap(m).cues[2].words[0].id = "w_1"; });
add("id-shared-across-namespaces", "a track, an item, a cue and a chapter share one id", (m) => { audio(m, 1).id = "x"; audio(m, 1).items[0].id = "x"; cap(m).cues[0].id = "x"; tl(m).chapters[0].id = "x"; });
add("ref-media-unknown", "a picture item names a medium the package does not have", (m) => { items(m)[0].mediaId = "vid_missing"; });
add("ref-sound-media-unknown", "a sound item names a medium the package does not have", (m) => { audio(m, 1).items[0].mediaId = "aud_missing"; });
add("ref-transition-item-unknown", "a transition names an item the track does not have", (m) => { base(m).transitions[0].toItem = "s9"; });
add("ref-transition-item-other-track", "a transition names an item of a sound track", (m) => { base(m).transitions[0].toItem = "n2"; });
add("ref-scene-unknown-on-item", "an item names a scene the timeline does not list", (m) => { items(m)[0].sceneId = "scn_9"; });
add("ref-scene-unknown-on-shot", "a shot names a scene the timeline does not list", (m) => { tl(m).shots[0].sceneId = "scn_9"; });
add("ref-scene-without-scenes", "items and shots name scenes, and the timeline lists none", (m) => { delete tl(m).scenes; });

// Kinds of media (SEM-005) and what the profile makes of them.
add("kind-sound-as-picture", "a picture item on an audio medium", (m) => { items(m)[0].mediaId = "aud_n1"; });
add("kind-picture-as-sound", "a sound item on a clip that has no audio stream", (m) => { audio(m, 2).items[0].mediaId = "vid_scene_3"; });
add("kind-clip-with-sound", "a sound item on the audio stream of a clip", (m) => { medium(m, "vid_scene_3").audioStreams = [{ sampleRate: 48000, channels: 2 }]; audio(m, 2).items[0].mediaId = "vid_scene_3"; audio(m, 2).items[0].audioStream = 0; });
add("kind-clip-stream-absent", "a sound item on a stream the clip does not have", (m) => { medium(m, "vid_scene_3").audioStreams = [{ sampleRate: 48000, channels: 2 }]; audio(m, 2).items[0].mediaId = "vid_scene_3"; audio(m, 2).items[0].audioStream = 1; });
add("kind-unknown", "a medium of a kind version 1 does not have", (m) => { medium(m, "aud_fx").kind = "movie"; });
add("kind-still-unused", "a still nothing refers to", (m) => { addImage(m); }, { outside: true });
add("kind-still-as-picture", "a still on the base track", (m) => { addImage(m); items(m)[2].mediaId = "img_1"; }, { outside: true });
add("kind-font-unused", "a font nothing refers to", (m) => { addFont(m); });
add("kind-font-optional", "a caption font, declared optional", (m) => { addFont(m); cap(m).style.fontMediaId = "fnt_1"; m.optionalFeatures.push("captionStyles.font"); });
add("kind-font-required", "a caption font, declared required", (m) => { addFont(m); cap(m).style.fontMediaId = "fnt_1"; m.requiredFeatures.push("captionStyles.font"); });
add("kind-font-is-a-clip", "the caption font names a clip", (m) => { cap(m).style.fontMediaId = "vid_scene_1"; m.optionalFeatures.push("captionStyles.font"); });
add("clip-other-size", "a clip twice the canvas's size", (m) => { medium(m, "vid_scene_2").width = 320; medium(m, "vid_scene_2").height = 180; });
add("clip-other-rate", "a clip at 25 fps on a 30 fps canvas", (m) => { medium(m, "vid_scene_2").frameRate = { num: 25, den: 1 }; });
add("clip-unused-other-size", "a further clip of another size that nothing shows", (m) => { addVideo(m, "vid_spare", { width: 320, height: 180 }); });
add("clip-rate-unreduced", "a clip at 60/2 fps", (m) => { medium(m, "vid_scene_2").frameRate = { num: 60, den: 2 }; });
add("clip-rate-above-120", "a clip at 121 fps", (m) => { medium(m, "vid_scene_2").frameRate = { num: 121, den: 1 }; });
add("clip-megapixels", "a spare clip of 8192 by 8192 pixels", (m) => { addVideo(m, "vid_spare", { width: 8192, height: 8192 }); });

// Features: declared exactly (SEM-022), then the reader's decision (RDR-001 to 003).
add("feature-undeclared", "the crossfade is used and transitions.dissolve is not declared", (m) => { m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("feature-emphasis-undeclared", "word emphasis is used and not declared", (m) => { m.optionalFeatures = ["transitions.dissolve", "loudness"]; });
add("feature-unused", "captionStyles.background is declared optional and nothing uses it", (m) => { m.optionalFeatures.push("captionStyles.background"); });
add("feature-unused-without-fallback", "overlays is declared optional and nothing uses it", (m) => { m.optionalFeatures.push("overlays"); });
add("feature-required", "the crossfade's feature is required (A1-R2)", (m) => { m.requiredFeatures = ["transitions.dissolve"]; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("feature-required-unused", "a required feature nothing uses", (m) => { m.requiredFeatures = ["playback.hold"]; });
add("feature-required-unknown", "a required feature version 1.0 does not know", (m) => { m.requiredFeatures = ["vendor.sparkle"]; });
add("feature-optional-unknown", "an optional feature version 1.0 does not know", (m) => { m.optionalFeatures.push("vendor.sparkle"); });
add("feature-both-lists", "one feature in both lists", (m) => { m.requiredFeatures = ["transitions.dissolve"]; });
add("feature-twice", "one feature twice in a list", (m) => { m.optionalFeatures.push("transitions.dissolve"); });
add("feature-malformed", "a feature id with a hyphen", (m) => { m.optionalFeatures.push("vendor-sparkle"); });
const withoutLoudness = (m) => { m.optionalFeatures = m.optionalFeatures.filter((f) => f !== "loudness"); };
add("feature-loudness-other-target", "the optional loudness target of the example with other numbers", (m) => { tl(m).loudness = { integratedLufs: -23, truePeakDbtp: -1, loudnessRange: 7.5 }; });
add("feature-loudness-required", "the loudness target, its feature required", (m) => { withoutLoudness(m); m.requiredFeatures = ["loudness"]; });
add("feature-loudness-undeclared", "the loudness target without its feature", (m) => { withoutLoudness(m); });
add("feature-loudness-unused", "the feature declared optional and no loudness target", (m) => { delete tl(m).loudness; });
add("feature-loudness-absent", "no loudness target and no feature", (m) => { delete tl(m).loudness; withoutLoudness(m); });
add("feature-named-like-object-member", "an unknown optional feature named constructor", (m) => { m.optionalFeatures.push("constructor"); });
add("feature-background", "a caption background and a shadow, declared optional", (m) => { cap(m).style.background = { type: "bar", color: "#101010", opacity: 0.6, padding: 0.01, cornerRadius: 0 }; cap(m).style.shadowOpacity = 0.4; m.optionalFeatures.push("captionStyles.background"); });
add("feature-background-none", "a background of type none needs no feature", (m) => { cap(m).style.background = { type: "none" }; });
add("feature-background-unknown", "an unknown background type without an unknown feature", (m) => { cap(m).style.background = { type: "glow", radius: 3 }; });
add("feature-background-unknown-declared", "an unknown background type beside an unknown optional feature", (m) => { cap(m).style.background = { type: "glow", radius: 3 }; m.optionalFeatures.push("vendor.glow"); });
add("feature-emphasis-none", "emphasis none with a highlight colour still uses the feature", (m) => { cap(m).style.wordEmphasis = "none"; });
add("feature-emphasis-unknown", "an unknown emphasis without an unknown feature", (m) => { cap(m).style.wordEmphasis = "wobble"; });
add("feature-emphasis-unknown-declared", "an unknown emphasis beside an unknown optional feature", (m) => { cap(m).style.wordEmphasis = "wobble"; m.optionalFeatures.push("vendor.wobble"); });
add("feature-languages", "sound tracks of two languages, multiLanguage optional", (m) => { audio(m, 1).language = "en-US"; m.optionalFeatures.push("multiLanguage"); });
add("feature-caption-tracks", "two caption tracks, multiLanguage optional", (m) => { const second = structuredClone(cap(m)); second.id = "cap_en"; second.language = "en-US"; tl(m).captionTracks.push(second); m.optionalFeatures.push("multiLanguage"); });
add("feature-caption-tracks-one-language", "two caption tracks of one language", (m) => { const second = structuredClone(cap(m)); second.id = "cap_2"; tl(m).captionTracks.push(second); m.optionalFeatures.push("multiLanguage"); });

// Transitions (SEM-014), their types and features (SEM-024, Appendix B).
const tr = (m, i) => base(m).transitions[i];
add("transition-unknown-type", "a type version 1.0 does not know, no unknown feature declared", (m) => { tr(m, 0).type = "zoom"; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("transition-unknown-type-declared", "the same type beside an unknown optional feature", (m) => { tr(m, 0).type = "zoom"; m.optionalFeatures = ["captionStyles.wordEmphasis", "vendor.zoom", "loudness"]; });
add("transition-unknown-type-required", "the same type beside an unknown required feature", (m) => { tr(m, 0).type = "zoom"; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; m.requiredFeatures = ["vendor.zoom"]; });
add("transition-unknown-type-own-members", "an unknown type with members of its own and none of a crossfade", (m) => { base(m).transitions[0] = { id: "tr_1", type: "zoom", fromItem: "s1", toItem: "s2", factor: 2.5, centre: { x: 0.5, y: 0.5 } }; m.optionalFeatures = ["captionStyles.wordEmphasis", "vendor.zoom", "loudness"]; });
add("transition-unknown-type-not-adjacent", "an unknown type between items that do not meet", (m) => { tr(m, 0).type = "zoom"; tr(m, 0).toItem = "s3"; m.optionalFeatures = ["captionStyles.wordEmphasis", "vendor.zoom", "loudness"]; });
add("transition-type-malformed", "a type that starts with a capital", (m) => { tr(m, 0).type = "Crossfade"; });
add("transition-member-of-other-type", "a crossfade with a direction", (m) => { tr(m, 0).direction = "left"; });
add("transition-mode-missing", "a crossfade without mode", (m) => { delete tr(m, 0).mode; });
add("transition-still-frame", "the crossfade in stillFrame mode", (m) => { tr(m, 0).mode = "stillFrame"; });
add("transition-slide", "a slide, transitions.motion optional", (m) => { tr(m, 0).type = "slide"; tr(m, 0).direction = "left"; m.optionalFeatures = ["captionStyles.wordEmphasis", "transitions.motion", "loudness"]; });
add("transition-slide-and-dissolve-declared", "a slide; dissolve is still declared and now unused", (m) => { tr(m, 0).type = "slide"; tr(m, 0).direction = "left"; m.optionalFeatures.push("transitions.motion"); });
add("transition-clock-wipe", "a clockWipe, its feature optional", (m) => { tr(m, 0).type = "clockWipe"; tr(m, 0).direction = "clockwise"; m.optionalFeatures = ["captionStyles.wordEmphasis", "transitions.clockWipe", "loudness"]; });
add("transition-iris-direction", "an iris with a slide's direction", (m) => { tr(m, 0).type = "iris"; tr(m, 0).direction = "left"; m.optionalFeatures = ["captionStyles.wordEmphasis", "transitions.motion", "loudness"]; });
add("transition-two-crossfades", "a crossfade at both cuts", (m) => { base(m).transitions[1] = { id: "tr_2", type: "crossfade", fromItem: "s2", toItem: "s3", duration: 10 * FRAME, mode: "stillFrame" }; });
add("transition-preroll-without-source", "pre-roll longer than the source before sourceIn", (m) => { items(m)[1].sourceIn = FRAME; });
add("transition-preroll-exact", "pre-roll exactly as long as the source before sourceIn", (m) => { tr(m, 0).duration = items(m)[1].sourceIn; });
add("transition-off-grid", "a crossfade one flick longer than whole frames", (m) => { tr(m, 0).duration += 1; });
add("transition-longer-than-item", "a crossfade longer than the item it leaves", (m) => { tr(m, 0).duration = items(m)[0].duration + FRAME; items(m)[1].sourceIn = FL; });
add("transition-not-adjacent", "a fade from the first to the third item", (m) => { tr(m, 1).fromItem = "s1"; base(m).transitions.shift(); });
add("transition-backwards", "a fade from the third item back to the second", (m) => { tr(m, 1).fromItem = "s3"; tr(m, 1).toItem = "s2"; });
add("transition-two-outgoing", "two transitions leave one item", (m) => { base(m).transitions.push({ id: "tr_3", type: "fadeThroughBlack", fromItem: "s1", toItem: "s2", outDuration: FRAME, inDuration: FRAME }); });
add("transition-on-sound-item", "a transition between two sound items", (m) => { tr(m, 1).fromItem = "n1"; tr(m, 1).toItem = "n2"; });
add("transitions-meet-in-item", "a fade into an item and a fade out of it that together fill it", (m) => { base(m).transitions = [{ id: "tr_1", type: "fadeThroughBlack", fromItem: "s1", toItem: "s2", outDuration: FL, inDuration: FL }, { id: "tr_2", type: "fadeThroughBlack", fromItem: "s2", toItem: "s3", outDuration: FL, inDuration: FL }]; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("transitions-overlap-in-item", "the same two fades, one frame too long each", (m) => { base(m).transitions = [{ id: "tr_1", type: "fadeThroughBlack", fromItem: "s1", toItem: "s2", outDuration: FL + FRAME, inDuration: FL + FRAME }, { id: "tr_2", type: "fadeThroughBlack", fromItem: "s2", toItem: "s3", outDuration: FL + FRAME, inDuration: FL + FRAME }]; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("fade-unequal", "fade halves of 10 and 5 frames (A1-R3)", (m) => { tr(m, 1).inDuration = 5 * FRAME; });
add("fade-out-longer-than-item", "a fade out longer than the item it leaves", (m) => { tr(m, 1).outDuration = items(m)[1].duration + FRAME; tr(m, 1).inDuration = tr(m, 1).outDuration; });
add("fade-in-longer-than-item", "a fade in longer than the item it enters", (m) => { tr(m, 1).inDuration = items(m)[2].duration + FRAME; });
add("fade-whole-items", "fade halves as long as the items", (m) => { base(m).transitions = [{ id: "tr_2", type: "fadeThroughBlack", fromItem: "s2", toItem: "s3", outDuration: 2 * FL, inDuration: 2 * FL }]; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("fade-off-grid", "fade halves one flick longer than whole frames", (m) => { tr(m, 1).outDuration += 1; tr(m, 1).inDuration += 1; });
add("fade-member-of-other-type", "a fade with a crossfade's duration", (m) => { tr(m, 1).duration = FRAME; });
// Doubled, the fades through black of a clip fit into the clip (0.4.10). A crossfade
// falls back to a cut and takes nothing from a clip.
add("fade-fits-exactly", "fade halves of 30 frames: doubled, the whole two seconds of the item they enter", (m) => { tr(m, 1).outDuration = 30 * FRAME; tr(m, 1).inDuration = 30 * FRAME; });
add("fade-one-frame-over", "fade halves of 31 frames: doubled, one frame more than the items hold", (m) => { tr(m, 1).outDuration = 31 * FRAME; tr(m, 1).inDuration = 31 * FRAME; });
const fadesAround = (m, a, b) => { base(m).transitions = [{ id: "tr_1", type: "fadeThroughBlack", fromItem: "s1", toItem: "s2", outDuration: a * FRAME, inDuration: a * FRAME }, { id: "tr_2", type: "fadeThroughBlack", fromItem: "s2", toItem: "s3", outDuration: b * FRAME, inDuration: b * FRAME }]; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; };
add("fades-both-sides-fit", "fades of 15 frames into and out of the middle item: doubled and together, its 60 frames", (m) => fadesAround(m, 15, 15));
add("fades-both-sides-over", "fades of 16 and 15 frames around the middle item: doubled and together, 62 frames", (m) => fadesAround(m, 16, 15));
add("fade-unequal-and-over", "unequal halves are refused for being unequal and counted for no clip", (m) => { tr(m, 1).outDuration = 40 * FRAME; tr(m, 1).inDuration = 35 * FRAME; });
add("transitions-absent", "hard cuts only", (m) => { delete base(m).transitions; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });

// Sound items (SEM-015, SEM-009) and gains.
const fx = (m) => audio(m, 2).items[0];
add("sound-fades", "fades that together fill the item", (m) => { fx(m).fadeIn = FL / 4; fx(m).fadeOut = FL / 4; });
add("sound-fades-too-long", "fades one flick longer than the item together", (m) => { fx(m).fadeIn = FL / 4 + 1; fx(m).fadeOut = FL / 4; });
add("sound-fade-longer-than-item", "one fade longer than the item", (m) => { fx(m).fadeOut = fx(m).duration + 1; });
add("sound-fade-zero", "a fade of zero length", (m) => { fx(m).fadeIn = 0; });
add("sound-gain-silence", "an item at -96 dB: exact silence", (m) => { fx(m).gainDb = -96; });
add("sound-gain-below-silence", "an item at -1000 dB", (m) => { fx(m).gainDb = -1000; });
add("sound-gain-almost-silence", "an item at -95.99 dB", (m) => { fx(m).gainDb = -95.99; });
add("sound-gain-loudest", "an item at +48 dB", (m) => { fx(m).gainDb = 48; });
add("sound-gain-too-loud", "an item at +48.5 dB", (m) => { fx(m).gainDb = 48.5; });
add("sound-gains-fractional", "gains of -3.5, 0.1 and 12.25 dB on a track and two items", (m) => { audio(m, 0).gainDb = -3.5; audio(m, 0).items[0].gainDb = 0.1; audio(m, 0).items[1].gainDb = 12.25; });
add("sound-gain-last-digit", "a gain whose linear value differs in its last bit between runtimes; the import keeps decibels", (m) => { fx(m).gainDb = -91.33; });
add("sound-gain-keyframes", "a keyframed gain, audioMix required", (m) => { fx(m).gainDb = [{ t: 0, value: -6, easing: "linear" }, { t: FL / 4, value: 0 }]; m.requiredFeatures = ["audioMix"]; }, { outside: true });
add("sound-gain-keyframes-undeclared", "a keyframed gain without its feature", (m) => { fx(m).gainDb = [{ t: 0, value: -6, easing: "linear" }, { t: FL / 4, value: 0 }]; }, { outside: true });
add("sound-muted", "a muted track, a muted item, a track gain", (m) => { audio(m, 0).muted = true; audio(m, 1).gainDb = -12; fx(m).muted = true; });
add("sound-track-silent", "the narration track at -96 dB", (m) => { audio(m, 0).gainDb = -96; });
add("sound-source-exceeded", "a sound item one sample longer than what is left of its source", (m) => { fx(m).sourceIn = SAMPLE; });
add("sound-source-in-at-end", "sourceIn at the end of the source", (m) => { fx(m).sourceIn = medium(m, "aud_fx").duration; });
add("sound-source-in", "a later start inside a longer source", (m) => { medium(m, "aud_fx").duration += FL; fx(m).sourceIn = FL; });
add("sound-stream-zero", "audioStream 0 on an audio medium", (m) => { fx(m).audioStream = 0; });
add("sound-stream-one", "audioStream 1 on an audio medium", (m) => { fx(m).audioStream = 1; });
add("sound-role-of-picture", "a sound track with role base", (m) => { audio(m, 1).role = "base"; });
add("sound-track-of-picture-member", "a sound track with hidden", (m) => { audio(m, 1).hidden = true; });
add("sound-tracks-absent", "no sound track at all", (m) => { tl(m).tracks.length = 1; m.media = m.media.filter((x) => x.kind === "video"); m.files = m.files.filter((f) => f.path.endsWith(".mp4")); });

// Source ranges of picture items (SEM-009) and what the profile refuses on them.
add("picture-source-exceeded", "a picture item starts one frame into a source that is exactly as long", (m) => { items(m)[0].sourceIn = FRAME; });
add("picture-source-in-at-end", "sourceIn at the end of the source", (m) => { items(m)[2].sourceIn = medium(m, "vid_scene_3").duration; });
add("picture-opacity", "a constant opacity on a picture item (A1-R3)", (m) => { items(m)[0].opacity = 0.5; });
add("picture-opacity-one", "an opacity of 1 is still an opacity", (m) => { items(m)[0].opacity = 1; });
add("picture-source-rect", "a source rectangle of the whole picture (A1-R3)", (m) => { items(m)[0].sourceRect = { x: 0, y: 0, w: 160, h: 90 }; });
add("picture-source-rect-outside", "a source rectangle wider than the picture", (m) => { items(m)[0].sourceRect = { x: 0, y: 0, w: 161, h: 90 }; });
add("picture-source-rect-epsilon", "a source rectangle wider than the picture by less than the slack", (m) => { items(m)[0].sourceRect = { x: 0, y: 0, w: 160.0000005, h: 90 }; });
add("picture-playback-empty", "an empty playback object", (m) => { items(m)[0].playback = {}; });
add("picture-fit", "fit contain on a clip of the canvas's size", (m) => { items(m)[0].fit = "contain"; });
add("picture-hint", "the informative hint and shotId", (m) => { items(m)[0].hint = "opening"; items(m)[0].shotId = "sht_1"; });
add("picture-hidden", "the base track is hidden: imported hidden, and its synthetic clip owes no marking", (m) => { base(m).hidden = true; });
add("picture-hidden-false", "the base track says it is not hidden", (m) => { base(m).hidden = false; });
add("picture-hidden-sound-muted", "a hidden picture and a muted narration: nothing synthetic is evaluated", (m) => { base(m).hidden = true; audio(m, 0).muted = true; });
add("picture-empty", "a base track without items", (m) => { base(m).items = []; delete base(m).transitions; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("picture-opacity-keyframes", "a keyframed opacity", (m) => { items(m)[0].opacity = [{ t: 0, value: 0, easing: "linear" }, { t: FL, value: 1 }]; }, { outside: true });
add("picture-opacity-keyframes-unsorted", "opacity keyframes that go back in time", (m) => { items(m)[0].opacity = [{ t: FL, value: 0, easing: "linear" }, { t: 0, value: 1 }]; }, { outside: true });
add("picture-opacity-keyframe-late", "an opacity keyframe after the item", (m) => { items(m)[0].opacity = [{ t: 0, value: 0, easing: "hold" }, { t: 2 * FL + 1, value: 1 }]; }, { outside: true });
add("picture-opacity-keyframe-easing", "an opacity keyframe that is not the last and has no easing", (m) => { items(m)[0].opacity = [{ t: 0, value: 0 }, { t: FL, value: 1 }]; }, { outside: true });
add("picture-speed", "half speed, playback.speed required", (m) => { items(m)[0].playback = { speed: { num: 1, den: 2 } }; m.requiredFeatures = ["playback.speed"]; }, { outside: true });
add("picture-speed-micro", "half speed, playback.speedMicro required", (m) => { items(m)[0].playback = { speed: { num: 1, den: 2 } }; m.requiredFeatures = ["playback.speedMicro"]; }, { outside: true });
add("picture-speed-general-as-micro", "a speed of 1/3 declared as playback.speedMicro", (m) => { items(m)[0].playback = { speed: { num: 1, den: 3 } }; m.requiredFeatures = ["playback.speedMicro"]; }, { outside: true });
add("picture-speed-unreduced", "a speed of 2/4", (m) => { items(m)[0].playback = { speed: { num: 2, den: 4 } }; m.requiredFeatures = ["playback.speed"]; }, { outside: true });
add("picture-speed-one", "a speed of 1/1 needs no feature", (m) => { items(m)[0].playback = { speed: { num: 1, den: 1 } }; }, { outside: true });
add("picture-speed-too-fast", "double speed runs out of source", (m) => { items(m)[0].playback = { speed: { num: 2, den: 1 } }; m.requiredFeatures = ["playback.speed"]; }, { outside: true });
add("picture-hold", "double speed, the last frame held", (m) => { items(m)[0].playback = { speed: { num: 2, den: 1 }, holdLastFrame: true }; m.requiredFeatures = ["playback.speed", "playback.hold"]; }, { outside: true });
add("picture-reverse-preroll", "the item after the crossfade plays in reverse", (m) => { items(m)[1].playback = { reverse: true }; m.requiredFeatures = ["playback.reverse"]; }, { outside: true });
add("picture-rect", "a rectangle on a base item, overlays required", (m) => { items(m)[0].rect = { x: 0, y: 0, w: 80, h: 45 }; items(m)[0].rotation = 15; items(m)[0].mask = { type: "roundedRect", radius: 4 }; m.requiredFeatures = ["overlays"]; }, { outside: true });
add("picture-mask-none", "a mask of type none needs no feature", (m) => { items(m)[0].mask = { type: "none" }; });
add("picture-mask-radius-on-ellipse", "an ellipse mask with a radius", (m) => { items(m)[0].mask = { type: "ellipse", radius: 4 }; m.requiredFeatures = ["overlays"]; }, { outside: true });
add("overlay-track", "a second video track, overlays required", (m) => { tl(m).tracks.push({ id: "trk_over", kind: "video", role: "overlay", items: [{ id: "o1", mediaId: "vid_scene_3", start: 0, duration: 2 * FL }] }); m.requiredFeatures = ["overlays"]; }, { outside: true });
add("overlay-track-first", "an overlay track before the base track", (m) => { tl(m).tracks.unshift({ id: "trk_over", kind: "video", role: "overlay", items: [] }); m.requiredFeatures = ["overlays"]; }, { outside: true });
add("base-track-twice", "two base tracks", (m) => { tl(m).tracks.push({ id: "trk_base_2", kind: "video", role: "base", items: [] }); }, { outside: true });
add("base-track-absent", "no video track", (m) => { tl(m).tracks.shift(); m.media = m.media.filter((x) => x.kind === "audio"); m.files = m.files.filter((f) => f.path.endsWith(".wav")); m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; }, { outside: true });
add("sequence-as-picture", "an image sequence on the base track, its feature required", (m) => { for (const n of [1, 2]) addFile(m, `sequences/a/${n}.png`); m.media.push({ id: "seq_1", kind: "imageSequence", frames: ["sequences/a/1.png", "sequences/a/2.png"], frameRate: { num: 1, den: 1 }, width: 160, height: 90, hasAlpha: false, provenance: unknown(), rights: rights() }); items(m)[2].mediaId = "seq_1"; m.requiredFeatures = ["imageSequences"]; }, { outside: true });
add("sequence-frame-twice", "an image sequence that shows one file twice", (m) => { addFile(m, "sequences/a/1.png"); m.media.push({ id: "seq_1", kind: "imageSequence", frames: ["sequences/a/1.png", "sequences/a/1.png"], frameRate: { num: 1, den: 1 }, width: 160, height: 90, hasAlpha: false, provenance: unknown(), rights: rights() }); }, { outside: true });
add("render", "a finished render beside the timeline", (m) => { addVideo(m, "vid_render", { duration: 6 * FL }); tl(m).renderMediaId = "vid_render"; }, { outside: true });
add("render-other-length", "a finished render two frames longer than the timeline", (m) => { addVideo(m, "vid_render", { duration: 6 * FL + 2 * FRAME }); tl(m).renderMediaId = "vid_render"; }, { outside: true });
add("transcript", "a source transcript of the first narration", (m) => { m.transcripts = [{ id: "trn_1", mediaId: "aud_n1", audioStream: 0, language: "de-DE", cues: [{ start: 0, end: FL, text: "Hallo Welt." }] }]; }, { outside: true });
add("transcript-beyond-medium", "a source transcript cue after the end of its medium", (m) => { m.transcripts = [{ id: "trn_1", mediaId: "aud_n1", audioStream: 0, language: "de-DE", cues: [{ start: 0, end: 2 * FL + 1, text: "Hallo Welt." }] }]; }, { outside: true });
add("transcripts-empty", "an empty transcripts list", (m) => { m.transcripts = []; });

// Captions, chapters, markers, scenes and shots.
add("caption-width", "a caption width of 0.8 (A1-R3)", (m) => { cap(m).style.maxWidthFraction = 0.8; });
add("caption-width-one", "a caption width of 1", (m) => { cap(m).style.maxWidthFraction = 1; });
add("caption-width-zero", "a caption width of 0", (m) => { cap(m).style.maxWidthFraction = 0; });
add("caption-style-core-only", "the core style without outline and without emphasis", (m) => { const s = cap(m).style; delete s.outlineColor; delete s.outlineWidth; delete s.wordEmphasis; delete s.highlightColor; m.optionalFeatures = ["transitions.dissolve", "loudness"]; });
add("caption-style-preset-hint", "an informative presetHint and a track name", (m) => { cap(m).style.presetHint = "Bold"; cap(m).name = "Deutsch"; });
add("caption-colour-malformed", "a colour of three digits", (m) => { cap(m).style.textColor = "#FFF"; });
add("caption-bottom-one", "a bottom fraction of 1", (m) => { cap(m).style.bottomFraction = 1; });
add("caption-track-without-cues", "a caption track without cues", (m) => { cap(m).cues = []; });
add("caption-tracks-absent", "no caption track", (m) => { delete tl(m).captionTracks; m.optionalFeatures = ["transitions.dissolve", "loudness"]; });
add("caption-language-other", "captions in another language than the narration", (m) => { cap(m).language = "en"; });
add("chapters-descend", "the second chapter starts before the first", (m) => { tl(m).chapters[0].start = 3 * FL; });
add("chapters-equal", "two chapters start together", (m) => { tl(m).chapters[1].start = 0; });
add("chapter-at-end", "a chapter starts where the timeline ends", (m) => { tl(m).chapters[1].start = 6 * FL; });
add("chapter-off-grid", "a chapter one flick off every grid", (m) => { tl(m).chapters[1].start += 1; });
add("chapter-without-title", "a chapter without title", (m) => { delete tl(m).chapters[1].title; });
add("chapters-absent", "no chapters", (m) => { delete tl(m).chapters; });
add("markers", "one marker (A1-R3)", (m) => { tl(m).markers = [{ id: "mrk_1", time: FL, label: "Schnitt" }]; });
add("markers-empty", "an empty markers list", (m) => { tl(m).markers = []; });
add("marker-after-end", "a marker after the timeline", (m) => { tl(m).markers = [{ id: "mrk_1", time: 6 * FL + 1, label: "Schnitt" }]; });
add("scene-beyond-timeline", "a scene ends after the timeline", (m) => { tl(m).scenes[2].duration += 1; });
add("scenes-overlap", "two scenes overlap", (m) => { tl(m).scenes[1].start -= FL; });
add("shot-beyond-timeline", "a shot ends after the timeline", (m) => { tl(m).shots[2].duration = 5 * FL; });
add("scenes-shots-absent", "no scenes and no shots", (m) => { delete tl(m).scenes; delete tl(m).shots; });

// Time range and the 24-hour limits (SEM-007, SEM-025).
add("timeline-24-hours", "a timeline of exactly 24 hours", (m) => { tl(m).duration = DAY; });
add("timeline-over-24-hours", "a timeline one frame longer than 24 hours", (m) => { tl(m).duration = DAY + FRAME; });
add("timeline-shorter-than-items", "a timeline one frame shorter than its items", (m) => { tl(m).duration -= FRAME; });
add("timeline-longest", "a timeline of 2^53 - 1 flicks", (m) => { tl(m).duration = MAX; });
add("medium-24-hours", "a medium of exactly 24 hours", (m) => { medium(m, "aud_music").duration = DAY; });
add("medium-over-24-hours", "a medium one flick longer than 24 hours", (m) => { medium(m, "aud_music").duration = DAY + 1; });
add("item-end-beyond-time-range", "a sound item whose end lies beyond 2^53 - 1", (m) => { tl(m).duration = MAX; fx(m).start = MAX - 1; fx(m).duration = SAMPLE; });
add("item-at-time-range-end", "a sound item that ends at the largest sample boundary below 2^53", (m) => { tl(m).duration = MAX; const end = Number((BigInt(MAX) / BigInt(SAMPLE)) * BigInt(SAMPLE)); fx(m).duration = SAMPLE; fx(m).start = end - SAMPLE; });
add("time-2-53", "a start of 2^53", () => swap('"start":2822400000,"duration":352800000', '"start":9007199254740992,"duration":352800000'));
add("time-negative", "a negative start", (m) => { fx(m).start = -SAMPLE; });
add("duration-zero", "an item without length", (m) => { fx(m).duration = 0; });
// The profile's shortest item is 1 ms, and its timeline ends with its last item (0.4.10).
add("item-under-1-ms", "a sound item of 24 samples, half a millisecond", (m) => { fx(m).duration = 24 * SAMPLE; });
add("item-one-sample-under-1-ms", "a sound item of 47 samples", (m) => { fx(m).duration = 47 * SAMPLE; });
add("item-of-1-ms", "a sound item of 48 samples, one millisecond", (m) => { fx(m).duration = 48 * SAMPLE; });
const lossless = (m) => { for (const c of cap(m).cues) delete c.words; delete tl(m).scenes; delete tl(m).shots; for (const t of tl(m).tracks) for (const it of t.items) { delete it.sceneId; delete it.shotId; } };
add("nothing-lost", "no words, scenes or shots: nothing the profile reports as not kept", lossless);
add("timeline-tail", "the same, and one second of timeline after the last item", (m) => { lossless(m); tl(m).duration += FL; });
add("timeline-tail-one-flick", "the same, and one flick of timeline after the last item", (m) => { lossless(m); tl(m).duration += 1; });
add("timeline-empty-with-length", "no items at all on a timeline of six seconds", (m) => { lossless(m); delete m.media; m.files = []; base(m).items = []; delete base(m).transitions; tl(m).tracks.length = 1; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("inventory-bytes-largest", "a listed file of 2^53 - 1 bytes", (m) => { m.files[0].bytes = MAX; });

// Number tokens (JSON-007, JSON-012, JSON-013) and their spelling.
add("number-negative-zero", "a start of -0", () => swap('"id":"s1","mediaId":"vid_scene_1","start":0,', '"id":"s1","mediaId":"vid_scene_1","start":-0,'));
add("number-negative-zero-fraction", "a gain of -0.0", () => swap('"gainDb":-6', '"gainDb":-0.0'));
add("number-negative-underflow", "a gain of -1e-999", () => swap('"gainDb":-6', '"gainDb":-1e-999'));
add("number-positive-underflow", "a gain of 1e-400", () => swap('"gainDb":-6', '"gainDb":1e-400'));
add("number-positive-underflow-integer", "a start of 1e-400", () => swap('"id":"s1","mediaId":"vid_scene_1","start":0,', '"id":"s1","mediaId":"vid_scene_1","start":1e-400,'));
add("number-integer-fraction", "a start of 0.0", () => swap('"id":"s1","mediaId":"vid_scene_1","start":0,', '"id":"s1","mediaId":"vid_scene_1","start":0.0,'));
add("number-integer-exponent", "a canvas width of 16e1", () => swap('"canvas":{"width":160,', '"canvas":{"width":16e1,'));
add("number-integer-not-whole", "a canvas width of 160.5", () => swap('"canvas":{"width":160,', '"canvas":{"width":160.5,'));
add("number-integer-spelled-out-of-range", "a canvas width of 1e5", () => swap('"canvas":{"width":160,', '"canvas":{"width":1e5,'));
add("number-rate-spelled", "a canvas rate of 30.0 over 1", () => swap('"canvas":{"width":160,"height":90,"frameRate":{"num":30,', '"canvas":{"width":160,"height":90,"frameRate":{"num":30.0,'));
add("number-sample-rate-spelled", "a sample rate of 48e3", () => swap('"sampleRate":48000}', '"sampleRate":48e3}'));
add("number-byte-range-spelled", "a byte range that starts at 0.0", () => swap('"bytes":[0,5]', '"bytes":[0.0,5]'));
add("number-byte-range-short-spelled", "a byte range of the one number 0.0", () => swap('"bytes":[0,5]', '"bytes":[0.0]'));
add("number-gain-spelled", "a gain of -6.0 and of -60e-1 are the gain -6", (m) => { audio(m, 1).items[0].gainDb = 77; return (text) => swap('"gainDb":77', '"gainDb":-60e-1')(swap('"gainDb":-6', '"gainDb":-6.0')(text)); });
add("number-width-spelled", "a caption width of 9e-1 and trailing zeros", () => swap('"maxWidthFraction":0.9', '"maxWidthFraction":9.000e-1'));
add("number-width-next", "the next binary64 number above 0.9", () => swap('"maxWidthFraction":0.9', '"maxWidthFraction":0.9000000000000001'));
add("number-width-same", "a longer decimal that is the binary64 number 0.9", () => swap('"maxWidthFraction":0.9', '"maxWidthFraction":0.90000000000000002'));
add("number-token-long", "a number token of 65 characters", () => swap('"gainDb":-6', `"gainDb":0.${"0".repeat(62)}1`));
add("number-leading-zero", "a start of 00", () => swap('"id":"s1","mediaId":"vid_scene_1","start":0,', '"id":"s1","mediaId":"vid_scene_1","start":00,'));
add("number-unsafe-in-extension", "1e20 inside extension data", (m) => { m.extensions = { "org.example": { big: 7 } }; return swap('"big":7', '"big":1e20'); });
add("number-fraction-in-extension", "1.0 and -1.5 inside extension data", (m) => { m.extensions = { "org.example": { a: 7 } }; return swap('"a":7', '"a":1.0,"b":-1.5'); });
add("number-as-string", "a start written as a string", (m) => { fx(m).start = "2822400000"; });

// Duplicate member names (JSON-004) and other strict JSON rules.
add("name-twice-root", "two id members at the root", () => swap('"kind":"project",', '"kind":"project","id":"pkg_other",'));
add("name-twice-nested", "two start members in one item", () => swap('"id":"s1","mediaId":"vid_scene_1","start":0,', '"id":"s1","mediaId":"vid_scene_1","start":0,"start":0,'));
add("name-twice-escaped", "the same name once plain and once escaped", () => swap('"kind":"project",', '"kind":"project","\\u0069d":"pkg_other",'));
add("name-twice-in-extension", "a duplicate name inside extension data", (m) => { m.extensions = { "org.example": { a: 7 } }; return swap('"a":7', '"a":7,"a":8'); });
add("json-trailing-comma", "a trailing comma in a list", () => swap('"requiredFeatures":[],', '"requiredFeatures":[,],'));
add("json-lone-surrogate", "an escaped lone surrogate in a title", () => swap('"title":"Einleitung"', '"title":"Ein\\ud800leitung"'));
add("json-surrogate-pair", "an escaped surrogate pair in a title", () => swap('"title":"Einleitung"', '"title":"Ein\\ud83d\\ude00leitung"'));
add("json-control-character", "an unescaped tab in a title", () => swap('"title":"Einleitung"', '"title":"Ein\tleitung"'));
add("json-after-value", "a second value after the manifest", () => (text) => `${text} {}`);
add("json-whitespace", "the manifest between line feeds, tabs and spaces", () => (text) => `\n\t ${text}\r\n `);

// Unknown members in 1.0 and in a newer minor version (SCH-001, SCH-002, VER-002).
const newer = (m) => { m.version = "1.1"; };
add("unknown-root", "an unknown root member in 1.0", (m) => { m.colour = "red"; });
add("unknown-root-newer", "the same in 1.1", (m) => { newer(m); m.colour = "red"; });
add("unknown-item", "an unknown item member in 1.0", (m) => { items(m)[0].blur = 3; });
add("unknown-item-newer", "the same in 1.1", (m) => { newer(m); items(m)[0].blur = 3; });
add("unknown-everywhere-newer", "unknown members in many objects in 1.1", (m) => { newer(m); m.generator.build = 7; m.files[0].mtime = 1; m.origin.branch = "x"; m.disclosure.platformFlags.other = "no"; m.canvas.colourSpace = "bt709"; medium(m, "aud_fx").bitDepth = 16; medium(m, "aud_fx").provenance.note = "x"; medium(m, "aud_fx").rights.jurisdiction = "x"; tl(m).tempo = 120; base(m).locked = true; tr(m, 0).curve = "s"; tr(m, 1).colour = "#000000"; audio(m, 0).solo = false; fx(m).pan = -1; cap(m).position = "top"; cap(m).style.italic = true; cap(m).cues[0].speaker = "A"; cap(m).cues[0].words[0].stress = 1; tl(m).chapters[0].image = "x"; tl(m).scenes[0].colour = "x"; tl(m).shots[0].camera = "x"; });
add("unknown-canvas-rate-newer", "an unknown member inside the canvas frame rate in 1.1", (m) => { newer(m); m.canvas.frameRate.dropFrame = false; });
add("unknown-clip-rate-newer", "an unknown member inside a clip's frame rate in 1.1", (m) => { newer(m); medium(m, "vid_scene_1").frameRate.dropFrame = false; });
add("unknown-and-violation-newer", "an unknown member and a violated known one in 1.1", (m) => { newer(m); items(m)[0].blur = 3; items(m)[0].start = -1; });
add("unknown-spelled-newer", "an unknown member written 1.0 beside a known integer written 0.0 in 1.1", (m) => { newer(m); items(m)[0].blur = 7; return (text) => swap('"blur":7', '"blur":1.0')(swap('"id":"s1","mediaId":"vid_scene_1","start":0,', '"id":"s1","mediaId":"vid_scene_1","start":0.0,')(text)); });
add("known-elsewhere-newer", "members known on other objects, here unknown and of any type, in 1.1", (m) => { newer(m); base(m).muted = "yes"; base(m).gainDb = "loud"; audio(m, 1).hidden = 3; fx(m).opacity = "half"; fx(m).playback = 2; items(m)[0].fadeIn = -1; items(m)[0].audioStream = "x"; medium(m, "aud_fx").width = -5; medium(m, "aud_fx").audioStreams = "none"; tl(m).chapters[0].duration = 0; tr(m, 1).mode = 9; });
add("known-elsewhere", "a picture item with a sound item's fade in 1.0", (m) => { items(m)[0].fadeIn = FRAME; });
add("refused-and-unknown-newer", "markers and an unknown member in 1.1", (m) => { newer(m); tl(m).markers = [{ id: "mrk_1", time: FL, label: "Schnitt", colour: "red" }]; });
add("newer-feature-values", "1.1 with an unknown transition type, emphasis, background and reason, beside an unknown optional feature", (m) => { newer(m); tr(m, 0).type = "zoom"; cap(m).style.wordEmphasis = "wobble"; cap(m).style.background = { type: "glow" }; medium(m, "vid_scene_1").provenance.reasons = ["ai-image", "ai-upscale"]; m.optionalFeatures = ["captionStyles.wordEmphasis", "vendor.future", "loudness"]; });
add("version-newest", "version 1.9999", (m) => { m.version = "1.9999"; });
add("version-too-long", "version 1.10000", (m) => { m.version = "1.10000"; });
add("version-minor-zeros", "version 1.00", (m) => { m.version = "1.00"; });
add("version-major-2", "version 2.0", (m) => { m.version = "2.0"; });
add("version-major-0", "version 0.9", (m) => { m.version = "0.9"; });
add("version-major-zeros", "version 01.0", (m) => { m.version = "01.0"; });
add("version-minor-letters", "version 2.x", (m) => { m.version = "2.x"; });
add("version-three-parts", "version 1.0.1", (m) => { m.version = "1.0.1"; });
add("version-number", "the version as a number", (m) => { m.version = 1; });
add("format-other", "another format", (m) => { m.format = "scene-pack"; });
add("kind-shotlist", "the example relabelled as a shotlist", (m) => { m.kind = "shotlist"; }, {
  outside: true,
  divergence: {
    why: "The reference checks the other kind completely and finds its members missing (SCH-001). The reader checks the members every kind shares and refuses the kind (PRF-001) without certifying it, as shotlist-meta-1 does for kinds other than its own.",
    reader: { valid: false, accepted: false, errors: ["PRF-001"], warnings: [] },
  },
});
add("kind-absent", "no kind", (m) => { delete m.kind; });
add("root-is-list", "a list instead of the manifest", () => (text) => `[${text}]`);

// Provenance and disclosure (SEM-020, SEM-024, SEM-032).
const prov = (m, id) => medium(m, id).provenance;
add("provenance-segments", "the first narration is synthetic in its first second only", (m) => { prov(m, "aud_n1").segments = [{ stream: 0, start: 0, duration: FL, reasons: ["ai-voice"] }]; prov(m, "aud_n1").segmentsComplete = true; });
add("provenance-segments-incomplete", "segments of the first clip's picture with segmentsComplete false", (m) => { prov(m, "vid_scene_1").segments = [{ stream: "video", start: FL, duration: FL, reasons: ["ai-image"] }]; prov(m, "vid_scene_1").segmentsComplete = false; });
add("provenance-segments-late", "the second narration is synthetic in its last half second only", (m) => { prov(m, "aud_n2").segments = [{ stream: 0, start: FL, duration: FL / 2, reasons: ["ai-voice"] }]; });
add("provenance-segments-video", "the first clip is synthetic in two ranges of its picture", (m) => { prov(m, "vid_scene_1").reasons = ["ai-image", "ai-video"]; prov(m, "vid_scene_1").segments = [{ stream: "video", start: 0, duration: FL / 2, reasons: ["ai-image"] }, { stream: "video", start: FL, duration: FL / 2, reasons: ["ai-video"] }]; });
add("provenance-segment-beyond-medium", "a segment ends one flick after its medium", (m) => { prov(m, "aud_n1").segments = [{ stream: 0, start: FL, duration: FL + 1, reasons: ["ai-voice"] }]; });
add("provenance-segments-overlap", "two segments of one stream overlap", (m) => { prov(m, "aud_n1").segments = [{ stream: 0, start: 0, duration: FL, reasons: ["ai-voice"] }, { stream: 0, start: FL - 1, duration: FL, reasons: ["ai-voice"] }]; });
add("provenance-segment-stream-absent", "a segment on the picture of an audio medium", (m) => { prov(m, "aud_n1").segments = [{ stream: "video", start: 0, duration: FL, reasons: ["ai-voice"] }]; });
add("provenance-segment-reason-unlisted", "a segment reason the medium does not list", (m) => { prov(m, "aud_n1").segments = [{ stream: 0, start: 0, duration: FL, reasons: ["ai-music"] }]; });
add("provenance-segments-on-unknown", "segments on a medium of unknown provenance", (m) => { prov(m, "aud_music").segments = [{ stream: 0, start: 0, duration: FL, reasons: ["ai-music"] }]; });
add("provenance-complete-without-segments", "segmentsComplete without segments", (m) => { prov(m, "aud_n1").segmentsComplete = true; });
add("provenance-stream-spelled", "a segment stream written 0.0", (m) => { prov(m, "aud_n1").segments = [{ stream: 77, start: 0, duration: FL, reasons: ["ai-voice"] }]; return swap('"stream":77', '"stream":0.0'); });
add("provenance-reason-unknown", "a reason version 1.0 does not list", (m) => { prov(m, "vid_scene_1").reasons = ["ai-image", "ai-upscale"]; });
add("provenance-synthetic-without-reason", "synthetic without a reason", (m) => { prov(m, "vid_scene_1").reasons = []; });
add("provenance-synthetic-without-assertion", "synthetic without assertedBy", (m) => { delete prov(m, "vid_scene_1").assertedBy; });
add("provenance-declared", "declared non-synthetic by the user", (m) => { medium(m, "vid_scene_2").provenance = { status: "declaredNonSynthetic", reasons: [], assertedBy: { kind: "user", name: "A. Person" } }; });
add("provenance-declared-without-assertion", "declared non-synthetic by nobody", (m) => { medium(m, "vid_scene_2").provenance = { status: "declaredNonSynthetic", reasons: [] }; });
add("provenance-unknown-with-reason", "unknown with a reason", (m) => { prov(m, "vid_scene_2").reasons = ["ai-image"]; });
add("provenance-unknown-asserted", "unknown with assertedBy", (m) => { prov(m, "vid_scene_2").assertedBy = { kind: "generator", name: "Example Generator" }; });
add("disclosure-reviewed", "a reviewed classification that names its reviewer", (m) => { m.disclosure = { deepfake: "no", platformFlags: { youtubeGenAi: "yes" }, reviewedBy: { name: "A. Person", reviewedAt: "2026-11-05T10:00:00Z" } }; });
add("disclosure-reviewed-by-nobody", "a reviewed classification without reviewer", (m) => { m.disclosure.deepfake = "no"; });
add("disclosure-review-date-impossible", "a review on the 31st of February", (m) => { m.disclosure = { deepfake: "no", platformFlags: { youtubeGenAi: "unreviewed" }, reviewedBy: { name: "A. Person", reviewedAt: "2026-02-31T10:00:00Z" } }; });

// Calendar (SEM-031), inventory (SEM-002, SEM-003) and extensions.
add("created-february-30", "created on the 30th of February", (m) => { m.createdAt = "2026-02-30T10:12:00+01:00"; });
add("created-leap-day", "created on a leap day, with nine fraction digits", (m) => { m.createdAt = "2024-02-29T23:59:59.123456789-23:59"; });
add("created-leap-second", "created in second 60", (m) => { m.createdAt = "2026-06-30T23:59:60Z"; });
add("created-offset-24", "created at an offset of 24 hours", (m) => { m.createdAt = "2026-11-05T10:12:00+24:00"; });
add("created-year-0", "created in the year 0000", (m) => { m.createdAt = "0000-01-01T00:00:00Z"; });
add("created-without-offset", "created without offset", (m) => { m.createdAt = "2026-11-05T10:12:00"; });
add("file-unreferenced", "a listed file no medium names", (m) => { addFile(m, "media/spare.bin"); });
add("file-unlisted", "a medium names a file that is not listed", (m) => { m.files = m.files.filter((f) => f.path !== "media/sound-1.wav"); });
add("file-twice", "one file listed twice", (m) => { m.files.push({ ...m.files[0] }); });
add("file-case-collision", "two listed files that differ in case only", (m) => { addFile(m, "media/Music.wav"); medium(m, "aud_fx").rights.licensePath = "media/Music.wav"; });
add("file-directory-collision", "a listed file below a path that is also a file", (m) => { addFile(m, "media/music.wav/licence.txt"); medium(m, "aud_fx").rights.licensePath = "media/music.wav/licence.txt"; });
add("file-reserved-name", "a listed file named after a Windows device", (m) => { const f = m.files.find((x) => x.path === "media/sound-1.wav"); f.path = "media/aux.wav"; medium(m, "aud_fx").path = "media/aux.wav"; });
add("file-reserved-name-unlisted", "a medium names an unlisted file with a device name", (m) => { medium(m, "aud_fx").path = "media/nul.wav"; });
add("file-shared-by-media", "two media name one file", (m) => { medium(m, "aud_n2").path = "media/narration-1.wav"; m.files = m.files.filter((f) => f.path !== "media/narration-2.wav"); });
add("file-licence-shared", "two media share one licence file", (m) => { addFile(m, "licenses/cc0.txt"); medium(m, "aud_n1").rights.licensePath = "licenses/cc0.txt"; medium(m, "aud_n2").rights.licensePath = "licenses/cc0.txt"; });
add("file-path-parent", "a listed path with a parent segment", (m) => { m.files[0].path = "media/../music.wav"; });
add("file-manifest-listed", "manifest.json listed as a file", (m) => { addFile(m, "Manifest.JSON"); medium(m, "aud_fx").rights.licensePath = "Manifest.JSON"; });
add("file-below-manifest", "a listed file below manifest.json", (m) => { addFile(m, "manifest.json/licence.txt"); medium(m, "aud_fx").rights.licensePath = "manifest.json/licence.txt"; });
add("extensions", "extension data on the root, a medium, a track, an item, a scene and a shot", (m) => { m.extensions = { "org.example": { a: 1 }, "com.vendor.tool": true }; medium(m, "aud_fx").extensions = { "org.example.audio": null }; audio(m, 1).extensions = { "org.example": [] }; items(m)[0].extensions = { "aa.first": 1 }; tl(m).scenes[0].extensions = { "zz.last": 1 }; tl(m).shots[0].extensions = { "org.example": 2 }; });
add("extensions-nested", "extension data that itself has a member called extensions", (m) => { m.extensions = { "org.example": { extensions: { "inner.name": 1, plain: 2 }, list: [{ extensions: ["x", "y"] }] } }; });
add("extensions-in-extension-only", "the only member called extensions inside extension data is in a list", (m) => { m.extensions = { "org.example": [{ extensions: { "inner.one": 1 } }, { deeper: { extensions: { "inner.two": 2 } } }] }; items(m)[0].extensions = { "org.item": { extensions: { "inner.three": 3 } } }; });
add("extensions-newer-unknown-member", "1.1: an unknown member holds an object that has extensions of its own", (m) => { newer(m); tl(m).future = { extensions: { "org.future": 1 }, list: [{ extensions: { "org.listed": 2 } }] }; cap(m).cues[0].extensions = { "org.cue": 3 }; });
add("extensions-newer-where-6-4-has-none", "1.1: members called extensions on the canvas, the disclosure, a transition, the caption track, its style and a chapter, beside one on a medium and one on a scene", (m) => { newer(m); m.canvas.extensions = { "org.canvas": 1 }; m.disclosure.extensions = { "org.disclosure": 1 }; tr(m, 0).extensions = { "org.transition": 1 }; cap(m).extensions = { "org.captions": 1 }; cap(m).style.extensions = { "org.style": 1 }; tl(m).chapters[0].extensions = { "org.chapter": 1 }; tl(m).extensions = { "org.timeline": 1 }; m.futureMember = { extensions: { "org.future": 1 } }; medium(m, "aud_fx").extensions = { "org.medium": 1 }; tl(m).scenes[0].extensions = { "org.scene": 1 }; });
add("extensions-namespace-malformed", "an extension namespace of one label", (m) => { m.extensions = { example: 1 }; });
add("extensions-on-cue", "extension data where the schema has none, in 1.0", (m) => { cap(m).cues[0].extensions = { "org.example": 1 }; });

// Members a newer minor version adds are unknown to this reader and ignored (spec
// 12.1), also where another kind of object has a member of that name.
add("newer-rate-on-sound-medium", "1.1 with a frameRate member on an audio medium", (m) => { newer(m); medium(m, "aud_fx").frameRate = { num: 50, den: 2 }; });
add("newer-transitions-on-sound-track", "1.1 with a transitions member on a sound track", (m) => { newer(m); audio(m, 1).transitions = [{ type: "fadeThroughBlack", outDuration: 1, inDuration: 2 }]; });
add("newer-transitions-on-sound-track-number", "1.1 with a transitions member that is a number on a sound track", (m) => { newer(m); audio(m, 1).transitions = 5; });

// Bounds of the schema: lengths in code points, ranges with and without their ends.
const style = (m) => cap(m).style;
add("bound-title-512", "a chapter title of 512 two-byte code points", (m) => { tl(m).chapters[0].title = "ö".repeat(512); });
add("bound-title-513", "a chapter title of 513 code points", (m) => { tl(m).chapters[0].title = "ö".repeat(513); });
add("bound-title-empty", "an empty chapter title", (m) => { tl(m).chapters[0].title = ""; });
add("bound-cue-text-4096", "a cue text of 4096 four-byte code points", (m) => { const c = cap(m).cues[2]; delete c.words; c.text = "\u{1F600}".repeat(4096); });
add("bound-cue-text-4097", "a cue text of 4097 code points", (m) => { const c = cap(m).cues[2]; delete c.words; c.text = "a".repeat(4097); });
add("bound-word-in-long-text", "a word at the end of a cue text of 16,384 bytes", (m) => { const c = cap(m).cues[2]; c.text = "\u{1F600}".repeat(4096); c.words = [{ bytes: [16380, 16384], text: "\u{1F600}", start: c.start, end: c.end }]; });
add("bound-hint-1025", "an item hint of 1025 characters", (m) => { items(m)[0].hint = "h".repeat(1025); });
add("bound-id-128", "an id of 128 characters", (m) => { tl(m).chapters[0].id = "c".repeat(128); });
add("bound-id-129", "an id of 129 characters", (m) => { tl(m).chapters[0].id = "c".repeat(129); });
add("bound-revision", "a revision with dots and colons", (m) => { m.origin.revision = "2026-11-05T10:12:00.5"; });
add("bound-revision-space", "a revision with a space", (m) => { m.origin.revision = "rev 2"; });
add("bound-language", "language tags of three letters and seven subtags", (m) => { m.language = "deu-a-b-c-d-e-f-g"; cap(m).language = "zh-Hant-TW"; });
add("bound-language-long", "a language tag of eight subtags", (m) => { m.language = "de-a-b-c-d-e-f-g-h"; });
add("bound-colour-lower-case", "colours in lower case", (m) => { style(m).textColor = "#ffffff"; style(m).outlineColor = "#0a0b0c"; });
add("bound-colour-letters", "a colour with a letter beyond f", (m) => { style(m).textColor = "#GGGGGG"; });
add("bound-size-fraction-zero", "a text size of 0", (m) => { style(m).sizeFraction = 0; });
add("bound-size-fraction-half", "a text size of 0.5", (m) => { style(m).sizeFraction = 0.5; });
add("bound-size-fraction-above", "a text size above 0.5", (m) => { style(m).sizeFraction = 0.5000001; });
add("bound-bottom-fraction-zero", "a bottom fraction of 0", (m) => { style(m).bottomFraction = 0; });
add("bound-outline-width", "an outline width of 0.05", (m) => { style(m).outlineWidth = 0.05; });
add("bound-outline-width-above", "an outline width of 0.06", (m) => { style(m).outlineWidth = 0.06; });
add("bound-shadow-above", "a shadow opacity of 1.5, its feature optional", (m) => { style(m).shadowOpacity = 1.5; m.optionalFeatures.push("captionStyles.background"); });
add("bound-background-padding", "a background with a padding above 0.5", (m) => { style(m).background = { type: "bar", color: "#101010", opacity: 0.6, padding: 0.51, cornerRadius: 0 }; m.optionalFeatures.push("captionStyles.background"); });
add("bound-background-member-missing", "a background of type block without colour", (m) => { style(m).background = { type: "block", opacity: 0.6, padding: 0.1, cornerRadius: 0 }; m.optionalFeatures.push("captionStyles.background"); });
add("bound-background-none-with-colour", "a background of type none with a colour", (m) => { style(m).background = { type: "none", color: "#101010" }; });
add("bound-emphasis-malformed", "an emphasis that starts with a capital", (m) => { style(m).wordEmphasis = "Color"; });
add("bound-timing-source-unknown", "an unknown word timing source", (m) => { cap(m).wordTimingSource = "guessed"; });
add("bound-confidence", "word confidences of 0, 1 and 1.5", (m) => { const w = cap(m).cues[0].words; w[0].confidence = 0; w[1].confidence = 1; cap(m).cues[1].words[0].confidence = 1.5; });
add("bound-word-range-zero-end", "a byte range that ends at 0", (m) => { word(m, 0).bytes = [0, 0]; delete word(m, 0).text; });
add("bound-word-text-empty", "an empty word text", (m) => { word(m, 0).text = ""; });
add("bound-date-fraction-ten", "a creation time with ten fraction digits", (m) => { m.createdAt = "2026-11-05T10:12:00.1234567890Z"; });
add("bound-date-lower-case", "a creation time with a lower-case t", (m) => { m.createdAt = "2026-11-05t10:12:00Z"; });
add("bound-sha-upper-case", "a digest in upper case", (m) => { m.files[0].sha256 = "A".repeat(64); });
add("bound-path-eight-segments", "a listed path of eight segments of 1 to 64 characters", (m) => { const path = `a/b/c/d/e/f/g/${"x".repeat(64)}`; m.files[0].path = path; medium(m, "aud_music").path = path; });
add("bound-path-nine-segments", "a listed path of nine segments", (m) => { const path = "a/b/c/d/e/f/g/h/i"; m.files[0].path = path; medium(m, "aud_music").path = path; });
add("bound-path-segment-65", "a listed path with a segment of 65 characters", (m) => { const path = `media/${"x".repeat(65)}`; m.files[0].path = path; medium(m, "aud_music").path = path; });
add("bound-path-dots", "listed paths with dots inside, and one that ends with a dot", (m) => { m.files[0].path = "media/mu.sic.v2.wav"; medium(m, "aud_music").path = "media/mu.sic.v2.wav"; m.files[1].path = "media/narration-1."; medium(m, "aud_n1").path = "media/narration-1."; });
add("bound-path-device-with-extension", "a listed path whose segment is a device name with two extensions", (m) => { m.files[0].path = "media/Com1.tar.wav"; medium(m, "aud_music").path = "media/Com1.tar.wav"; });
add("bound-path-device-like", "listed paths that only resemble device names", (m) => { m.files[0].path = "media/com10.wav"; medium(m, "aud_music").path = "media/com10.wav"; m.files[1].path = "media/console.wav"; medium(m, "aud_n1").path = "media/console.wav"; });
add("bound-audio-streams-eight", "a clip with eight audio streams", (m) => { medium(m, "vid_scene_3").audioStreams = Array.from({ length: 8 }, () => ({ sampleRate: 48000, channels: 2 })); });
add("bound-channels-three", "an audio medium with three channels", (m) => { medium(m, "aud_fx").channels = 3; });
add("bound-sample-rate-low", "an audio medium at 7999 Hz", (m) => { medium(m, "aud_fx").sampleRate = 7999; });
add("bound-canvas-small", "a canvas of 15 pixels height", (m) => { m.canvas.height = 15; });
add("bound-generator-name-long", "a generator name of 129 characters", (m) => { m.generator.name = "g".repeat(129); });
add("bound-extensions-64", "64 extension namespaces", (m) => { m.extensions = Object.fromEntries(Array.from({ length: 64 }, (_, i) => [`org.example.n${i}`, i])); });
add("bound-extensions-65", "65 extension namespaces", (m) => { m.extensions = Object.fromEntries(Array.from({ length: 65 }, (_, i) => [`org.example.n${i}`, i])); });
add("bound-extension-namespace-upper", "an extension namespace with a capital", (m) => { m.extensions = { "org.Example": 1 }; });
add("bound-extension-namespace-hyphen", "extension namespaces with a hyphen in a later and in the first label", (m) => { m.extensions = { "org.my-tool": 1 }; items(m)[0].extensions = { "my-org.tool": 1 }; });
add("bound-extensions-list", "extensions as a list", (m) => { m.extensions = ["org.example"]; });
add("bound-reasons-twice", "one provenance reason twice", (m) => { prov(m, "vid_scene_1").reasons = ["ai-image", "ai-image"]; });
add("bound-reason-malformed", "a provenance reason with a capital", (m) => { prov(m, "vid_scene_1").reasons = ["AI-image"]; });
add("bound-asserter-unknown", "an assertion by a kind version 1 does not have", (m) => { prov(m, "vid_scene_1").assertedBy.kind = "vendor"; });
add("bound-segments-empty", "an empty segments list", (m) => { prov(m, "aud_n1").segments = []; });
add("bound-segment-stream-seven", "a segment on audio stream 7", (m) => { prov(m, "aud_n1").segments = [{ stream: 7, start: 0, duration: FL, reasons: ["ai-voice"] }]; });
add("bound-rights-member-missing", "rights without source", (m) => { delete medium(m, "aud_fx").rights.source; });
add("bound-track-kind-missing", "a track without kind, whose items nothing describes", (m) => { delete audio(m, 1).kind; audio(m, 1).items = [{ anything: 1.0 }]; });
add("bound-track-kind-unknown-spelled", "a track of an unknown kind with an item start written 0.0", (m) => { audio(m, 2).kind = "data"; return swap('"start":2822400000,"duration":352800000', '"start":0.0,"duration":352800000'); });
add("bound-tracks-empty", "a timeline without tracks", (m) => { tl(m).tracks = []; });
add("bound-fit-unknown", "an unknown fit", (m) => { items(m)[0].fit = "fill"; });
add("bound-playback-member", "a playback object with a member of its own", (m) => { items(m)[0].playback = { loop: true }; }, { outside: true });
add("bound-rect-zero-width", "a source rectangle without width", (m) => { items(m)[0].sourceRect = { x: 0, y: 0, w: 0, h: 90 }; });
add("bound-opacity-above", "an opacity of 1.5", (m) => { items(m)[0].opacity = 1.5; });
add("bound-opacity-keyframes-empty", "an empty opacity keyframe list", (m) => { items(m)[0].opacity = []; }, { outside: true });
add("bound-keyframe-time-spelled", "an opacity keyframe at t 0.0 with the value 1.0", (m) => { items(m)[0].opacity = [{ t: 77, value: 78 }]; return (text) => swap('"t":77', '"t":0.0')(swap('"value":78', '"value":1.0')(text)); }, { outside: true });
add("bound-keyframe-easing-unknown", "an opacity keyframe with an unknown easing", (m) => { items(m)[0].opacity = [{ t: 0, value: 1, easing: "bounce" }]; }, { outside: true });
add("bound-mask-without-radius", "a rounded mask without radius", (m) => { items(m)[0].mask = { type: "roundedRect" }; m.requiredFeatures = ["overlays"]; }, { outside: true });
add("bound-mask-unknown", "an unknown mask type with members of its own", (m) => { items(m)[0].mask = { type: "star", points: 5 }; m.requiredFeatures = ["overlays"]; }, { outside: true });
add("bound-speed-zero", "a speed of 0/1", (m) => { items(m)[0].playback = { speed: { num: 0, den: 1 } }; }, { outside: true });
add("bound-loudness-range", "a loudness target outside its range", (m) => { tl(m).loudness.integratedLufs = -4; });
add("bound-disclosure-value", "an unknown review state", (m) => { m.disclosure.deepfake = "maybe"; });
add("bound-disclosure-flag-missing", "platform flags without the one flag", (m) => { m.disclosure.platformFlags = {}; });
add("bound-origin-missing", "no origin", (m) => { delete m.origin; });
add("bound-disclosure-missing", "no disclosure", (m) => { delete m.disclosure; });
add("bound-timeline-missing", "no timeline", (m) => { delete m.timeline; });
add("bound-files-missing", "no files member", (m) => { delete m.files; });
add("bound-shotlist-member", "a shotlist's shots in a project", (m) => { m.shots = []; });

// Strict JSON limits that need no large input.
add("json-depth-32", "extension data nested to depth 32", (m) => { m.extensions = { "org.example": 7 }; return swap('"org.example":7', `"org.example":${"[".repeat(30)}7${"]".repeat(30)}`); });
add("json-depth-33", "extension data nested to depth 33", (m) => { m.extensions = { "org.example": 7 }; return swap('"org.example":7', `"org.example":${"[".repeat(31)}7${"]".repeat(31)}`); });
add("json-literals", "true, false and null as extension data, and an invalid literal", (m) => { m.extensions = { "org.example": 7 }; return swap('"org.example":7', '"org.example":[true,false,null,nil]'); });
add("json-escapes", "every escape in a title", () => swap('"title":"Einleitung"', '"title":"\\"\\\\\\/\\b\\f\\n\\r\\t\\u00e4"'));
add("json-escape-unknown", "an unknown escape in a title", () => swap('"title":"Einleitung"', '"title":"Ein\\xleitung"'));
add("json-name-unquoted", "an unquoted member name", () => swap('"kind":"project",', 'kind:"project",'));
add("json-empty", "an empty manifest", () => () => "");
add("json-object-empty", "an empty object", () => () => "{}");

// More of the semantic rules.
add("marker-at-end", "a marker exactly at the end of the timeline", (m) => { tl(m).markers = [{ id: "mrk_1", time: 6 * FL, label: "Ende" }]; });
add("markers-twice", "two markers with one id", (m) => { tl(m).markers = [{ id: "mrk_1", time: 0, label: "A" }, { id: "mrk_1", time: 0, label: "B" }]; });
add("render-unknown", "a finished render that names no medium", (m) => { tl(m).renderMediaId = "vid_missing"; }, { outside: true });
add("render-is-sound", "a finished render that names an audio medium", (m) => { tl(m).renderMediaId = "aud_music"; }, { outside: true });
add("transcript-on-clip-stream-absent", "a source transcript of a stream a clip does not have", (m) => { m.transcripts = [{ id: "trn_1", mediaId: "vid_scene_1", audioStream: 0, language: "de-DE", cues: [] }]; }, { outside: true });
add("transcript-cues-overlap", "a source transcript whose cues overlap, as two speakers do", (m) => { m.transcripts = [{ id: "trn_1", mediaId: "aud_n1", audioStream: 0, language: "de-DE", cues: [{ start: 0, end: FL, text: "A" }, { start: FL / 2, end: FL, text: "B" }] }]; }, { outside: true });
add("transcript-cues-unsorted", "a source transcript whose cues go back in time", (m) => { m.transcripts = [{ id: "trn_1", mediaId: "aud_n1", audioStream: 0, language: "de-DE", cues: [{ start: FL, end: 2 * FL, text: "A" }, { start: 0, end: FL, text: "B" }] }]; }, { outside: true });
add("transcript-cue-id-of-caption", "a source transcript cue with the id of a caption cue", (m) => { cap(m).cues[0].id = "cue_1"; m.transcripts = [{ id: "trn_1", mediaId: "aud_n1", audioStream: 0, language: "de-DE", cues: [{ id: "cue_1", start: 0, end: FL, text: "A" }] }]; }, { outside: true });
add("transcripts-twice", "two source transcripts with one id", (m) => { const t = { id: "trn_1", mediaId: "aud_n1", audioStream: 0, language: "de-DE", cues: [] }; m.transcripts = [t, { ...t }]; }, { outside: true });
add("sequence-rate-not-whole", "an image sequence whose frame is no whole number of flicks", (m) => { addFile(m, "sequences/a/1.png"); m.media.push({ id: "seq_1", kind: "imageSequence", frames: ["sequences/a/1.png"], frameRate: { num: 11, den: 1 }, width: 160, height: 90, hasAlpha: false, provenance: unknown(), rights: rights() }); }, { outside: true });
add("sequence-over-24-hours", "an image sequence of two frames of 13 hours each", (m) => { for (const n of [1, 2]) addFile(m, `sequences/a/${n}.png`); m.media.push({ id: "seq_1", kind: "imageSequence", frames: ["sequences/a/1.png", "sequences/a/2.png"], frameRate: { num: 1, den: 46800 }, width: 160, height: 90, hasAlpha: false, provenance: unknown(), rights: rights() }); }, { outside: true });
add("sequence-segments", "an image sequence with a synthetic range beyond its two seconds", (m) => { for (const n of [1, 2]) addFile(m, `sequences/a/${n}.png`); m.media.push({ id: "seq_1", kind: "imageSequence", frames: ["sequences/a/1.png", "sequences/a/2.png"], frameRate: { num: 1, den: 1 }, width: 160, height: 90, hasAlpha: false, provenance: { status: "synthetic", reasons: ["ai-image"], assertedBy: { kind: "generator", name: "G" }, segments: [{ stream: "video", start: FL, duration: FL + 1, reasons: ["ai-image"] }] }, rights: rights() }); }, { outside: true });
add("still-with-segments", "a still with provenance segments", (m) => { addImage(m); medium(m, "img_1").provenance = { status: "synthetic", reasons: ["ai-image"], assertedBy: { kind: "generator", name: "G" }, segments: [{ stream: "video", start: 0, duration: 1, reasons: ["ai-image"] }] }; }, { outside: true });
add("still-with-source-in", "a still on the base track with a source time and playback options", (m) => { addImage(m); items(m)[2].mediaId = "img_1"; items(m)[2].sourceIn = FRAME; items(m)[2].playback = { reverse: true }; m.requiredFeatures = ["playback.reverse"]; }, { outside: true });
add("still-megapixels", "a still of 8192 by 8192 pixels", (m) => { addImage(m); medium(m, "img_1").width = 8192; medium(m, "img_1").height = 8192; }, { outside: true });
add("overlay-item-rect-keyframes", "an overlay item with a keyframed rectangle and rotation", (m) => { tl(m).tracks.push({ id: "trk_over", kind: "video", role: "overlay", hidden: true, items: [{ id: "o1", mediaId: "vid_scene_3", start: 0, duration: 2 * FL, rect: [{ t: 0, value: { x: 0, y: 0, w: 80, h: 45 }, easing: "easeInOut" }, { t: 2 * FL, value: { x: 80, y: 45, w: 80, h: 45 } }], rotation: [{ t: 0, value: -36000, easing: "hold" }, { t: FL, value: 36000 }] }] }); m.requiredFeatures = ["overlays"]; }, { outside: true });
add("overlay-undeclared", "an overlay track without its feature", (m) => { tl(m).tracks.push({ id: "trk_over", kind: "video", role: "overlay", items: [] }); }, { outside: true });
add("overlay-optional", "an overlay track with its feature declared optional", (m) => { tl(m).tracks.push({ id: "trk_over", kind: "video", role: "overlay", items: [] }); m.optionalFeatures.push("overlays"); }, { outside: true });
add("speed-micro-as-speed", "a speed of 1/2 declared as playback.speed", (m) => { items(m)[0].playback = { speed: { num: 1, den: 2 } }; m.requiredFeatures = ["playback.speed"]; }, { outside: true });
add("speed-both-declared", "a speed of 1/2 with both speed features declared", (m) => { items(m)[0].playback = { speed: { num: 1, den: 2 } }; m.requiredFeatures = ["playback.speed", "playback.speedMicro"]; }, { outside: true });
add("speed-out-of-range", "a speed of 1/101", (m) => { items(m)[0].playback = { speed: { num: 1, den: 101 } }; m.requiredFeatures = ["playback.speed"]; }, { outside: true });
add("speed-source-beyond-time-range", "a speed of 100 on an item as long as the Time range allows", (m) => { tl(m).duration = MAX; const it = items(m)[2]; const frames = Math.floor((MAX - it.start) / FRAME); it.duration = frames * FRAME; it.playback = { speed: { num: 100, den: 1 }, holdLastFrame: true }; m.requiredFeatures = ["playback.speed", "playback.hold"]; }, { outside: true });
add("sound-on-clip-without-stream-member", "a sound item on a clip with audio and no audioStream", (m) => { medium(m, "vid_scene_3").audioStreams = [{ sampleRate: 48000, channels: 2, language: "de" }]; fx(m).mediaId = "vid_scene_3"; });
add("multilanguage-required", "sound tracks of two languages, multiLanguage required", (m) => { audio(m, 1).language = "en-US"; m.requiredFeatures = ["multiLanguage"]; });
add("multilanguage-same-language", "every sound track names the one language", (m) => { audio(m, 1).language = "de-DE"; audio(m, 2).language = "de-DE"; });
add("multilanguage-case", "sound track languages that differ in case only", (m) => { audio(m, 1).language = "de-de"; m.optionalFeatures.push("multiLanguage"); });
add("picture-track-language", "a language on the picture track counts for nothing", (m) => { base(m).language = "en-US"; });
add("media-absent", "a project without media, files and items", (m) => { delete m.media; m.files = []; base(m).items = []; delete base(m).transitions; tl(m).tracks.length = 1; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("media-empty", "the same with an empty media list", (m) => { m.media = []; m.files = []; base(m).items = []; delete base(m).transitions; tl(m).tracks.length = 1; m.optionalFeatures = ["captionStyles.wordEmphasis", "loudness"]; });
add("emphasis-without-captions-cues", "word emphasis on a track without cues", (m) => { cap(m).cues = []; });
add("item-refs-without-lists", "an item names a shot and the timeline lists no shots", (m) => { delete tl(m).shots; items(m)[0].shotId = "sht_9"; });
add("shot-scene-without-scenes", "a shot names a scene and the timeline lists no scenes", (m) => { delete tl(m).scenes; });
add("scenes-empty-list", "items name scenes and the scenes list is empty", (m) => { tl(m).scenes = []; });

// ------------------------------------------------------------------- random

// node reference.mjs <checkout> --random <count> <seed> <out.json>
//
// replaces the cases above by random mutations of the example and writes them, with
// the reference verdicts, to <out.json>. Nothing next to this file is written. The
// Rust corpus tests read that file instead of reference/corpus.json when the
// environment variable CT_PROJECT_CUT_CORPUS names it. The mutations stay clear of
// the divergences named above, so every difference such a run shows is a finding.
const random = args.indexOf("--random");
if (random >= 0) {
  const [count, seed, out] = [Number(args[random + 1]), Number(args[random + 2]), args[random + 3]];
  assert.ok(count > 0 && Number.isInteger(seed) && out, "--random <count> <seed> <out.json>");
  let state = seed | 0;
  const rnd = () => { // mulberry32
    state = (state + 0x6d2b79f5) | 0;
    let t = Math.imul(state ^ (state >>> 15), 1 | state);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
  const pick = (list) => list[Math.floor(rnd() * list.length)];
  const numbers = (v) => [0, 1, v + 1, v - 1, v + FRAME, v - FRAME, v + SAMPLE, v - SAMPLE, 2 * v, Math.floor(v / 2), FL / 2, 2 * FL, 6 * FL, DAY, DAY + 1, MAX, -1, 0.5, 0.9, -96, -6, 48, 25, 30, 90, 160, 44100, 48000];
  const strings = ["s1", "s2", "s3", "n1", "fx1", "vid_scene_1", "vid_scene_2", "aud_n1", "aud_music", "scn_1", "sht_1", "cap_de", "trk_base", "x", "", "video", "audio", "base", "overlay", "narration", "music", "crossfade", "fadeThroughBlack", "slide", "zoom", "preroll", "stillFrame", "left", "color", "none", "pill", "wobble", "de-DE", "en", "#FFFFFF", "#fff", "synthetic", "unknown", "declaredNonSynthetic", "ai-voice", "ai-new", "yes", "unreviewed", "media/music.wav", "media/scene-1.mp4", "media/new.bin", "Hallo Welt.", "Größe", "2026-02-30T10:12:00Z", "1.0", "1.1"];
  const features = ["transitions.dissolve", "transitions.motion", "transitions.clockWipe", "captionStyles.wordEmphasis", "captionStyles.background", "captionStyles.font", "loudness", "multiLanguage", "overlays", "audioMix", "playback.speed", "playback.hold", "vendor.new"];
  const members = [
    ["opacity", 0.5], ["opacity", [{ t: 0, value: 1, easing: "linear" }, { t: FRAME, value: 0 }]], ["sourceRect", { x: 0, y: 0, w: 160, h: 90 }], ["sourceRect", { x: 1, y: 0, w: 160, h: 90 }],
    ["playback", {}], ["playback", { speed: { num: 1, den: 2 } }], ["playback", { reverse: true }], ["hidden", true], ["muted", true], ["gainDb", -3], ["gainDb", -96], ["fadeIn", FRAME], ["fadeOut", 3 * FL],
    ["sourceIn", FRAME], ["sourceIn", 0], ["language", "en-US"], ["audioStream", 0], ["audioStream", 1], ["mask", { type: "none" }], ["mask", { type: "ellipse" }], ["fit", "cover"], ["rect", { x: 0, y: 0, w: 80, h: 45 }], ["rotation", 10],
    ["extensions", { "org.example": { extensions: { inner: 1 } } }], ["unknownMember", 1], ["name", "A name"], ["hint", "a hint"], ["sceneId", "scn_9"], ["shotId", "sht_1"], ["id", "s1"], ["id", "new_id"],
    ["markers", []], ["markers", [{ id: "mrk_1", time: FL, label: "M" }]], ["loudness", { integratedLufs: -16, truePeakDbtp: -1.5, loudnessRange: 11 }], ["renderMediaId", "vid_scene_1"], ["transcripts", []],
    ["segments", [{ stream: 0, start: 0, duration: FL, reasons: ["ai-voice"] }]], ["segments", [{ stream: "video", start: FL, duration: FL, reasons: ["ai-image"] }]], ["segmentsComplete", true], ["assertedBy", { kind: "user", name: "N" }],
    ["reviewedBy", { name: "N", reviewedAt: "2026-11-05T10:00:00Z" }], ["background", { type: "none" }], ["background", { type: "glow" }], ["shadowOpacity", 0.5], ["fontMediaId", "vid_scene_1"], ["highlightColor", "#000000"], ["wordEmphasis", "none"], ["presetHint", "p"],
    ["words", [{ bytes: [0, 1] }]], ["at", FL], ["start", 0], ["end", FL], ["duration", FRAME], ["mode", "stillFrame"], ["direction", "left"], ["outDuration", FRAME], ["inDuration", FRAME], ["text", "Text"], ["confidence", 1], ["title", "T"], ["licensePath", "media/music.wav"], ["attribution", "a"],
  ];
  const mutateOnce = (m) => {
    const all = [];
    (function walk(v, top) {
      if (v === null || typeof v !== "object") return;
      for (const k of Object.keys(v)) {
        if (!(top && (k === "kind" || k === "version"))) all.push([v, k]);
        walk(v[k], false);
      }
    })(m, true);
    const [parent, key] = pick(all);
    const v = parent[key];
    const roll = rnd();
    if (roll < 0.12) {
      if (Array.isArray(parent)) parent.splice(Number(key), 1);
      else delete parent[key];
    } else if (typeof v === "number") parent[key] = pick(numbers(v));
    else if (typeof v === "string") parent[key] = pick(strings);
    else if (typeof v === "boolean") parent[key] = roll < 0.9 ? !v : "yes";
    else if (Array.isArray(v)) {
      if (v.length === 0 || roll < 0.3) v.push(v.length ? structuredClone(pick(v)) : pick(strings));
      else if (roll < 0.6 && v.length > 1) { const i = Math.floor(rnd() * (v.length - 1)); [v[i], v[i + 1]] = [v[i + 1], v[i]]; }
      else if (roll < 0.8) v.length = 0;
      else parent[key] = pick(members)[1];
    } else if (v !== null) {
      const [name, value] = pick(members);
      v[name] = structuredClone(value);
    }
  };
  cases.length = 0;
  for (let n = 0; n < count; n++) {
    add(`random-${seed}-${n}`, "random mutations", (m) => {
      for (let steps = 1 + Math.floor(rnd() * 3); steps > 0; steps--) mutateOnce(m);
      if (rnd() < 0.2) m.version = "1.1";
      if (rnd() < 0.15 && Array.isArray(m.optionalFeatures)) m.optionalFeatures.push(pick(features));
      if (rnd() < 0.05 && Array.isArray(m.requiredFeatures)) m.requiredFeatures.push(pick(features));
    });
  }
}

// ------------------------------------------------------------------- record

const baseCompact = JSON.stringify(JSON.parse(baseText));
// Strings, the characters of the JSON grammar, and whatever stands between them.
const tokens = (text) => text.match(/"(?:[^"\\]|\\.)*"|[,:{}[\]]|[^",:{}[\]]+|"/g) ?? [];
const bytesOf = (text) => Buffer.byteLength(text, "utf8");

/**
 * `text` as edits of `base`: `[offset, length, insert]` replaces `length` bytes at
 * byte `offset` of the base, in ascending order. The edits follow a longest common
 * subsequence of the two texts' tokens.
 */
function edits(base, text) {
  const baseTokens = tokens(base);
  const next = tokens(text);
  assert.equal(next.join(""), text, "the tokens cover the text");
  let head = 0;
  while (head < next.length && head < baseTokens.length && next[head] === baseTokens[head]) head++;
  let tail = 0;
  while (tail < next.length - head && tail < baseTokens.length - head && next[next.length - 1 - tail] === baseTokens[baseTokens.length - 1 - tail]) tail++;
  const a = baseTokens.slice(head, baseTokens.length - tail);
  const b = next.slice(head, next.length - tail);
  // common[i][j]: the length of a longest common subsequence of a[i..] and b[j..].
  const width = b.length + 1;
  const common = new Uint16Array((a.length + 1) * width);
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      common[i * width + j] = a[i] === b[j] ? common[(i + 1) * width + j + 1] + 1 : Math.max(common[(i + 1) * width + j], common[i * width + j + 1]);
    }
  }
  const out = [];
  let offset = bytesOf(baseTokens.slice(0, head).join(""));
  const change = (drop, insert) => {
    const last = out.at(-1);
    if (last && last[0] + last[1] === offset) {
      last[1] += bytesOf(drop);
      last[2] += insert;
    } else out.push([offset, bytesOf(drop), insert]);
    offset += bytesOf(drop);
  };
  let i = 0;
  let j = 0;
  while (i < a.length || j < b.length) {
    if (i < a.length && j < b.length && a[i] === b[j]) {
      offset += bytesOf(a[i]);
      i++;
      j++;
    } else if (j < b.length && (i === a.length || common[i * width + j + 1] >= common[(i + 1) * width + j])) change("", b[j++]);
    else change(a[i++], "");
  }
  // Apply them the way the Rust tests do, and compare.
  const bytes = Buffer.from(base, "utf8");
  const parts = [];
  let at = 0;
  for (const [start, length, insert] of out) {
    parts.push(bytes.subarray(at, start), Buffer.from(insert, "utf8"));
    at = start + length;
  }
  parts.push(bytes.subarray(at));
  assert.ok(Buffer.concat(parts).equals(Buffer.from(text, "utf8")), "the edits reproduce the case");
  return out;
}

// For the example these are the four ranges of A1-R6.
const markingsOf = (manifest) => {
  const d = manifest.timeline.duration;
  const third = Math.floor((2 * d) / 3);
  const narration = manifest.timeline.tracks.filter((t) => t.kind === "audio" && t.role === "narration").map((t) => t.id);
  return [
    { start: 0, end: d, mutedTracks: [] },
    { start: third, end: d, mutedTracks: [] },
    { start: Math.floor((7 * d) / 12), end: third, mutedTracks: [] },
    { start: 0, end: d, mutedTracks: narration },
  ].map((range) => ({ ...range, marking: referenceMarking(manifest, range) }));
};
const baseImport = JSON.stringify(referenceImport(JSON.parse(baseText)));
const baseMarkings = markingsOf(JSON.parse(baseText));

const corpus = cases.map((c) => {
  const bytes = Buffer.from(c.text, "utf8");
  let reference;
  try {
    const { report } = validateManifestBytes(bytes, { profile: PROFILE });
    reference = { valid: report.valid, accepted: report.accepted, errors: report.codes("error"), warnings: report.codes("warning") };
  } catch (e) {
    reference = { crashed: `${e.name}: ${e.message}` };
  }
  const out = { name: c.name, about: c.about, outside: c.outside, reference };
  if (c.divergence) out.divergence = c.divergence;
  if (reference.accepted) {
    const manifest = JSON.parse(c.text);
    try {
      out.importEdits = edits(baseImport, JSON.stringify(referenceImport(manifest)));
      const markings = markingsOf(manifest);
      // Most accepted variants mark exactly like the example.
      out.markings = JSON.stringify(markings) === JSON.stringify(baseMarkings) ? "unchanged" : markings;
    } catch (e) {
      out.importCrashed = `${e.name}: ${e.message}`;
    }
  }
  out.edits = edits(baseCompact, c.text);
  return out;
});

const header = { source: "Scene-Package-Spec", commit: PINNED, profile: PROFILE.name, writtenBy: "reference.mjs" };
const lines = (list) => `[\n${list.map((x) => `    ${JSON.stringify(x)}`).join(",\n")}\n  ]`;
const corpusText = `{
  "header": ${JSON.stringify(header)},
  "base": ${JSON.stringify(baseCompact)},
  "baseImport": ${JSON.stringify(baseImport)},
  "baseMarkings": ${JSON.stringify(baseMarkings)},
  "cases": ${lines(corpus)}
}
`;
if (random >= 0) {
  writeFileSync(args[random + 3], corpusText);
  const tally = {};
  for (const c of corpus) {
    const r = c.reference;
    const key = r.crashed ? "crashed" : `${r.valid ? (r.accepted ? "accepted" : "refused") : "invalid"} ${r.errors.join(",")}`;
    tally[key] = (tally[key] ?? 0) + 1;
  }
  for (const [key, n] of Object.entries(tally).sort((a, b) => b[1] - a[1])) console.log(String(n).padStart(6), key);
  process.exit(0);
}
mkdirSync(join(here, "reference"), { recursive: true });
writeFileSync(join(here, "reference/examples.json"), `{\n  "header": ${JSON.stringify(header)},\n  "examples": ${lines(examples)}\n}\n`);
writeFileSync(join(here, "reference/corpus.json"), corpusText);

const state = (r) => (r.crashed ? "CRASHED" : r.valid ? (r.accepted ? "accepted" : "refused") : "invalid");
for (const c of corpus) {
  const r = c.reference;
  console.log(`${state(r).padEnd(9)} ${c.name.padEnd(40)} ${(r.errors ?? []).join(",")}${r.warnings?.length ? `  [${r.warnings.join(",")}]` : ""}${c.outside ? "  (outside)" : ""}${c.divergence ? "  (divergence)" : ""}${c.importCrashed ? `  import: ${c.importCrashed}` : ""}`);
}
const count = (f) => corpus.filter(f).length;
console.log(`\n${examples.length} examples, ${examples.filter((e) => e.copied).length} of them copied; ${corpus.length} corpus cases, ${count((c) => !c.outside)} inside the subset, ${count((c) => c.reference.accepted)} accepted, ${count((c) => c.divergence)} marked as divergence (reference ${PINNED}, checkout at ${checkout})`);
