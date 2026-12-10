from __future__ import annotations

import hashlib
import itertools
import json
import re
import sys
from pathlib import Path
from typing import Iterator, NamedTuple

from .. import task
from ..task import TaskError
from . import app_scan, authority, capabilities, curate, routes, runner, state

HELP = "list the route patterns that the code of the app suggests, with capability proposals; never requests a route"
RECORD = "routes.json"
EDITS = "route-edits.json"
UNSET_DIGEST = "0" * 64
DEFAULT_FILE_BYTES = 4 << 20
DEFAULT_ROUTES = 20000
CAPTURE_ENTRY = re.compile(r"^C/runs/(w-[0-9a-f]{16})/capture\.json$")
SCAN_SUFFIXES = (".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".vue", ".svelte", ".py", ".go", ".java", ".kt")
STATIC = "Static analysis only: no route was requested and no code of the app ran."
PREFIX = "Nested, mounted and included routes are listed without the prefix of their parent route."
DYNAMIC = "A route that the code builds at run time from variables or configuration is not listed."
NONE_FOUND = "No route pattern was found in the code."


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--max-file-bytes", type=int, default=DEFAULT_FILE_BYTES, help="the largest text file to read")
    p.add_argument("--max-routes", type=int, default=DEFAULT_ROUTES, help="stop the scan at this many routes")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


class Source(NamedTuple):
    origin: str
    path: str
    text: str


class Scan(NamedTuple):
    rows: list[dict]
    truncated: bool
    files: int
    scripts: int


def _parsed(name: str, body: bytes, kind: str) -> dict:
    try:
        doc = json.loads(body)
        app_scan.require_shallow(doc)
        return state.validate(Path(name), doc, kind)
    except (ValueError, RecursionError, state.SchemaFailure) as e:
        raise TaskError(f"refused: {name} is damaged: {e}") from None


class Loaded(NamedTuple):
    doc: dict
    sha256: str


def _input(t: task.Task, name: str, kind: str, hint: str) -> Loaded:
    path = t.c / name
    if not path.is_file():
        raise TaskError(f"no {name} in {t.c}; {hint}")
    body = authority.check(t, path, retry=False)
    return Loaded(_parsed(name, body, kind), hashlib.sha256(body).hexdigest())


def _capture(t: task.Task, cid: str) -> dict:
    body = authority.check(t, t.c / "runs" / cid / "capture.json", retry=False)
    if not curate.valid_capture(body, cid, t.id):
        raise TaskError(f"refused: runs/{cid}/capture.json is not a valid capture record of this task")
    return json.loads(body)


def _captures(t: task.Task) -> list[tuple[str, dict]]:
    ids = [m.group(1) for m in map(CAPTURE_ENTRY.match, authority.recorded(t)) if m]
    return [(cid, _capture(t, cid)) for cid in ids]


class Reader:
    def __init__(self, t: task.Task, limit: int):
        self.t = t
        self.limit = limit
        self.unread: list[dict] = []

    def _skip(self, origin: str, path: str, reason: str) -> None:
        self.unread.append({"origin": origin, "path": path, "reason": reason})

    def _body(self, rel: str) -> bytes | None:
        try:
            return runner.read_under(self.t.c, rel, self.limit)
        except TaskError:
            return None

    def _fetch(self, stored: dict, rel: str) -> bytes | None:
        return None if stored["bytes"] > self.limit else self._body(rel)

    def read(self, origin: str, path: str, stored: dict, rel: str) -> Source | None:
        body = self._fetch(stored, rel)
        if body is None:
            return self._skip(origin, path, "too-large" if stored["bytes"] > self.limit else "unreadable")
        return _checked(Source(origin, path, body.decode("utf-8", errors="replace")), body, stored["sha256"])


def _checked(src: Source, body: bytes, sha256: str) -> Source:
    if hashlib.sha256(body).hexdigest() != sha256:
        raise TaskError(f"refused: {src.path} {_DIFFERS[src.origin]}")
    return src


_DIFFERS = {"tree": "in the quarantine differs from its inventory record; routes reads only the acquired bytes",
            "script": "differs from its capture record; routes reads only the captured bytes"}


def _scanned(f: dict) -> bool:
    return f["role"] == "source" and f["sha256"] is not None and f["path"].endswith(SCAN_SUFFIXES)


def _tree(reader: Reader, files: list[dict]) -> Iterator[Source | None]:
    for f in sorted((f for f in files if _scanned(f)), key=lambda f: f["path"]):
        yield reader.read("tree", f["path"], f, f"quarantine/src/{f['path']}")


def _stored(row: dict) -> list[dict]:
    return [row, *row["originals"]]


def _scripts(reader: Reader, captures: list[tuple[str, dict]]) -> Iterator[Source | None]:
    for _, doc in captures:
        items = {s["path"]: s for row in doc["scripts"] for s in _stored(row)}
        for path in sorted(items):
            yield reader.read("script", path, items[path], path)


def _file_rows(files: list[dict]) -> list[dict]:
    rows = (routes.file_route(f["path"]) for f in files if f["role"] == "source")
    return [r for r in rows if r]


def _scan(sources: Iterator[Source | None], first: list[dict], limit: int) -> Scan:
    rows, counts = list(first), {"tree": 0, "script": 0}
    for src in filter(None, sources):
        if len(rows) > limit:
            break
        counts[src.origin] += 1
        rows.extend(routes.scan(*src))
    return Scan(rows[:limit], len(rows) > limit, counts["tree"], counts["script"])


class Found(NamedTuple):
    scan: Scan
    unread: list[dict]


def _unknowns(found: Found, limit: int) -> list[str]:
    out = [STATIC, PREFIX, DYNAMIC]
    out += [f"{len(found.unread)} file(s) were not read, so their routes are not listed."] if found.unread else []
    out += [f"The scan stopped at {limit} routes; later files were not read."] if found.scan.truncated else []
    return out + ([NONE_FOUND] if not found.scan.rows else [])


def _summary(found: Found, groups: int, edits: int) -> dict:
    scan = found.scan
    return {"routes": len(scan.rows), "groups": groups, "files": scan.files, "scripts": scan.scripts,
            "unread": len(found.unread), "truncated": scan.truncated, "edits": edits}


class Inputs(NamedTuple):
    inventory: dict
    caps: dict
    captures: list[tuple[str, dict]]
    digests: dict


def _digests(inventory: Loaded, caps: Loaded, captures: list[tuple[str, dict]]) -> dict:
    return {"inventory_sha256": inventory.sha256, "capability_list_sha256": caps.sha256,
            "captures": [c for c, _ in captures]}


def _inputs(t: task.Task) -> Inputs:
    inventory = _input(t, "inventory.json", "app-inventory", "run recreate acquire first")
    caps = _input(t, "capabilities.json", "capability-list", "run recreate capabilities first")
    captures = _captures(t)
    return Inputs(inventory.doc, caps.doc, captures, _digests(inventory, caps, captures))


def _found(t: task.Task, args, given: Inputs) -> Found:
    reader = Reader(t, args.max_file_bytes)
    files = given.inventory["files"]
    sources = itertools.chain(_tree(reader, files), _scripts(reader, given.captures))
    return Found(_scan(sources, routes.unique(_file_rows(files)), args.max_routes), reader.unread)


def _head(t: task.Task, args, given: Inputs) -> dict:
    return {"schema_version": 1, "task_id": t.id, "inputs": given.digests,
            "limits": {"max_file_bytes": args.max_file_bytes, "max_routes": args.max_routes}}


def _body(found: Found, groups: dict, limit: int) -> dict:
    return {"routes": found.scan.rows, "groups": [g.record(name) for name, g in groups.items()],
            "unread": found.unread, "edits": None, "unknowns": _unknowns(found, limit)}


def _analyze(t: task.Task, args, given: Inputs) -> tuple[dict, list[dict]]:
    found = _found(t, args, given)
    groups = routes.grouped(found.scan.rows)
    edits = routes.propose(groups, given.caps["capabilities"])
    summary = _summary(found, len(groups), len(edits))
    return {**_head(t, args, given), "summary": summary, **_body(found, groups, args.max_routes)}, edits


def _edits_doc(edits: list[dict]) -> dict | None:
    return {"schema_version": 1, "author": routes.AUTHOR, "edits": edits} if edits else None


def _edits_entry(digest: str, count: int) -> dict:
    return {"path": EDITS, "sha256": digest, "count": count}


def _schema_failure(t: task.Task, doc: dict, edits: dict | None) -> str | None:
    try:
        state.validate(t.c / RECORD, {**doc, "edits": _edits_entry(UNSET_DIGEST, 1) if edits else None}, "routes")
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
    return (f"recreate routes: {s['routes']} routes in {s['groups']} groups from {s['files']} files and "
            f"{s['scripts']} script(s), {s['unread']} unread, {s['edits']} edits")


def _brief(c: Path, doc: dict) -> str:
    edits = str(c / EDITS) if doc["edits"] else None
    return capabilities.brief({"artifact": str(c / RECORD), "edits_file": edits, **doc["summary"]})


def _publish(t: task.Task, doc: dict, edits: list[dict], full: bool) -> int:
    failure = _write(t, doc, _edits_doc(edits))
    if failure:
        print(f"recreate routes: internal error: {failure}", file=sys.stderr)
        return 1
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(t.c, doc))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def _check_limits(args) -> None:
    if args.max_file_bytes < 1 or args.max_routes < 1:
        raise TaskError("--max-file-bytes and --max-routes must be 1 or more")


def run(args) -> int:
    _check_limits(args)
    t = state.load(args.task)
    with state.transition(t):
        doc, edits = _analyze(t, args, _inputs(t))
        return _publish(t, doc, edits, args.json)
