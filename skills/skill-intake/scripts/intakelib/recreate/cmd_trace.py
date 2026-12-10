from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path
from typing import NamedTuple

from .. import task
from ..task import TaskError
from . import app_scan, authority, capabilities, curate, runner, state, trace

HELP = ("trace 1 literal seed (a module, a channel, a route, an API path or a string) through the application "
        "graph to the code that serves it, in pages of paths, nodes and edges")
RECORD = "trace.json"
EDITS = "trace-edits.json"
UNSET_DIGEST = "0" * 64
MAX_JSON_BYTES = 64 * 1024 * 1024
MAX_TEXT_BYTES = 4 * 1024 * 1024
MAX_SEED = 512
KINDS = ("module", "channel", "route", "api", "string")
RANGES = (("depth", 1, 64), ("max_nodes", 1, 50000), ("page", 1, 1_000_000), ("page_size", 1, 1000))
AUTHOR = "recreate trace"
SOURCES = {"app-graph.json": ("app-graph", "app-graph"), "routes.json": ("routes", "routes"),
           "endpoints.json": ("endpoints", "endpoints"), "inventory.json": ("app-inventory", "acquire"),
           "capabilities.json": ("capability-list", "capabilities")}
SEED_INPUT = {"route": "routes.json", "api": "endpoints.json", "string": "inventory.json"}


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--kind", required=True, choices=KINDS, help="what the seed names")
    p.add_argument("--seed", required=True, help="the literal seed, matched exactly")
    p.add_argument("--direction", choices=("outgoing", "incoming", "both"), default="outgoing",
                   help="follow edges from the seed, to the seed, or both walks")
    p.add_argument("--depth", type=int, default=16, help="the most hops from a seed node (1 to 64)")
    p.add_argument("--max-nodes", type=int, default=5000, help="stop the walk at this many nodes (1 to 50000)")
    p.add_argument("--page", type=int, default=1, help="the page of paths, nodes and edges to print")
    p.add_argument("--page-size", type=int, default=100, help="the rows of each list on 1 page (1 to 1000)")
    p.add_argument("--edits", action="store_true", help="also write C/trace-edits.json for recreate curate")
    p.add_argument("--json", action="store_true", help="print 1 page of the trace, not the summary")


def _check_args(args) -> None:
    for name, low, high in RANGES:
        if not low <= getattr(args, name) <= high:
            raise TaskError(f"--{name.replace('_', '-')} must be {low} to {high}")
    if not 1 <= len(args.seed) <= MAX_SEED or "\n" in args.seed or "\r" in args.seed:
        raise TaskError(f"--seed must be 1 to {MAX_SEED} characters with no line break")


class Loaded(NamedTuple):
    doc: dict
    sha256: str


def _parsed(name: str, body: bytes, kind: str) -> dict:
    if len(body) > MAX_JSON_BYTES:
        raise TaskError(f"refused: {name} is over {MAX_JSON_BYTES} bytes")
    try:
        doc = json.loads(body)
        app_scan.require_shallow(doc)
        return state.validate(Path(name), doc, kind)
    except (ValueError, RecursionError, state.SchemaFailure) as e:
        raise TaskError(f"refused: {name} is damaged: {e}") from None


def _input(t: task.Task, name: str) -> Loaded:
    kind, command = SOURCES[name]
    path = t.c / name
    if not path.is_file():
        raise TaskError(f"refused: no {name} in {t.c}; run recreate {command} first")
    body = authority.check(t, path, retry=False)
    return Loaded(_parsed(name, body, kind), hashlib.sha256(body).hexdigest())


class Reader:
    def __init__(self, t: task.Task, inventory: dict):
        self.t = t
        self.rows = {f["path"]: f for f in inventory["files"]}

    def _usable(self, path: str) -> dict | None:
        row = self.rows.get(path)
        return row if row and row.get("sha256") and row.get("bytes", 0) <= MAX_TEXT_BYTES else None

    def _body(self, path: str) -> bytes | None:
        try:
            return runner.read_under(self.t.c, f"quarantine/src/{path}", MAX_TEXT_BYTES)
        except TaskError:
            return None

    def read(self, path: str) -> str | None:
        row = self._usable(path)
        body = self._body(path) if row else None
        if body is None:
            return None
        if hashlib.sha256(body).hexdigest() != row["sha256"]:
            raise TaskError(f"refused: {path} in the quarantine differs from its inventory record; "
                            "trace reads only the acquired bytes")
        return body.decode("utf-8", errors="replace")


class Inputs(NamedTuple):
    graph: dict
    extra: Loaded | None
    caps: Loaded | None
    digests: dict


def _digests(graph: Loaded, kind: str, extra: Loaded | None, caps: Loaded | None) -> dict:
    out = {"app_graph_sha256": graph.sha256, "routes_sha256": None, "endpoints_sha256": None,
           "inventory_sha256": None, "capabilities_sha256": caps.sha256 if caps else None}
    if extra:
        out[SEED_INPUT[kind].replace(".json", "_sha256")] = extra.sha256
    return out


def _inputs(t: task.Task, args) -> Inputs:
    graph = _input(t, "app-graph.json")
    extra = _input(t, SEED_INPUT[args.kind]) if args.kind in SEED_INPUT else None
    caps = _input(t, "capabilities.json") if args.edits else None
    return Inputs(graph.doc, extra, caps, _digests(graph, args.kind, extra, caps))


def _found(t: task.Task, args, given: Inputs) -> trace.Found:
    graph, seed = given.graph, args.seed
    if args.kind == "module":
        return trace.module_seeds(graph, seed)
    if args.kind == "channel":
        return trace.channel_seeds(graph, seed)
    if args.kind == "string":
        return trace.string_seeds(graph, seed, Reader(t, given.extra.doc).read)
    sites = trace.route_sites if args.kind == "route" else trace.api_sites
    return trace.site_seeds(graph, sites(given.extra.doc, seed))


def _seeds(t: task.Task, args, given: Inputs) -> trace.Found:
    found = _found(t, args, given)
    if not found.nodes:
        raise TaskError(f"refused: the {args.kind} seed names no node of the graph "
                        f"({len(found.unknowns)} match(es) outside the graph)")
    return found


class Traced(NamedTuple):
    doc: dict
    edits: list[dict]


def _walked(graph: dict, args, found: trace.Found) -> dict:
    reaches, truncated = trace.walk(graph, found.nodes, args.direction, trace.Limits(args.depth, args.max_nodes))
    nodes = trace.node_rows(graph, reaches, found.nodes)
    return {"nodes": nodes, "edges": trace.edge_rows(reaches), "paths": trace.path_rows(reaches),
            "files": trace.files_of(nodes), "truncated": truncated,
            "unknowns": found.unknowns + trace.walk_unknowns(graph, reaches, truncated)}


def _summary(seeds: list[str], body: dict, edits: int) -> dict:
    return {"seed_nodes": len(seeds), **{k: len(body[k]) for k in ("nodes", "edges", "paths", "files", "unknowns")},
            "truncated": body["truncated"], "edits": edits}


def _traced(t: task.Task, args, given: Inputs) -> Traced:
    found = _seeds(t, args, given)
    body = _walked(given.graph, args, found)
    edits, unplaced = trace.propose(body["files"], given.caps.doc["capabilities"], args.kind) if given.caps else ([], [])
    body["unknowns"] += unplaced
    truncated = body.pop("truncated")
    doc = {"schema_version": 1, "task_id": t.id, "inputs": given.digests,
           "seed": {"kind": args.kind, "value": args.seed, "nodes": found.nodes}, "direction": args.direction,
           "limits": {"depth": args.depth, "max_nodes": args.max_nodes},
           "summary": _summary(found.nodes, {**body, "truncated": truncated}, len(edits)), **body, "edits": None}
    return Traced(doc, edits)


def _edits_doc(edits: list[dict]) -> dict | None:
    return {"schema_version": 1, "author": AUTHOR, "edits": edits} if edits else None


def _edits_entry(digest: str, count: int) -> dict:
    return {"path": EDITS, "sha256": digest, "count": count}


def _schema_failure(t: task.Task, doc: dict, edits: dict | None) -> str | None:
    try:
        state.validate(t.c / RECORD, {**doc, "edits": _edits_entry(UNSET_DIGEST, 1) if edits else None}, "trace")
        if edits:
            state.validate(t.c / EDITS, edits, curate.EDITS_SCHEMA)
    except state.SchemaFailure as e:
        return str(e)
    return None


def _write(t: task.Task, doc: dict, edits: dict | None) -> str | None:
    failure = _schema_failure(t, doc, edits)
    if failure:
        return failure
    digest = authority.record(t, t.c / EDITS, edits)
    doc["edits"] = _edits_entry(digest, len(edits["edits"])) if edits else None
    authority.record(t, t.c / RECORD, doc)
    return None


def _summary_line(s: dict) -> str:
    return (f"recreate trace: {s['seed_nodes']} seed node(s), {s['nodes']} nodes, {s['edges']} edges, "
            f"{s['paths']} paths, {s['files']} files, {s['unknowns']} unknowns, {s['edits']} edits")


def _brief(c: Path, doc: dict) -> str:
    edits = str(c / EDITS) if doc["edits"] else None
    return capabilities.brief({"artifact": str(c / RECORD), "edits_file": edits, **doc["summary"]})


def _page(doc: dict, args) -> dict:
    try:
        return trace.page(doc, args.page, args.page_size)
    except trace.Refused as e:
        raise TaskError(f"refused: {e}") from None


def _publish(t: task.Task, traced: Traced, args) -> int:
    view = _page(traced.doc, args)
    failure = _write(t, traced.doc, _edits_doc(traced.edits))
    if failure:
        print(f"recreate trace: internal error: {failure}", file=sys.stderr)
        return 1
    out = {"record": str(t.c / RECORD), **view} if args.json else None
    print(json.dumps(out, indent=2, sort_keys=True) if out else _brief(t.c, traced.doc))
    print(_summary_line(traced.doc["summary"]), file=sys.stderr)
    return 0


def _graph_checked(given: Inputs) -> Inputs:
    try:
        trace.check_graph(given.graph)
    except trace.Refused as e:
        raise TaskError(f"refused: app-graph.json is damaged: {e}") from None
    return given


def run(args) -> int:
    _check_args(args)
    t = state.load(args.task)
    with state.transition(t):
        given = _graph_checked(_inputs(t, args))
        return _publish(t, _traced(t, args, given), args)
