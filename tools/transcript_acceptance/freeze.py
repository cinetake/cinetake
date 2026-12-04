"""Freeze gates, adjudicated reference and held-out windows before any inference.

The freeze record names every input by SHA-256 and lists only the held-out clip
windows (no annotation), so an inference run can read it without seeing labels.
`evaluate.py` refuses inputs whose bytes differ from this record.
"""

import argparse
import sys

from acceptance import (FREEZE_VERSION, agreement, corpus_check, dump, held_out_windows, load,
                        parse_gates, require_v2_reference, same_clips, write_new)
from score import require


def freeze(gates, gates_hash, adjudicated, adjudicated_hash, annotators, tolerance_ms):
    require_v2_reference(adjudicated, "adjudicated", "adjudicated")
    corpus = gates["corpus"]
    require(len(annotators) >= corpus["required_independent_annotators"],
            "freeze: fewer independent annotations than the gates require")
    ids = [document.annotation["annotator_id"] for document, _ in annotators]
    require(len(set(ids)) == len(ids), "freeze: annotator IDs must be distinct")
    for document, _ in annotators:
        require_v2_reference(document, "annotator", "annotator")
        same_clips(adjudicated, document, "adjudicated/annotator")
    split = corpus["evaluation_split"]
    clips = held_out_windows(adjudicated, split)
    require(clips, "freeze: the reference has no held-out clips")
    first, second = annotators[0][0], annotators[1][0]
    agree = agreement(first, second, tolerance_ms)
    return {
        "version": FREEZE_VERSION,
        "gates": {"id": gates["id"], "sha256": gates_hash},
        "reference": {"sha256": adjudicated_hash,
                      "annotator_id": adjudicated.annotation["annotator_id"]},
        "annotators": [{"annotator_id": document.annotation["annotator_id"], "sha256": digest}
                       for document, digest in annotators],
        "agreement": {key: agree[key] for key in
                      ("first_annotator", "second_annotator", "tolerance_ms", "by_language")}
        | {"adjudication_items": len(agree["adjudication_items"])},
        "corpus": corpus_check(adjudicated, gates),
        "evaluation_split": split,
        "clips": clips,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gates", required=True)
    parser.add_argument("--adjudicated", required=True)
    parser.add_argument("--annotator", action="append", required=True,
                        help="one independent annotation; give it at least twice")
    parser.add_argument("--tolerance-ms", type=int, default=20)
    parser.add_argument("--out", required=True, help="new freeze record (never replaced)")
    args = parser.parse_args()
    try:
        gates, gates_hash = load(args.gates)
        gates = parse_gates(gates)
        adjudicated, adjudicated_hash = load(args.adjudicated, True)
        annotators = [load(path, True) for path in args.annotator]
        record = freeze(gates, gates_hash, adjudicated, adjudicated_hash, annotators,
                        args.tolerance_ms)
        write_new(args.out, dump(record))
    except (OSError, ValueError, RecursionError) as error:
        print(f"freeze: {error}", file=sys.stderr)
        return 2
    print(f"froze {len(record['clips'])} held-out clips; corpus "
          f"{'sufficient' if record['corpus']['passed'] else 'INSUFFICIENT'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
