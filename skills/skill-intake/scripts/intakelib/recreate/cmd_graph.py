from __future__ import annotations

import json
import sys
from pathlib import Path

from .. import task
from ..task import TaskError
from . import capabilities, graph, state

HELP = "build the coarse import graph, its cycles and the dependency waves of the capabilities"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full graph, not the summary")


def _require(path: Path, hint: str) -> dict:
    if not path.is_file():
        raise TaskError(f"no {path.name} in {path.parent}; {hint}")
    return task.read_json(path)


def _derived(c: Path) -> set[tuple[str, str]]:
    path = c / "graph.json"
    edges = task.read_json(path)["units"]["edges"] if path.is_file() else []
    return {(e["from"], e["to"]) for e in edges if e["kinds"] == ["import"]}


def _declared_only(capabilities: list[dict], derived: set[tuple[str, str]]) -> list[dict]:
    return [{**cap, "depends_on": [d for d in cap["depends_on"] if (cap["capability_id"], d) not in derived]}
            for cap in capabilities]


def _graph(c: Path, task_id: str, capabilities: list[dict]) -> dict:
    inventory = _require(c / "inventory.json", "run recreate acquire first")
    doc = graph.analyze(c / "quarantine" / "src", inventory["files"], _declared_only(capabilities, _derived(c)))
    doc["task_id"] = task_id
    return doc


def _apply(caps: dict, units: list[dict]) -> None:
    by_id = {u["capability_id"]: u for u in units}
    for cap in caps["capabilities"]:
        cap["depends_on"] = by_id[cap["capability_id"]]["depends_on"]
        cap["wave"] = by_id[cap["capability_id"]]["wave"]
    caps["unknowns"] = [u for u in caps["unknowns"] if u != capabilities.EMPTY_DEPENDS]


def _write(c: Path, doc: dict, caps: dict) -> str | None:
    try:
        state.write_valid(c / "graph.json", doc, "import-graph")
        state.write_valid(c / "capabilities.json", caps, "capability-list")
    except state.SchemaFailure as e:
        return str(e)
    return None


def _summary_line(s: dict) -> str:
    return (f"recreate graph: {s['files']} files, {s['edges']} edges, {s['file_cycles']} file cycles, "
            f"{s['unit_cycles']} unit cycles, {s['waves']} waves")


def _brief(c: Path, doc: dict) -> str:
    units = doc["units"]
    return capabilities.brief({
        "artifact": str(c / "graph.json"), "capabilities": str(c / "capabilities.json"), **doc["summary"],
        "unit_edges": len(units["edges"]), "test_only_edges": len(units["test_only_edges"]),
        "largest_unit_cycle": max((len(cycle) for cycle in units["cycles"]), default=0),
    })


def _publish(c: Path, doc: dict, caps: dict, full: bool) -> int:
    failure = _write(c, doc, caps)
    if failure:
        print(f"recreate graph: internal error: {failure}", file=sys.stderr)
        return 1
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(c, doc))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    t = state.load(args.task)
    caps = _require(t.c / "capabilities.json", "run recreate capabilities first")
    doc = _graph(t.c, t.id, caps["capabilities"])
    _apply(caps, doc["units"]["nodes"])
    return _publish(t.c, doc, caps, args.json)
