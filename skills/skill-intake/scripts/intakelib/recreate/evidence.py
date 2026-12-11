from __future__ import annotations

import hashlib
import os
from collections import Counter
from pathlib import Path
from typing import NamedTuple

from .. import schema, task
from ..task import TaskError
from . import app_scan, authority, state

MAX_IDS = 64
MAX_DRAFTS = 500
MAX_BEHAVIORS = 20000
MAX_PARSE_BYTES = 64 * 1024 * 1024
BASES = ("observed", "derived", "inferred", "unknown", "unlabeled")
STATUSES = ("found", "missing", "unchecked")
OBSERVATIONS = ("capture", "scenario", "run")
RECORDS = {"capture": "capture.json", "scenario": "scenario.json", "run": "run.json"}
RECORD = "evidence.json"
CAPABILITIES = "capabilities.json"
INVENTORY = "inventory.json"


class Subject(NamedTuple):
    scope: str
    owner: str
    behaviors: list[str]
    entries: list[tuple[str, dict]]


class Unreadable(NamedTuple):
    owner: str
    reason: str


def sha256(body: bytes) -> str:
    return hashlib.sha256(body).hexdigest()


def _parsed(name: str, body: bytes):
    try:
        doc = app_scan.parse_json(body, name)
        app_scan.require_shallow(doc)
    except (app_scan.ArtifactError, ValueError) as e:
        raise TaskError(f"refused: {name} is not readable ({e})") from None
    return doc


def _seqs(doc) -> set:
    rows = (v for v in doc.values() if isinstance(v, list)) if isinstance(doc, dict) else ()
    return {item.get("seq") for items in rows for item in items if isinstance(item, dict)}


def _listed(doc) -> set:
    files = doc.get("files") if isinstance(doc, dict) else None
    return {f.get("path") for f in files if isinstance(f, dict)} if isinstance(files, list) else set()


class Lookup:
    def __init__(self, t: task.Task) -> None:
        self.t = t
        self.docs: dict[Path, object] = {}

    def status(self, evidence_id: str) -> str:
        kind, rest = evidence_id.split(":", 1)
        if kind == "file":
            return self._in_inventory(rest)
        ref, _, row = rest.partition("#")
        return self._in_record(self.t.c / "runs" / ref / RECORDS[kind], row)

    def _doc(self, path: Path):
        if path not in self.docs:
            body = authority.check(self.t, path)
            self.docs[path] = None if len(body) > MAX_PARSE_BYTES else _parsed(path.name, body)
        return self.docs[path]

    def _in_record(self, path: Path, row: str) -> str:
        if not os.path.lexists(path):
            return "missing"
        if not row:
            authority.check(self.t, path)
            return "found"
        doc = self._doc(path)
        return "unchecked" if doc is None else ("found" if int(row) in _seqs(doc) else "missing")

    def _in_inventory(self, rel: str) -> str:
        path = self.t.c / INVENTORY
        if not os.path.lexists(path):
            return "missing"
        doc = self._doc(path)
        return "unchecked" if doc is None else ("found" if rel in _listed(doc) else "missing")


class Report:
    def __init__(self) -> None:
        self.behaviors: list[dict] = []
        self.no_evidence: list[dict] = []
        self.problems: list[dict] = []

    def problem(self, subject: Subject, name: str, detail: str, behavior: str | None = None) -> None:
        row = {"scope": subject.scope, "owner": subject.owner, "problem": name, "detail": detail}
        self.problems.append({**row, "behavior": behavior} if behavior else row)


def _place(subject: Subject, key: str) -> dict:
    return {"scope": subject.scope, "owner": subject.owner, "behavior": key}


def _checked_ids(ids: list[str], lookup: Lookup) -> list[dict]:
    return [{"id": i, "status": lookup.status(i)} for i in ids]


def _id_problems(subject: Subject, key: str, rows: list[dict], report: Report) -> None:
    for row in rows:
        if row["status"] != "found":
            report.problem(subject, f"{row['status']}-id", f"the evidence id {row['id']} is {row['status']}", key)


def _basis_problem(basis: str, rows: list[dict]) -> str | None:
    found = [r["id"].split(":", 1)[0] for r in rows if r["status"] == "found"]
    if basis == "observed" and not any(kind in OBSERVATIONS for kind in found):
        return "observed-without-observation"
    if basis == "derived" and not found:
        return "derived-without-evidence"
    return None


def _rows_problems(subject: Subject, key: str, basis: str, rows: list[dict], report: Report) -> None:
    _id_problems(subject, key, rows, report)
    problem = _basis_problem(basis, rows)
    if problem:
        report.problem(subject, problem, f"the basis {basis} has no found evidence of its kind", key)


def _evidence(subject: Subject, key: str, entry: dict, lookup: Lookup, report: Report) -> list[dict]:
    count = len(entry["evidence"])
    if count > MAX_IDS:
        report.problem(subject, "too-many-ids", f"{count} evidence ids; the limit is {MAX_IDS}", key)
        return []
    rows = _checked_ids(entry["evidence"], lookup)
    _rows_problems(subject, key, entry["basis"], rows, report)
    return rows


def _labeled(subject: Subject, key: str, entry: dict, lookup: Lookup, report: Report) -> dict:
    rows = _evidence(subject, key, entry, lookup, report)
    if not entry["evidence"]:
        report.no_evidence.append(_place(subject, key))
    return {**_place(subject, key), "basis": entry["basis"], "confidence": entry.get("confidence"),
            "evidence": rows}


def _unlabeled(subject: Subject, key: str, report: Report) -> dict:
    report.no_evidence.append(_place(subject, key))
    return {**_place(subject, key), "basis": "unlabeled", "confidence": None, "evidence": []}


def _entries(subject: Subject, report: Report) -> dict[str, dict]:
    known, seen = set(subject.behaviors), {}
    for key, entry in subject.entries:
        if key not in known:
            report.problem(subject, "dangling", "the entry names no behavior of its owner", key)
        elif key in seen:
            report.problem(subject, "repeated", "2 entries name the same behavior", key)
        else:
            seen[key] = entry
    return seen


def judge(subject: Subject, lookup: Lookup, report: Report) -> None:
    entries = _entries(subject, report)
    for key in subject.behaviors:
        entry = entries.get(key)
        row = _labeled(subject, key, entry, lookup, report) if entry else _unlabeled(subject, key, report)
        report.behaviors.append(row)


def capability_subjects(doc: dict) -> list[Subject]:
    return [Subject("capability", cap["capability_id"], list(cap["behaviors"]),
                    [(e["behavior"], e) for e in cap.get("behavior_evidence", [])])
            for cap in doc["capabilities"]]


def read_capabilities(t: task.Task) -> tuple[list[Subject], dict]:
    path = t.c / CAPABILITIES
    if not os.path.lexists(path):
        raise TaskError(f"no {CAPABILITIES} in {t.c}; run recreate capabilities first")
    body = authority.check(t, path)
    try:
        doc = state.validate(path, _parsed(CAPABILITIES, body), "capability-list")
    except state.SchemaFailure as e:
        raise TaskError(f"refused: {e}") from None
    return capability_subjects(doc), {"scope": "capability", "owner": CAPABILITIES, "sha256": sha256(body)}


def draft_paths(t: task.Task) -> list[Path]:
    folder = t.d / "drafts"
    paths = sorted(folder.glob("*/spec.json")) if folder.is_dir() else []
    if len(paths) > MAX_DRAFTS:
        raise TaskError(f"refused: {len(paths)} drafts; the limit is {MAX_DRAFTS} drafts")
    return paths


def _draft_doc(t: task.Task, path: Path) -> tuple[bytes, dict]:
    raw = app_scan.read_artifact(path, t, (t.d / "drafts",))
    spec = app_scan.parse_json(raw, path.name)
    app_scan.require_shallow(spec)
    errors = schema.validate(spec, state.load_schema("app-unit-spec"))
    if errors:
        raise ValueError("schema: " + "; ".join(errors[:5]))
    return raw, spec


def draft_subject(spec: dict, owner: str) -> Subject:
    entries = spec.get("provenance", {}).get("behaviors", [])
    return Subject("unit", owner, [b["behavior_id"] for b in spec["behaviors"]],
                   [(e["behavior_id"], e) for e in entries])


def read_draft(t: task.Task, path: Path) -> tuple[Subject, dict] | Unreadable:
    owner = path.parent.name
    try:
        raw, spec = _draft_doc(t, path)
    except (app_scan.ArtifactError, TaskError, ValueError) as e:
        return Unreadable(owner, str(e) or type(e).__name__)
    return draft_subject(spec, owner), {"scope": "unit", "owner": owner, "sha256": sha256(raw)}


def _tally(report: Report) -> tuple[dict, dict]:
    bases = Counter(b["basis"] for b in report.behaviors)
    statuses = Counter(e["status"] for b in report.behaviors for e in b["evidence"])
    return {b: bases[b] for b in BASES}, {s: statuses[s] for s in STATUSES}


def document(t: task.Task, sources: list[dict], report: Report) -> dict:
    counts, ids = _tally(report)
    return {"schema_version": 1, "task_id": t.id, "created": task.now(), "sources": sources,
            "behaviors": report.behaviors, "no_evidence": report.no_evidence, "problems": report.problems,
            "counts": counts, "ids": ids}


def require_size(subjects: list[Subject]) -> None:
    total = sum(len(s.behaviors) for s in subjects)
    if total > MAX_BEHAVIORS:
        raise TaskError(f"refused: {total} behaviors; the limit is {MAX_BEHAVIORS} behaviors")


def _add_draft(t: task.Task, path: Path, found: tuple[list[Subject], list[dict]], report: Report) -> None:
    result = read_draft(t, path)
    if isinstance(result, Unreadable):
        report.problem(Subject("unit", result.owner, [], []), "unreadable-draft", result.reason)
        return
    found[0].append(result[0])
    found[1].append(result[1])


def assess(t: task.Task) -> dict:
    subjects, source = read_capabilities(t)
    found, report = (subjects, [source]), Report()
    for path in draft_paths(t):
        _add_draft(t, path, found, report)
    require_size(subjects)
    lookup = Lookup(t)
    for subject in subjects:
        judge(subject, lookup, report)
    return document(t, found[1], report)


def write(t: task.Task, doc: dict) -> Path:
    path = t.c / RECORD
    try:
        state.validate(path, doc, "evidence")
    except state.SchemaFailure as e:
        raise TaskError(f"internal error: {e}") from None
    authority.record(t, path, doc)
    return path
