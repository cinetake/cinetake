"""Judge held-out predictions against frozen gates.

Exit 0 when every gate passed on a sufficient corpus (listening still pending),
1 when any gate failed or could not be measured, 2 for invalid or changed input.
"""

import argparse
import csv
import io
import sys

from acceptance import (FREEZE_VERSION, corpus_check, dump, gate_rows, held_out_windows, load,
                        parse_gates, require_v2_reference, write_new)
from score import KINDS, LANGUAGES, fields, measures, require, score


def check_freeze(record, gates_hash, reference_hash, reference):
    fields(record, "version gates reference annotators agreement corpus evaluation_split clips",
           "freeze")
    require(record["version"] == FREEZE_VERSION, "freeze: unsupported version")
    require(record["gates"]["sha256"] == gates_hash, "gates differ from the freeze record")
    require(record["reference"]["sha256"] == reference_hash,
            "reference differs from the freeze record")
    require(record["clips"] == held_out_windows(reference, record["evaluation_split"]),
            "held-out windows differ from the freeze record")


def verdict(corpus, gates):
    outcomes = [row["status"] for language in gates.values() for kind in language.values()
                for row in kind.values()]
    if "FAIL" in outcomes:
        return "FAILED"
    if not corpus["passed"] or "NOT_MEASURABLE" in outcomes:
        return "INCOMPLETE"
    return "GATES_PASSED"


def listening_sheet(report, reference):
    """One row per offered filler cut interval for the separate listening check."""
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(["clip_id", "recording_id", "source_sha256", "language", "prediction_id",
                     "start_sample", "end_sample", "sample_rate_hz", "start_seconds",
                     "end_seconds", "matched_reference", "adjacent_speech_overlap_samples",
                     "heard_result", "notes"])
    for item in report["details"]:
        if item["kind"] != "filler":
            continue
        clip = reference.clips[item["clip_id"]]
        matched = {row["prediction"]: row["reference"] for row in item["matches"]}
        spill = {row["prediction"]: row["overlap_samples"]
                 for row in item["adjacent_speech_overlaps"]}
        for event in sorted(item["interval_events"], key=lambda e: (e.span, e.id)):
            start, end = event.span
            rate = clip.sample_rate
            writer.writerow([item["clip_id"], clip.recording,
                             reference.recordings[clip.recording]["source_sha256"],
                             clip.language, event.id, start, end, rate,
                             f"{start / rate:.6f}", f"{end / rate:.6f}",
                             matched.get(event.id, ""), spill.get(event.id, 0), "", ""])
    return out.getvalue()


def evaluate(record, gates, gates_hash, reference, reference_hash, predictions,
             predictions_hash):
    gates = parse_gates(gates)
    require_v2_reference(reference, "adjudicated", "reference")
    check_freeze(record, gates_hash, reference_hash, reference)
    require(predictions.version == 2, "predictions: expected version 2")
    clip_ids = [clip["id"] for clip in record["clips"]]
    report = score(reference, predictions, clip_ids)
    for item in report["details"]:
        pred = predictions.clips[item["clip_id"]]
        item["interval_events"] = [e for e in pred.events
                                   if e.kind == item["kind"] and not e.point]
    corpus = corpus_check(reference, gates)
    results = {
        language: {kind: gate_rows(
            measures([item for item in report["details"]
                      if (item["language"], item["kind"]) == (language, kind)]),
            gates["kinds"][kind], kind) for kind in KINDS}
        for language in LANGUAGES
    }
    outcome = verdict(corpus, results)
    sheet = listening_sheet(report, reference)
    for item in report["details"]:
        del item["interval_events"]
    return {
        "version": 1,
        "verdict": outcome,
        "listening_required": True,
        "gates_id": gates["id"],
        "freeze_reference_annotator": record["reference"]["annotator_id"],
        "gates_sha256": gates_hash,
        "reference_sha256": reference_hash,
        "predictions_sha256": predictions_hash,
        "producer": predictions.producer,
        "evaluated_clips": len(clip_ids),
        "ignored_prediction_clips": sorted(predictions.clips.keys() - set(clip_ids)),
        "corpus": corpus,
        "gates": results,
        "measurements": report["by_language"],
        "details": report["details"],
    }, sheet


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--freeze", required=True)
    parser.add_argument("--gates", required=True)
    parser.add_argument("--reference", required=True, help="the adjudicated reference")
    parser.add_argument("--predictions", required=True)
    parser.add_argument("--out", help="write the report to this new file instead of stdout")
    parser.add_argument("--listening", help="write a new CSV of offered filler cuts to hear")
    args = parser.parse_args()
    try:
        record, freeze_hash = load(args.freeze)
        gates, gates_hash = load(args.gates)
        reference, reference_hash = load(args.reference, True)
        predictions, predictions_hash = load(args.predictions, False)
        report, sheet = evaluate(record, gates, gates_hash, reference, reference_hash,
                                 predictions, predictions_hash)
        report["freeze_sha256"] = freeze_hash
        text = dump(report)
        if args.listening:
            write_new(args.listening, sheet)
        if args.out:
            write_new(args.out, text)
        else:
            sys.stdout.write(text)
    except (OSError, ValueError, KeyError, TypeError, RecursionError) as error:
        print(f"evaluate: {error}", file=sys.stderr)
        return 2
    print(f"verdict: {report['verdict']}", file=sys.stderr)
    return 0 if report["verdict"] == "GATES_PASSED" else 1


if __name__ == "__main__":
    sys.exit(main())
