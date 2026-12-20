from __future__ import annotations

import hashlib
import json
import os
import stat
import sys
from functools import reduce

from ..task import TaskError
from . import android_package, app_scan, app_triage, authority, capabilities, state

HELP = "read each Android package of the task statically: manifest, classes, references, resources, signatures"
RECORD = "apk.json"
MAX_APKS = 32
MAX_APK_BYTES = 1 << 30
CHUNK = 1 << 20
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
EMPTY = {"entries": None, "manifest": None, "dex": [], "classes": [], "references": [], "resources": None,
         "signing": None, "flutter": None, "unknowns": []}


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _inventory(t) -> dict:
    doc = json.loads(authority.check(t, t.c / "inventory.json"))
    try:
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise TaskError(f"refused: inventory.json: {e}") from None
    return doc


def _apks(inventory: dict) -> list[dict]:
    found = sorted((f for f in inventory["files"] if f["path"].lower().endswith(".apk")), key=lambda f: f["path"])
    if not found:
        raise TaskError("refused: the inventory holds no .apk file; acquire a folder or an archive that holds one")
    if len(found) > MAX_APKS:
        raise TaskError(f"refused: the inventory holds more than {MAX_APKS} .apk files")
    return found


def _parts(rel: str) -> list[str]:
    parts = rel.split("/")
    if any(p in ("", ".", "..") for p in parts):
        raise OSError("an unsafe path")
    return parts


def _descend(fd: int, part: str) -> int:
    try:
        return os.open(part, DIR_FLAGS, dir_fd=fd)
    finally:
        os.close(fd)


def _open_beneath(root, rel: str) -> int:
    parts = _parts(rel)
    fd = reduce(_descend, parts[:-1], os.open(root, DIR_FLAGS))
    try:
        return os.open(parts[-1], FILE_FLAGS, dir_fd=fd)
    finally:
        os.close(fd)


def _opened(t, rel: str):
    try:
        fh = os.fdopen(_open_beneath(t.c / "quarantine" / "src", rel), "rb")
    except OSError:
        fh = None
    if fh is None or not stat.S_ISREG(os.fstat(fh.fileno()).st_mode):
        raise TaskError(f"refused: {rel} in the quarantine is not a readable regular file")
    return fh


def _require_same(fh, record: dict) -> None:
    digest = hashlib.sha256()
    for block in iter(lambda: fh.read(CHUNK), b""):
        digest.update(block)
    if digest.hexdigest() != record["sha256"]:
        raise TaskError(f"refused: {record['path']} in the quarantine differs from its inventory record; "
                        "apk reads only the acquired bytes")
    fh.seek(0)


def _refused(base: dict, reason: str) -> dict:
    return {**base, "status": "refused", "reason": reason, **EMPTY}


def _precheck(record: dict) -> str | None:
    if record["sha256"] is None:
        return "the inventory has no digest of the file; acquire it again with a larger --max-read-bytes"
    if record["bytes"] > MAX_APK_BYTES:
        return f"the package is over {MAX_APK_BYTES} bytes"
    return None


def _package(t, record: dict) -> dict:
    base = {"path": record["path"], "sha256": record["sha256"], "bytes": record["bytes"]}
    reason = _precheck(record)
    if reason:
        return _refused(base, reason)
    with _opened(t, record["path"]) as fh:
        _require_same(fh, record)
        try:
            return {**base, "status": "read", "reason": None, **android_package.read(fh)}
        except android_package.PackageRefused as e:
            return _refused(base, str(e))


def _summary(packages: list[dict]) -> dict:
    return {"packages": len(packages), "refused": sum(p["status"] == "refused" for p in packages),
            "classes": sum(len(p["classes"]) for p in packages),
            "methods": sum(len(c["methods"]) for p in packages for c in p["classes"]),
            "references": sum(len(p["references"]) for p in packages)}


def _record(t) -> dict:
    packages = [_package(t, r) for r in _apks(_inventory(t))]
    limits = {"apks": MAX_APKS, "apk_bytes": MAX_APK_BYTES, **android_package.limits()}
    return {"schema_version": 1, "task_id": t.id, "summary": _summary(packages), "limits": limits,
            "packages": packages}


def _summary_line(s: dict) -> str:
    return (f"recreate apk: {s['packages']} packages, {s['classes']} classes, {s['methods']} methods, "
            f"{s['references']} references")


def _schema_failure(t, doc: dict) -> str | None:
    try:
        state.validate(t.c / RECORD, doc, "apk")
    except state.SchemaFailure as e:
        return str(e)
    return None


def _show(t, doc: dict, full: bool) -> None:
    brief = {"artifact": str(t.c / RECORD), **doc["summary"]}
    print(json.dumps(doc, indent=2, sort_keys=True) if full else capabilities.brief(brief))
    print(_summary_line(doc["summary"]), file=sys.stderr)


def _publish(t, doc: dict, full: bool) -> int:
    failure = _schema_failure(t, doc)
    if failure:
        print(f"recreate apk: internal error: {failure}", file=sys.stderr)
        return 1
    authority.record(t, t.c / RECORD, doc)
    _show(t, doc, full)
    return 3 if doc["summary"]["refused"] else 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = app_triage.trust_manifest(state.load(args.task))
        return _publish(t, _record(t), args.json)
