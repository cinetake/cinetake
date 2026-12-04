"""Compare independent source-sample annotations with offered temporal predictions."""

import argparse
from bisect import bisect_right
from collections import Counter
from dataclasses import dataclass
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import re
import sys

KINDS = ("word", "filler")
LANGUAGES = ("de", "en")
SPLITS = ("held_out", "development")
ROLES = ("annotator", "adjudicated")
MAX_INPUT_BYTES = 16 * 1024 * 1024
MAX_ASSIGNMENT_WORK = 25_000_000
ID = re.compile(r"[A-Za-z0-9_.:-]{1,128}")
SHA256 = re.compile(r"[0-9a-f]{64}")
Span = tuple[int, int]


@dataclass(frozen=True)
class Event:
    id: str
    kind: str
    span: Span
    # A version-2 prediction may offer a single source sample instead of an
    # interval. It matches as the one-sample span [point, point + 1) and has
    # an onset but no end measurement or cut interval.
    point: bool = False


@dataclass(frozen=True)
class Clip:
    recording: str
    stream: int
    language: str
    sample_rate: int
    span: Span
    events: tuple[Event, ...]
    adjacent_speech: tuple[Span, ...]
    refusals: tuple[tuple[str, str, str], ...]
    speaker: str | None = None
    split: str | None = None
    controls: tuple[tuple[str, Span], ...] = ()


@dataclass(frozen=True)
class Document:
    version: int
    clips: dict
    # Version-2 reference only: {"role", "annotator_id"} and recording hashes.
    annotation: dict | None = None
    recordings: dict | None = None
    # Version-2 predictions only: an opaque producer ID.
    producer: str | None = None


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fields(value, keys, context):
    require(isinstance(value, dict) and set(value) == set(keys.split()),
            f"{context}: unexpected or missing fields")


def sequence(value, context):
    require(isinstance(value, list), f"{context}: expected an array")
    return value


def identifier(value, context):
    require(isinstance(value, str) and ID.fullmatch(value), f"{context}: invalid ID")
    return value


def span(value, context):
    require(isinstance(value, list) and len(value) == 2
            and all(type(n) is int and -(2**63) <= n < 2**63 for n in value)
            and value[0] < value[1], f"{context}: expected a positive half-open sample span")
    return tuple(value)


def within(value, source, context):
    result = span(value, context)
    require(source[0] <= result[0] and result[1] <= source[1],
            f"{context}: span outside declared clip")
    return result


def point_within(value, source, context):
    require(type(value) is int and source[0] <= value < source[1],
            f"{context}: point outside declared clip")
    return (value, value + 1)


def header(document, reference):
    """Validate the version-specific top level; return its extra fields."""
    require(isinstance(document, dict) and type(document.get("version")) is int
            and document["version"] in (1, 2), "document: expected version 1 or 2")
    version = document["version"]
    if version == 1:
        fields(document, "version clips", "document")
        return version, None, None, None
    if not reference:
        fields(document, "version producer clips", "document")
        return version, None, None, identifier(document["producer"], "producer")
    fields(document, "version annotation recordings clips", "document")
    annotation = document["annotation"]
    fields(annotation, "role annotator_id", "annotation")
    require(annotation["role"] in ROLES, "annotation: invalid role")
    annotation = {"role": annotation["role"],
                  "annotator_id": identifier(annotation["annotator_id"], "annotator")}
    recordings = {}
    for row in sequence(document["recordings"], "recordings"):
        fields(row, "id source_sha256 rights_clearance", "recording")
        recording = identifier(row["id"], "recording")
        require(recording not in recordings, "duplicate recording ID")
        require(isinstance(row["source_sha256"], str) and SHA256.fullmatch(row["source_sha256"]),
                "recording: expected a lowercase SHA-256 of the source file")
        recordings[recording] = {
            "source_sha256": row["source_sha256"],
            "rights_clearance": identifier(row["rights_clearance"], "rights clearance"),
        }
    require(recordings, "at least one recording is required")
    return version, annotation, recordings, None


def parse(document, reference):
    version, annotation, recordings, producer = header(document, reference)
    clips = {}
    tail = "adjacent_speech" if reference else "refusals"
    extra = " speaker_id split controls" if reference and version == 2 else ""
    for row in sequence(document["clips"], "clips"):
        fields(row, "id recording_id stream_index language sample_rate_hz span events "
               + tail + extra, "clip")
        clip_id = identifier(row["id"], "clip")
        require(clip_id not in clips, "duplicate clip ID")
        recording = identifier(row["recording_id"], "recording")
        require(recordings is None or recording in recordings,
                f"{clip_id}: recording is not declared")
        stream = row["stream_index"]
        require(type(stream) is int and 0 <= stream < 2**31, "invalid global stream index")
        base = row["sample_rate_hz"]
        require(type(base) is int and 0 < base < 2**31, "invalid sample rate")
        require(row["language"] in LANGUAGES, "invalid language")
        source = span(row["span"], "source")
        events = []
        refusals = []
        ids = set()
        points = not reference and version == 2
        for event in sequence(row["events"], "events"):
            require(isinstance(event, dict), "event: expected an object")
            is_point = points and "point" in event
            fields(event, "id kind " + ("point" if is_point else "span"), "event")
            event_id = identifier(event["id"], "event")
            require(event_id not in ids, "duplicate event ID")
            ids.add(event_id)
            require(event["kind"] in KINDS, "invalid event kind")
            bounds = (point_within(event["point"], source, "event") if is_point
                      else within(event["span"], source, "event"))
            events.append(Event(event_id, event["kind"], bounds, is_point))
        adjacent = ()
        speaker = split = None
        controls = []
        if extra:
            speaker = identifier(row["speaker_id"], "speaker")
            require(row["split"] in SPLITS, "invalid split")
            split = row["split"]
            for control in sequence(row["controls"], "controls"):
                fields(control, "id span", "control")
                control_id = identifier(control["id"], "control")
                require(control_id not in ids, "duplicate event/control ID")
                ids.add(control_id)
                controls.append((control_id, within(control["span"], source, "control")))
        if reference:
            adjacent = tuple(within(s, source, "adjacent speech")
                             for s in sequence(row[tail], tail))
        else:
            for refusal in sequence(row[tail], tail):
                fields(refusal, "id kind reason", "refusal")
                event_id = identifier(refusal["id"], "refusal")
                require(event_id not in ids, "duplicate event/refusal ID")
                ids.add(event_id)
                require(refusal["kind"] in KINDS, "invalid refusal kind")
                reason = identifier(refusal["reason"], "refusal reason")
                refusals.append((event_id, refusal["kind"], reason))
        clips[clip_id] = Clip(recording, stream, row["language"], base, source, tuple(events),
                              adjacent, tuple(refusals), speaker, split, tuple(controls))
    require(clips, "at least one clip is required")
    return Document(version, clips, annotation, recordings, producer)


def intersection(a, b):
    return max(0, min(a[1], b[1]) - max(a[0], b[0]))


def groups(reference, predicted):
    """Split disjoint components without considering a touching edge overlap."""
    items = [(event, side) for side, events in enumerate((reference, predicted))
             for event in events]
    parts = ([], [])
    stop = None
    for event, side in sorted(items, key=lambda item: (item[0].span, item[0].id, item[1])):
        if stop is not None and event.span[0] >= stop:
            yield parts
            parts = ([], [])
            stop = None
        parts[side].append(event)
        stop = event.span[1] if stop is None else max(stop, event.span[1])
    yield parts


def minimum_assignment(cost):
    """Rectangular Hungarian assignment, one distinct column per row."""
    rows, cols = len(cost), len(cost[0])
    u = [0] * (rows + 1)
    v = [0] * (cols + 1)
    owner = [0] * (cols + 1)
    predecessor = [0] * (cols + 1)
    for row in range(1, rows + 1):
        owner[0] = row
        column = 0
        slack = [None] * (cols + 1)
        used = [False] * (cols + 1)
        while True:
            used[column] = True
            active = owner[column]
            step = None
            next_column = 0
            for col in range(1, cols + 1):
                if used[col]:
                    continue
                distance = cost[active - 1][col - 1] - u[active] - v[col]
                if slack[col] is None or distance < slack[col]:
                    slack[col] = distance
                    predecessor[col] = column
                if step is None or slack[col] < step:
                    step, next_column = slack[col], col
            for col in range(cols + 1):
                if used[col]:
                    u[owner[col]] += step
                    v[col] -= step
                else:
                    slack[col] -= step
            column = next_column
            if owner[column] == 0:
                break
        while column:
            previous = predecessor[column]
            owner[column] = owner[previous]
            column = previous
    return [(row - 1, col - 1) for col, row in enumerate(owner[1:], 1) if row]


def match(reference, predicted, work_left):
    matched = []
    for refs, preds in groups(reference, predicted):
        if not refs or not preds:
            continue
        swapped = len(refs) > len(preds)
        left, right = (preds, refs) if swapped else (refs, preds)
        work_left -= len(left) ** 2 * len(right)
        require(work_left >= 0, "assignment work limit exceeded; freeze shorter clips")
        # No assignment can sum more shared samples than all left-hand spans.
        # One extra positive match therefore outranks any overlap improvement.
        bonus = 1 + sum(event.span[1] - event.span[0] for event in left)
        costs = [[-(bonus + overlap) if (overlap := intersection(a.span, b.span))
                  else 0 for b in right] for a in left]
        for row, col in minimum_assignment(costs):
            if costs[row][col] < 0:
                a, b = left[row], right[col]
                matched.append((b, a) if swapped else (a, b))
    matched.sort(key=lambda pair: (pair[0].span, pair[0].id))
    return matched, work_left


def union(spans):
    merged = []
    for a, b in sorted(spans):
        if merged and a <= merged[-1][1]:
            merged[-1] = (merged[-1][0], max(b, merged[-1][1]))
        else:
            merged.append((a, b))
    return merged


class SpeechCoverage:
    def __init__(self, spans):
        merged = union(spans)
        self.starts = [a for a, _ in merged]
        self.ends = [b for _, b in merged]
        self.prefix = [0]
        for a, b in merged:
            self.prefix.append(self.prefix[-1] + b - a)

    def before(self, sample):
        index = bisect_right(self.ends, sample)
        partial = max(0, sample - self.starts[index]) if index < len(self.starts) else 0
        return self.prefix[index] + partial

    def intersection(self, span):
        return self.before(span[1]) - self.before(span[0])


def p95(values):
    """Nearest-rank 95th percentile as an exact Fraction, or None."""
    if not values:
        return None
    rated = sorted(values)
    rank = (95 * len(rated) + 99) // 100
    return rated[rank - 1]


def p95_ms(values):
    value = p95(values)
    return None if value is None else float(1000 * value)


def ratio(numerator, denominator):
    return Fraction(numerator, denominator) if denominator else None


def measures(details):
    """Exact measurements of one language/kind group, used by summaries and gates."""
    matches = sum(len(item["matches"]) for item in details)
    misses = sum(len(item["misses"]) for item in details)
    false_matches = sum(len(item["false_matches"]) for item in details)
    refusals = Counter(row["reason"] for item in details for row in item["refusals"])
    starts = [Fraction(abs(row["onset_error_samples"]), item["sample_rate_hz"])
              for item in details for row in item["matches"]]
    ends = [Fraction(abs(row["end_error_samples"]), item["sample_rate_hz"])
            for item in details for row in item["matches"]
            if row["end_error_samples"] is not None]
    controls = sum(item.get("difficult_negatives", 0) for item in details)
    offered = sum(len(item.get("difficult_negatives_offered", ())) for item in details)
    return {
        "matches": matches,
        "misses": misses,
        "false_matches": false_matches,
        "refusals": sum(refusals.values()),
        "refusal_reasons": dict(sorted(refusals.items())),
        "precision": ratio(matches, matches + false_matches),
        "recall": ratio(matches, matches + misses),
        "p95_onset": p95(starts),
        "p95_end": p95(ends),
        "end_measured_matches": len(ends),
        "point_offers": sum(item.get("point_offers", 0) for item in details),
        "interval_offers": sum(item.get("interval_offers", 0) for item in details),
        "offers_overlapping_adjacent_speech": sum(
            len(item["adjacent_speech_overlaps"]) for item in details),
        "difficult_negatives": controls,
        "difficult_negatives_offered": offered,
    }


def summarize(details, version=1):
    exact = measures(details)
    summary = {
        "matches": exact["matches"],
        "misses": exact["misses"],
        "false_matches": exact["false_matches"],
        "refusals": exact["refusals"],
        "refusal_reasons": exact["refusal_reasons"],
        "precision": None if exact["precision"] is None else float(exact["precision"]),
        "recall": None if exact["recall"] is None else float(exact["recall"]),
        "p95_absolute_onset_error_ms": (None if exact["p95_onset"] is None
                                        else float(1000 * exact["p95_onset"])),
        "p95_absolute_end_error_ms": (None if exact["p95_end"] is None
                                      else float(1000 * exact["p95_end"])),
        "offers_overlapping_adjacent_speech": exact["offers_overlapping_adjacent_speech"],
    }
    if version == 2:
        for key in ("end_measured_matches", "point_offers", "interval_offers",
                    "difficult_negatives", "difficult_negatives_offered"):
            summary[key] = exact[key]
    return summary


def score(reference, predicted, clip_ids=None):
    """Score parsed or raw documents; `clip_ids` restricts both to that set."""
    reference = reference if isinstance(reference, Document) else parse(reference, True)
    predicted = predicted if isinstance(predicted, Document) else parse(predicted, False)
    require(reference.version == predicted.version,
            "reference and prediction versions differ")
    version = reference.version
    if clip_ids is None:
        require(reference.clips.keys() == predicted.clips.keys(),
                "reference and prediction clip IDs differ")
        clip_ids = reference.clips.keys()
    else:
        clip_ids = set(clip_ids)
        require(clip_ids <= reference.clips.keys(), "evaluated clip missing from reference")
        require(clip_ids <= predicted.clips.keys(), "evaluated clip missing from predictions")
    details = []
    work_left = MAX_ASSIGNMENT_WORK
    for clip_id in sorted(clip_ids):
        ref, pred = reference.clips[clip_id], predicted.clips[clip_id]
        require((ref.recording, ref.stream, ref.language, ref.sample_rate, ref.span)
                == (pred.recording, pred.stream, pred.language, pred.sample_rate, pred.span),
                f"{clip_id}: recording, stream, language, sample rate or source span differs")
        # Difficult negatives are ordinary speech: a cut into one also spills.
        protected = SpeechCoverage(ref.adjacent_speech
                                   + tuple(bounds for _, bounds in ref.controls))
        for kind in KINDS:
            refs = [event for event in ref.events if event.kind == kind]
            preds = [event for event in pred.events if event.kind == kind]
            pairs, work_left = match(refs, preds, work_left)
            matched_ref = {a.id for a, _ in pairs}
            matched_pred = {b.id for _, b in pairs}
            details.append({
                "clip_id": clip_id, "recording_id": ref.recording, "stream_index": ref.stream,
                "language": ref.language, "kind": kind, "sample_rate_hz": ref.sample_rate,
                "span": ref.span,
                "matches": [{
                    "reference": a.id, "prediction": b.id,
                    "onset_error_samples": b.span[0] - a.span[0],
                    "end_error_samples": None if b.point else b.span[1] - a.span[1],
                    "intersection_samples": intersection(a.span, b.span),
                } for a, b in pairs],
                "misses": sorted(event.id for event in refs if event.id not in matched_ref),
                "false_matches": sorted(event.id for event in preds if event.id not in matched_pred),
                "refusals": [{"id": event_id, "reason": reason}
                             for event_id, event_kind, reason in sorted(pred.refusals)
                             if event_kind == kind],
                # A point offers no cut interval, so it cannot spill into speech.
                "adjacent_speech_overlaps": [{
                    "prediction": event.id, "span": event.span, "overlap_samples": overlap,
                } for event in sorted(preds, key=lambda event: event.id)
                    if kind == "filler" and not event.point and
                    (overlap := protected.intersection(event.span))],
            })
            if version == 2:
                row = details[-1]
                row["point_offers"] = sum(event.point for event in preds)
                row["interval_offers"] = sum(not event.point for event in preds)
                if kind == "filler":
                    # Difficult negatives: ordinary speech that resembles a filler.
                    # Any filler offer touching one, matched or not, is reported.
                    row["difficult_negatives"] = len(ref.controls)
                    row["difficult_negatives_offered"] = sorted(
                        control_id for control_id, bounds in ref.controls
                        if any(intersection(bounds, event.span) for event in preds))
    return {
        "version": version,
        "by_language": {
            language: {kind: summarize([item for item in details
                                        if (item["language"], item["kind"]) == (language, kind)],
                                       version)
                       for kind in KINDS}
            for language in LANGUAGES
        },
        "details": details,
    }


def unique_pairs(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate JSON key")
        result[key] = value
    return result


def invalid_constant(_):
    raise ValueError("non-finite JSON value")


def read(path):
    with path.open("rb") as stream:
        data = stream.read(MAX_INPUT_BYTES + 1)
    require(len(data) <= MAX_INPUT_BYTES, "input exceeds 16 MiB")
    document = json.loads(data.decode("utf-8-sig"), object_pairs_hook=unique_pairs,
                          parse_constant=invalid_constant)
    return document, hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("predictions", type=Path)
    args = parser.parse_args()
    try:
        reference, ref_hash = read(args.reference)
        predicted, pred_hash = read(args.predictions)
        report = score(reference, predicted)
    except (OSError, ValueError, RecursionError) as error:
        print(f"score: {error}", file=sys.stderr)
        return 2
    report["reference_sha256"] = ref_hash
    report["predictions_sha256"] = pred_hash
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
