# Test data of the `project-cut-1` reader

Everything here comes from the Scene Package format repository (`Scene-Package-Spec`)
at commit `745ab03` (draft 0.4.10), or was recorded from its reference validator at
that commit. The reader's tests read these files; nothing here is built into the
application.

## Copies

`examples/` holds unchanged copies of the format repository's `examples/`:

- `expected.json` and `contract/a1-import.json` (the reference import of the example);
- every manifest of kind `project`, every manifest that fails before its kind is
  known (strict JSON, schema), and one manifest of each other kind;
- five packages: `project-cut` (the accepted example), `zip64-data-descriptor` (a
  layout the two readers' dialects decide differently), `shotlist` (another kind),
  `zip-deflate-and-directories` (deflated media and directory entries) and
  `bad-descriptor-mismatch` (an archive the directory stage rejects).

The other 47 package examples of kind `project`, or failing before their kind is
known, are not copied: together they are 10 MB of the same media. Their reference
verdicts and SHA-256 digests are recorded all the same, and the package test runs
them from a checkout of the format repository when asked to:

```
CT_SCENE_PACKAGE_SPEC=<checkout> cargo test -p ct-app --lib scene_package::project::
```

A file of that checkout whose digest is not the recorded one stops the test.

The format repository licenses its schema, validator, tools and examples under the MIT
licence; its text is in `LICENSE` beside this file. The specification text is under
CC BY 4.0 and is not copied here.

`.gitattributes` switches end-of-line conversion off for this directory: some
fixtures are invalid UTF-8 or carry a byte order mark on purpose, and packages are
compared with the digests their manifests list.

## Recorded reference verdicts

`reference.mjs` runs the format repository's validator under `--profile project-cut-1`
and its reference import (`tools/lib/a1-reference.mjs`) and writes:

- `reference/examples.json`: kind, validity, acceptance, the error and warning codes
  and the digest of every example named above, copied or not;
- `reference/corpus.json`: the differential corpus. Each case is a mutated variant of
  `examples/manifests/valid/project-cut.json` with the verdict of the reference, and
  for an accepted manifest the reference import and four reference markings.

To record again, with Node 22 or later and `npm ci` done in the checkout:

```
node reference.mjs <path to the Scene-Package-Spec checkout>          # verify copies, record
node reference.mjs <path to the Scene-Package-Spec checkout> --copy   # refresh the copies first
```

The script stops when the checkout's validator, schema, reference tools or examples
differ from the pinned commit. A newer format draft is then a decision of its own:
move the pin in the script, read what changed, and bring the reader along.

A corpus case stores its manifest as edits of the example serialized without
whitespace (`base`): `[offset, length, insert]` replaces `length` bytes at byte
`offset` of the base, in ascending order. Its reference import is stored the same way
against the import of the example (`baseImport`); `markings` of `"unchanged"` are
those of the example (`baseMarkings`). `outside` marks a case that leaves the subset
of the profile (overlay tracks, stills, image sequences, keyframes, playback options,
transcripts, a finished render).

## A random differential run

The corpus is written by hand, case by case. For a wider look, the script also
mutates the example at random and records the reference verdicts into a file of the
same form, which the corpus tests read instead when `CT_PROJECT_CUT_CORPUS` names it:

```
node reference.mjs <checkout> --random 8000 1 <out.json>      # count, seed, output
CT_PROJECT_CUT_CORPUS=<out.json> cargo test -p ct-app --lib scene_package::project::
```

Nothing is written into this directory by such a run.

## The media check

The media verdict (`media.rs`, MED-001 to MED-013) and the confined process that
measures the media (`confined.rs`) are tested with `examples/packages/project-cut.scenepkg`
and with variants the tests build from it: a file replaced, a number of the manifest
changed, the inventory recomputed. Nothing more is stored here for them.

The format's own media negatives that concern video and sound
(`bad-disguised-playlist`, `bad-wav-float`, `bad-wav-duration`,
`bad-external-data-reference`) are packages of kinds or with media the profile refuses
before any medium is read. With `CT_SCENE_PACKAGE_SPEC` set, the evidence test takes
the offending file of each from the checkout, puts it in place of a file of the example,
and requires the code `examples/expected.json` lists for that example. The negatives
about stills and fonts (`bad-dimension-mismatch`, `bad-alpha-mismatch`,
`bad-oversized-image`, `bad-font-collection`, `harness-font-family-mismatch`) have no
counterpart: `project-cut-1` admits neither, so MED-003 and MED-011 are not implemented.

The verdict has no difference from the reference validator on these examples. It sees
more than the reference, which reads headers: every stream is decoded to its end, so
a clip that ends early or holds damage fails (MED-004, MED-012) where the header alone
would pass.

One test measures instead of asserting, and is run by hand:

```
CT_SCENE_MEDIA_CLIP=<video file> [CT_SCENE_MEDIA_CLI=<console binary>] \
  cargo test -p ct-app --lib confined_media_check_measurement -- --ignored --nocapture
```

## The import

The import of a package as a project folder (`job.rs`, `adapter.rs`, `copies.rs`,
`controller.rs`) is tested with the example package and with variants built from it,
like the media check. Three things come from outside this directory, each only when
it is named:

- The colour evidence makes its own clips with the FFmpeg program of the SDK
  (`FFMPEG_DIR/bin/ffmpeg.exe`, else the first one on `PATH`): stripes that rise to
  pure red, green and blue, undescribed and described as BT.709, small and large.
- `CT_SCENE_PACKAGE_INT02=<fine-cut-e2e.scenepkg>` runs a package that Cineplot's own
  package job wrote through the whole import and says what the project then holds. The
  package belongs to the planning repository and is not copied here; the test stops
  when its SHA-256 is not the recorded one.
- `CT_SCENE_PACKAGE_INT02_PACKAGE=<int02.scenepkg>` does the same with the package of
  the INT-02 run itself, and holds it against what Cineplot says it put into it: a
  crossfade in `stillFrame` mode (which falls back to a cut), a fade through black of
  fifteen frames each way, caption cues with and without words. Not copied here
  either; the test stops when its size or SHA-256 is not the recorded one.
- `CT_SCENE_IMPORT_PARENT=<folder>` runs the example's import in a folder of the
  test's own inside the named one, with the access rules that folder has: for folders
  outside the user's own, where the user may modify files and no more. No rule is
  changed there, and the test removes its folder again.
- One more test measures and is run by hand. `CT_SCENE_IMPORT_CLIPS` names a directory
  with `scene-1.mp4`, `scene-2.mp4` and `scene-3.mp4` (1920x1080 at 30 frames per
  second; twenty seconds, twenty and a half, twenty), `CT_SCENE_IMPORT_KEEP` a
  directory that keeps the project folders, `CT_SCENE_MEDIA_CLI` the console binary:

```
cargo test -p ct-app --lib import_measurement -- --ignored --nocapture
```

## Where the reader deliberately decides otherwise

A case with a `divergence` records a decision of the reference validator that the
reader does not follow, why, and what the reader reports instead. The test requires
both: the reader's own verdict, and that the reference still differs. One is left:

| Case | Reference | Reader |
| --- | --- | --- |
| `kind-shotlist` | checks the other kind completely (here SCH-001) | checks the members all kinds share and refuses the kind (PRF-001) without certifying it, as `shotlist-meta-1` does for kinds other than its own |

The import plan has no difference from the reference import.
