from __future__ import annotations

import base64
import binascii
import csv
import gzip
import os
import re
import shutil
import struct
import zlib
from pathlib import Path, PurePosixPath
from typing import NamedTuple

from .. import acquire
from ..acquire import Caps, Refused
from ..task import Task, TaskError
from . import acquire_app, app_scan

MB = 1024 * 1024
SCHEMA_VERSION = 1
DEFAULT_DEPTH = 3
MAX_DEPTH = 8
ASAR_HEADER_MAX = 16 * MB
CHUNK = 65536
KINDS = (
    ("tar", (".tar", ".tar.gz", ".tgz", ".tar.bz2", ".tar.xz")),
    ("zip", (".zip", ".jar", ".war", ".apk", ".ipa", ".vsix", ".nupkg", ".whl")),
    ("gzip", (".gz",)),
    ("asar", (".asar",)),
    ("image", (".dmg", ".iso", ".img", ".pkg", ".mpkg", ".msi", ".exe", ".deb", ".rpm", ".appimage", ".snap",
               ".7z", ".rar", ".xar", ".cab")),
)
HELD_SUFFIX = {"zip": ".zip", "tar": ".tar"}
WHEEL_RECORD = re.compile(r"^[^/]+\.dist-info/RECORD$")
HEX64 = re.compile(r"^[0-9a-f]{64}$")
UNSAFE_NAME = re.compile(r"[/\\\0]")
WORK = ".unpack-work"
KEEP = "unpack"


class Found(NamedTuple):
    source: Path
    path: str
    parent: str | None
    depth: int
    sha256: str | None
    bytes: int


class Declared(NamedTuple):
    kind: str | None
    digests: dict
    unpacked: list


def kind_of(name: str) -> str | None:
    lower = name.lower()
    return next((kind for kind, suffixes in KINDS if lower.endswith(suffixes)), None)


def _refuse(reason: str, name: str | None = None) -> Refused:
    return Refused("ACQ-01", reason, name)


def _wheel_digest(field: str) -> str | None:
    try:
        raw = base64.urlsafe_b64decode(field + "=" * (-len(field) % 4))
    except (binascii.Error, ValueError):
        return None
    return raw.hex() if len(raw) == 32 else None


def _wheel_rows(text: str) -> dict:
    rows = [r for r in csv.reader(text.splitlines()) if len(r) >= 2 and r[1].startswith("sha256=")]
    return {r[0]: _wheel_digest(r[1][len("sha256="):]) for r in rows}


def _wheel_record(staging: Path) -> Declared:
    found = sorted(p for p in staging.glob("*/RECORD") if WHEEL_RECORD.match(p.relative_to(staging).as_posix()))
    if not found:
        return Declared(None, {}, [])
    return Declared("wheel-record", _wheel_rows(found[0].read_bytes().decode("utf-8", "replace")), [])


def _archive(held: Path, staging: Path, caps: Caps, path: str) -> Declared:
    acquire_app.extract_archive(held, staging, caps)
    return _wheel_record(staging) if held.suffix == ".zip" else Declared(None, {}, [])


def _gzip_name(path: str) -> str:
    stem = PurePosixPath(path).name[:-len(".gz")]
    return stem if stem not in ("", ".", "..") else "data"


def _check_ratio(total: int, size: int) -> None:
    if total > acquire.RATIO_MIN_SIZE and total > acquire.RATIO_LIMIT * max(size, 1):
        raise _refuse(f"compression ratio over {acquire.RATIO_LIMIT}:1")


def _gunzip(held: Path, target: Path, limit: int) -> int:
    try:
        with gzip.open(held, "rb") as fin, open(target, "xb") as fout:
            return acquire._stream(fin, fout, limit, target.name)
    except (OSError, EOFError, zlib.error) as e:
        raise _refuse(f"not a readable gzip stream ({type(e).__name__})") from None


def _gzip(held: Path, staging: Path, caps: Caps, path: str) -> Declared:
    if caps.files < 1:
        raise Refused("ACQ-04", f"more than {caps.files} files")
    total = _gunzip(held, staging / _gzip_name(path), min(caps.file_bytes, caps.total_bytes))
    _check_ratio(total, held.stat().st_size)
    return Declared(None, {}, [])


def _asar_files(text: bytes) -> dict:
    try:
        doc = app_scan.parse_json(text, "the asar header")
    except app_scan.ArtifactError as e:
        raise _refuse(f"not a readable asar header ({e})") from None
    files = doc.get("files") if isinstance(doc, dict) else None
    if not isinstance(files, dict):
        raise _refuse("not a readable asar header (no files object)")
    return files


def _asar_sizes(head: bytes, size: int) -> tuple[int, int]:
    if len(head) < 16:
        raise _refuse("not a readable asar header (it ends early)")
    four, pickle, _, text = struct.unpack("<IIII", head)
    if four != 4 or pickle > ASAR_HEADER_MAX or 16 + text > 8 + pickle or 8 + pickle > size:
        raise _refuse("not a readable asar header (bad sizes)")
    return pickle, text


def _asar_header(f, size: int) -> tuple[dict, int]:
    pickle, text = _asar_sizes(f.read(16), size)
    return _asar_files(f.read(text)), 8 + pickle


def _asar_name(prefix: str, name: str, entry) -> str:
    if not isinstance(entry, dict) or name in ("", ".", "..") or UNSAFE_NAME.search(name):
        raise _refuse("an unsafe entry name", name)
    if "link" in entry:
        raise _refuse("a link entry", name)
    return f"{prefix}/{name}" if prefix else name


def _asar_folder(entry: dict, rel: str) -> dict:
    if not isinstance(entry["files"], dict):
        raise _refuse("a folder entry with no files object", rel)
    return entry["files"]


def _asar_entries(tree: dict):
    stack = [("", tree)]
    while stack:
        prefix, node = stack.pop()
        for name, entry in sorted(node.items()):
            rel = _asar_name(prefix, name, entry)
            if "files" in entry:
                stack.append((rel, _asar_folder(entry, rel)))
            else:
                yield rel, entry


def _asar_size(entry: dict, rel: str) -> int:
    size = entry.get("size")
    if type(size) is not int or size < 0:
        raise _refuse("an entry with no valid size", rel)
    return size


def _asar_start(entry: dict, rel: str, base: int) -> int:
    offset = entry.get("offset")
    if not isinstance(offset, str) or not offset.isdigit() or len(offset) > 20:
        raise _refuse("an entry with no valid offset", rel)
    return base + int(offset)


def _integrity(entry: dict) -> tuple[bool, str | None]:
    found = entry.get("integrity")
    if not isinstance(found, dict) or found.get("algorithm") != "SHA256":
        return False, None
    value = str(found.get("hash", "")).lower()
    return True, value if HEX64.match(value) else None


def _copy_range(f, start: int, size: int, target: Path) -> None:
    f.seek(start)
    target.parent.mkdir(parents=True, exist_ok=True)
    with open(target, "xb") as fout:
        left = size
        while left > 0:
            chunk = f.read(min(CHUNK, left))
            left -= len(chunk)
            fout.write(chunk)
    os.chmod(target, 0o644)


class _Asar:
    def __init__(self, f, size: int, staging: Path, caps: Caps) -> None:
        self.f, self.size, self.staging = f, size, staging
        self.budget = acquire._Budget(caps)
        self.declared = Declared("asar-integrity", {}, [])

    def _file(self, rel: str, entry: dict, base: int) -> None:
        size = _asar_size(entry, rel)
        self.budget.file(rel, size)
        if entry.get("unpacked") is True:
            self.declared.unpacked.append((rel, size))
        else:
            self._stored(rel, entry, base, size)

    def _stored(self, rel: str, entry: dict, base: int, size: int) -> None:
        start = _asar_start(entry, rel, base)
        if start + size > self.size or self.budget.bytes > self.size:
            raise _refuse("an entry points outside the archive or overlaps another", rel)
        _copy_range(self.f, start, size, self.staging / PurePosixPath(rel))
        self._declare(rel, entry)

    def _declare(self, rel: str, entry: dict) -> None:
        listed, value = _integrity(entry)
        if listed:
            self.declared.digests[rel] = value

    def extract(self) -> Declared:
        tree, base = _asar_header(self.f, self.size)
        for rel, entry in _asar_entries(tree):
            self._file(rel, entry, base)
        return self.declared if self.declared.digests else self.declared._replace(kind=None)


def _asar(held: Path, staging: Path, caps: Caps, path: str) -> Declared:
    try:
        with open(held, "rb") as f:
            return _Asar(f, held.stat().st_size, staging, caps).extract()
    except OSError as e:
        raise _refuse(f"an entry cannot be extracted ({type(e).__name__})") from None


EXTRACTORS = {"zip": _archive, "tar": _archive, "gzip": _gzip, "asar": _asar}


def _staged(staging: Path) -> list[tuple[str, int, str]]:
    rows = []
    for folder, dirs, files in os.walk(staging):
        dirs.sort()
        for name in sorted(files):
            p = Path(folder) / name
            rows.append((p.relative_to(staging).as_posix(), p.lstat().st_size, acquire.sha256_file(p)))
    return rows


def _staged_rows(cid: str, staging: Path) -> list[dict]:
    return [{"container": cid, "path": rel, "bytes": size, "sha256": digest, "kind": kind_of(rel) or "file"}
            for rel, size, digest in _staged(staging)]


def _unpacked_rows(cid: str, declared: Declared) -> list[dict]:
    return [{"container": cid, "path": rel, "bytes": size, "sha256": None, "kind": "unpacked"}
            for rel, size in declared.unpacked]


def _manifest(declared: Declared, members: list[dict]) -> dict:
    actual = {m["path"]: m["sha256"] for m in members}
    contradictions = [{"path": p, "declared": d, "sha256": actual.get(p)}
                      for p, d in sorted(declared.digests.items()) if actual.get(p) != d or d is None]
    return {"kind": declared.kind, "checked": len(declared.digests), "contradictions": contradictions}


def _remove(folder: Path) -> None:
    if folder.exists():
        acquire.make_writable(folder)
        shutil.rmtree(folder)


class _Budget:
    def __init__(self, caps: Caps) -> None:
        self.base, self.bytes, self.files = caps, caps.total_bytes, caps.files

    def caps(self) -> Caps:
        return Caps(total_bytes=max(self.bytes, 0), files=max(self.files, 0),
                    file_bytes=self.base.file_bytes, depth=self.base.depth)

    def charge(self, members: list[dict]) -> None:
        self.files -= len(members)
        self.bytes -= sum(m["bytes"] for m in members)


class Unpacker:
    def __init__(self, c: Path, caps: Caps, max_depth: int, extract: bool) -> None:
        self.work, self.keep = c / "quarantine" / WORK, c / "quarantine" / KEEP
        self.budget, self.max_depth, self.extract = _Budget(caps), max_depth, extract
        self.containers: list[dict] = []
        self.members: list[dict] = []

    def _entry(self, found: Found, kind: str) -> dict:
        entry = {"id": f"n{len(self.containers) + 1:04d}", "parent": found.parent, "path": found.path,
                 "kind": kind, "depth": found.depth, "bytes": found.bytes, "sha256": found.sha256,
                 "status": "read", "rule": None, "reason": None, "folder": None,
                 "manifest": {"kind": None, "checked": 0, "contradictions": []}}
        self.containers.append(entry)
        return entry

    def visit(self, found: Found, kind: str) -> None:
        entry = self._entry(found, kind)
        if kind == "image":
            entry.update(status="not-read", reason="a disk image or installer needs a third-party tool")
        elif found.sha256 is None:
            entry.update(status="not-read", reason="the inventory has no digest of this file")
        elif found.depth > self.max_depth:
            entry.update(status="depth-limit", reason=f"deeper than --max-depth {self.max_depth}")
        else:
            self._open(entry, found)

    def _held(self, entry: dict, found: Found) -> Path:
        held = self.work / f"{entry['id']}.held{HELD_SUFFIX.get(entry['kind'], '.bin')}"
        try:
            digest = acquire_app.hold_archive(found.source, held, self.budget.caps())
        except OSError as e:
            raise TaskError(f"refused: {found.path} cannot be read ({e.strerror}); run recreate acquire again") from None
        if digest != found.sha256:
            raise TaskError(f"refused: {found.path} differs from its inventory digest; run recreate acquire again")
        return held

    def _extract(self, entry: dict, found: Found, staging: Path) -> Declared:
        held = self._held(entry, found)
        try:
            staging.mkdir()
            return EXTRACTORS[entry["kind"]](held, staging, self.budget.caps(), found.path)
        finally:
            held.unlink()

    def _open(self, entry: dict, found: Found) -> None:
        staging = self.work / entry["id"]
        try:
            declared = self._extract(entry, found, staging)
        except Refused as e:
            entry.update(status="refused", rule=e.rule, reason=e.reason)
            _remove(staging)
            return
        self._read(entry, found, staging, declared)

    def _read(self, entry: dict, found: Found, staging: Path, declared: Declared) -> None:
        rows = _staged_rows(entry["id"], staging) + _unpacked_rows(entry["id"], declared)
        self.budget.charge(rows)
        self.members += rows
        entry["manifest"] = _manifest(declared, rows)
        self._nested(entry["id"], found.depth + 1, staging, rows)
        self._settle(entry, staging)

    def _nested(self, cid: str, depth: int, staging: Path, rows: list[dict]) -> None:
        for row in rows:
            if row["kind"] not in ("file", "unpacked"):
                source = staging / PurePosixPath(row["path"])
                self.visit(Found(source, row["path"], cid, depth, row["sha256"], row["bytes"]), row["kind"])

    def _settle(self, entry: dict, staging: Path) -> None:
        if not self.extract:
            _remove(staging)
            return
        target = self.keep / entry["id"]
        os.replace(staging, target)
        acquire.make_read_only(target)
        entry["folder"] = f"quarantine/{KEEP}/{entry['id']}"

    def run(self, src: Path, rows: list[dict]) -> None:
        _remove(self.work)
        _remove(self.keep)
        self.work.mkdir()
        if self.extract:
            self.keep.mkdir()
        try:
            for row in sorted(rows, key=lambda r: r["path"]):
                self._top(src, row)
        finally:
            _remove(self.work)

    def _top(self, src: Path, row: dict) -> None:
        kind = kind_of(row["path"])
        if kind is None:
            return
        rel = PurePosixPath(row["path"])
        if rel.is_absolute() or ".." in rel.parts:
            raise TaskError(f"refused: the inventory path {row['path']} is not inside the quarantine")
        self.visit(Found(src / rel, row["path"], None, 1, row["sha256"], row["bytes"]), kind)


def _count(containers: list[dict], status: str) -> int:
    return sum(1 for c in containers if c["status"] == status)


def _summary(u: Unpacker) -> dict:
    return {"containers": len(u.containers), "read": _count(u.containers, "read"),
            "refused": _count(u.containers, "refused"), "not_read": _count(u.containers, "not-read"),
            "depth_limit": _count(u.containers, "depth-limit"), "members": len(u.members),
            "contradictions": sum(len(c["manifest"]["contradictions"]) for c in u.containers)}


UNKNOWN_LINES = (
    ("images", "{} packages need a third-party tool and were not read"),
    ("no_digest", "{} packages have no inventory digest and were not read"),
    ("depth_limit", "{} packages are deeper than --max-depth and were not opened"),
    ("refused", "{} packages were refused; their members are unknown"),
    ("unpacked", "{} asar members are stored outside the archive and have no digest here"),
)


def _unknown_counts(u: Unpacker, summary: dict) -> dict:
    images = sum(1 for c in u.containers if c["kind"] == "image")
    return {"images": images, "no_digest": summary["not_read"] - images, "depth_limit": summary["depth_limit"],
            "refused": summary["refused"], "unpacked": sum(1 for m in u.members if m["kind"] == "unpacked")}


def _unknowns(u: Unpacker, summary: dict) -> list[str]:
    counts = _unknown_counts(u, summary)
    return [text.format(counts[key]) for key, text in UNKNOWN_LINES if counts[key]]


def build(t: Task, rows: list[dict], caps: Caps, max_depth: int, extract: bool) -> dict:
    u = Unpacker(t.c, caps, max_depth, extract)
    u.run(t.c / "quarantine" / "src", rows)
    summary = _summary(u)
    return {"schema_version": SCHEMA_VERSION, "task_id": t.id, "max_depth": max_depth,
            "containers": u.containers, "members": u.members, "summary": summary,
            "unknowns": _unknowns(u, summary)}
