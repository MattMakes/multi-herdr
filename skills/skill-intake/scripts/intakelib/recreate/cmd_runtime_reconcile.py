from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path
from typing import NamedTuple

from .. import task
from ..task import TaskError
from . import app_scan, authority, capabilities, runtime_reconcile, state

HELP = "match the known scripts and modules with the web captures and the observe-run runs of a task"
RECORD = "runtime-reconcile.json"
CAPTURE = re.compile(r"^C/runs/([^/]+)/capture\.json$")
RUN = re.compile(r"^C/runs/([^/]+)/run\.json$")
MAX_INPUTS = 1000
MAX_INPUT_BYTES = 64 << 20


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _parse(path: Path, body: bytes) -> dict:
    if len(body) > MAX_INPUT_BYTES:
        raise TaskError(f"refused: {path.name} is over {MAX_INPUT_BYTES} bytes")
    try:
        doc = json.loads(body)
    except (ValueError, RecursionError) as e:
        raise TaskError(f"refused: {path.name} is not valid JSON ({e})") from None
    if not isinstance(doc, dict):
        raise TaskError(f"refused: {path.name} is not a JSON object")
    return doc


def _load(t: task.Task, path: Path, kind: str) -> tuple[dict, str]:
    if not path.is_file():
        raise TaskError(f"refused: no {path.name} in {path.parent}; run recreate acquire first")
    body = authority.check(t, path)
    doc = _parse(path, body)
    try:
        app_scan.require_shallow(doc)
        state.validate(path, doc, kind)
    except (ValueError, state.SchemaFailure) as e:
        raise TaskError(f"refused: {path.name}: {e}") from None
    return doc, hashlib.sha256(body).hexdigest()


def _owned(doc: dict, expected: dict[str, str], folder: str) -> None:
    for key, value in expected.items():
        if doc[key] != value:
            what = "holds a record of another task" if key == "task_id" else f"has a {key} that is not its folder name"
            raise TaskError(f"refused: runs/{folder} {what}")


def _recorded(t: task.Task) -> list[tuple[str, str]]:
    found = [(kind, m.group(1)) for rel in authority.recorded(t)
             for kind, pattern in (("capture", CAPTURE), ("run", RUN)) if (m := pattern.match(rel))]
    if len(found) > MAX_INPUTS:
        raise TaskError(f"refused: the task records more than {MAX_INPUTS} captures and runs")
    return found


class _Kind(NamedTuple):
    name: str
    schema: str
    key: str


KINDS = {"capture": _Kind("capture.json", "web-capture", "capture_id"),
         "run": _Kind("run.json", "observation-run", "run_id")}


def _side(t: task.Task, kind: str, folder: str) -> tuple[dict, str]:
    spec = KINDS[kind]
    loaded = _load(t, t.c / "runs" / folder / spec.name, spec.schema)
    _owned(loaded[0], {"task_id": t.id, spec.key: folder}, folder)
    return loaded


def _graph(t: task.Task) -> tuple[dict | None, str | None]:
    path = t.c / "graph.json"
    return _load(t, path, "import-graph") if path.is_file() else (None, None)


def _quarantine(t: task.Task) -> tuple[str, ...]:
    root = t.c / "quarantine"
    return tuple(dict.fromkeys([str(root), str(root.resolve())]))


def _input_rows(sides: list[tuple[str, dict, str]]) -> dict:
    return {"captures": [{"capture_id": d["capture_id"], "source": d["source"], "sha256": s}
                         for k, d, s in sides if k == "capture"],
            "runs": [{"run_id": d["run_id"], "status": d["status"], "sha256": s} for k, d, s in sides if k == "run"]}


def _require_runs(inp: runtime_reconcile.Inputs) -> None:
    if not inp.runs and not any(c["source"] in runtime_reconcile.WEB_SOURCES for c in inp.captures):
        raise TaskError("refused: no run to reconcile; run recreate web capture, web scenario, web har "
                        "or observe-run first")


def _docs(sides: list[tuple[str, dict, str]], kind: str) -> list[dict]:
    return [doc for k, doc, _ in sides if k == kind]


def _inputs(t: task.Task) -> tuple[runtime_reconcile.Inputs, dict]:
    inventory = _load(t, t.c / "inventory.json", "app-inventory")
    graph = _graph(t)
    sides = [(kind, *_side(t, kind, folder)) for kind, folder in _recorded(t)]
    inp = runtime_reconcile.Inputs(inventory[0], graph[0], _docs(sides, "capture"), _docs(sides, "run"),
                                   _quarantine(t))
    return inp, {"inventory_sha256": inventory[1], "graph_sha256": graph[1], **_input_rows(sides)}


def _build(t: task.Task) -> dict:
    inp, inputs = _inputs(t)
    _require_runs(inp)
    return {"schema_version": 1, "task_id": t.id, "created": task.now(), "inputs": inputs,
            **runtime_reconcile.reconcile(inp)}


def _brief(path: Path, doc: dict) -> str:
    return capabilities.brief({"artifact": str(path), **doc["summary"]})


def _summary_line(s: dict) -> str:
    return (f"recreate runtime-reconcile: {s['files']['loaded']} files loaded, {s['files']['never_seen']} never seen, "
            f"{s['dead_candidates']} dead-code candidates, {s['unmatched_runtime']} unmatched runtime scripts, "
            f"{s['gaps']} gaps")


def _schema_failure(path: Path, doc: dict) -> str | None:
    try:
        state.validate(path, doc, "runtime-reconcile")
    except state.SchemaFailure as e:
        return str(e)
    return None


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    path = t.c / RECORD
    failure = _schema_failure(path, doc)
    if failure:
        print(f"recreate runtime-reconcile: internal error: {failure}", file=sys.stderr)
        return 1
    authority.record(t, path, doc)
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(path, doc))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        return _publish(t, _build(t), args.json)
