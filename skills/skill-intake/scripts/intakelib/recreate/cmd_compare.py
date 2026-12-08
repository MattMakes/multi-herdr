from __future__ import annotations

import json
import sys
from pathlib import Path

from . import compare

HELP = "compare an outside capability list with an internal one"


def add_arguments(p) -> None:
    p.add_argument("outside", help="the capability list of the outside app (or of its new revision)")
    p.add_argument("inside", help="the capability list of the internal app (or of the old outside revision)")
    p.add_argument("--map", metavar="FILE", help='JSON object {"outside_id": "internal_id"} for ids that differ')


def run(args) -> int:
    outside = compare.load_list(Path(args.outside))
    inside = compare.load_list(Path(args.inside))
    mapping = compare.load_map(Path(args.map)) if args.map else {}
    report = compare.compare(outside, inside, mapping)
    print(json.dumps(report, indent=2, sort_keys=True))
    print(f"recreate compare: {compare.summary(report)}", file=sys.stderr)
    hint = compare.no_clean_match_line(report, mapping)
    if hint:
        print(f"recreate compare: {hint}", file=sys.stderr)
    return 0
