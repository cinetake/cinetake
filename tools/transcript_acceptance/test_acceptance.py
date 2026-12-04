"""Generated corpora for agreement, freeze and gate evaluation, without any audio."""

import copy
import csv
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from acceptance import agreement, corpus_check, parse_gates
from evaluate import evaluate
from freeze import freeze
from score import parse, score

HERE = Path(__file__).parent
GATES = json.loads((HERE / "gates.v1.json").read_text(encoding="utf-8"))
RATE = 16000
STEP = 30000  # samples between generated items
ITEMS = 10


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


def windows(language, speaker):
    """Word, filler and difficult-negative spans of one generated clip."""
    for i in range(ITEMS):
        base = i * STEP
        yield i, (base, base + 3200), (base + 8000, base + 11200), (base + 16000, base + 19200)


def reference(role="adjudicated", annotator="adj", speakers=12, shift=0, dev_speaker="dev"):
    recordings, clips = [], []
    for language in ("de", "en"):
        rows = [(f"{language}-s{n:02}", f"{language}-spk{n:02}", "held_out")
                for n in range(speakers)]
        rows.append((f"{language}-dev", f"{language}-{dev_speaker}", "development"))
        for clip_id, speaker, split in rows:
            recording = "rec-" + clip_id
            recordings.append({"id": recording, "source_sha256": sha(recording),
                               "rights_clearance": "clearance-1"})
            events, controls, adjacent = [], [], []
            for i, word, filler, control in windows(language, speaker):
                events.append({"id": f"w{i}", "kind": "word",
                               "span": [word[0] + shift, word[1]]})
                events.append({"id": f"f{i}", "kind": "filler", "span": list(filler)})
                controls.append({"id": f"c{i}", "span": list(control)})
                adjacent.append(list(word))
            clips.append({"id": clip_id, "recording_id": recording, "stream_index": 1,
                          "language": language, "sample_rate_hz": RATE,
                          "span": [0, ITEMS * STEP], "speaker_id": speaker, "split": split,
                          "events": events, "controls": controls,
                          "adjacent_speech": adjacent})
    return {"version": 2, "annotation": {"role": role, "annotator_id": annotator},
            "recordings": recordings, "clips": clips}


def predictions(ref, edit=None, *, points=False):
    """Perfect interval offers for every reference event, then an optional edit."""
    clips = []
    for row in ref["clips"]:
        events = []
        for event in row["events"]:
            if points:
                events.append({"id": "p" + event["id"], "kind": event["kind"],
                               "point": event["span"][0] + 160})
            else:
                events.append({"id": "p" + event["id"], "kind": event["kind"],
                               "span": list(event["span"])})
        clips.append({key: row[key] for key in
                      ("id", "recording_id", "stream_index", "language", "sample_rate_hz",
                       "span")} | {"events": events, "refusals": []})
    document = {"version": 2, "producer": "generated", "clips": clips}
    if edit:
        edit(document)
    return document


def frozen(ref=None):
    ref = ref or reference()
    a = parse(ref | {"annotation": {"role": "annotator", "annotator_id": "ann-a"}}, True)
    b = parse(ref | {"annotation": {"role": "annotator", "annotator_id": "ann-b"}}, True)
    adjudicated = parse(ref, True)
    gates = parse_gates(copy.deepcopy(GATES))
    record = freeze(gates, "g" * 64, adjudicated, "r" * 64, [(a, "a" * 64), (b, "b" * 64)], 20)
    return json.loads(json.dumps(record)), adjudicated


def judge(pred, ref=None):
    record, adjudicated = frozen(ref)
    return evaluate(record, copy.deepcopy(GATES), "g" * 64, adjudicated, "r" * 64,
                    parse(pred, False), "p" * 64)


class Points(unittest.TestCase):
    def test_point_inside_a_word_matches_with_onset_but_no_end(self):
        ref = reference(speakers=1)
        pred = predictions(ref, points=True)
        result = score(ref, pred)
        word = result["by_language"]["de"]["word"]
        self.assertEqual((word["matches"], word["point_offers"]), (20, 20))
        self.assertEqual(word["p95_absolute_onset_error_ms"], 10.0)
        self.assertIsNone(word["p95_absolute_end_error_ms"])
        first = result["details"][0]["matches"][0]
        self.assertIsNone(first["end_error_samples"])

    def test_point_at_the_exclusive_end_does_not_match(self):
        ref = reference(speakers=1)

        def edit(document):
            document["clips"][0]["events"] = [{"id": "p", "kind": "word", "point": 3200}]
        result = score(ref, predictions(ref, edit))
        detail = next(item for item in result["details"]
                      if (item["clip_id"], item["kind"]) == ("de-s00", "word"))
        self.assertEqual((len(detail["matches"]), detail["false_matches"]), (0, ["p"]))

    def test_points_and_v1_reject_each_other(self):
        ref = reference(speakers=1)
        old = {"version": 1, "clips": [{key: value for key, value in ref["clips"][0].items()
                                        if key not in ("speaker_id", "split", "controls")}]}
        with self.assertRaisesRegex(ValueError, "versions differ"):
            score(old, predictions(ref))
        with self.assertRaisesRegex(ValueError, "point outside"):
            score(ref, predictions(ref, lambda d: d["clips"][0]["events"].append(
                {"id": "far", "kind": "word", "point": ITEMS * STEP})))

    def test_point_offers_leave_end_and_cut_gates_unmeasured(self):
        report, sheet = judge(predictions(reference(), points=True))
        filler = report["gates"]["de"]["filler"]
        self.assertEqual(filler["precision"]["status"], "PASS")
        self.assertEqual(filler["p95_onset_error_ms"]["value"], 10.0)
        self.assertEqual(filler["p95_end_error_ms"]["status"], "NOT_MEASURABLE")
        self.assertEqual(filler["offers_overlapping_adjacent_speech"]["status"],
                         "NOT_MEASURABLE")
        self.assertEqual(report["verdict"], "INCOMPLETE")
        self.assertEqual(len(sheet.splitlines()), 1)  # header only: no cut to hear


class Gates(unittest.TestCase):
    def test_perfect_intervals_on_a_sufficient_corpus_pass_pending_listening(self):
        report, sheet = judge(predictions(reference()))
        self.assertTrue(report["corpus"]["passed"])
        self.assertEqual(report["verdict"], "GATES_PASSED")
        self.assertTrue(report["listening_required"])
        self.assertEqual(report["evaluated_clips"], 24)
        self.assertEqual(report["ignored_prediction_clips"], ["de-dev", "en-dev"])
        rows = list(csv.DictReader(sheet.splitlines()))
        self.assertEqual(len(rows), 240)
        self.assertEqual(rows[0]["matched_reference"], "f0")
        self.assertEqual(rows[0]["start_seconds"], "0.500000")

    def test_thresholds_are_exact_at_the_boundary(self):
        def drop(count):
            def edit(document):
                held = [c for c in document["clips"] if c["language"] == "en"
                        and not c["id"].endswith("dev")]
                for clip in held[:count]:
                    for event in clip["events"]:
                        if event["kind"] == "word":
                            event["span"] = [event["span"][0] + 20000, event["span"][1] + 20000]
                            break
            return edit
        # 6 of 120 English words become false offers: 114/120 = 95.0 % precision.
        gates = judge(predictions(reference(), drop(6)))[0]["gates"]["en"]["word"]
        self.assertEqual((gates["precision"]["value"], gates["precision"]["status"]),
                         (0.95, "PASS"))
        gates = judge(predictions(reference(), drop(7)))[0]["gates"]["en"]["word"]
        self.assertEqual(gates["precision"]["status"], "FAIL")
        self.assertEqual(gates["recall"]["status"], "PASS")  # 113/120 > 90 %

    def test_p95_timing_limit_is_inclusive(self):
        def late(samples):
            def edit(document):
                for clip in document["clips"]:
                    for event in clip["events"]:
                        if event["kind"] == "filler":
                            event["span"][1] += samples
            return edit
        ok = judge(predictions(reference(), late(1200)))[0]  # 75 ms at 16 kHz
        bad = judge(predictions(reference(), late(1201)))[0]
        self.assertEqual(ok["gates"]["de"]["filler"]["p95_end_error_ms"]["status"], "PASS")
        self.assertEqual(bad["gates"]["de"]["filler"]["p95_end_error_ms"]["status"], "FAIL")
        self.assertEqual(bad["verdict"], "FAILED")

    def test_cut_into_a_difficult_negative_spills_and_is_reported(self):
        def edit(document):
            document["clips"][0]["events"].append(
                {"id": "bad", "kind": "filler", "span": [16100, 16200]})
        report, sheet = judge(predictions(reference(), edit))
        filler = report["gates"]["de"]["filler"]
        self.assertEqual(filler["offers_overlapping_adjacent_speech"],
                         {"value": 1, "maximum": 0, "status": "FAIL"})
        self.assertEqual(report["measurements"]["de"]["filler"]["difficult_negatives_offered"], 1)
        self.assertIn("bad", sheet)

    def test_small_or_leaking_corpus_is_incomplete(self):
        report = judge(predictions(reference(speakers=11)), reference(speakers=11))[0]
        speakers = report["corpus"]["by_language"]["de"]["speakers"]
        self.assertEqual((speakers["value"], speakers["passed"]), (11, False))
        self.assertEqual(report["verdict"], "INCOMPLETE")
        leak = reference(dev_speaker="spk03")
        check = corpus_check(parse(leak, True), parse_gates(copy.deepcopy(GATES)))
        self.assertEqual(check["by_language"]["en"]["disjoint_splits"]["speakers_in_both"],
                         ["en-spk03"])
        self.assertFalse(check["passed"])

    def test_freeze_lists_windows_without_annotations(self):
        record, _ = frozen()
        self.assertEqual(len(record["clips"]), 24)
        self.assertEqual(set(record["clips"][0]), {"id", "recording_id", "source_sha256",
                                                   "stream_index", "language",
                                                   "sample_rate_hz", "span"})
        self.assertNotIn("events", json.dumps(record["clips"]))


class Agreement(unittest.TestCase):
    def test_boundary_and_unmatched_items_need_adjudication(self):
        a = reference("annotator", "ann-a", speakers=1)
        b = reference("annotator", "ann-b", speakers=1, shift=480)  # 30 ms later onsets
        del b["clips"][0]["controls"][0]
        report = agreement(parse(a, True), parse(b, True), 20)
        words = report["by_language"]["de"]["word"]
        self.assertEqual((words["pairs"], words["p95_absolute_onset_difference_ms"]), (20, 30.0))
        issues = {(item["clip_id"], item["kind"], item["issue"])
                  for item in report["adjudication_items"]}
        self.assertIn(("de-s00", "word", "boundary"), issues)
        self.assertIn(("de-s00", "control", "only_first"), issues)
        self.assertNotIn(("de-s00", "filler", "boundary"), issues)

    def test_same_annotator_or_other_windows_refuse(self):
        a = reference("annotator", "ann-a", speakers=1)
        with self.assertRaisesRegex(ValueError, "different annotator"):
            agreement(parse(a, True), parse(a, True), 20)
        b = reference("annotator", "ann-b", speakers=1)
        b["clips"][0]["speaker_id"] = "someone-else"
        with self.assertRaisesRegex(ValueError, "metadata differs"):
            agreement(parse(a, True), parse(b, True), 20)


class CommandLine(unittest.TestCase):
    def run_tool(self, *args):
        return subprocess.run([sys.executable, "-B", *map(str, args)], capture_output=True,
                              cwd=HERE)

    def test_freeze_then_evaluate_and_refuse_changed_inputs(self):
        with tempfile.TemporaryDirectory() as temp:
            temp = Path(temp)
            paths = {}
            for name, value in (("a", reference("annotator", "ann-a")),
                                ("b", reference("annotator", "ann-b")),
                                ("ref", reference()),
                                ("pred", predictions(reference()))):
                paths[name] = temp / f"{name}.json"
                paths[name].write_text(json.dumps(value), encoding="utf-8")
            freeze_path = temp / "freeze.json"
            args = ["freeze.py", "--gates", HERE / "gates.v1.json", "--adjudicated",
                    paths["ref"], "--annotator", paths["a"], "--annotator", paths["b"],
                    "--out", freeze_path]
            self.assertEqual(self.run_tool(*args).returncode, 0)
            before = freeze_path.read_bytes()
            again = self.run_tool(*args)
            self.assertEqual(again.returncode, 2)  # never replaces a freeze record
            self.assertEqual(freeze_path.read_bytes(), before)

            evaluate_args = ["evaluate.py", "--freeze", freeze_path, "--gates",
                             HERE / "gates.v1.json", "--reference", paths["ref"],
                             "--predictions", paths["pred"]]
            run = self.run_tool(*evaluate_args, "--listening", temp / "listen.csv")
            self.assertEqual(run.returncode, 0, run.stderr)
            report = json.loads(run.stdout)
            self.assertEqual(report["verdict"], "GATES_PASSED")
            self.assertEqual(report["freeze_sha256"], hashlib.sha256(before).hexdigest())
            self.assertTrue((temp / "listen.csv").exists())

            changed = reference()
            changed["clips"][0]["events"][0]["span"][1] += 1
            paths["ref"].write_text(json.dumps(changed), encoding="utf-8")
            run = self.run_tool(*evaluate_args)
            self.assertEqual(run.returncode, 2)
            self.assertIn(b"reference differs", run.stderr)
            self.assertEqual(run.stdout, b"")

    def test_agreement_command_reports_items(self):
        with tempfile.TemporaryDirectory() as temp:
            a, b = Path(temp) / "a.json", Path(temp) / "b.json"
            a.write_text(json.dumps(reference("annotator", "ann-a", speakers=1)), "utf-8")
            b.write_text(json.dumps(reference("annotator", "ann-b", speakers=1, shift=480)),
                         "utf-8")
            run = self.run_tool("agreement.py", a, b)
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertEqual(len(json.loads(run.stdout)["adjudication_items"]), 40)


if __name__ == "__main__":
    unittest.main()
