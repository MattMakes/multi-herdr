#!/usr/bin/env python3
from collections import namedtuple
from pathlib import Path
import sys

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parents[1] / "scripts")]

from depth_panel import SHALLOW_MIN_FORWARDER_SHARE, THRESHOLDS, Scope, in_band, panel
from humanize_code import OneLineParser, json_text, write_text
from sweep_two import repository_root
from workspace import adapter_for, fail, relative, require_file, scope_files

Place = namedtuple("Place", "path start_line end_line function")

NOTES = [
    "Name resolution is by name only: a call or a use counts for every item with that name in scope.",
    "Rust only. Test code is measured nowhere and never counts as a use or a caller.",
    "The numbers are a panel. No depth metric is validated, so no single score is printed.",
]

FIXED_FIELDS = {"lane": "A", "command": "analyze", "thresholds": THRESHOLDS, "notes": NOTES}

OUTCOMES = {
    "shallow": {
        "reading": "interface large for what it hides",
        "proposed_outcome": "deepen: merge forwarders into their callers, or hide pub surface behind fewer entry points",
    },
    "unused-surface": {
        "reading": "pub item with no use outside its file",
        "proposed_outcome": "make the item private, or remove it when nothing uses it",
    },
    "bouncing": {
        "reading": "a reader opens many files to follow 1 concept",
        "proposed_outcome": "move the called helpers next to this function, or deepen the module it bounces through",
    },
    "cluster": {
        "reading": "files that change together and call each other",
        "proposed_outcome": "name the concept in 1 sentence; deepen it when it is 1 concept, else leave",
    },
}


def main(argv):
    args = build_parser().parse_args(argv)
    return args.run(args)


def build_parser():
    parser = OneLineParser(prog="depth_lane.py")
    commands = parser.add_subparsers(dest="command", required=True)
    analyze_parser = commands.add_parser("analyze")
    analyze_parser.add_argument("--file", required=True)
    analyze_parser.add_argument("--scope", nargs="+", action="extend", required=True)
    analyze_parser.add_argument("--repo", required=True)
    analyze_parser.add_argument("--out", required=True)
    analyze_parser.set_defaults(run=run_analyze)
    return parser


def run_analyze(args):
    target = require_file(args.file)
    if adapter_for(target) is None:
        fail(f"no language adapter for: {target}")
    root = repository_root(args.repo)
    write_text(args.out, json_text(analyze(relative(target, root), args.scope, root)))
    return 0


def analyze(path, scope_dirs, root):
    scope = Scope(sorted(set(scope_files(scope_dirs, root)) | {path}), root)
    numbers = panel(scope, path, root)
    found = numbered(candidates(Place(path, 1, scope.files[path].lines, None), numbers))
    return {**FIXED_FIELDS, **target_fields(path, scope_dirs, root), "numbers": numbers, "candidates": found}


def target_fields(path, scope_dirs, root):
    return {"file": path, "scope": sorted(relative(folder, root) for folder in scope_dirs)}


def candidates(whole_file, numbers):
    path = whole_file.path
    found = shallow(numbers, whole_file) + unused_surface(numbers, path) + bouncing(numbers, path) + cluster(numbers, whole_file)
    return sorted(found, key=candidate_order)


def candidate_order(found):
    return found["start_line"], found["type"], found["function"] or "", json_text(found["evidence"])


def shallow(numbers, whole_file):
    share, body = numbers["A3"]["share"], numbers["A2"]
    forwarding = share is not None and share >= SHALLOW_MIN_FORWARDER_SHARE
    if not (forwarding or in_band(body["depth_rank"], body["files_ranked"])):
        return []
    evidence = {key: body[key] for key in ("depth_ratio", "depth_rank", "files_ranked", "lines")}
    return [candidate("shallow", whole_file, {"A3": share, **evidence})]


def unused_surface(numbers, path):
    use = numbers["A4"]
    evidence = {"pub_items": use["pub_items"], "share_used": use["share_used"]}
    return [candidate("unused-surface", Place(path, row["line"], row["line"], None), {"item": row["item"], **evidence}) for row in use["unused_rows"]]


def bouncing(numbers, path):
    rows = sorted(numbers["A5"].items())
    found = [(name, row) for name, row in rows if row["count"] > 0 and in_band(row["rank"], row["functions_ranked"])]
    return [candidate("bouncing", Place(path, row["line"], row["end_line"], name), bounce_evidence(row)) for name, row in found]


def bounce_evidence(row):
    return {"A5": row["count"], "files": row["files"], "rank": row["rank"], "functions_ranked": row["functions_ranked"]}


def cluster(numbers, whole_file):
    rows = numbers["A6"]["cluster"]
    return [candidate("cluster", whole_file, {"files": [row["path"] for row in rows], "rows": rows})] if rows else []


def candidate(kind, place, evidence):
    return {"lane": "A", "type": kind, **place._asdict(), "evidence": evidence, **OUTCOMES[kind]}


def numbered(found):
    return [{**item, "id": f"A-{number:03d}"} for number, item in enumerate(found, start=1)]


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
