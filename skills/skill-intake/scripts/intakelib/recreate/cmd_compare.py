from __future__ import annotations

import json
import sys
from pathlib import Path

from ..task import TaskError
from . import compare, state

HELP = "compare an outside capability list with an internal one; optionally write an incremental GATE 1 packet"


def add_arguments(p) -> None:
    p.add_argument("outside", help="the capability list of the outside app (or of its new revision)")
    p.add_argument("inside", help="the capability list of the internal app (or of the old outside revision)")
    p.add_argument("--map", metavar="FILE", help='JSON object {"outside_id": "internal_id"} for ids that differ')
    p.add_argument("--out-selection", metavar="PATH",
                   help="write the only_outside and changed capabilities as a pending GATE 1 packet")


def _write_selection(path: Path, packet: dict) -> None:
    if path.exists():
        if compare.load_list(path) == packet:
            return
        raise TaskError(f"refused to overwrite {path}: it differs from the new packet; move it or pick another path")
    try:
        state.write_valid(path, packet, compare.LIST_KIND)
    except OSError as e:
        raise TaskError(f"cannot write {path}: {e.strerror}") from None


def _emit_selection(path: Path, outside: dict, report: dict) -> None:
    packet = compare.selection(outside, report)
    _write_selection(path, packet)
    print(f"recreate compare: selection: {len(packet['capabilities'])} pending in {path}", file=sys.stderr)


def run(args) -> int:
    outside = compare.load_list(Path(args.outside))
    inside = compare.load_list(Path(args.inside))
    mapping = compare.load_map(Path(args.map)) if args.map else {}
    report = compare.compare(outside, inside, mapping)
    if args.out_selection:
        _emit_selection(Path(args.out_selection), outside, report)
    print(json.dumps(report, indent=2, sort_keys=True))
    print(f"recreate compare: {compare.summary(report)}", file=sys.stderr)
    return 0
