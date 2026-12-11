from __future__ import annotations

import json
import sys

from .. import task
from ..task import TaskError
from . import app_scan, app_triage, authority, capabilities, flow, state

HELP = "trace the data flow, calls, returns and closures of the JavaScript files of a task, without running them"
FLOW = "flow.json"
INVENTORY = "inventory.json"
QUARANTINE = ("quarantine", "src")
TRACED = frozenset((flow.LANGUAGE, flow.TYPESCRIPT))


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--file", action="append", metavar="PATH",
                   help="trace only this JavaScript path of the inventory; give it again for more files")
    p.add_argument("--name", help="print the bindings and functions of this name, not the summary")
    p.add_argument("--json", action="store_true", help="print the whole flow record, not the summary")


def _inventory(t: task.Task) -> list[dict]:
    path = t.c / INVENTORY
    if not path.is_file():
        raise TaskError(f"no {INVENTORY} in {t.c}; run recreate acquire first")
    return _parsed(path, authority.check(t, path, retry=False))["files"]


def _parsed(path, raw: bytes) -> dict:
    try:
        doc = app_scan.parse_json(raw, INVENTORY)
        app_scan.require_shallow(doc)
        state.validate(path, doc, "app-inventory")
    except (app_scan.ArtifactError, ValueError, state.SchemaFailure) as e:
        raise TaskError(f"refused: {INVENTORY} is not a valid inventory ({e})") from None
    return doc


def _selected(files: list[dict], paths: list[str] | None) -> list[dict]:
    if paths is None:
        return [f for f in files if f["language"] in TRACED]
    by_path = {f["path"]: f for f in files}
    for path in paths:
        if by_path.get(path, {}).get("language") != flow.LANGUAGE:
            raise TaskError(f"refused: {path} is not a JavaScript file of the inventory")
    return [by_path[p] for p in sorted(set(paths))]


def _analyze(t: task.Task, files: list[dict]) -> dict:
    try:
        doc = flow.analyze(t.c, QUARANTINE, files)
    except (flow.SourceChanged, flow.FlowLimit) as e:
        raise TaskError(f"refused: {e}") from None
    return {"schema_version": doc.pop("schema_version"), "task_id": t.id, **doc}


def _output(t: task.Task, doc: dict, args) -> str:
    if args.name is not None:
        return json.dumps(flow.query(doc, args.name), indent=2, sort_keys=True)
    if args.json:
        return json.dumps(doc, indent=2, sort_keys=True)
    return capabilities.brief({"artifact": str(t.c / FLOW), **doc["summary"]})


def _summary_line(s: dict) -> str:
    return (f"recreate flow: {s['files']} files, {s['unread']} unread, {s['functions']} functions, "
            f"{s['bindings']} bindings, {s['calls']} calls, {s['unknowns']} unknowns")


def _publish(t: task.Task, doc: dict, args) -> int:
    try:
        state.validate(t.c / FLOW, doc, "flow")
    except state.SchemaFailure as e:
        print(f"recreate flow: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, t.c / FLOW, doc)
    print(_output(t, doc, args))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = app_triage.trust_manifest(state.load(args.task))
        doc = _analyze(t, _selected(_inventory(t), args.file))
        return _publish(t, doc, args)
