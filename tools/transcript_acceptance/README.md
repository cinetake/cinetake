# Offline word and filler timing comparison

These tools measure word boundaries and filler cuts (P4/E22/U8) on independently
annotated DE/EN speech against frozen gates. They read only the named local
UTF-8 JSON files, use Python's standard library and never replace an existing
output file. `score.py` prints the raw comparison without gates:

```text
python -B tools/transcript_acceptance/score.py reference.json predictions.json
```

Run the tests with:

```text
python -B -m unittest discover -s tools/transcript_acceptance -p "test_*.py"
```

## Acceptance workflow

1. Two annotators label the same clips independently in version-2 reference
   files (`"role": "annotator"`). Compare them and list items for adjudication:

   ```text
   python -B tools/transcript_acceptance/agreement.py a.json b.json --tolerance-ms 20
   ```

2. Write the adjudicated reference (`"role": "adjudicated"`) with the same clips.
   Review `gates.v1.json`. It holds the proposed pilot thresholds from the
   closeout document, and the owner may change them before freezing. Freeze
   the gates, references and held-out windows **before any inference**:

   ```text
   python -B tools/transcript_acceptance/freeze.py --gates tools/transcript_acceptance/gates.v1.json      --adjudicated adjudicated.json --annotator a.json --annotator b.json --out freeze.json
   ```

   The freeze record names each input by SHA-256. It also records annotator
   agreement, the corpus check and the held-out clip windows without any labels.

3. Produce predictions for the held-out windows. For Cinetake's current saved
   transcripts, import each source, transcribe it with word points, save the
   project and run the read-only exporter:

   ```text
   cinetake-cli word-timing-predictions freeze.json project.ctproj predictions.json
   ```

   It matches a window to the saved transcript whose source-file SHA-256 and
   global audio stream index agree. The transcript language must equal the
   window's language. Each saved word point becomes a `word` point. A word that the
   transcript panel flags as a possible filler (`uh`/`um`, `äh`/`ähm`) is also
   emitted as a `filler` point. Source time t maps to sample floor(t · rate),
   with sample 0 at source time 0. The annotations must use the same origin, so
   check it on one known event first.

4. Evaluate against the freeze:

   ```text
   python -B tools/transcript_acceptance/evaluate.py --freeze freeze.json      --gates tools/transcript_acceptance/gates.v1.json --reference adjudicated.json      --predictions predictions.json --out report.json --listening listen.csv
   ```

   Changed gates, reference or held-out windows produce exit 2 and no report.
   The verdict is `GATES_PASSED` (exit 0), or `FAILED` or `INCOMPLETE` (exit 1).
   `INCOMPLETE` means an insufficient corpus or a gate that could not be measured,
   with no gate failing. Every verdict keeps `listening_required: true`. Use
   `listen.csv` to hear each offered filler cut interval and record the result.
   The tools do not judge audible joins, trim/speed mapping, locked-partner
   refusal or Undo. Those stay manual acceptance steps.

## Gates (`gates.v1.json`)

All thresholds are integers and are compared exactly. Precision and recall are
percentages, and timing limits are inclusive milliseconds. Each language and kind
is judged separately:

- precision ≥ 95 %, recall ≥ 90 %, p95 absolute onset and end error ≤ 75 ms;
- for fillers, at most 0 offered cut intervals touching protected speech
  (`adjacent_speech` and difficult negatives);
- per language in the held-out split: at least 12 speakers, 120 positive words,
  120 positive fillers and 120 difficult negatives;
- at least two independent annotations, and disjoint speakers and recordings
  between the held-out and development splits.

A gate with no data is `NOT_MEASURABLE`, for example precision without offers.
Point offers have no word end and propose no cut interval. Their end-error and
adjacent-speech gates are therefore `NOT_MEASURABLE`. The current saved word
points can therefore reach `INCOMPLETE` at best. That is an expected result,
not an error.

## Input version 1

The same unique clip IDs must appear in both files, even if a clip produces no
events. Each clip declares an opaque recording ID, the global selected audio
stream index, the recognition language (`de` or `en`), sample rate and span.
These must agree between files. Attach the source-byte and annotation provenance
to the evaluation separately. IDs are case-sensitive and use 1–128 ASCII
letters, digits, underscores, dots, hyphens or colons. Event and refusal IDs
are unique within their clip and file.

Each `span` is a pair of signed integer coordinates `[start, end)` in the
selected recording stream's common source-sample basis. Both files use the
same origin. The clip span establishes the evaluation bounds in that basis.
Every event and speech annotation must lie inside the clip with positive
duration. Use the independently declared decoded sample clock, before any
timeline trim, speed or source-offset mapping. Use separate IDs and explicit
spans for distinct evaluation windows of one recording.

Example reference with a filler and a separately annotated neighboring word:

```json
{
  "version": 1,
  "clips": [{
    "id": "en-01",
    "recording_id": "source-01",
    "stream_index": 2,
    "language": "en",
    "sample_rate_hz": 16000,
    "span": [16000, 32000],
    "events": [{"id": "r1", "kind": "filler", "span": [19200, 20000]}],
    "adjacent_speech": [[20000, 20320]]
  }]
}
```

Example predictions with one offered interval and one explicit refusal:

```json
{
  "version": 1,
  "clips": [{
    "id": "en-01",
    "recording_id": "source-01",
    "stream_index": 2,
    "language": "en",
    "sample_rate_hz": 16000,
    "span": [16000, 32000],
    "events": [{"id": "p1", "kind": "filler", "span": [19168, 20032]}],
    "refusals": [{"id": "p2", "kind": "filler", "reason": "native_refusal"}]
  }]
}
```

Both event lists accept `word` and `filler`. A filler proposal is a proposed
cut interval. A word event is a temporal detection. Reference rows use
`adjacent_speech` to mark protected neighboring and ordinary speech; it can
be an empty list where the independent annotation found none. Prediction rows
use `refusals` for explicit abstentions with an opaque reason code and no
interval. Use empty lists when a file has no events, refusals or speech
annotations for that clip.

## Input version 2

Version 2 keeps the clip fields of version 1. A reference adds a top-level
`annotation` (`role` is `annotator` or `adjudicated`, plus an opaque
`annotator_id`) and `recordings`. Each recording has an ID, the lowercase
SHA-256 of the source file and an opaque rights-clearance ID. Each reference
clip adds `speaker_id`, `split` (`held_out` or `development`) and `controls`.
Controls are difficult negatives: ordinary speech that resembles a filler, such
as German “ähnlich” or English “um” as a word. A control has an `id` and a `span`,
and its ID is unique among the clip's events and controls.

```json
{
  "version": 2,
  "annotation": {"role": "adjudicated", "annotator_id": "adj-1"},
  "recordings": [{"id": "source-01", "source_sha256": "<64 hex>",
                  "rights_clearance": "clearance-7"}],
  "clips": [{
    "id": "en-01", "recording_id": "source-01", "stream_index": 2, "language": "en",
    "sample_rate_hz": 16000, "span": [16000, 32000],
    "speaker_id": "spk-03", "split": "held_out",
    "events": [{"id": "r1", "kind": "filler", "span": [19200, 20000]}],
    "controls": [{"id": "c1", "span": [24000, 25600]}],
    "adjacent_speech": [[20000, 20320]]
  }]
}
```

Version-2 predictions add a top-level opaque `producer` ID. An event offers
either a `span` or a single `point`, a source sample inside the clip. A point
matches a reference event that contains it, as the one-sample span
`[point, point + 1)`. It reports an onset error but no end error, and it never
counts as a cut into protected speech. Reference and predictions must use the
same version.

## Scoring

- Within a clip and kind, matching requires at least one shared sample.
  Choose the one-to-one assignment with the largest number of matches,
  then the largest summed intersection. Disjoint time groups are solved
  separately. Equal solutions use deterministic assignment traversal after
  sorting spans by start, end and ID. In competing cases, an overlap-first
  greedy choice could strand a second valid match. The generated tests cover
  that case and verify preference for the larger overlap at equal count.
- Reports show matched IDs and signed predicted-minus-reference onset and end
  errors in samples. An unmatched proposal is a false match in this temporal
  comparison. An unmatched reference is a miss. Refusals are counted separately
  and leave any unmatched references in the recall denominator. DE and EN
  have separate word and filler counts. Precision uses all offered events.
  Recall uses all reference events. Empty denominators produce JSON null.
- Onset/end p95 use absolute matched errors. Sort exact rational elapsed
  times across sample rates, pick the nearest-ranked observation
  at `ceil(0.95 * n)`, then express it in milliseconds. A group without matches
  produces null. The report retains sample-level measurements.
- Any offered filler cut can touch adjacent speech, including an unmatched
  proposal. Count the intersection with the union of protected reference spans
  so overlapping annotations do not double-count samples. The example above
  reports a 32-sample spill despite a temporal match.
- In version 2, difficult negatives count as protected speech. The report
  also lists each control touched by any filler offer, including point offers,
  as `difficult_negatives_offered`.
- Invalid input, duplicate JSON keys, inconsistent source clocks and exceeded
  work bounds produce exit 2 and no report. Files are limited to 16 MiB each.
  Matching accepts up to 25 million assignment work units across the report,
  estimated per connected group as the square of the smaller event count
  times the larger. Freeze shorter evaluation clips before inference if needed.

A match establishes temporal overlap. It does not establish transcript
equality, correct filler classification in context or a safe audible join.
Run the separately agreed acceptance criteria on independently annotated
held-out speech and listen to proposed joins. The generated fixtures establish
scorer behavior only.
