from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path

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


def _owned(t: task.Task, doc: dict, key: str, folder: str) -> dict:
    if doc["task_id"] != t.id:
        raise TaskError(f"refused: runs/{folder} holds a record of another task")
    if doc[key] != folder:
        raise TaskError(f"refused: the {key} of runs/{folder} is not its folder name")
    return doc


def _recorded(t: task.Task) -> list[tuple[str, str]]:
    found = [(kind, m.group(1)) for rel in authority.recorded(t)
             for kind, pattern in (("capture", CAPTURE), ("run", RUN)) if (m := pattern.match(rel))]
    if len(found) > MAX_INPUTS:
        raise TaskError(f"refused: the task records more than {MAX_INPUTS} captures and runs")
    return found


def _side(t: task.Task, kind: str, folder: str) -> tuple[dict, str]:
    name, schema, key = (("capture.json", "web-capture", "capture_id") if kind == "capture"
                         else ("run.json", "observation-run", "run_id"))
    doc, digest = _load(t, t.c / "runs" / folder / name, schema)
    return _owned(t, doc, key, folder), digest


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


def _build(t: task.Task) -> dict:
    inventory, inventory_sha = _load(t, t.c / "inventory.json", "app-inventory")
    graph, graph_sha = _graph(t)
    sides = [(kind, *_side(t, kind, folder)) for kind, folder in _recorded(t)]
    inp = runtime_reconcile.Inputs(inventory, graph, [d for k, d, _ in sides if k == "capture"],
                                   [d for k, d, _ in sides if k == "run"], _quarantine(t))
    _require_runs(inp)
    inputs = {"inventory_sha256": inventory_sha, "graph_sha256": graph_sha, **_input_rows(sides)}
    return {"schema_version": 1, "task_id": t.id, "created": task.now(), "inputs": inputs,
            **runtime_reconcile.reconcile(inp)}


def _brief(path: Path, doc: dict) -> str:
    return capabilities.brief({"artifact": str(path), **doc["summary"]})


def _summary_line(s: dict) -> str:
    return (f"recreate runtime-reconcile: {s['files']['loaded']} files loaded, {s['files']['never_seen']} never seen, "
            f"{s['dead_candidates']} dead-code candidates, {s['unmatched_runtime']} unmatched runtime scripts, "
            f"{s['gaps']} gaps")


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    path = t.c / RECORD
    try:
        state.validate(path, doc, "runtime-reconcile")
    except state.SchemaFailure as e:
        print(f"recreate runtime-reconcile: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, path, doc)
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(path, doc))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        return _publish(t, _build(t), args.json)
