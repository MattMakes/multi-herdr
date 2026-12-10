from __future__ import annotations

import json
import os
import re
from pathlib import Path
from urllib.parse import urlsplit

from .. import task
from ..task import TaskError
from . import app_scan, authority, state

KIND = "compare-versions"
OWN = "compare-versions.json"
DEFAULT_MAX_READ_BYTES = 64 * 1024 * 1024
VOLATILE = frozenset({"task_id", "capture_id", "created", "recorded", "capability_list_sha256"})
HANDLED = frozenset({"task.json", "inventory.json", "graph.json", OWN})
SKIPPED_FOLDERS = frozenset({"runs", "units", "quarantine"})
CAPTURE = re.compile(r"runs/(w-[0-9a-f]{16})/capture\.json")
COMPARED, UNKNOWN = "compared", "unknown"
CHANGED, UNCHANGED = "changed", "unchanged"


class Side:
    def __init__(self, t: task.Task, limit: int, label: str) -> None:
        self.t = t
        self.limit = limit
        self.label = label
        prefix = "C/"
        self.recorded = sorted(r[len(prefix):] for r in authority.recorded(t) if r.startswith(prefix))
        self.records = [n for n in self.recorded if _extra_record(n)]

    def exists(self, name: str) -> bool:
        return name in self.recorded or os.path.lexists(self.t.c / name)

    def read(self, name: str, kind: str | None = None) -> tuple[dict | None, str | None]:
        if not self.exists(name):
            return None, f"{name} is missing in the {self.label} version"
        body = authority.check(self.t, self.t.c / name)
        if len(body) > self.limit:
            return None, f"{name} of the {self.label} version is larger than {self.limit} bytes, the read limit"
        return parse(name, body, kind), None

    def captures(self) -> list[str]:
        on_disk = [p.relative_to(self.t.c).as_posix() for p in sorted((self.t.c / "runs").glob("*/capture.json"))]
        return sorted({n for n in [*self.recorded, *on_disk] if CAPTURE.fullmatch(n)})


def _extra_record(name: str) -> bool:
    return name.endswith(".json") and name not in HANDLED and name.split("/")[0] not in SKIPPED_FOLDERS


def _unique_keys(pairs: list[tuple[str, object]]) -> dict:
    out: dict = {}
    for key, value in pairs:
        if key in out:
            raise ValueError(f"the key {key!r} appears more than once in 1 object")
        out[key] = value
    return out


def _decode(name: str, body: bytes):
    try:
        doc = json.loads(body.decode("utf-8"), object_pairs_hook=_unique_keys)
        app_scan.require_shallow(doc)
    except (ValueError, RecursionError) as e:
        raise TaskError(f"refused: {name} is not valid JSON ({str(e)[:200]})") from None
    return doc


def parse(name: str, body: bytes, kind: str | None) -> dict:
    doc = _decode(name, body)
    if not isinstance(doc, dict):
        raise TaskError(f"refused: {name} is not a JSON object")
    try:
        return state.validate(Path(name), doc, kind) if kind else doc
    except state.SchemaFailure as e:
        raise TaskError(f"refused: {e}") from None


def _section(reason: str | None, **body) -> dict:
    return {"status": UNKNOWN if reason else COMPARED, "reason": reason, **body}


def _pair(new: Side, old: Side, name: str, kind: str | None) -> tuple[dict | None, dict | None, str | None]:
    reads = [side.read(name, kind) for side in (new, old)]
    return reads[0][0], reads[1][0], reads[0][1] or reads[1][1]


def _blind_prefix(path: str, prefixes: list[str]) -> bool:
    return any(path == p.rstrip("/") or path.startswith(p.rstrip("/") + "/") for p in prefixes)


def _blind(inv: dict, path: str) -> bool:
    cov = inv["coverage"]
    exact = set(cov["unread"]) | {s["path"] for s in cov["skipped"]}
    return path in exact or _blind_prefix(path, cov.get("submodules", []))


def _files(inv: dict) -> dict[str, str | None]:
    return {f["path"]: f["sha256"] for f in inv["files"]}


def _in_both(path: str, new_sha: str | None, old_sha: str | None) -> tuple[str, str | None]:
    if new_sha is None or old_sha is None:
        return UNKNOWN, f"{path} was not read in the {'new' if new_sha is None else 'old'} version"
    return (UNCHANGED, None) if new_sha == old_sha else (CHANGED, None)


def _in_one(path: str, other: dict, label: str) -> tuple[str, str | None]:
    if _blind(other, path):
        return UNKNOWN, f"{path} was not read in the {label} version"
    if not other["coverage"]["complete"]:
        return UNKNOWN, f"the inventory of the {label} version is incomplete"
    return ("added" if label == "old" else "removed"), None


def _file_status(path: str, sides: tuple[dict, dict], digests: tuple[dict, dict]) -> tuple[str, str | None]:
    nf, of = digests
    if path in nf and path in of:
        return _in_both(path, nf[path], of[path])
    return _in_one(path, sides[1], "old") if path in nf else _in_one(path, sides[0], "new")


def _empty_inventory() -> dict:
    return {"complete": False, "added": [], "removed": [], "changed": [], "unchanged": 0, "unknown": []}


def _place(out: dict, path: str, verdict: tuple[str, str | None], digests: tuple) -> None:
    status, reason = verdict
    if status == UNCHANGED:
        out["unchanged"] += 1
    elif status == CHANGED:
        out["changed"].append({"path": path, "new_sha256": digests[0], "old_sha256": digests[1]})
    elif status == UNKNOWN:
        out["unknown"].append({"path": path, "reason": reason})
    else:
        out[status].append(path)


def compare_inventories(new: dict, old: dict) -> dict:
    out = {**_empty_inventory(), "complete": new["coverage"]["complete"] and old["coverage"]["complete"]}
    nf, of = _files(new), _files(old)
    for path in sorted(set(nf) | set(of)):
        _place(out, path, _file_status(path, (new, old), (nf, of)), (nf.get(path), of.get(path)))
    return out


def _nodes(graph: dict) -> dict[str, set[str]]:
    return {n["path"]: set(n["depends_on"]) for n in graph["files"]["nodes"]}


def _edges(src: str, targets: set[str]) -> list[dict]:
    return [{"from": src, "to": d} for d in sorted(targets)]


def _graph_unknown(src: str, views: tuple) -> str | None:
    for label, nodes, unread in views:
        if src not in nodes:
            return f"{src} is not a node of the {label} graph"
        if src in unread:
            return f"{src} was not read by the graph of the {label} version"
    return None


def _view(label: str, graph: dict) -> tuple[str, dict[str, set[str]], set[str]]:
    return label, _nodes(graph), set(graph["files"]["unread"])


def _diff_source(out: dict, src: str, views: tuple) -> None:
    reason = _graph_unknown(src, views)
    if reason:
        out["unknown"].append({"path": src, "reason": reason})
        return
    new_deps, old_deps = views[0][1][src], views[1][1][src]
    out["edges_added"] += _edges(src, new_deps - old_deps)
    out["edges_removed"] += _edges(src, old_deps - new_deps)


def compare_graphs(new: dict, old: dict) -> dict:
    out: dict = {"edges_added": [], "edges_removed": [], "unknown": []}
    views = (_view("new", new), _view("old", old))
    for src in sorted(set(views[0][1]) | set(views[1][1])):
        _diff_source(out, src, views)
    return out


def _local(url: str | None) -> str:
    parts = urlsplit(url or "")
    return (parts.path or "/") + (f"?{parts.query}" if parts.query else "")


def _http_line(x: dict) -> str:
    return f"http {x['method']} {_local(x['url'])} {x['status'] if x['status'] is not None else 'failed'}"


def _evidence(capture: dict) -> set[str]:
    routes = capture["routes"]
    lines = {f"route {_local(r)}" for r in [*routes["discovered"], *routes["reached"]]}
    return lines | {_http_line(x) for x in capture["http"]}


def compare_captures(new: list[dict], old: list[dict]) -> dict:
    ne = set().union(*(_evidence(c) for c in new))
    oe = set().union(*(_evidence(c) for c in old))
    complete = not any(c["coverage_unknowns"] for c in [*new, *old])
    return {"complete": complete, "captures": {"new": len(new), "old": len(old)},
            "only_new": sorted(ne - oe), "only_old": sorted(oe - ne), "in_both": len(ne & oe)}


def stable(value):
    if isinstance(value, dict):
        return {k: stable(v) for k, v in value.items() if k not in VOLATILE}
    if isinstance(value, list):
        return [stable(v) for v in value]
    return value


def compare_record(name: str, new: dict | None, old: dict | None, reason: str | None) -> dict:
    if reason:
        return {"path": name, "status": UNKNOWN, "reason": reason}
    same = json.dumps(stable(new), sort_keys=True) == json.dumps(stable(old), sort_keys=True)
    return {"path": name, "status": UNCHANGED if same else CHANGED, "reason": None}


def inventory_section(new: Side, old: Side) -> dict:
    new_doc, old_doc, reason = _pair(new, old, "inventory.json", "app-inventory")
    return _section(reason, **(_empty_inventory() if reason else compare_inventories(new_doc, old_doc)))


def graph_section(new: Side, old: Side) -> dict:
    new_doc, old_doc, reason = _pair(new, old, "graph.json", "import-graph")
    empty = {"edges_added": [], "edges_removed": [], "unknown": []}
    return _section(reason, **(empty if reason else compare_graphs(new_doc, old_doc)))


def _captures(side: Side) -> tuple[list[dict], str | None]:
    names = side.captures()
    if not names:
        return [], f"the {side.label} version has no web capture"
    read = [side.read(n, "web-capture") for n in names]
    reason = next((r for _, r in read if r), None)
    return [doc for doc, _ in read if doc is not None], reason


def web_section(new: Side, old: Side) -> dict:
    new_docs, new_reason = _captures(new)
    old_docs, old_reason = _captures(old)
    reason = new_reason or old_reason
    empty = {"complete": False, "captures": {"new": len(new_docs), "old": len(old_docs)},
             "only_new": [], "only_old": [], "in_both": 0}
    return _section(reason, **(empty if reason else compare_captures(new_docs, old_docs)))


def _record_row(new: Side, old: Side, name: str) -> dict:
    for side in (new, old):
        if name not in side.records:
            return compare_record(name, None, None, f"{name} is missing in the {side.label} version")
    return compare_record(name, *_pair(new, old, name, None))


def records_section(new: Side, old: Side) -> list[dict]:
    return [_record_row(new, old, n) for n in sorted(set(new.records) | set(old.records))]


def _unknown_count(doc: dict) -> int:
    sections = [doc["inventory"], doc["graph"], doc["web"]]
    listed = len(doc["inventory"]["unknown"]) + len(doc["graph"]["unknown"])
    return listed + sum(s["status"] == UNKNOWN for s in sections) + sum(r["status"] == UNKNOWN for r in doc["records"])


def summary(doc: dict) -> dict:
    inv, graph, web = doc["inventory"], doc["graph"], doc["web"]
    return {"files_added": len(inv["added"]), "files_removed": len(inv["removed"]),
            "files_changed": len(inv["changed"]), "files_unchanged": inv["unchanged"],
            "edges_added": len(graph["edges_added"]), "edges_removed": len(graph["edges_removed"]),
            "web_only_new": len(web["only_new"]), "web_only_old": len(web["only_old"]),
            "records_changed": sum(r["status"] == CHANGED for r in doc["records"]),
            "unknown": _unknown_count(doc)}


def compare(new: Side, old: Side) -> dict:
    doc = {"schema_version": 1, "task_id": new.t.id, "old_task_id": old.t.id, "created": task.now(),
           "inventory": inventory_section(new, old), "graph": graph_section(new, old),
           "web": web_section(new, old), "records": records_section(new, old)}
    doc["summary"] = summary(doc)
    return doc
