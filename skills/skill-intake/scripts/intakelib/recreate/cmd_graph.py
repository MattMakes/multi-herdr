from __future__ import annotations

import fcntl
import json
import os
import sys
from contextlib import contextmanager
from pathlib import Path
from typing import NamedTuple

from .. import task
from ..task import TaskError
from . import authority, capabilities, curate, graph, state

HELP = "build the coarse import graph, its cycles and the dependency waves of the capabilities"
LOCK = "capabilities.lock"
UNSET_DIGEST = "0" * 64


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full graph, not the summary")


def _require(t: task.Task, name: str, hint: str) -> dict:
    path = t.c / name
    if not path.is_file():
        raise TaskError(f"no {path.name} in {path.parent}; {hint}")
    return json.loads(authority.check(t, path))


class _Earlier(NamedTuple):
    imported: set[tuple[str, str]]
    declared: set[tuple[str, str]]


def _earlier(t: task.Task) -> _Earlier:
    edges = _require(t, "graph.json", "")["units"]["edges"] if (t.c / "graph.json").is_file() else []
    pairs = [((e["from"], e["to"]), e["kinds"]) for e in edges]
    return _Earlier({p for p, kinds in pairs if kinds == ["import"]}, {p for p, kinds in pairs if "declared" in kinds})


def _declarations(cap: dict, earlier: _Earlier) -> list[str]:
    cid = cap["capability_id"]
    kept = {d for d in cap["depends_on"] if (cid, d) not in earlier.imported}
    return sorted(kept | {d for a, d in earlier.declared if a == cid})


def _declared_only(capabilities: list[dict], earlier: _Earlier) -> list[dict]:
    return [{**cap, "depends_on": _declarations(cap, earlier)} for cap in capabilities]


def _graph(t: task.Task, capabilities: list[dict]) -> dict:
    inventory = _require(t, "inventory.json", "run recreate acquire first")
    doc = graph.analyze(t.c / "quarantine" / "src", inventory["files"], _declared_only(capabilities, _earlier(t)))
    doc["task_id"] = t.id
    return doc


def _apply(caps: dict, units: list[dict]) -> None:
    by_id = {u["capability_id"]: u for u in units}
    for cap in caps["capabilities"]:
        cap["depends_on"] = by_id[cap["capability_id"]]["depends_on"]
        cap["wave"] = by_id[cap["capability_id"]]["wave"]
    caps["unknowns"] = [u for u in caps["unknowns"] if u != capabilities.EMPTY_DEPENDS]


def _write(t: task.Task, doc: dict, caps: dict) -> str | None:
    graph_path, caps_path = t.c / "graph.json", t.c / "capabilities.json"
    try:
        state.validate(graph_path, {**doc, "capability_list_sha256": UNSET_DIGEST}, "import-graph")
        state.validate(caps_path, caps, "capability-list")
    except state.SchemaFailure as e:
        return str(e)
    doc["capability_list_sha256"] = authority.record(t, caps_path, caps)
    authority.record(t, graph_path, doc)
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


@contextmanager
def locked(t: task.Task):
    fd = os.open(state.private_root(state.authority_root(t)) / LOCK, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def run(args) -> int:
    t = state.load(args.task)
    curate.check_open(t.manifest)
    with locked(t):
        caps = _require(t, "capabilities.json", "run recreate capabilities first")
        doc = _graph(t, caps["capabilities"])
        _apply(caps, doc["units"]["nodes"])
        return _publish(t, doc, caps, args.json)
