# Offline word and filler timing comparison

Run on two approved local UTF-8 JSON files. The scorer prints a JSON report with
SHA-256 identities for the exact inputs. It reads only those files and uses
Python's standard library.

```text
python -B tools/transcript_acceptance/score.py reference.json predictions.json
python -B -m unittest discover -s tools/transcript_acceptance -p test_score.py
```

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
