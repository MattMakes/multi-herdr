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


def run(args) -> int:
    t = state.load(args.task)
    inventory = _require(t.c / "inventory.json", "run recreate acquire first")
    caps = _require(t.c / "capabilities.json", "run recreate capabilities first")
    doc = graph.analyze(t.c / "quarantine" / "src", inventory["files"], caps["capabilities"])
    doc["task_id"] = t.id
    units = {u["capability_id"]: u for u in doc["units"]["nodes"]}
    for cap in caps["capabilities"]:
        cap["depends_on"] = units[cap["capability_id"]]["depends_on"]
        cap["wave"] = units[cap["capability_id"]]["wave"]
    try:
        state.write_valid(t.c / "graph.json", doc, "import-graph")
        state.write_valid(t.c / "capabilities.json", caps, "capability-list")
    except state.SchemaFailure as e:
        raise TaskError(str(e)) from e
    print(json.dumps(doc, indent=2, sort_keys=True))
    s = doc["summary"]
    print(f"recreate graph: {s['files']} files, {s['edges']} edges, {s['file_cycles']} file cycles, "
          f"{s['unit_cycles']} unit cycles, {s['waves']} waves", file=sys.stderr)
    return 0
