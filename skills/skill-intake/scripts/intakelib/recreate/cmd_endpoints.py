from __future__ import annotations

import hashlib
import json
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple

from .. import schema
from ..task import Task, TaskError
from . import app_scan, authority, endpoints, runner, standin, state

HELP = "list the HTTP call sites of the code and pair each endpoint with the recorded requests of web captures"
RECORD = "endpoints.json"
SCHEMA = "endpoints"
INVENTORY = "inventory.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--capture", action="append", default=[], metavar="FILE",
                   help="a web capture C/runs/<capture-id>/capture.json to pair with; repeat it")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _file_row(f) -> bool:
    return (isinstance(f, dict) and isinstance(f.get("path"), str) and isinstance(f.get("role"), str)
            and isinstance(f.get("bytes"), int) and isinstance(f.get("sha256"), (str, type(None))))


def _parsed_inventory(raw: bytes):
    try:
        doc = app_scan.parse_json(raw, INVENTORY)
        app_scan.require_shallow(doc)
    except (app_scan.ArtifactError, ValueError) as e:
        raise TaskError(f"refused: {INVENTORY} is damaged ({e}); run recreate acquire again") from None
    return doc


def _inventory(t: Task) -> list[dict]:
    raw = authority.check(t, t.c / INVENTORY)
    if len(raw) > endpoints.MAX_INVENTORY_BYTES:
        raise TaskError(f"refused: {INVENTORY} is larger than {endpoints.MAX_INVENTORY_BYTES} bytes")
    doc = _parsed_inventory(raw)
    files = doc.get("files") if isinstance(doc, dict) else None
    if not isinstance(files, list) or not all(_file_row(f) for f in files):
        raise TaskError(f"refused: {INVENTORY} has no valid file list; run recreate acquire again")
    return files


def _too_deep(t: Task, doc: dict) -> str | None:
    try:
        app_scan.require_shallow(doc)
    except ValueError as e:
        return str(e)
    return None


def _not_redacted(t: Task, doc: dict) -> str | None:
    flag = standin.unresolved_flag(doc)
    return f"it is not redacted ({flag}); run recreate redact on it first" if flag else None


def _invalid(t: Task, doc: dict) -> str | None:
    errors = schema.validate(doc, state.load_schema(standin.CAPTURE_SCHEMA))
    return f"it fails {standin.CAPTURE_SCHEMA}.schema.json: {'; '.join(errors[:5])}" if errors else None


def _other_task(t: Task, doc: dict) -> str | None:
    return None if doc.get("task_id") == t.id else f"it belongs to task {doc.get('task_id')}, not to task {t.id}"


def _broken_record(t: Task, doc: dict) -> str | None:
    return standin.record_problem(doc, standin.CAPTURE_SCHEMA)


CAPTURE_CHECKS = (_too_deep, _not_redacted, _invalid, _other_task, _broken_record)


def _capture_problem(t: Task, doc: dict) -> str | None:
    return next((p for p in (check(t, doc) for check in CAPTURE_CHECKS) if p), None)


@dataclass(frozen=True)
class Capture:
    rel: str
    sha256: str
    doc: dict


def _capture(t: Task, given: str) -> Capture:
    rel = runner.relative_to(t.c, given)
    found = authority.trusted(t, t.c / rel)
    if len(found.body) > standin.CAPTURE_LIMIT:
        raise TaskError(f"refused: {rel} is larger than {standin.CAPTURE_LIMIT} bytes")
    problem = _capture_problem(t, found.doc)
    if problem:
        raise TaskError(f"refused {rel}: {problem}")
    return Capture(rel, found.sha256, found.doc)


def _unread_reason(size: int, digest: str | None, used: int) -> str | None:
    if digest is None:
        return "no-digest"
    if size > endpoints.MAX_FILE_BYTES:
        return "too-large"
    return "total-limit" if used + size > endpoints.MAX_TOTAL_BYTES else None


def _checked_text(root: Path, rel: str, digest: str) -> str:
    data = runner.read_under(root, rel, endpoints.MAX_FILE_BYTES)
    if hashlib.sha256(data).hexdigest() != digest:
        raise TaskError(f"refused: {rel} differs from the digest of its record; the endpoint list reads only "
                        "the acquired or captured bytes")
    return data.decode("utf-8", errors="replace")


class Input(NamedTuple):
    root: Path
    rel: str
    source: str
    size: int
    digest: str | None


@dataclass
class Scan:
    used: int = 0
    sites: list = field(default_factory=list)
    unresolved: list = field(default_factory=list)
    unread: list = field(default_factory=list)
    read: dict = field(default_factory=lambda: {"tree": 0, "script": 0})
    truncated: bool = False

    def admit(self, item: Input) -> bool:
        reason = _unread_reason(item.size, item.digest, self.used)
        if reason:
            self.unread.append({"file": item.rel, "source": item.source, "reason": reason})
            return False
        self.used += item.size
        self.read[item.source] += 1
        return True

    def add(self, text: str, rel: str, source: str) -> None:
        found, unresolved = endpoints.call_sites(text, rel, source)
        budget = endpoints.MAX_SITES - len(self.sites) - len(self.unresolved)
        self.truncated = self.truncated or len(found) + len(unresolved) > budget
        self.sites += found[:budget]
        self.unresolved += unresolved[:max(0, budget - len(found))]

    def read_file(self, item: Input) -> None:
        if self.admit(item):
            self.add(_checked_text(item.root, item.rel, item.digest), item.rel, item.source)


def _scripts(t: Task, captures: list[Capture]) -> list[Input]:
    unique = {s["sha256"]: s for c in captures for s in c.doc["scripts"]}
    return [Input(t.c, s["path"], "script", s["bytes"], s["sha256"])
            for s in sorted(unique.values(), key=lambda s: s["path"])]


def _sources(t: Task, files: list[dict]) -> list[Input]:
    root = t.c / "quarantine" / "src"
    return [Input(root, f["path"], "tree", f["bytes"], f["sha256"])
            for f in sorted((f for f in files if f["role"] == "source"), key=lambda f: f["path"])]


def _scan(t: Task, files: list[dict], captures: list[Capture]) -> Scan:
    scan = Scan()
    for item in _sources(t, files) + _scripts(t, captures):
        scan.read_file(item)
    return scan


def _unknowns(scan: Scan, captures: list[Capture]) -> list[str]:
    out = [endpoints.SHAPES_UNKNOWN] + ([] if captures else [endpoints.NO_CAPTURE])
    if scan.unread:
        out.append(f"{len(scan.unread)} files or scripts were not read, so their call sites are unknown.")
    if scan.unresolved:
        out.append(f"{len(scan.unresolved)} call sites have a URL that the code builds at run time, "
                   "so their endpoints are unknown.")
    if scan.truncated:
        out.append(f"The limit of {endpoints.MAX_SITES} call sites was reached, so later call sites are not listed.")
    return out


def _summary(scan: Scan, paired: dict, captures: list[Capture]) -> dict:
    statuses = [e["status"] for e in paired["endpoints"]]
    return {"files_read": scan.read["tree"], "scripts_read": scan.read["script"], "captures": len(captures),
            "call_sites": len(scan.sites), "endpoints": len(statuses), "paired": statuses.count("paired"),
            "static_only": statuses.count("static_only"), "recorded_only": len(paired["recorded_only"]),
            "recorded_excluded": paired["recorded_excluded"], "unresolved": len(scan.unresolved),
            "unread": len(scan.unread), "sites_truncated": scan.truncated}


def _unique_captures(t: Task, given: list[str]) -> list[Capture]:
    captures = {c.rel: c for c in (_capture(t, g) for g in given)}
    return list(captures.values())


def _record(t: Task, captures: list[Capture], scan: Scan, paired: dict) -> dict:
    return {"schema_version": 1, "task_id": t.id,
            "captures": [{"path": c.rel, "sha256": c.sha256} for c in captures],
            "endpoints": paired["endpoints"], "recorded_only": paired["recorded_only"],
            "unresolved": scan.unresolved, "unread": scan.unread, "unknowns": _unknowns(scan, captures),
            "summary": _summary(scan, paired, captures)}


def _analyze(t: Task, given: list[str]) -> dict:
    files = _inventory(t)
    captures = _unique_captures(t, given)
    scan = _scan(t, files, captures)
    paired = endpoints.pair(scan.sites, [(c.rel, row) for c in captures for row in c.doc["http"]])
    return _record(t, captures, scan, paired)


def _summary_line(s: dict) -> str:
    return (f"recreate endpoints: {s['endpoints']} endpoints, {s['paired']} paired, {s['static_only']} static only, "
            f"{s['recorded_only']} recorded only, {s['unresolved']} unresolved call sites, {s['unread']} unread")


def _schema_failure(path: Path, doc: dict) -> str | None:
    try:
        state.validate(path, doc, SCHEMA)
    except state.SchemaFailure as e:
        return str(e)
    return None


def _show(path: Path, doc: dict, full: bool) -> None:
    print(json.dumps(doc if full else {"artifact": str(path), **doc["summary"]}, indent=2, sort_keys=True))
    print(_summary_line(doc["summary"]), file=sys.stderr)


def _publish(t: Task, doc: dict, full: bool) -> int:
    path = t.c / RECORD
    failure = _schema_failure(path, doc)
    if failure:
        print(f"recreate endpoints: internal error: {failure}", file=sys.stderr)
        return 1
    authority.record(t, path, doc)
    _show(path, doc, full)
    return 0


def run(args) -> int:
    if len(args.capture) > endpoints.MAX_CAPTURES:
        raise TaskError(f"refused: {len(args.capture)} captures; the limit is {endpoints.MAX_CAPTURES}")
    t = state.load(args.task)
    with state.transition(t):
        return _publish(t, _analyze(t, args.capture), args.json)
