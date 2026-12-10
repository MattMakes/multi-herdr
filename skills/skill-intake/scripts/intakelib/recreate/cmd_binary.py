from __future__ import annotations

import json
import sys
from pathlib import Path

from .. import task
from ..task import TaskError
from . import app_scan, authority, capabilities, native_binary, state

HELP = "read the native binaries of the quarantine statically: headers, sections, symbols, imports, exports, strings"
RECORD = "binary.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _inventory(t: task.Task) -> dict:
    path = t.c / "inventory.json"
    if not path.is_file():
        raise TaskError(f"no {path.name} in {t.c}; run recreate acquire first")
    body = authority.check(t, path, retry=False)
    try:
        doc = json.loads(body)
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise TaskError(f"refused: {path.name} is not readable ({e})") from None
    return doc


def _analysis(t: task.Task, inventory: dict) -> dict:
    try:
        doc = native_binary.analyze(t.c / "quarantine" / "src", inventory["files"])
    except native_binary.SourceChanged as e:
        raise TaskError(f"refused: {e}") from None
    return {"task_id": t.id, **doc}


def _summary_line(s: dict) -> str:
    return (f"recreate binary: {s['binaries']} binaries, {s['slices']} slices, {s['with_problems']} with problems, "
            f"{s['unread']} unread")


def _schema_failure(path: Path, doc: dict) -> str | None:
    try:
        state.validate(path, doc, "binary")
    except state.SchemaFailure as e:
        return str(e)
    return None


def _output(path: Path, doc: dict, full: bool) -> str:
    return json.dumps(doc, indent=2, sort_keys=True) if full else capabilities.brief({"artifact": str(path),
                                                                                       **doc["summary"]})


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    path = t.c / RECORD
    failure = _schema_failure(path, doc)
    if failure:
        print(f"recreate binary: internal error: {failure}", file=sys.stderr)
        return 1
    authority.record(t, path, doc)
    print(_output(path, doc, full))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        return _publish(t, _analysis(t, _inventory(t)), args.json)
