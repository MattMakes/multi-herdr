from __future__ import annotations

import json
import re
import sys
from pathlib import Path

from .. import task
from ..task import TaskError
from . import app_graph, app_scan, app_triage, authority, capabilities, state

HELP = ("build the semantic graph of a JavaScript or TypeScript app: modules, packages, entries, chunks, "
        "processes, IPC channels and native bindings, with evidence, coverage and unknowns")
RECORD = "app-graph.json"
INVENTORY = "inventory.json"
CAPTURE = "capture.json"
MAX_JSON_BYTES = 64 * 1024 * 1024
CAPTURE_DIR = re.compile(r"^w-[0-9a-f]{16}\Z")
FILE_KEYS = (("path", str), ("role", str), ("language", str))


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full graph, not the summary")


def _trusted_body(t: task.Task, path: Path) -> bytes:
    if not path.is_file():
        raise TaskError(f"refused: no {path.name} in {path.parent}; run recreate acquire first")
    body = authority.check(t, path)
    if len(body) > MAX_JSON_BYTES:
        raise TaskError(f"refused: {path} is over {MAX_JSON_BYTES} bytes")
    return body


def _trusted_json(t: task.Task, path: Path) -> object:
    try:
        doc = json.loads(_trusted_body(t, path))
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise TaskError(f"refused: {path} is not usable JSON ({e})") from None
    return doc


def _file_ok(row) -> bool:
    return isinstance(row, dict) and all(isinstance(row.get(k), kind) for k, kind in FILE_KEYS)


def _inventory_files(t: task.Task) -> list[dict]:
    doc = _trusted_json(t, t.c / INVENTORY)
    files = doc.get("files") if isinstance(doc, dict) else None
    if not isinstance(files, list) or not all(_file_ok(f) for f in files):
        raise TaskError(f"refused: {t.c / INVENTORY} has no valid file list")
    return files


def _capture_paths(c: Path) -> list[Path]:
    runs = c / "runs"
    if not runs.is_dir() or runs.is_symlink():
        return []
    return sorted(d / CAPTURE for d in runs.iterdir() if CAPTURE_DIR.match(d.name) and (d / CAPTURE).exists())


def _captures(t: task.Task) -> list[app_graph.Capture]:
    found = []
    for path in _capture_paths(t.c):
        doc = _trusted_json(t, path)
        if not isinstance(doc, dict):
            raise TaskError(f"refused: {path} is not a JSON object")
        found.append(app_graph.Capture(path.parent.name, doc))
    return found


def _graph(t: task.Task) -> dict:
    inputs = app_graph.Inputs(t.c, _inventory_files(t), _captures(t))
    try:
        doc = app_graph.build(inputs)
    except app_graph.Refused as e:
        raise TaskError(f"refused: {e}") from None
    return {**doc, "task_id": t.id}


def _summary_line(doc: dict) -> str:
    c = doc["coverage"]
    unresolved = c["unresolved_package"] + c["unresolved_local"] + c["unresolved_dynamic"]
    return (f"recreate app-graph: {c['modules']} modules, {len(doc['edges'])} edges, {unresolved} unresolved "
            f"({c['unresolved_package']} package, {c['unresolved_local']} local, {c['unresolved_dynamic']} dynamic), "
            f"{len(doc['unknowns'])} unknowns")


def _brief(c: Path, doc: dict) -> str:
    cov = doc["coverage"]
    return capabilities.brief({"artifact": str(c / RECORD), "nodes": len(doc["nodes"]), "edges": len(doc["edges"]),
                               "unknowns": len(doc["unknowns"]), **{k: v for k, v in cov.items()}})


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    try:
        state.validate(t.c / RECORD, doc, "app-graph")
    except state.SchemaFailure as e:
        print(f"recreate app-graph: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, t.c / RECORD, doc)
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(t.c, doc))
    print(_summary_line(doc), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = app_triage.trust_manifest(state.load(args.task))
        return _publish(t, _graph(t), args.json)
