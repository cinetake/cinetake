"""Compare two independent version-2 annotations before adjudication."""

import argparse
import sys

from acceptance import agreement, dump, load, require_v2_reference, write_new


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("first")
    parser.add_argument("second")
    parser.add_argument("--tolerance-ms", type=int, default=20,
                        help="list matched boundaries further apart than this (default 20)")
    parser.add_argument("--out", help="write the report to this new file instead of stdout")
    args = parser.parse_args()
    try:
        first, first_hash = load(args.first, True)
        second, second_hash = load(args.second, True)
        require_v2_reference(first, "annotator", "first")
        require_v2_reference(second, "annotator", "second")
        report = agreement(first, second, args.tolerance_ms)
        report["first_sha256"], report["second_sha256"] = first_hash, second_hash
        text = dump(report)
        if args.out:
            write_new(args.out, text)
        else:
            sys.stdout.write(text)
    except (OSError, ValueError, RecursionError) as error:
        print(f"agreement: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
