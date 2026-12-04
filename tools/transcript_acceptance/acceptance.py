"""Shared acceptance logic: frozen gates, corpus sufficiency and annotator agreement.

The command-line front ends are `agreement.py`, `freeze.py` and `evaluate.py`.
Everything here is pure and uses Python's standard library only.
"""

from fractions import Fraction
import json
from pathlib import Path

from score import (KINDS, LANGUAGES, Event, MAX_ASSIGNMENT_WORK, fields, identifier,
                   match, p95, parse, read, require)

FREEZE_VERSION = 1
GATE_KEYS = {
    "word": ("min_precision_percent", "min_recall_percent", "max_p95_onset_error_ms",
             "max_p95_end_error_ms"),
    "filler": ("min_precision_percent", "min_recall_percent", "max_p95_onset_error_ms",
               "max_p95_end_error_ms", "max_offers_overlapping_adjacent_speech"),
}
CORPUS_KEYS = ("evaluation_split", "min_speakers_per_language",
               "min_positive_per_language_and_kind", "min_difficult_negatives_per_language",
               "required_independent_annotators", "require_disjoint_splits")


def load(path, reference=None):
    """Read one JSON file with its SHA-256; parse it when `reference` is a bool."""
    document, digest = read(Path(path))
    return (document if reference is None else parse(document, reference)), digest


def write_new(path, text):
    """Create a new UTF-8 file; never replace an existing result."""
    with Path(path).open("x", encoding="utf-8", newline="\n") as stream:
        stream.write(text)


def dump(value):
    return json.dumps(value, indent=2, ensure_ascii=False) + "\n"


def count(value, context, maximum=None):
    require(type(value) is int and value >= 0 and (maximum is None or value <= maximum),
            f"{context}: expected a nonnegative integer")
    return value


def parse_gates(document):
    """Validate the frozen acceptance criteria. All thresholds are exact integers."""
    fields(document, "version id corpus kinds", "gates")
    require(type(document["version"]) is int and document["version"] == 1,
            "gates: expected version 1")
    identifier(document["id"], "gates ID")
    corpus = document["corpus"]
    fields(corpus, " ".join(CORPUS_KEYS), "gates corpus")
    require(corpus["evaluation_split"] == "held_out", "gates: evaluate the held_out split")
    for key in CORPUS_KEYS[1:5]:
        count(corpus[key], f"gates corpus {key}")
    require(corpus["required_independent_annotators"] >= 2,
            "gates: at least two independent annotators are required")
    require(type(corpus["require_disjoint_splits"]) is bool,
            "gates: require_disjoint_splits must be true or false")
    kinds = document["kinds"]
    fields(kinds, " ".join(KINDS), "gates kinds")
    for kind, keys in GATE_KEYS.items():
        fields(kinds[kind], " ".join(keys), f"gates {kind}")
        for key in keys:
            count(kinds[kind][key], f"gates {kind} {key}",
                  100 if key.endswith("_percent") else None)
    return document


def windows(clip):
    """Clip metadata that every annotation and prediction must share."""
    return (clip.recording, clip.stream, clip.language, clip.sample_rate, clip.span,
            clip.speaker, clip.split)


def same_clips(first, second, context):
    require(first.clips.keys() == second.clips.keys(), f"{context}: clip IDs differ")
    require(first.recordings == second.recordings, f"{context}: recordings differ")
    for clip_id in first.clips:
        require(windows(first.clips[clip_id]) == windows(second.clips[clip_id]),
                f"{context}: {clip_id} metadata differs")


def require_v2_reference(document, role, context):
    require(document.version == 2, f"{context}: expected a version-2 reference")
    require(document.annotation["role"] == role, f"{context}: expected role {role}")


def corpus_check(reference, gates):
    """Count held-out speakers, positives and difficult negatives per language."""
    corpus = gates["corpus"]
    split = corpus["evaluation_split"]
    result = {}
    passed = True
    for language in LANGUAGES:
        clips = [c for c in reference.clips.values() if c.language == language]
        held = [c for c in clips if c.split == split]
        other = [c for c in clips if c.split != split]
        rows = {
            "speakers": (len({c.speaker for c in held}), corpus["min_speakers_per_language"]),
            "difficult_negatives": (sum(len(c.controls) for c in held),
                                    corpus["min_difficult_negatives_per_language"]),
        }
        for kind in KINDS:
            rows[f"positive_{kind}"] = (
                sum(e.kind == kind for c in held for e in c.events),
                corpus["min_positive_per_language_and_kind"])
        checks = {name: {"value": value, "minimum": minimum, "passed": value >= minimum}
                  for name, (value, minimum) in rows.items()}
        if corpus["require_disjoint_splits"]:
            shared_speakers = sorted({c.speaker for c in held} & {c.speaker for c in other})
            shared_recordings = sorted({c.recording for c in held}
                                       & {c.recording for c in other})
            checks["disjoint_splits"] = {
                "speakers_in_both": shared_speakers,
                "recordings_in_both": shared_recordings,
                "passed": not shared_speakers and not shared_recordings,
            }
        passed &= all(row["passed"] for row in checks.values())
        result[language] = checks
    return {"passed": passed, "by_language": result}


def ms(value):
    return None if value is None else float(1000 * value)


def agreement(first, second, tolerance_ms):
    """Compare two independent annotations and list items for adjudication."""
    same_clips(first, second, "annotators")
    require(first.annotation["annotator_id"] != second.annotation["annotator_id"],
            "annotators: the two annotations need different annotator IDs")
    tolerance = Fraction(count(tolerance_ms, "tolerance"), 1000)
    work_left = MAX_ASSIGNMENT_WORK
    groups = {(language, kind): {"pairs": 0, "only_first": 0, "only_second": 0,
                                 "onsets": [], "ends": []}
              for language in LANGUAGES for kind in KINDS + ("control",)}
    adjudicate = []
    for clip_id in sorted(first.clips):
        a, b = first.clips[clip_id], second.clips[clip_id]
        rate = a.sample_rate
        for kind in KINDS + ("control",):
            if kind == "control":
                left = [Event(i, kind, s) for i, s in a.controls]
                right = [Event(i, kind, s) for i, s in b.controls]
            else:
                left = [e for e in a.events if e.kind == kind]
                right = [e for e in b.events if e.kind == kind]
            pairs, work_left = match(left, right, work_left)
            group = groups[(a.language, kind)]
            group["pairs"] += len(pairs)
            for x, y in pairs:
                onset = Fraction(abs(y.span[0] - x.span[0]), rate)
                end = Fraction(abs(y.span[1] - x.span[1]), rate)
                group["onsets"].append(onset)
                group["ends"].append(end)
                if onset > tolerance or end > tolerance:
                    adjudicate.append({"clip_id": clip_id, "kind": kind, "issue": "boundary",
                                       "first": x.id, "second": y.id,
                                       "first_span": x.span, "second_span": y.span,
                                       "onset_difference_ms": ms(onset),
                                       "end_difference_ms": ms(end)})
            for side, events, paired in (("first", left, {x.id for x, _ in pairs}),
                                         ("second", right, {y.id for _, y in pairs})):
                for event in events:
                    if event.id not in paired:
                        group[f"only_{side}"] += 1
                        adjudicate.append({"clip_id": clip_id, "kind": kind,
                                           "issue": f"only_{side}", side: event.id,
                                           f"{side}_span": event.span})
    summary = {
        language: {kind: {
            "pairs": g["pairs"], "only_first": g["only_first"],
            "only_second": g["only_second"],
            "p95_absolute_onset_difference_ms": ms(p95(g["onsets"])),
            "p95_absolute_end_difference_ms": ms(p95(g["ends"])),
        } for (lang, kind), g in groups.items() if lang == language}
        for language in LANGUAGES
    }
    return {
        "first_annotator": first.annotation["annotator_id"],
        "second_annotator": second.annotation["annotator_id"],
        "tolerance_ms": tolerance_ms,
        "by_language": summary,
        "adjudication_items": adjudicate,
    }


def held_out_windows(reference, split):
    """The clip windows an inference run needs, without any annotation."""
    return [{
        "id": clip_id,
        "recording_id": clip.recording,
        "source_sha256": reference.recordings[clip.recording]["source_sha256"],
        "stream_index": clip.stream,
        "language": clip.language,
        "sample_rate_hz": clip.sample_rate,
        "span": list(clip.span),
    } for clip_id, clip in sorted(reference.clips.items()) if clip.split == split]


def status(value, limit, at_least):
    if value is None:
        return "NOT_MEASURABLE"
    return "PASS" if (value >= limit if at_least else value <= limit) else "FAIL"


def exact_ms(seconds):
    return None if seconds is None else 1000 * seconds


def gate_rows(measured, thresholds, kind):
    """Gate outcomes for one language/kind from exact `score.measures` values."""
    points = measured["point_offers"] > 0
    rows = {
        "precision": (measured["precision"], Fraction(thresholds["min_precision_percent"], 100),
                      True, None),
        "recall": (measured["recall"], Fraction(thresholds["min_recall_percent"], 100),
                   True, None),
        "p95_onset_error_ms": (exact_ms(measured["p95_onset"]),
                               thresholds["max_p95_onset_error_ms"], False, None),
        # Point offers carry no word end, so the end gate cannot be judged.
        "p95_end_error_ms": (None if points else exact_ms(measured["p95_end"]),
                             thresholds["max_p95_end_error_ms"], False,
                             "point offers have no end" if points else None),
    }
    if kind == "filler":
        rows["offers_overlapping_adjacent_speech"] = (
            None if points else measured["offers_overlapping_adjacent_speech"],
            thresholds["max_offers_overlapping_adjacent_speech"], False,
            "point offers propose no cut interval" if points else None)
    result = {}
    for name, (value, limit, at_least, reason) in rows.items():
        # Values and limits are exact Fractions or integers; floats are for reading.
        outcome = status(value, limit, at_least)
        result[name] = {
            "value": float(value) if isinstance(value, Fraction) else value,
            ("minimum" if at_least else "maximum"):
                float(limit) if isinstance(limit, Fraction) else limit,
            "status": outcome,
        }
        if outcome == "NOT_MEASURABLE":
            result[name]["reason"] = reason or "no matched or offered events"
    return result
