from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import NamedTuple

from .. import task
from ..task import TaskError
from . import authority, capabilities, curate, graph, state

HELP = "build the coarse import graph, its cycles and the dependency waves of the capabilities"
UNSET_DIGEST = "0" * 64
EDGES = "graph-edges.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full graph, not the summary")


def _require(t: task.Task, name: str, hint: str, retry: bool = False) -> dict:
    path = t.c / name
    if not path.is_file():
        raise TaskError(f"no {path.name} in {path.parent}; {hint}")
    return json.loads(authority.check(t, path, retry=retry))


class _Earlier(NamedTuple):
    imported: set[tuple[str, str]]
    declared: set[tuple[str, str]]


def _edges_path(t: task.Task) -> Path:
    return state.private_root(state.authority_root(t)) / EDGES


def _partition(doc: dict) -> dict:
    pairs = [([e["from"], e["to"]], e["kinds"]) for e in doc["units"]["edges"]]
    return {"imported": [p for p, kinds in pairs if kinds == ["import"]],
            "declared": [p for p, kinds in pairs if "declared" in kinds]}


def _earlier(t: task.Task) -> _Earlier:
    path = _edges_path(t)
    if not path.is_file():
        return _Earlier(set(), set())
    try:
        doc = task.read_json(path)
        return _Earlier({(a, b) for a, b in doc["imported"]}, {(a, b) for a, b in doc["declared"]})
    except (OSError, ValueError, KeyError, TypeError) as e:
        raise TaskError(f"refused: the graph edge record {path} is not readable ({e})") from None


def _declarations(cap: dict, earlier: _Earlier) -> list[str]:
    cid = cap["capability_id"]
    kept = {d for d in cap["depends_on"] if (cid, d) not in earlier.imported}
    return sorted(kept | {d for a, d in earlier.declared if a == cid})


def _declared_only(capabilities: list[dict], earlier: _Earlier) -> list[dict]:
    return [{**cap, "depends_on": _declarations(cap, earlier)} for cap in capabilities]


def _graph(t: task.Task, capabilities: list[dict]) -> dict:
    inventory = _require(t, "inventory.json", "run recreate acquire first")
    try:
        doc = graph.analyze(t.c / "quarantine" / "src", inventory["files"],
                            _declared_only(capabilities, _earlier(t)), anchor=t.c)
    except graph.SourceChanged as e:
        raise TaskError(f"refused: {e}") from None
    doc["task_id"] = t.id
    return doc


def _apply(caps: dict, units: list[dict]) -> None:
    by_id = {u["capability_id"]: u for u in units}
    for cap in caps["capabilities"]:
        cap["depends_on"] = by_id[cap["capability_id"]]["depends_on"]
        cap["wave"] = by_id[cap["capability_id"]]["wave"]
    caps["unknowns"] = [u for u in caps["unknowns"] if u != capabilities.EMPTY_DEPENDS]


def _schema_failure(t: task.Task, doc: dict, caps: dict) -> str | None:
    try:
        state.validate(t.c / "graph.json", {**doc, "capability_list_sha256": UNSET_DIGEST}, "import-graph")
        state.validate(t.c / "capabilities.json", caps, "capability-list")
    except state.SchemaFailure as e:
        return str(e)
    return None


def _write(t: task.Task, doc: dict, caps: dict) -> str | None:
    failure = _schema_failure(t, doc, caps)
    if failure:
        return failure
    task.write_json(_edges_path(t), _partition(doc))
    doc["capability_list_sha256"] = authority.record(t, t.c / "capabilities.json", caps)
    authority.record(t, t.c / "graph.json", doc)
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


def _publish(t: task.Task, doc: dict, caps: dict, full: bool) -> int:
    failure = _write(t, doc, caps)
    if failure:
        print(f"recreate graph: internal error: {failure}", file=sys.stderr)
        return 1
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(t.c, doc))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = curate.require_open(state.load(args.task))
        caps = _require(t, "capabilities.json", "run recreate capabilities first", retry=True)
        doc = _graph(t, caps["capabilities"])
        _apply(caps, doc["units"]["nodes"])
        return _publish(t, doc, caps, args.json)
