from __future__ import annotations

import json
import sys

from . import authority, scenario_compare, state

HELP = "compare a run of a web scenario on the outside app with a run on the internal app, step by step"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--reference", required=True, help="the scenario.json of a run on the outside app, inside C")
    p.add_argument("--candidate", required=True, help="the scenario.json of a run on the internal app, inside C")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _summary(doc: dict, path) -> str:
    c = doc["counts"]
    return (f"recreate scenario-compare: {doc['status']}; {c['steps']} aligned steps, {c['same']} same, "
            f"{c['different']} different, {c['unknown']} unknown, {c['unaligned']} alignment failures; wrote {path}")


def _write(t, doc: dict):
    path = scenario_compare.record_path(t, doc)
    state.validate(path, doc, scenario_compare.KIND)
    authority.record(t, path, doc)
    return path


def _recorded(args) -> tuple[dict, object]:
    t = state.load(args.task)
    with state.transition(t):
        doc = scenario_compare.compare(state.load(args.task), args.reference, args.candidate)
        return doc, _write(t, doc)


def _report(doc: dict, path, full: bool) -> None:
    brief = {"artifact": str(path), "status": doc["status"], **doc["counts"]}
    print(json.dumps(doc if full else brief, indent=2, sort_keys=True))
    print(_summary(doc, path), file=sys.stderr)


def run(args) -> int:
    try:
        doc, path = _recorded(args)
    except state.SchemaFailure as e:
        print(f"recreate scenario-compare: internal error: {e}", file=sys.stderr)
        return 1
    _report(doc, path, args.json)
    return 0 if doc["status"] == scenario_compare.SAME else 1
