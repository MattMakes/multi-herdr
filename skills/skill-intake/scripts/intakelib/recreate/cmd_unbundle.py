from __future__ import annotations

import hashlib
import json
import os
import re
import sys
from pathlib import Path
from typing import NamedTuple

from .. import task
from ..task import TaskError
from . import acquire_app, app_scan, authority, runner, state, unbundle

HELP = "split a minified JavaScript bundle on C into readable module files with byte-range provenance, without running it"
FOLDER = "unbundle"
RECORD = "unbundle.json"
FINGERPRINTS = "fingerprints.json"
QUARANTINE = "quarantine/src/"
SCRIPT = re.compile(r"runs/([^/]+)/scripts/[^/]+")
BAD_PARTS = ("", ".", "..")


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--input", required=True,
                   help="the bundle, relative to the task folder: runs/<capture-id>/scripts/<file> or "
                        "quarantine/src/<path>")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


class Bundle(NamedTuple):
    rel: str
    origin: str
    sha256: str
    size: int


class Job(NamedTuple):
    bundle: Bundle
    raw: bytes
    folder: Path


def _trusted(t: task.Task, path: Path, retry: bool = False) -> dict:
    doc = authority.trusted(t, path, retry=retry).doc
    try:
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise TaskError(f"refused: {path.name}: {e}") from None
    return doc


def _listed(rows, key: str, rel: str) -> dict | None:
    good = (row for row in rows if isinstance(row, dict)) if isinstance(rows, list) else ()
    return next((row for row in good if row.get(key) == rel and isinstance(row.get("sha256"), str)), None)


def _quarantine_row(t: task.Task, rel: str) -> dict | None:
    inventory = _trusted(t, t.c / "inventory.json")
    return _listed(inventory.get("files"), "path", rel[len(QUARANTINE):])


def _capture_row(t: task.Task, capture_id: str, rel: str) -> dict | None:
    capture = _trusted(t, t.c / "runs" / capture_id / "capture.json")
    return _listed(capture.get("scripts"), "path", rel)


def _row(t: task.Task, rel: str) -> tuple[str, dict | None]:
    if rel.startswith(QUARANTINE):
        return "quarantine", _quarantine_row(t, rel)
    script = SCRIPT.fullmatch(rel)
    if script:
        return "capture", _capture_row(t, script.group(1), rel)
    raise TaskError(f"refused: --input {rel!r} is not runs/<capture-id>/scripts/<file> or quarantine/src/<path>")


def _bundle(t: task.Task, rel: str) -> Bundle:
    if rel.startswith("/") or any(part in BAD_PARTS for part in rel.split("/")):
        raise TaskError(f"refused: --input {rel!r} is not a plain path relative to the task folder")
    origin, row = _row(t, rel)
    if row is None:
        raise TaskError(f"refused: {rel} is not listed with a digest in a recorded capture or inventory")
    size = row.get("bytes")
    return Bundle(rel, origin, row["sha256"], size if isinstance(size, int) else 0)


def _read(t: task.Task, bundle: Bundle) -> bytes:
    if bundle.size > unbundle.MAX_BUNDLE_BYTES:
        raise unbundle.Refused("bundle_too_large", f"{bundle.rel} holds {bundle.size} bytes; the limit is "
                               f"{unbundle.MAX_BUNDLE_BYTES}")
    raw = runner.read_under(t.c, bundle.rel, unbundle.MAX_BUNDLE_BYTES)
    if hashlib.sha256(raw).hexdigest() != bundle.sha256:
        raise TaskError(f"refused: {bundle.rel} changed after its record; its SHA-256 is not the recorded digest")
    return raw


def _earlier(t: task.Task, folder: Path) -> dict | None:
    if not os.path.lexists(folder):
        return None
    try:
        return _trusted(t, folder / RECORD)
    except TaskError as e:
        raise unbundle.Refused("output_exists", f"C/{FOLDER}/{folder.name} exists with no valid record ({e}); "
                               "remove that folder and run again") from None


def _range(raw: bytes, start: int, end: int) -> dict:
    return {"start": start, "end": end, "sha256": hashlib.sha256(raw[start:end]).hexdigest()}


def _file_row(raw: bytes, f: unbundle.OutFile) -> dict:
    data = f.text.encode("utf-8")
    return {"path": f.path, "kind": f.kind, "key": f.key, "ranges": [_range(raw, a, b) for a, b in f.ranges],
            "sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)}


def _doc(t: task.Task, bundle: Bundle, bundle_id: str, raw: bytes, result: unbundle.Result) -> dict:
    return {"schema_version": 1, "task_id": t.id, "bundle_id": bundle_id, "created": task.now(),
            "input": {"path": bundle.rel, "origin": bundle.origin, "sha256": bundle.sha256, "bytes": len(raw)},
            "shape": result.shape, "files": [_file_row(raw, f) for f in result.files], "unknowns": result.unknowns}


def _strings(value) -> set[str]:
    return {v for v in value if isinstance(v, str)} if isinstance(value, list) else set()


def _union(prior, mine) -> list[str]:
    return sorted(_strings(prior) | set(mine))


def _list(value) -> list:
    return value if isinstance(value, list) else []


def _flags(coverage: dict, found: dict) -> dict:
    return {"complete": coverage.get("complete") is True and found["complete"],
            "truncated": coverage.get("truncated") is True or found["truncated"]}


def _merged_coverage(coverage: dict, mine: acquire_app.Fingerprints) -> dict:
    found = mine.coverage()
    return {**coverage, **_flags(coverage, found), "omitted": _list(coverage.get("omitted")) + found["omitted"],
            "fingerprinted": _union(coverage.get("fingerprinted"), found["fingerprinted"])}


def _prints(folder: str, raw: bytes, result: unbundle.Result) -> acquire_app.Fingerprints:
    mine = acquire_app.Fingerprints()
    for f in result.files:
        for start, end in f.ranges:
            mine.add(f"{folder}/{f.path}@{start}", raw[start:end].decode("utf-8"), end - start)
    return mine


def _wall(t: task.Task, mine: acquire_app.Fingerprints) -> dict:
    if f"C/{FINGERPRINTS}" not in authority.recorded(t):
        raise TaskError(f"no recorded C/{FINGERPRINTS}; run recreate acquire first")
    doc = _trusted(t, t.c / FINGERPRINTS, retry=True)
    doc["identifiers"] = _union(doc.get("identifiers"), mine.identifiers)
    doc["shingles"] = _union(doc.get("shingles"), mine.shingles)
    if isinstance(doc.get("coverage"), dict):
        doc["coverage"] = _merged_coverage(doc["coverage"], mine)
    return doc


def _write(t: task.Task, folder: Path, doc: dict, result: unbundle.Result, wall: dict) -> None:
    (folder / "modules").mkdir(parents=True)
    for f in result.files:
        runner.write_under(t.c, f"{FOLDER}/{folder.name}/{f.path}", f.text.encode("utf-8"))
    authority.record(t, t.c / FINGERPRINTS, wall)
    authority.record(t, folder / RECORD, doc)


def _summary(folder: Path, doc: dict) -> str:
    kinds = [f["kind"] for f in doc["files"]]
    return json.dumps({"record": str(folder / RECORD), "bundle_id": doc["bundle_id"], "shape": doc["shape"],
                       "modules": kinds.count("module"), "rest": "rest" in kinds, "unknowns": doc["unknowns"]},
                      indent=2, sort_keys=True)


def _print(folder: Path, doc: dict, full: bool, note: str) -> int:
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _summary(folder, doc))
    print(f"recreate unbundle: {note}: shape {doc['shape']}, {len(doc['files'])} files in {folder}", file=sys.stderr)
    return 0


def _schema_failure(folder: Path, doc: dict) -> str | None:
    try:
        state.validate(folder / RECORD, doc, "unbundle")
    except state.SchemaFailure as e:
        return str(e)
    return None


def _fresh(t: task.Task, job: Job, full: bool) -> int:
    result = unbundle.unbundle(job.raw)
    doc = _doc(t, job.bundle, job.folder.name, job.raw, result)
    failure = _schema_failure(job.folder, doc)
    if failure:
        print(f"recreate unbundle: internal error: {failure}", file=sys.stderr)
        return 1
    _write(t, job.folder, doc, result, _wall(t, _prints(f"{FOLDER}/{job.folder.name}", job.raw, result)))
    return _print(job.folder, doc, full, "done")


def _unbundle(t: task.Task, args) -> int:
    bundle = _bundle(t, args.input)
    raw = _read(t, bundle)
    folder = t.c / FOLDER / f"b-{bundle.sha256[:16]}"
    earlier = _earlier(t, folder)
    if earlier is not None:
        return _print(folder, earlier, args.json, "already unbundled")
    return _fresh(t, Job(bundle, raw, folder), args.json)


def run(args) -> int:
    with state.transition(state.load(args.task)):
        try:
            return _unbundle(state.load(args.task), args)
        except unbundle.Refused as e:
            print(f"recreate unbundle: refused: {e}", file=sys.stderr)
            return 3
