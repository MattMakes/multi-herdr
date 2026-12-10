from __future__ import annotations

import hashlib
import json
import os
import posixpath
import re
import stat
import struct
from functools import partial
from pathlib import Path
from typing import Callable, NamedTuple

from . import app_scan

MB = 1024 * 1024
SENTINEL = b"dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX"
CHUNK = MB
MAX_ARCHIVE_BYTES = 256 * MB
MAX_HEADER_BYTES = 16 * MB
MAX_MEMBERS = 50_000
MAX_PACKAGE_BYTES = MB
MAX_TEXT_BYTES = 4 * MB
MAX_SCAN_BYTES = 64 * MB
MAX_BINARY_BYTES = 1024 * MB
MAX_WIRES = 16
MAX_WIRE_VERSION = 31
MAX_PRELOAD_TOKENS = 32
WIRE_TAIL = len(SENTINEL) + 2 + 255
FUSES_V1 = ("RunAsNode", "EnableCookieEncryption", "EnableNodeOptionsEnvironmentVariable",
            "EnableNodeCliInspectArguments", "EnableEmbeddedAsarIntegrityValidation", "OnlyLoadAppFromAsar",
            "LoadBrowserProcessSpecificV8Snapshot", "GrantFileProtocolExtraPrivileges")
STATES = {0x30: "disabled", 0x31: "enabled", 0x72: "removed"}
SCRIPT_SUFFIXES = (".js", ".cjs", ".mjs", ".jsx", ".ts", ".tsx")
PAGE_SUFFIXES = (".html", ".htm")
DEPENDENCIES = "node_modules"
DEPENDENCY_KEYS = ("dependencies", "devDependencies", "optionalDependencies")
RESOURCES_APP = "resources/app/package.json"
PACKAGE = "package.json"
DEFAULT_MAIN = "index.js"
MAIN_METHODS = ("on", "once", "handle", "handleOnce", "removeHandler", "removeListener", "removeAllListeners")
RENDERER_METHODS = ("send", "sendSync", "invoke", "on", "once", "postMessage", "removeListener",
                    "removeAllListeners", "sendToHost")
CALLS = {**{("ipcMain", m): "main" for m in MAIN_METHODS}, ("webContents", "send"): "main",
         **{("ipcRenderer", m): "renderer" for m in RENDERER_METHODS}}
LOADS = ("loadFile", "loadURL")
TOKEN_RE = re.compile(r"//[^\n]*|/\*(?:[^*]|\*(?!/))*(?:\*/)?|'(?:[^'\\\n]|\\.)*'?|\"(?:[^\"\\\n]|\\.)*\"?"
                      r"|`(?:[^`\\]|\\.)*`?|[A-Za-z_$][\w$]*|\d[\w.]*|\S", re.S)
NONE = ("", "")

Token = tuple[str, str | None]


class SourceChanged(ValueError):
    pass


class Damaged(ValueError):
    pass


class OverLimit(ValueError):
    pass


class Archive(NamedTuple):
    status: str
    reason: str | None
    members: dict[str, tuple[int, int]]
    unpacked: list[str]
    links: list[str]
    data: bytes


class AppFiles(NamedTuple):
    root: str
    kind: str
    archive: dict | None
    sizes: dict[str, int]
    read: Callable[[str], bytes]
    unread: list[str]


class Facts(NamedTuple):
    calls: list[tuple[str, str, str | None]]
    preloads: list[str | None]
    loads: list[tuple[str, str | None]]


class Scan(NamedTuple):
    calls: list[tuple[str, str, str, str | None]]
    preloads: list[tuple[str, str | None]]
    loads: list[dict]
    summary: dict


def _u32(body: bytes, at: int) -> int:
    if at + 4 > len(body):
        raise Damaged("the archive header is truncated")
    return struct.unpack_from("<I", body, at)[0]


def _parsed_header(raw: bytes):
    try:
        return json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, ValueError) as e:
        raise Damaged(f"the archive header is not JSON ({e})") from None
    except RecursionError:
        raise OverLimit("the archive header nests too deep") from None


def _header_doc(raw: bytes) -> dict:
    doc = _parsed_header(raw)
    try:
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise OverLimit(f"the archive header: {e}") from None
    if not isinstance(doc, dict) or not isinstance(doc.get("files"), dict):
        raise Damaged("the archive header has no files object")
    return doc


def _declared_size(body: bytes) -> int:
    if _u32(body, 0) != 4:
        raise Damaged("the archive does not start with a size record of 4 bytes")
    size = _u32(body, 4)
    if size > MAX_HEADER_BYTES:
        raise OverLimit(f"the archive header is over {MAX_HEADER_BYTES} bytes")
    return size


def _header_size(body: bytes) -> int:
    size = _declared_size(body)
    if 8 + size > len(body):
        raise Damaged("the archive header runs past the end of the file")
    return size


def _header(body: bytes) -> tuple[dict, int]:
    size = _header_size(body)
    length = _u32(body, 12)
    if 8 + length > size:
        raise Damaged("the header text runs past the header record")
    return _header_doc(body[16:16 + length]), 8 + size


def _plain_name(name) -> str:
    if not isinstance(name, str) or name in ("", ".", "..") or any(c in name for c in "/\\\0"):
        raise Damaged(f"the archive has a member name that is not a plain name: {name!r}")
    return name


def _number(value, what: str) -> int:
    if isinstance(value, str) and value.isascii() and value.isdigit():
        value = int(value)
    if isinstance(value, bool) or not isinstance(value, int) or value < 0:
        raise Damaged(f"the archive member {what} has no valid size or offset")
    return value


class _Walk:
    def __init__(self, data_len: int) -> None:
        self.data_len = data_len
        self.count = 0
        self.members: dict[str, tuple[int, int]] = {}
        self.unpacked: list[str] = []
        self.links: list[str] = []
        self.stack: list[tuple[str, dict]] = []

    def run(self, files: dict) -> None:
        self.stack.append(("", files))
        while self.stack:
            prefix, folder = self.stack.pop()
            for name, node in folder.items():
                self.entry(prefix + _plain_name(name), node)

    def counted(self, path: str, node) -> dict:
        self.count += 1
        if self.count > MAX_MEMBERS:
            raise OverLimit(f"the archive has more than {MAX_MEMBERS} members")
        if not isinstance(node, dict):
            raise Damaged(f"the archive member {path} is not an object")
        return node

    def entry(self, path: str, raw) -> None:
        node = self.counted(path, raw)
        if isinstance(node.get("files"), dict):
            self.stack.append((path + "/", node["files"]))
        elif "link" in node:
            self.links.append(path)
        elif node.get("unpacked") is True:
            self.unpacked.append(path)
        else:
            self.file(path, node)

    def file(self, path: str, node: dict) -> None:
        offset, size = _number(node.get("offset"), path), _number(node.get("size"), path)
        if offset + size > self.data_len:
            raise Damaged(f"the archive member {path} runs past the end of the file")
        self.members[path] = (offset, size)


def _failed(status: str, e: Exception) -> Archive:
    return Archive(status, str(e), {}, [], [], b"")


def read_archive(body: bytes) -> Archive:
    try:
        header, start = _header(body)
        walk = _Walk(len(body) - start)
        walk.run(header["files"])
    except OverLimit as e:
        return _failed("over-limit", e)
    except Damaged as e:
        return _failed("damaged", e)
    return Archive("read", None, walk.members, sorted(walk.unpacked), sorted(walk.links), body[start:])


def _member(archive: Archive, path: str) -> bytes:
    offset, size = archive.members[path]
    return archive.data[offset:offset + size]


def _open_dir(name, fd: int | None) -> int:
    return os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)


def _descend(fd: int, part: str) -> int:
    try:
        return _open_dir(part, fd)
    finally:
        os.close(fd)


def _open_beneath(q: Path, parts: list[str]) -> int:
    fd = _open_dir(q, None)
    for part in parts[:-1]:
        fd = _descend(fd, part)
    try:
        return os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fd)
    finally:
        os.close(fd)


def _plain_parts(rel: str) -> list[str]:
    parts = rel.split("/")
    if any(p in ("", ".", "..") for p in parts):
        raise SourceChanged(f"{rel} is not a plain path in the quarantine")
    return parts


def _open_file(q: Path, rel: str):
    parts = _plain_parts(rel)
    try:
        fh = os.fdopen(_open_beneath(q, parts), "rb")
    except OSError as e:
        raise SourceChanged(f"{rel} in the quarantine cannot be read ({e.strerror})") from None
    if not stat.S_ISREG(os.fstat(fh.fileno()).st_mode):
        fh.close()
        raise SourceChanged(f"{rel} in the quarantine is not a regular file")
    return fh


def _changed(rel: str) -> SourceChanged:
    return SourceChanged(f"{rel} in the quarantine differs from its inventory record; "
                         "the reader reads only the acquired bytes")


def read_verified(q: Path, record: dict) -> bytes:
    with _open_file(q, record["path"]) as fh:
        data = fh.read(record["bytes"] + 1)
    if hashlib.sha256(data).hexdigest() != record["sha256"]:
        raise _changed(record["path"])
    return data


def _wire_body(buf: bytes, at: int) -> tuple[int, bytes] | None:
    head = at + len(SENTINEL)
    version, length = (buf[head], buf[head + 1]) if head + 2 <= len(buf) else (0, 0)
    body = buf[head + 2:head + 2 + length]
    valid = 1 <= version <= MAX_WIRE_VERSION and 0 < length == len(body)
    return (version, body) if valid else None


def _fuse_rows(version: int, body: bytes) -> list[dict]:
    names = FUSES_V1 if version == 1 else ()
    return [{"index": i, "name": names[i] if i < len(names) else None, "state": STATES.get(b, "unknown")}
            for i, b in enumerate(body)]


def _wire(buf: bytes, at: int, offset: int, name: str) -> dict:
    found = _wire_body(buf, at)
    if found is None:
        return {"file": name, "offset": offset, "status": "invalid", "version": None, "fuses": []}
    return {"file": name, "offset": offset, "status": "read", "version": found[0], "fuses": _fuse_rows(*found)}


class _WireScan:
    def __init__(self, name: str) -> None:
        self.name = name
        self.buf = b""
        self.start = 0
        self.next = 0
        self.wires: list[dict] = []

    def feed(self, chunk: bytes) -> None:
        self.buf += chunk
        keep = max(0, len(self.buf) - WIRE_TAIL)
        self.collect(keep)
        self.start += keep
        self.buf = self.buf[keep:]

    def collect(self, stop: int) -> None:
        at = self.buf.find(SENTINEL, self.next - self.start)
        while 0 <= at < stop and len(self.wires) <= MAX_WIRES:
            self.wires.append(_wire(self.buf, at, self.start + at, self.name))
            at = self.buf.find(SENTINEL, at + 1)
        self.next = max(self.next, self.start + stop)


def fuse_wires(fh, name: str, limit: int = MAX_BINARY_BYTES) -> tuple[str, list[dict], bool]:
    digest = hashlib.sha256()
    scan = _WireScan(name)
    total = 0
    while total <= limit and (chunk := fh.read(CHUNK)):
        total += len(chunk)
        digest.update(chunk)
        scan.feed(chunk)
    scan.collect(len(scan.buf))
    return digest.hexdigest(), scan.wires[:MAX_WIRES], len(scan.wires) > MAX_WIRES


def _literal(raw: str) -> str | None:
    body = raw[1:-1] if len(raw) > 1 and raw[-1] == raw[0] else None
    if body is None or "\\" in body or (raw[0] == "`" and "${" in body):
        return None
    return body


def _token(raw: str) -> Token | None:
    if raw.startswith(("//", "/*")):
        return None
    if raw[0] in "'\"`":
        return ("s", _literal(raw))
    return ("w" if raw[0].isalpha() or raw[0] in "_$" else "p", raw)


def tokens(text: str) -> list[Token]:
    return [t for m in TOKEN_RE.finditer(text) if (t := _token(m.group())) is not None]


def _at(toks: list[Token], i: int) -> Token:
    return toks[i] if 0 <= i < len(toks) else NONE


def _argument(toks: list[Token], i: int) -> str | None:
    tok = _at(toks, i)
    return tok[1] if tok[0] == "s" else None


def _call(toks: list[Token], i: int, facts: Facts) -> None:
    side = CALLS.get((toks[i][1], _at(toks, i + 2)[1]))
    if side and _at(toks, i + 1) == ("p", ".") and _at(toks, i + 3) == ("p", "("):
        facts.calls.append((side, f"{toks[i][1]}.{toks[i + 2][1]}", _argument(toks, i + 4)))


def _load(toks: list[Token], i: int, facts: Facts) -> None:
    if toks[i][1] in LOADS and _at(toks, i - 1) == ("p", ".") and _at(toks, i + 1) == ("p", "("):
        facts.loads.append((toks[i][1], _argument(toks, i + 2)))


def _preload_value(toks: list[Token], i: int) -> str | None:
    found, depth = None, 0
    for kind, value in toks[i:i + MAX_PRELOAD_TOKENS]:
        if kind == "p" and value in ",}" and depth == 0:
            break
        depth += (value in "([{") - (value in ")]}") if kind == "p" else 0
        found = value if kind == "s" and value and value.endswith((".js", ".cjs", ".mjs")) else found
    return found


def _preload(toks: list[Token], i: int, facts: Facts) -> None:
    if toks[i][1] == "preload" and _at(toks, i + 1) == ("p", ":"):
        facts.preloads.append(_preload_value(toks, i + 2))


def js_facts(text: str) -> Facts:
    toks = tokens(text)
    facts = Facts([], [], [])
    for i in (k for k, tok in enumerate(toks) if tok[0] == "w"):
        _call(toks, i, facts)
        _load(toks, i, facts)
        _preload(toks, i, facts)
    return facts


def _load_package(raw: bytes) -> dict | None:
    try:
        doc = json.loads(raw.decode("utf-8"))
        app_scan.require_shallow(doc)
    except (UnicodeDecodeError, ValueError, RecursionError):
        return None
    return doc if isinstance(doc, dict) else None


def _text(doc: dict, key: str) -> str | None:
    value = doc.get(key)
    return value if isinstance(value, str) else None


def _scripts(doc: dict) -> list[dict]:
    scripts = doc.get("scripts")
    items = sorted(scripts.items()) if isinstance(scripts, dict) else []
    return [{"name": k, "command": v} for k, v in items if isinstance(v, str)]


def _package(app: AppFiles, unknowns: list[str]) -> dict | None:
    size = app.sizes.get(PACKAGE)
    doc = _load_package(app.read(PACKAGE)) if size is not None and size <= MAX_PACKAGE_BYTES else None
    if doc is None:
        unknowns.append(f"{app.root or '.'}: the {PACKAGE} at the app root is missing, unread, over "
                        f"{MAX_PACKAGE_BYTES} bytes, not 1 JSON object or nested too deep")
        return None
    return {"name": _text(doc, "name"), "version": _text(doc, "version"), "main": _text(doc, "main"),
            "scripts": _scripts(doc)}


def _candidates(target: str) -> list[str]:
    clean = posixpath.normpath(target)
    return [clean, clean + ".js", posixpath.join(clean, DEFAULT_MAIN)]


def _main_entry(package: dict | None, sizes: dict[str, int]) -> dict:
    if package is None:
        return {"path": None, "declared": False, "found": False}
    declared = package["main"] is not None
    target = package["main"] if declared else DEFAULT_MAIN
    found = next((c for c in _candidates(target) if c in sizes), None)
    return {"path": found or posixpath.normpath(target), "declared": declared, "found": found is not None}


def _resolve(file: str, literal: str | None, sizes: dict[str, int]) -> str | None:
    if literal is None:
        return None
    tries = [posixpath.normpath(posixpath.join(posixpath.dirname(file), literal)), posixpath.normpath(literal)]
    return next((p for p in tries if p in sizes), None)


def _preloads(found: list[tuple[str, str | None]], sizes: dict[str, int]) -> list[dict]:
    return [{"file": f, "literal": lit, "path": _resolve(f, lit, sizes)} for f, lit in found]


def _dependency(path: str) -> bool:
    return DEPENDENCIES in path.split("/")[:-1]


class _Scanner:
    def __init__(self, app: AppFiles) -> None:
        self.app = app
        self.used = 0
        self.scan = Scan([], [], [], {"files": 0, "bytes": 0, "skipped_dependencies": 0,
                                      "unread": sorted(p for p in app.unread if p.endswith(SCRIPT_SUFFIXES))})

    def run(self) -> Scan:
        for path in sorted(p for p in self.app.sizes if p.endswith(SCRIPT_SUFFIXES)):
            self.one(path, self.app.sizes[path])
        self.scan.summary["unread"].sort()
        return self.scan

    def one(self, path: str, size: int) -> None:
        if _dependency(path):
            self.scan.summary["skipped_dependencies"] += 1
        elif size > MAX_TEXT_BYTES or self.used + size > MAX_SCAN_BYTES:
            self.scan.summary["unread"].append(path)
        else:
            self.used += size
            self.add(path, js_facts(self.app.read(path).decode("utf-8", errors="replace")))

    def add(self, path: str, facts: Facts) -> None:
        self.scan.summary["files"] += 1
        self.scan.summary["bytes"] = self.used
        self.scan.calls.extend((path, *call) for call in facts.calls)
        self.scan.preloads.extend((path, lit) for lit in facts.preloads)
        self.scan.loads.extend({"file": path, "method": m, "target": t} for m, t in facts.loads)


class _Channels:
    def __init__(self) -> None:
        self.channels: dict[str, dict] = {}
        self.dynamic: list[dict] = []

    def add(self, file: str, side: str, method: str, name: str | None) -> None:
        site = {"file": file, "method": method}
        if name is None:
            self.dynamic.append({**site, "side": side})
            return
        entry = self.channels.setdefault(name, {"name": name, "main": [], "renderer": []})
        entry[side] += [] if site in entry[side] else [site]

    def doc(self) -> dict:
        rows = [{**c, "paired": bool(c["main"] and c["renderer"])} for _, c in sorted(self.channels.items())]
        return {"channels": rows, "dynamic": self.dynamic}


def _ipc(calls: list[tuple[str, str, str, str | None]]) -> dict:
    channels = _Channels()
    for call in calls:
        channels.add(*call)
    return channels.doc()


def _describe(app: AppFiles, unknowns: list[str]) -> dict:
    package = _package(app, unknowns)
    scan = _Scanner(app).run()
    return {"root": app.root, "kind": app.kind, "archive": app.archive, "package": package,
            "main_entry": _main_entry(package, app.sizes), "preloads": _preloads(scan.preloads, app.sizes),
            "pages": {"files": sorted(p for p in app.sizes if p.endswith(PAGE_SUFFIXES)), "loads": scan.loads},
            "ipc": _ipc(scan.calls), "scanned": scan.summary}


def _archive_doc(archive: Archive) -> dict:
    return {"status": archive.status, "reason": archive.reason, "members": len(archive.members),
            "unpacked": archive.unpacked, "links": archive.links}


def _readable(record: dict, limit: int) -> bool:
    return record["sha256"] is not None and record["bytes"] <= limit


def _load_archive(q: Path, record: dict) -> Archive:
    if _readable(record, MAX_ARCHIVE_BYTES):
        return read_archive(read_verified(q, record))
    reason = f"the inventory holds no digest of it, or it is over {MAX_ARCHIVE_BYTES} bytes"
    return Archive("unread", reason, {}, [], [], b"")


def _archive_app(q: Path, record: dict, unknowns: list[str]) -> AppFiles:
    archive = _load_archive(q, record)
    if archive.status != "read":
        unknowns.append(f"{record['path']}: the archive is {archive.status}: {archive.reason}")
    sizes = {p: size for p, (_, size) in archive.members.items()}
    return AppFiles(record["path"], "archive", _archive_doc(archive), sizes, partial(_member, archive), [])


def _uses_electron(rel: str, doc: dict) -> bool:
    listed = any(isinstance(doc.get(k), dict) and "electron" in doc[k] for k in DEPENDENCY_KEYS)
    return listed or rel == RESOURCES_APP or rel.endswith("/" + RESOURCES_APP)


def _folder_bytes(q: Path, records: dict[str, dict], rel: str) -> bytes:
    return read_verified(q, records[rel])


def _inside(root: str, files: list[dict]) -> dict[str, dict]:
    prefix = root + "/" if root else ""
    return {f["path"][len(prefix):]: f for f in files if f["path"].startswith(prefix)}


def _sizes(inside: dict[str, dict]) -> dict[str, int]:
    return {rel: f["bytes"] for rel, f in inside.items() if f["sha256"] is not None}


def _folder_files(q: Path, root: str, files: list[dict]) -> AppFiles:
    inside = _inside(root, files)
    unread = [rel for rel, f in inside.items() if f["sha256"] is None]
    return AppFiles(root, "folder", None, _sizes(inside), partial(_folder_bytes, q, inside), unread)


def _folder_app(q: Path, record: dict, files: list[dict], unknowns: list[str]) -> AppFiles | None:
    rel = record["path"]
    doc = _load_package(read_verified(q, record)) if _readable(record, MAX_PACKAGE_BYTES) else None
    if doc is None:
        unknowns.append(f"{rel}: not read as an app manifest; it can name an Electron app")
        return None
    return _folder_files(q, posixpath.dirname(rel), files) if _uses_electron(rel, doc) else None


def _is_package(path: str) -> bool:
    return posixpath.basename(path) == PACKAGE and not _dependency(path)


def _apps(q: Path, files: list[dict], unknowns: list[str]) -> list[AppFiles]:
    archives = [_archive_app(q, f, unknowns) for f in files if f["path"].endswith(".asar")]
    folders = [_folder_app(q, f, files, unknowns) for f in files if _is_package(f["path"])]
    return archives + [app for app in folders if app is not None]


def _search(q: Path, record: dict) -> tuple[list[dict], bool]:
    with _open_file(q, record["path"]) as fh:
        digest, wires, more = fuse_wires(fh, record["path"], record["bytes"])
    if digest != record["sha256"]:
        raise _changed(record["path"])
    return wires, more


def _search_all(q: Path, records: list[dict], unknowns: list[str]) -> list[dict]:
    wires: list[dict] = []
    for record in records:
        found, more = _search(q, record)
        wires += found
        unknowns += [f"{record['path']}: more than {MAX_WIRES} fuse wires; the rest are not listed"] if more else []
    return wires


def _fuses(q: Path, files: list[dict], unknowns: list[str]) -> dict:
    wires = _search_all(q, [f for f in files if _readable(f, MAX_BINARY_BYTES)], unknowns)
    unread = sorted(f["path"] for f in files if not _readable(f, MAX_BINARY_BYTES))
    if unread:
        unknowns.append(f"{len(unread)} files were not searched for the fuse wire: see fuses.unread")
    return {"wires": wires, "unread": unread}


def analyze(quarantine: Path, files: list[dict]) -> dict:
    unknowns: list[str] = []
    apps = [_describe(app, unknowns) for app in _apps(quarantine, files, unknowns)]
    return {"apps": apps, "fuses": _fuses(quarantine, files, unknowns), "unknowns": unknowns}


def found(doc: dict) -> bool:
    return bool(doc["apps"]) or any(w["status"] == "read" for w in doc["fuses"]["wires"])


def summary(doc: dict) -> dict:
    channels = [c for app in doc["apps"] for c in app["ipc"]["channels"]]
    return {"apps": len(doc["apps"]), "channels": len(channels), "paired": sum(c["paired"] for c in channels),
            "wires": sum(w["status"] == "read" for w in doc["fuses"]["wires"]), "unknowns": len(doc["unknowns"])}
