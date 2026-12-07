from __future__ import annotations

import json
import sys
from pathlib import Path

from .. import task
from ..task import TaskError
from . import graph, state

HELP = "build the coarse import graph, its cycles and the dependency waves of the capabilities"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")


def _require(path: Path, hint: str) -> dict:
    if not path.is_file():
        raise TaskError(f"no {path.name} in {path.parent}; {hint}")
    return task.read_json(path)


def _graph(c: Path, task_id: str, capabilities: list[dict]) -> dict:
    inventory = _require(c / "inventory.json", "run recreate acquire first")
    doc = graph.analyze(c / "quarantine" / "src", inventory["files"], capabilities)
    doc["task_id"] = task_id
    return doc


def _apply(capabilities: list[dict], units: list[dict]) -> None:
    by_id = {u["capability_id"]: u for u in units}
    for cap in capabilities:
        cap["depends_on"] = by_id[cap["capability_id"]]["depends_on"]
        cap["wave"] = by_id[cap["capability_id"]]["wave"]


def _write(c: Path, doc: dict, caps: dict) -> None:
    try:
        state.write_valid(c / "graph.json", doc, "import-graph")
        state.write_valid(c / "capabilities.json", caps, "capability-list")
    except state.SchemaFailure as e:
        raise TaskError(str(e)) from e


def _summary_line(s: dict) -> str:
    return (f"recreate graph: {s['files']} files, {s['edges']} edges, {s['file_cycles']} file cycles, "
            f"{s['unit_cycles']} unit cycles, {s['waves']} waves")


def run(args) -> int:
    t = state.load(args.task)
    caps = _require(t.c / "capabilities.json", "run recreate capabilities first")
    doc = _graph(t.c, t.id, caps["capabilities"])
    _apply(caps["capabilities"], doc["units"]["nodes"])
    _write(t.c, doc, caps)
    print(json.dumps(doc, indent=2, sort_keys=True))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0
