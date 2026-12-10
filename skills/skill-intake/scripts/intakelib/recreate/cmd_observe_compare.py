from __future__ import annotations

import json
import re
import sys
from pathlib import Path

from .. import task
from ..task import TaskError
from . import app_scan, authority, observe_compare, state

HELP = "compare 2 sandboxed runs of 1 task: exit status, output and file effects"
RUN_ID = re.compile(r"^r-[0-9a-f]{16}\Z")
FOLDER = "observe-compare"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--left", required=True, help="the run id of the first run, r-<16 hex digits>")
    p.add_argument("--right", required=True, help="the run id of the second run, r-<16 hex digits>")


def _run_ids(args) -> tuple[str, str]:
    for given in (args.left, args.right):
        if not RUN_ID.match(given):
            raise TaskError(f"refused: {given!r} is not a run id; give r-<16 hex digits> as observe-run printed it")
    if args.left == args.right:
        raise TaskError("refused: give 2 different runs")
    return args.left, args.right


def _identity(t: task.Task, run_id: str, doc: dict) -> None:
    if doc["task_id"] != t.id:
        raise TaskError(f"refused: the record of {run_id} names another task")
    if doc["run_id"] != run_id:
        raise TaskError(f"refused: the record of {run_id} names another run")


def _checked(path: Path, trusted: authority.Trusted) -> dict:
    if len(trusted.body) > observe_compare.RUN_LIMIT:
        raise TaskError(f"refused: {path} is larger than {observe_compare.RUN_LIMIT} bytes")
    try:
        app_scan.require_shallow(trusted.doc)
        return state.validate(path, trusted.doc, "observation-run")
    except (ValueError, state.SchemaFailure) as e:
        raise TaskError(f"refused: {path}: {e}") from None


def _run(t: task.Task, run_id: str) -> tuple[dict, str]:
    path = t.c / "runs" / run_id / "run.json"
    trusted = authority.trusted(t, path)
    doc = _checked(path, trusted)
    _identity(t, run_id, doc)
    return doc, trusted.sha256


def _side(t: task.Task, run_id: str) -> tuple[dict, dict]:
    doc, digest = _run(t, run_id)
    return doc, {"run_id": run_id, "run_sha256": digest}


def _record(t: task.Task, ids: tuple[str, str]) -> tuple[Path, dict]:
    sides = [_side(t, run_id) for run_id in ids]
    doc = {"task_id": t.id, "created": task.now(), "left": sides[0][1], "right": sides[1][1],
           **observe_compare.compare(sides[0][0], sides[1][0])}
    return t.c / FOLDER / f"{ids[0]}.{ids[1]}.json", doc


def _written(t: task.Task, path: Path, doc: dict) -> bool:
    try:
        state.validate(path, doc, "observe-compare")
    except state.SchemaFailure as e:
        print(f"recreate observe-compare: internal error: {e}", file=sys.stderr)
        return False
    authority.record(t, path, doc)
    return True


def _summary(doc: dict) -> str:
    named = [name for name, part in doc["parts"].items() if part["result"] != observe_compare.EQUAL]
    return f"recreate observe-compare: {doc['verdict']}" + (f" ({', '.join(named)})" if named else "")


def _report(path: Path, doc: dict) -> int:
    print(json.dumps(dict(doc, record=str(path)), indent=2))
    print(_summary(doc), file=sys.stderr)
    return 0


def run(args) -> int:
    ids = _run_ids(args)
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        path, doc = _record(t, ids)
        if not _written(t, path, doc):
            return 1
    return _report(path, doc)
