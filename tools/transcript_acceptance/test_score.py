"""Generated fixtures for the timing scorer, without any audio or model."""

import copy
import hashlib
import itertools
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from score import MAX_ASSIGNMENT_WORK, Event, match, score


def event(id_, kind, start, end):
    return {"id": id_, "kind": kind, "span": [start, end]}


def clip(id_, events, *, language="en", rate=1000, reference=True, tail=()):
    return {
        "id": id_, "recording_id": "source-" + id_, "stream_index": 2,
        "language": language, "sample_rate_hz": rate, "span": [-100, 9000],
        "events": events, ("adjacent_speech" if reference else "refusals"): list(tail),
    }


def data(*clips):
    return {"version": 1, "clips": list(clips)}


class Matching(unittest.TestCase):
    def test_competing_proposals_maximize_count_before_total_overlap(self):
        # A greedy largest-overlap match would use r1/p1 (100 samples)
        # and strand r2. Reassign r1/p2 and r2/p1, even at lower total overlap.
        refs = [Event("r1", "word", (0, 100)), Event("r2", "word", (100, 110))]
        preds = [Event("p1", "word", (0, 110)), Event("p2", "word", (1, 2))]
        actual, _ = match(refs, preds, MAX_ASSIGNMENT_WORK)
        self.assertEqual([(a.id, b.id) for a, b in actual], [("r1", "p2"), ("r2", "p1")])

    def test_overlap_breaks_competing_scores_with_stable_empty_touch_rule(self):
        refs = [Event("r1", "word", (-3, 0)), Event("r2", "word", (5, 17))]
        preds = [Event("touch", "word", (0, 3)), Event("partial", "word", (9, 11)),
                 Event("strong", "word", (9, 16))]
        actual, _ = match(refs, preds, MAX_ASSIGNMENT_WORK)
        self.assertEqual([(a.id, b.id) for a, b in actual], [("r2", "strong")])

    def test_identical_intervals_have_order_independent_pairing(self):
        refs = [Event("r", "word", (0, 10)), Event("q", "word", (0, 10))]
        preds = [Event("p", "word", (0, 10)), Event("a", "word", (0, 10))]
        for rf, pd in itertools.product(itertools.permutations(refs),
                                       itertools.permutations(preds)):
            actual, _ = match(rf, pd, MAX_ASSIGNMENT_WORK)
            self.assertEqual([(a.id, b.id) for a, b in actual], [("q", "a"), ("r", "p")])

    def test_matching_work_limit_never_guesses(self):
        refs = [Event("r", "word", (0, 10))]
        preds = [Event("p", "word", (0, 10))]
        with self.assertRaisesRegex(ValueError, "assignment work limit"):
            match(refs, preds, 0)


class Score(unittest.TestCase):
    def test_separate_language_type_counts_refusal_and_union_overlap(self):
        ref_en = clip("a", [event("r1", "filler", 100, 240), event("r2", "filler", 400, 450),
                            event("word", "word", 30, 40)], tail=([220, 260], [250, 280]))
        pred_en = clip("a", [event("p1", "filler", 110, 275), event("extra", "filler", 277, 330),
                             event("boundary", "word", 40, 60)], reference=False,
                       tail=({"id": "skip", "kind": "filler", "reason": "native_refusal"},))
        ref_de = clip("b", [event("r1", "filler", 1, 2)], language="de")
        pred_de = clip("b", [], language="de", reference=False)
        result = score(data(ref_en, ref_de), data(pred_de, pred_en))
        en = result["by_language"]["en"]["filler"]
        self.assertEqual((en["matches"], en["misses"], en["false_matches"], en["refusals"]),
                         (1, 1, 1, 1))
        self.assertEqual(en["refusal_reasons"], {"native_refusal": 1})
        self.assertEqual((en["precision"], en["recall"]), (0.5, 0.5))
        self.assertEqual(en["p95_absolute_onset_error_ms"], 10.0)
        self.assertEqual(en["p95_absolute_end_error_ms"], 35.0)
        self.assertEqual(en["offers_overlapping_adjacent_speech"], 2)
        overlaps = result["details"][1]["adjacent_speech_overlaps"]
        self.assertEqual([(x["prediction"], x["overlap_samples"]) for x in overlaps],
                         [("extra", 3), ("p1", 55)])
        self.assertIsNone(result["by_language"]["de"]["filler"]["precision"])
        self.assertEqual(result["by_language"]["de"]["filler"]["recall"], 0.0)
        self.assertEqual(result["by_language"]["en"]["word"]["false_matches"], 1)
        self.assertEqual(result["by_language"]["en"]["word"]["misses"], 1)

    def test_nearest_rank_uses_exact_elapsed_times_across_sample_rates(self):
        refs, preds = [], []
        for i in range(20):
            rate = 1000 if i % 2 else 2000
            shift = (200 if i == 19 else i) * (rate // 1000)
            refs.append(clip(f"r{i}", [event("r", "word", 10, 500)], rate=rate))
            preds.append(clip(f"r{i}", [event("p", "word", 10 + shift, 500 - shift)],
                              rate=rate, reference=False))
        en = score(data(*refs), data(*preds))["by_language"]["en"]["word"]
        self.assertEqual(en["matches"], 20)
        self.assertEqual(en["p95_absolute_onset_error_ms"], 18.0)
        self.assertEqual(en["p95_absolute_end_error_ms"], 18.0)

    def test_mismatched_or_invalid_source_metadata_refuses(self):
        ref = data(clip("a", [event("r", "word", 10, 30)]))
        base = data(clip("a", [event("p", "word", 10, 30)], reference=False))
        for field, value, issue in (
            ("recording_id", "other", "differs"),
            ("stream_index", 1, "differs"),
            ("sample_rate_hz", 16000, "differs"),
            ("span", [0, 9000], "differs"),
            ("id", "b", "clip IDs differ"),
            ("events", [event("p", "word", 10, 10)], "positive"),
            ("events", [event("p", "word", False, 20)], "positive"),
            ("events", [event("p", "word", 0.0, 20)], "positive"),
            ("events", [event("p", "word", 10, 9001)], "outside"),
            ("events", [event("p", "word", 1, 5), event("p", "word", 7, 8)], "duplicate"),
        ):
            with self.subTest(field=field, issue=issue):
                other = copy.deepcopy(base)
                other["clips"][0][field] = value
                with self.assertRaisesRegex(ValueError, issue):
                    score(ref, other)

    def test_argv_receipt_and_invalid_json_do_not_modify_inputs(self):
        script = Path(__file__).with_name("score.py")
        with tempfile.TemporaryDirectory() as temp:
            ref, pred = Path(temp) / "ref.json", Path(temp) / "pred.json"
            before = json.dumps(data(clip("a", []))).encode()
            ref.write_bytes(before)
            pred.write_text(json.dumps(data(clip("a", [], reference=False))), encoding="utf-8")
            run = subprocess.run([sys.executable, "-B", script, ref, pred],
                                 capture_output=True, check=True)
            self.assertEqual(json.loads(run.stdout)["reference_sha256"],
                             hashlib.sha256(before).hexdigest())
            self.assertEqual(json.loads(run.stdout)["predictions_sha256"],
                             hashlib.sha256(pred.read_bytes()).hexdigest())
            self.assertEqual(ref.read_bytes(), before)
            invalid = b'{"version":1,"version":1,"clips":[]}'
            pred.write_bytes(invalid)
            run = subprocess.run([sys.executable, "-B", script, ref, pred], capture_output=True)
            self.assertEqual(run.returncode, 2)
            self.assertEqual(run.stdout, b"")
            self.assertIn(b"duplicate JSON key", run.stderr)
            self.assertEqual(pred.read_bytes(), invalid)


if __name__ == "__main__":
    unittest.main()
