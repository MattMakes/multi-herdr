from __future__ import annotations

import hashlib
import json
import os
import stat
import sys

from .. import task
from ..task import TaskError
from . import app_scan, app_triage, authority, capabilities, dotnet_assembly, state

HELP = "read the metadata and the CIL of the managed .NET assemblies in the quarantine, without loading them"
RECORD = "dotnet.json"
SCHEMA = "dotnet"
SUFFIXES = (".dll", ".exe", ".winmd", ".netmodule")
MAX_ASSEMBLIES = 256
STATUSES = ("managed", "not_pe", "not_managed", "damaged", "unsupported", "over_limit", "unread", "skipped")
QUARANTINE = ("quarantine", "src")
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _inventory(t: task.Task):
    path = t.c / "inventory.json"
    if not os.path.lexists(path):
        raise TaskError(f"no inventory.json in {t.c}; run recreate acquire first")
    try:
        doc = json.loads(authority.check(t, path))
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise TaskError(f"refused: inventory.json is not usable ({e})") from None
    return doc


def _file_record(item) -> bool:
    return isinstance(item, dict) and isinstance(item.get("path"), str)


def _files(doc) -> list:
    files = doc.get("files") if isinstance(doc, dict) else None
    if not isinstance(files, list) or not all(_file_record(f) for f in files):
        raise TaskError("refused: inventory.json has no list of file records")
    return files


def _candidates(files: list[dict]) -> list[dict]:
    return sorted((f for f in files if f["path"].lower().endswith(SUFFIXES)), key=lambda f: f["path"])


def _parts(rel: str) -> list[str]:
    parts = rel.split("/")
    if any(p in ("", ".", "..") for p in parts) or "\0" in rel:
        raise TaskError(f"refused: the inventory path {rel} is not a plain relative path")
    return [*QUARANTINE, *parts]


def _open_beneath(anchor, parts: list[str]) -> int:
    fd = os.open(anchor, DIR_FLAGS)
    try:
        for part in parts[:-1]:
            step = os.open(part, DIR_FLAGS, dir_fd=fd)
            os.close(fd)
            fd = step
        return os.open(parts[-1], FILE_FLAGS, dir_fd=fd)
    finally:
        os.close(fd)


def _read(t: task.Task, rel: str) -> bytes:
    parts = _parts(rel)
    try:
        with os.fdopen(_open_beneath(t.c, parts), "rb") as fh:
            if not stat.S_ISREG(os.fstat(fh.fileno()).st_mode):
                raise TaskError(f"refused: cannot read {rel} in the quarantine (not a regular file)")
            return fh.read(dotnet_assembly.MAX_ASSEMBLY_BYTES + 1)
    except OSError as e:
        raise TaskError(f"refused: cannot read {rel} in the quarantine ({e.strerror})") from None


def _closed(status: str, reason: str) -> dict:
    return {"status": status, "reason": reason, "metadata": None}


def _head(record: dict) -> dict:
    return {"path": record["path"], "sha256": record.get("sha256")}


def _not_read(record: dict) -> dict | None:
    if record.get("sha256") is None:
        return _closed("unread", "the inventory has no digest: the file is over the read cap of acquire")
    if record.get("bytes", 0) > dotnet_assembly.MAX_ASSEMBLY_BYTES:
        return _closed("over_limit", f"the file is over {dotnet_assembly.MAX_ASSEMBLY_BYTES} bytes")
    return None


def _acquired_bytes(t: task.Task, record: dict) -> bytes:
    data = _read(t, record["path"])
    if hashlib.sha256(data).hexdigest() != record["sha256"]:
        raise TaskError(f"refused: {record['path']} in the quarantine differs from its inventory record; "
                        "the reader reads only the acquired bytes")
    return data


def _assembly(t: task.Task, record: dict) -> dict:
    closed = _not_read(record)
    if closed is not None:
        return {**_head(record), **closed}
    return {**_head(record), **dotnet_assembly.read(_acquired_bytes(t, record))}


def _skipped(record: dict) -> dict:
    return {**_head(record), **_closed("skipped", f"over the limit of {MAX_ASSEMBLIES} assemblies in 1 run")}


def _counts(entries: list[dict]) -> dict:
    return {s: sum(1 for e in entries if e["status"] == s) for s in STATUSES}


def _totals(found: list[dict]) -> dict:
    types = [t for m in found for t in m["types"]]
    methods = sum(len(t["methods"]) for t in types)
    return {"types": len(types), "methods": methods, "pinvoke": sum(len(m["pinvoke"]) for m in found)}


def _summary(entries: list[dict]) -> dict:
    found = [e["metadata"] for e in entries if e["metadata"] is not None]
    return {"candidates": len(entries), **_counts(entries), **_totals(found)}


def _record(t: task.Task) -> dict:
    candidates = _candidates(_files(_inventory(t)))
    entries = [_assembly(t, r) for r in candidates[:MAX_ASSEMBLIES]]
    entries += [_skipped(r) for r in candidates[MAX_ASSEMBLIES:]]
    return {"schema_version": 1, "task_id": t.id, "created": task.now(), "summary": _summary(entries),
            "assemblies": entries}


def _summary_line(s: dict) -> str:
    return (f"recreate dotnet: {s['candidates']} candidates, {s['managed']} managed, {s['types']} types, "
            f"{s['methods']} methods, {s['pinvoke']} P/Invoke declarations")


def _output(path, doc: dict, full: bool) -> str:
    if full:
        return json.dumps(doc, indent=2, sort_keys=True)
    return capabilities.brief({"artifact": str(path), **doc["summary"]})


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    path = t.c / RECORD
    try:
        state.validate(path, doc, SCHEMA)
    except state.SchemaFailure as e:
        print(f"recreate dotnet: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, path, doc)
    print(_output(path, doc, full))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = app_triage.trust_manifest(state.load(args.task))
        return _publish(t, _record(t), args.json)
