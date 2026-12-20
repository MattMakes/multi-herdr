from __future__ import annotations

from collections import deque
from typing import Callable, NamedTuple

from . import capabilities

DIRECTIONS = ("incoming", "outgoing")
SERVED = frozenset(("ipc-handle", "ipc-listen"))
SERVED_BY = "ipc-served-by"
LISTS = ("nodes", "edges", "paths")


class Refused(Exception):
    pass


class Edge(NamedTuple):
    src: str
    dst: str
    kind: str
    derived: bool
    evidence: list


class Found(NamedTuple):
    nodes: list[str]
    unknowns: list[dict]


class Reach(NamedTuple):
    hops: dict[str, int]
    parent: dict[str, str]
    followed: list[Edge]


class Limits(NamedTuple):
    depth: int
    max_nodes: int


def unknown(kind: str, reason: str, node: str | None = None, path: str | None = None,
            line: int | None = None) -> dict:
    return {"kind": kind, "node": node, "path": path, "line": line, "reason": reason}


def check_graph(graph: dict) -> None:
    ids = {n["id"] for n in graph["nodes"]}
    stray = sorted({x for e in graph["edges"] for x in (e["from"], e["to"])} - ids)
    if stray:
        raise Refused(f"an edge names a node that the graph does not hold: {stray[0]}")


def _module_match(node: dict, seed: str) -> bool:
    if node["kind"] == "package":
        return node["name"] == seed
    return node["kind"] == "module" and seed in (node["id"], node.get("path"))


def module_seeds(graph: dict, seed: str) -> Found:
    return Found([n["id"] for n in graph["nodes"] if _module_match(n, seed)], [])


def channel_seeds(graph: dict, seed: str) -> Found:
    return Found([n["id"] for n in graph["nodes"] if n["kind"] == "ipc-channel" and n["name"] == seed], [])


class Site(NamedTuple):
    origin: str
    path: str
    line: int | None


class SiteIndex:
    def __init__(self, graph: dict):
        self.ids = {n["id"] for n in graph["nodes"]}
        self.chunks = {n["path"]: n["id"] for n in graph["nodes"] if n["kind"] == "chunk" and n.get("path")}

    def node(self, site: Site) -> str | None:
        if site.origin != "tree":
            return self.chunks.get(site.path)
        nid = f"module:tree:{site.path}"
        return nid if nid in self.ids else None


def _site_unknown(site: Site) -> dict:
    return unknown("site", "the seed is found here, but the graph has no node for this file",
                   path=site.path, line=site.line)


def site_seeds(graph: dict, sites: list[Site]) -> Found:
    index = SiteIndex(graph)
    named = [(index.node(s), s) for s in sites]
    return Found(sorted({nid for nid, _ in named if nid}), [_site_unknown(s) for nid, s in named if not nid])


def route_sites(routes: dict, seed: str) -> list[Site]:
    return [Site(r["source"]["origin"], r["source"]["path"], r["source"]["line"])
            for r in routes["routes"] if r["pattern"] == seed]


def api_sites(endpoints: dict, seed: str) -> list[Site]:
    return [Site(s["source"], s["file"], s["line"]) for e in endpoints["endpoints"] if e["template"] == seed
            for s in e["sites"]]


def tree_modules(graph: dict) -> list[dict]:
    return [n for n in graph["nodes"] if n["kind"] == "module" and n.get("origin") == "tree" and n.get("path")]


def _unread(node: dict) -> dict:
    return unknown("unread", "the text of this module was not read, so the seed can be in it",
                   node=node["id"], path=node["path"])


def string_seeds(graph: dict, seed: str, read: Callable[[str], str | None]) -> Found:
    texts = [(n, read(n["path"])) for n in sorted(tree_modules(graph), key=lambda n: n["id"])]
    return Found([n["id"] for n, text in texts if text is not None and seed in text],
                 [_unread(n) for n, text in texts if text is None])


def edges_of(graph: dict) -> list[Edge]:
    base = [Edge(e["from"], e["to"], e["kind"], False, e["evidence"]) for e in graph["edges"]]
    served = [Edge(e["to"], e["from"], SERVED_BY, True, e["evidence"]) for e in graph["edges"] if e["kind"] in SERVED]
    return base + served


def adjacency(edges: list[Edge], direction: str) -> dict[str, list[tuple[str, Edge]]]:
    out: dict[str, list[tuple[str, Edge]]] = {}
    for e in edges:
        here, there = (e.src, e.dst) if direction == "outgoing" else (e.dst, e.src)
        out.setdefault(here, []).append((there, e))
    return {k: sorted(v, key=lambda p: (p[0], p[1].kind, p[1].derived)) for k, v in out.items()}


class Budget:
    def __init__(self, limit: int, seeds: list[str]):
        self.limit = limit
        self.seen = set(seeds)
        self.truncated = False

    def admit(self, node: str) -> bool:
        if node in self.seen:
            return True
        if len(self.seen) >= self.limit:
            self.truncated = True
            return False
        self.seen.add(node)
        return True


class Walker:
    def __init__(self, adj: dict[str, list[tuple[str, Edge]]], depth: int, budget: Budget):
        self.adj = adj
        self.depth = depth
        self.budget = budget
        self.hops: dict[str, int] = {}
        self.parent: dict[str, str] = {}
        self.followed: list[Edge] = []

    def _visit(self, node: str, there: str) -> bool:
        if there in self.hops or not self.budget.admit(there):
            return False
        self.hops[there] = self.hops[node] + 1
        self.parent[there] = node
        return True

    def _step(self, node: str) -> list[str]:
        fresh = []
        for there, edge in self.adj.get(node, ()):
            if self._visit(node, there):
                fresh.append(there)
            if there in self.hops:
                self.followed.append(edge)
        return fresh

    def run(self, seeds: list[str]) -> Reach:
        self.hops = dict.fromkeys(seeds, 0)
        queue = deque(seeds)
        while queue:
            node = queue.popleft()
            if self.hops[node] < self.depth:
                queue.extend(self._step(node))
        return Reach(self.hops, self.parent, self.followed)


def directions(direction: str) -> tuple[str, ...]:
    return DIRECTIONS if direction == "both" else (direction,)


def walk(graph: dict, seeds: list[str], direction: str, limits: Limits) -> tuple[dict[str, Reach], bool]:
    edges, budget = edges_of(graph), Budget(limits.max_nodes, seeds)
    return ({d: Walker(adjacency(edges, d), limits.depth, budget).run(seeds) for d in directions(direction)},
            budget.truncated)


def _node_row(node: dict, reaches: dict[str, Reach], seeds: set[str]) -> dict:
    nid = node["id"]
    return {"id": nid, "kind": node["kind"], "name": node["name"], "path": node.get("path"), "seed": nid in seeds,
            "reached": [{"direction": d, "hops": r.hops[nid]} for d, r in sorted(reaches.items()) if nid in r.hops]}


def node_rows(graph: dict, reaches: dict[str, Reach], seeds: list[str]) -> list[dict]:
    reached = {nid for r in reaches.values() for nid in r.hops}
    rows = (_node_row(n, reaches, set(seeds)) for n in graph["nodes"] if n["id"] in reached)
    return sorted(rows, key=lambda n: n["id"])


def edge_rows(reaches: dict[str, Reach]) -> list[dict]:
    unique = {(e.src, e.dst, e.kind, e.derived): e for r in reaches.values() for e in r.followed}
    return [{"from": e.src, "to": e.dst, "kind": e.kind, "derived": e.derived, "evidence": e.evidence}
            for _, e in sorted(unique.items())]


def _path(reach: Reach, nid: str) -> list[str]:
    out = [nid]
    while out[-1] in reach.parent:
        out.append(reach.parent[out[-1]])
    return out[::-1]


def path_rows(reaches: dict[str, Reach]) -> list[dict]:
    return [{"direction": d, "to": nid, "nodes": _path(r, nid)}
            for d, r in sorted(reaches.items()) for nid in sorted(r.parent)]


def files_of(rows: list[dict]) -> list[str]:
    return sorted(n["path"] for n in rows if n["kind"] == "module" and n["id"].startswith("module:tree:"))


def _open_imports(graph: dict) -> list[dict]:
    return [u for u in graph["unresolved"] if u["class"] != "package"]


def _reached_unresolved(graph: dict, reach: Reach) -> list[dict]:
    rows = (u for u in _open_imports(graph) if f"module:{u['origin']}:{u['path']}" in reach.hops)
    return [unknown("unresolved", f"the {u['class']} import {u['specifier']!r} does not resolve; the walk stops here",
                    node=f"module:{u['origin']}:{u['path']}", path=u["path"], line=u["line"]) for u in rows]


def _incoming_unresolved(graph: dict) -> list[dict]:
    count = len(_open_imports(graph))
    return [unknown("unresolved", f"{count} import(s) of the graph do not resolve; each one can name a reached "
                    "module, so an importer can be missing")] if count else []


def walk_unknowns(graph: dict, reaches: dict[str, Reach], truncated: bool) -> list[dict]:
    out = _reached_unresolved(graph, reaches["outgoing"]) if "outgoing" in reaches else []
    out += _incoming_unresolved(graph) if "incoming" in reaches else []
    unread = graph["coverage"]["unread"]
    out += [unknown("unread", f"{unread} file(s) of the app were not read by app-graph, so their edges are not "
                    "in the trace")] if unread else []
    return out + ([unknown("truncated", "the walk stopped at the node limit; later nodes are not listed")]
                  if truncated else [])


def _owners(caps: list[dict]) -> dict[str, str]:
    out: dict[str, str] = {}
    for cap in sorted(caps, key=lambda c: c["capability_id"]):
        for placement in cap.get("placements", []):
            out.setdefault(placement["path"], cap["capability_id"])
    return out


class Ids:
    def __init__(self, taken: set[str], kind: str):
        self.taken = set(taken) | capabilities.FOLDER_EXCLUDED_IDS
        self.base = f"trace-{kind}"

    def fresh(self) -> str:
        cid, n = self.base, 1
        while cid in self.taken:
            n += 1
            cid = f"{self.base}-{n}"
        self.taken.add(cid)
        return cid


def _split(cap: dict, files: list[str], ids: Ids, kind: str) -> dict | None:
    held = {p["path"] for p in cap.get("placements", [])}
    if held <= set(files):
        return None
    part = {"capability_id": ids.fresh(), "files": files, "title": f"Trace of a {kind} seed",
            "summary": f"{len(files)} file(s) that 1 {kind} trace reaches."}
    return {"op": "split", "capability_id": cap["capability_id"], "parts": [part],
            "reason": f"{len(files)} of the {len(held)} files of {cap['capability_id']} are on the trace"}


def _grouped(files: list[str], owners: dict[str, str]) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for path in files:
        if path in owners:
            out.setdefault(owners[path], []).append(path)
    return out


class Splitter:
    def __init__(self, caps: list[dict], kind: str):
        self.by_id = {c["capability_id"]: c for c in caps}
        self.ids = Ids(set(self.by_id), kind)
        self.kind = kind

    def edit(self, cid: str, files: list[str]) -> dict | None:
        return _split(self.by_id[cid], files, self.ids, self.kind)


def _splits(grouped: dict[str, list[str]], splitter: Splitter) -> list[dict]:
    edits = [splitter.edit(cid, held) for cid, held in sorted(grouped.items())]
    return [e for e in edits if e]


def _unplaced(files: list[str], owners: dict[str, str]) -> list[dict]:
    return [unknown("unplaced", "no capability holds this file, so no edit moves it", path=p)
            for p in files if p not in owners]


def propose(files: list[str], caps: list[dict], kind: str) -> tuple[list[dict], list[dict]]:
    owners = _owners(caps)
    return _splits(_grouped(files, owners), Splitter(caps, kind)), _unplaced(files, owners)


def page_count(doc: dict, size: int) -> int:
    return max(1, *((len(doc[k]) + size - 1) // size for k in LISTS))


def page(doc: dict, number: int, size: int) -> dict:
    pages = page_count(doc, size)
    if number > pages:
        raise Refused(f"page {number} is after the last page {pages}")
    lo = (number - 1) * size
    return {"page": number, "page_size": size, "pages": pages, "totals": {k: len(doc[k]) for k in LISTS},
            **{k: doc[k][lo:lo + size] for k in LISTS}}
