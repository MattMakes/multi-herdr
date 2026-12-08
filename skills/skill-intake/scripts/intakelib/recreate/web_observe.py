from __future__ import annotations

import base64
import binascii
import hashlib
import itertools
import json
import os
import posixpath
import re
import secrets
import stat
import time
import urllib.parse
import zlib
from dataclasses import dataclass, field
from pathlib import Path

from .. import schema, task
from ..task import TaskError
from . import cdp, redact, runner, sourcemap, state

BODY_LIMIT = 64 << 10
FRAME_LIMIT = 4 << 10
TEXT_LIMIT = 2000
NODE_TEXT = 200
DOM_NODES = 5000
MAX_RECORDS = 500
SCRIPT_LIMIT = 32 << 20
INPUT_LIMIT = 256 << 20
SCENARIO_LIMIT = 1 << 20
BUNDLE_FILES = 5000
MAP_BUDGET = 64 << 20
READ_CHUNK = 1 << 20
READ_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
MAX_SHOT_HEIGHT = 16384
DEFAULT_VIEWPORT = (1024, 768)
POLL_SECONDS = 0.1
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
IHDR_HEAD = b"\x00\x00\x00\x0dIHDR"
EMPTY_SHOT = {"path": None, "sha256": None, "width": None, "height": None, "error": None}
SCRIPT_SUFFIXES = (".js", ".mjs", ".cjs")
CALLER_CODES = frozenset({"usage", "scenario_invalid", "input_invalid", "input_too_large", "origin_refused"})
ACTIONS = frozenset({"navigate", "click", "input", "wait"})
ROUTE_REASON = "discovered in the observed pages; no navigation reached it"
ENTRY_REASON = "offline bundle import; no scenario ran this entry point"
KEPT_ATTRS = ("id", "class", "role", "name", "type", "href", "src", "action", "aria-label", "placeholder")
SOURCE_MAP_COMMENT = re.compile(r"[#@][ \t]*sourceMappingURL=([^\s'\"]+)")
HREF = re.compile(r"""\bhref[ \t]*=[ \t]*["']([^"'<>\s]{1,2048})["']""", re.I)
NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,99}$")
WS_SCHEMES = {"ws": "http", "wss": "https"}
LOCATION_JS = "location.href"
STORAGE_JS = "({local:Object.entries(localStorage),session:Object.entries(sessionStorage)})"
CLICK_JS = "(function(s){var e=document.querySelector(s);if(!e)return false;e.click();return true})(%s)"
INPUT_JS = ("(function(s,v){var e=document.querySelector(s);if(!e)return false;e.focus();e.value=v;"
            "e.dispatchEvent(new Event('input',{bubbles:true}));e.dispatchEvent(new Event('change',{bubbles:true}));"
            "return true})(%s,%s)")
EXISTS_JS = "document.querySelector(%s)!==null"
TEXT_JS = "(function(s){var e=document.querySelector(s);return e?e.textContent:null})(%s)"
ITEM_JS = "(function(a,k){return (a==='local'?localStorage:sessionStorage).getItem(k)})(%s,%s)"
SEED_JS = ("(function(seed,origins){if(origins.indexOf(location.origin)<0)return;"
           "[['local',localStorage],['session',sessionStorage]].forEach(function(p){"
           "Object.entries(seed[p[0]]||{}).forEach(function(kv){if(p[1].getItem(kv[0])===null)p[1].setItem(kv[0],kv[1]);});"
           "});})(%s,%s)")
STEP_FIELDS = {
    "navigate": {"url": str},
    "click": {"selector": str},
    "input": {"selector": str, "value": str},
    "wait": {"selector": str, "ms": int, "timeout_ms": int},
    "assert": {"selector": str, "text": str, "request": str, "status": int, "storage": dict},
}
COMMON_FIELDS = {"action": str, "screenshot": bool}
REQUIRED = {"navigate": ("url",), "click": ("selector",), "input": ("selector", "value")}
ONE_OF = {"wait": ("selector", "ms"), "assert": ("selector", "request", "storage")}
MODE_FIELDS = {
    ("wait", "selector"): {"timeout_ms"}, ("wait", "ms"): set(),
    ("assert", "selector"): {"text"}, ("assert", "request"): {"status"}, ("assert", "storage"): set(),
}
MAY_BE_EMPTY = frozenset({"value", "equals"})
BOUNDS = {"ms": (0, 10000), "timeout_ms": (1, 30000), "status": (100, 599)}
MAX_STEPS = 200
MAX_STRING = 2048
MAX_SEED = 1000
DEFAULT_WAIT_MS = 5000


class WebError(TaskError):
    def __init__(self, code: str, message: str):
        super().__init__(f"{code}: {message}")
        self.code = code

    @property
    def caller_mistake(self) -> bool:
        return self.code in CALLER_CODES


@dataclass(frozen=True)
class Output:
    c: Path
    task_id: str
    declared: list[str]


@dataclass(frozen=True)
class LoadedScript:
    url: str
    raw: bytes
    cdp_hash: object = None
    ref: str | None = None


class StepFailure(Exception):
    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code


def new_capture_id() -> str:
    return "w-" + secrets.token_hex(8)


def clean_url(url: str) -> str:
    return cdp.strip_userinfo(url)


def route(url: object) -> str | None:
    if not isinstance(url, str):
        return None
    parts = urllib.parse.urlsplit(clean_url(url))
    if parts.scheme not in ("http", "https") or not parts.netloc:
        return None
    return f"{parts.scheme}://{parts.netloc}{parts.path or '/'}"


def _header_items(headers) -> list[tuple]:
    if isinstance(headers, dict):
        return list(headers.items())
    rows = headers if isinstance(headers, list) else []
    return [(h.get("name"), h.get("value")) for h in rows if isinstance(h, dict)]


def _pair_key(row: dict) -> tuple[str, str]:
    return row["name"].lower(), row["value"]


def pairs(headers) -> list[dict]:
    rows = [{"name": str(k), "value": str(v)} for k, v in _header_items(headers) if k is not None and v is not None]
    return sorted(rows, key=_pair_key)


def _text(cut: bytes, truncated: bool) -> str | None:
    try:
        return cut.decode("utf-8")
    except UnicodeDecodeError as e:
        if truncated and e.start >= len(cut) - 3:
            return cut[:e.start].decode("utf-8")
        return None


def body(raw: bytes | None, limit: int = BODY_LIMIT) -> dict | None:
    if raw is None:
        return None
    truncated = len(raw) > limit
    text = _text(raw[:limit], truncated)
    return {"text": text, "bytes": len(raw), "truncated": truncated, "binary": text is None}


def _ihdr_ok(data: bytes) -> bool:
    head = data[:8] == PNG_SIGNATURE and data[8:16] == IHDR_HEAD and len(data) >= 33
    return head and zlib.crc32(data[12:29]) == int.from_bytes(data[29:33], "big")


def _check_size(width: int, height: int) -> None:
    if not width or not height:
        raise WebError("screenshot_invalid", "the PNG has a zero width or height")
    if height > MAX_SHOT_HEIGHT:
        raise WebError("screenshot_too_tall", f"the PNG is {height} px tall; the cap is {MAX_SHOT_HEIGHT} px")


def png_size(data: bytes) -> tuple[int, int]:
    if not _ihdr_ok(data):
        raise WebError("screenshot_invalid", "the screenshot is not a PNG with a valid IHDR chunk")
    width, height = int.from_bytes(data[16:20], "big"), int.from_bytes(data[20:24], "big")
    _check_size(width, height)
    return width, height


def _data_url(ref: str) -> bytes:
    meta, _, payload = ref[5:].partition(",")
    if meta.endswith(";base64"):
        return base64.b64decode(payload, validate=True)
    return urllib.parse.unquote_to_bytes(payload)


def map_reference(text: str) -> str | None:
    found = SOURCE_MAP_COMMENT.findall(text[-4096:])
    return found[-1] if found else None


def _no_map() -> dict:
    return {"status": "none", "url": None, "error": None, "summary": None}


def _map_bytes(ref: str, script_url: str, fetch) -> tuple[str, bytes | None]:
    if ref.startswith("data:"):
        try:
            return "inline", _data_url(ref)
        except (binascii.Error, ValueError):
            return "inline", b""
    resolved = urllib.parse.urljoin(script_url, ref)
    return resolved, fetch(resolved)


def _decoded(shown: str, data: bytes, text: str) -> dict:
    try:
        decoded = sourcemap.parse(data)
    except sourcemap.SourceMapError as e:
        return {**_no_map(), "status": "error", "url": shown, "error": e.code}
    return {**_no_map(), "status": "decoded", "url": shown, "summary": sourcemap.summary(decoded, text)}


def map_record(ref: str | None, script_url: str, text: str, fetch) -> dict:
    if not ref:
        return _no_map()
    shown, data = _map_bytes(ref, script_url, fetch)
    if data is None:
        return {**_no_map(), "status": "unavailable", "url": shown}
    return _decoded(shown, data, text)


class Recorder:
    def __init__(self, source: str, origins: list[str], allow, capture_id: str):
        self.allow = allow
        self.capture_id = capture_id
        self.step: int | None = None
        self._seq = itertools.count(1)
        self.discovered: set[str] = set()
        self.reached: set[str] = set()
        self.entries: list[str] = []
        self.data = {"source": source, "origins": sorted(origins), "navigations": [], "dom": [], "console": [],
                     "storage": {"seeded": None, "snapshots": []}, "http": [], "websocket": [], "screenshots": [],
                     "scripts": [], "excluded": 0, "dropped": 0, "omitted": {}, "lost": 0}

    def allows(self, url: object) -> bool:
        return self.allow is None or self.allow(url)

    def omit(self, reason: str) -> None:
        omitted = self.data["omitted"]
        omitted[reason] = omitted.get(reason, 0) + 1
        self.data["dropped"] += 1

    def add(self, key: str, record: dict) -> dict:
        record = {"seq": next(self._seq), "step": self.step, **record}
        self.data[key].append(record)
        return record

    def snapshot(self, record: dict) -> dict:
        record = {"seq": next(self._seq), "step": self.step, **record}
        self.data["storage"]["snapshots"].append(record)
        return record

    def exclude(self) -> None:
        self.data["excluded"] += 1

    def navigated(self, kind: str, url: str | None) -> dict:
        found = route(url)
        if found:
            self.reached.add(found)
        return self.add("navigations", {"kind": kind, "url": clean_url(url) if url else None})

    def discover(self, base: str, href: str) -> None:
        found = route(urllib.parse.urljoin(base, href))
        if found and self.allows(found):
            self.discovered.add(found)

    def coverage(self) -> dict:
        routes = sorted(self.discovered - self.reached)
        unknowns = [{"kind": "route", "value": r, "reason": ROUTE_REASON} for r in routes]
        unknowns += [{"kind": "entry", "value": e, "reason": ENTRY_REASON} for e in sorted(self.entries)]
        return {"routes": {"discovered": sorted(self.discovered | self.reached), "reached": sorted(self.reached)},
                "coverage_unknowns": unknowns}


class Scripts:
    def __init__(self, c: Path, capture_id: str):
        self.c = c
        self.folder = f"runs/{capture_id}/scripts"
        self.written: dict[str, bool] = {}

    def _store(self, raw: bytes, digest: str) -> bool:
        rel = f"{self.folder}/{digest}.js"
        if digest not in self.written:
            (self.c / self.folder).mkdir(parents=True, exist_ok=True)
            runner.write_under(self.c, rel, raw)
            again = hashlib.sha256(runner.read_under(self.c, rel, len(raw) + 1)).hexdigest()
            self.written[digest] = again == digest
        return self.written[digest]

    def _provenance(self, raw: bytes, cdp_hash: object) -> dict:
        digest = hashlib.sha256(raw).hexdigest()
        return {"path": f"{self.folder}/{digest}.js", "sha256": digest, "bytes": len(raw),
                "verified": self._store(raw, digest), "body_redacted": False,
                "cdp_hash": cdp_hash if isinstance(cdp_hash, str) else None}

    def add(self, recorder: Recorder, script: LoadedScript, fetch) -> dict:
        if len(script.raw) > SCRIPT_LIMIT or len(recorder.data["scripts"]) >= MAX_RECORDS:
            recorder.omit("script_too_large" if len(script.raw) > SCRIPT_LIMIT else "script_limit")
            return {}
        url = clean_url(script.url)
        found = _analysis(url, script.raw.decode("utf-8", "replace"), script.ref, fetch)
        return recorder.add("scripts", {"url": url, **self._provenance(script.raw, script.cdp_hash), **found})


def _analysis(url: str, text: str, ref: str | None, fetch) -> dict:
    return {"source_map": map_record(ref or map_reference(text), url, text, fetch),
            "modules": sourcemap.module_table(text)}


def write_capture(out: Output, recorder: Recorder) -> dict:
    data = {"capture_id": recorder.capture_id, "task_id": out.task_id, "created": task.now(), **recorder.data,
            **recorder.coverage()}
    capture = redacted(data, out.declared)
    (out.c / "runs" / recorder.capture_id).mkdir(parents=True, exist_ok=True)
    write_artifact(out.c, f"runs/{recorder.capture_id}/capture.json", capture, "web-capture")
    return capture


def redacted(data: dict, declared: list[str]) -> dict:
    result = redact.Redactor(declared).json(data)
    if result.suppressed:
        raise WebError("redaction_suppressed", "redaction would reconstruct a declared secret; nothing was written")
    kinds = dict(sorted(result.kinds.items()))
    return {**result.data, "redaction": {"redacted": True, "count": sum(kinds.values()), "kinds": kinds}}


def write_artifact(c: Path, rel: str, data: dict, kind: str) -> None:
    errors = schema.validate(data, state.load_schema(kind))
    if errors:
        raise state.SchemaFailure(f"{rel} fails {kind}.schema.json: {'; '.join(errors[:5])}")
    runner.write_under(c, rel, redact.serialize(data))


def _read_regular(fd: int, limit: int) -> bytes:
    with os.fdopen(fd, "rb") as f:
        if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
            raise WebError("input_invalid", "the input is not a regular file")
        return _read_chunks(f, limit)


def _read_chunks(f, limit: int) -> bytes:
    chunks: list[bytes] = []
    left = limit
    while left > 0:
        chunk = f.read(min(left, READ_CHUNK))
        if not chunk:
            break
        chunks.append(chunk)
        left -= len(chunk)
    return b"".join(chunks)


def read_input(path: str, limit: int) -> bytes:
    try:
        data = _read_regular(os.open(path, os.O_RDONLY | os.O_NONBLOCK), limit + 1)
    except OSError as e:
        raise WebError("input_invalid", f"cannot read {path}: {e.strerror}") from None
    except WebError:
        raise WebError("input_invalid", f"{path} is not a regular file") from None
    if len(data) > limit:
        raise WebError("input_too_large", f"{path} is larger than {limit} bytes")
    return data


def read_json_input(path: str, limit: int, code: str):
    try:
        return json.loads(read_input(path, limit))
    except (ValueError, UnicodeDecodeError) as e:
        raise WebError(code, f"{path} is not JSON: {e}") from None
    except RecursionError:
        raise WebError(code, f"{path} nests too deep") from None


def _base64_or_none(text: str) -> bytes | None:
    try:
        return base64.b64decode(text, validate=True)
    except (binascii.Error, ValueError):
        return None


def _har_body(content: dict) -> bytes | None:
    text = content.get("text")
    if not isinstance(text, str):
        return None
    if content.get("encoding") == "base64":
        return _base64_or_none(text)
    return text.encode("utf-8", "surrogatepass")


def _har_entries(doc) -> list:
    log = doc.get("log") if isinstance(doc, dict) else None
    entries = log.get("entries") if isinstance(log, dict) else None
    if not isinstance(entries, list):
        raise WebError("input_invalid", "the HAR file has no log.entries list")
    return [e for e in entries if isinstance(e, dict)]


@dataclass
class HarEntry:
    url: str
    method: str
    status: int | None
    mime: str
    request_headers: list
    response_headers: list
    request_body: bytes | None
    response_body: bytes | None
    redirect: str | None
    frames: list = field(default_factory=list)


def _status(value) -> int | None:
    return value if isinstance(value, int) and not isinstance(value, bool) and value > 0 else None


def _dict_at(value: dict, key: str) -> dict:
    found = value.get(key)
    return found if isinstance(found, dict) else {}


def _list_at(value: dict, key: str) -> list:
    found = value.get(key)
    return found if isinstance(found, list) else []


def _har_request(request: dict) -> dict:
    return {"url": request["url"], "method": str(request.get("method", "GET"))[:16],
            "request_headers": pairs(request.get("headers")), "request_body": _har_body(_dict_at(request, "postData"))}


def _har_response(response: dict) -> dict:
    content = _dict_at(response, "content")
    return {"status": _status(response.get("status")), "mime": str(content.get("mimeType") or ""),
            "response_headers": pairs(response.get("headers")), "response_body": _har_body(content),
            "redirect": _string_or_none(response.get("redirectURL"))}


def _string_or_none(value) -> str | None:
    return value if isinstance(value, str) and value else None


def _har_entry(entry: dict) -> HarEntry | None:
    request = _dict_at(entry, "request")
    if not isinstance(request.get("url"), str) or not isinstance(entry.get("response"), dict):
        return None
    response = _har_response(entry["response"])
    return HarEntry(**_har_request(request), **response, frames=_list_at(entry, "_webSocketMessages"))


def _transaction(e: HarEntry) -> dict:
    return {"method": e.method, "url": clean_url(e.url), "status": e.status, "mime": e.mime or None,
            "redirects": [], "request_headers": e.request_headers, "response_headers": e.response_headers,
            "request_body": body(e.request_body), "response_body": body(e.response_body), "redacted": True}


def _is_script(e: HarEntry) -> bool:
    path = urllib.parse.urlsplit(e.url).path
    return "javascript" in e.mime or path.endswith(SCRIPT_SUFFIXES)


def _is_map(e: HarEntry) -> bool:
    return urllib.parse.urlsplit(e.url).path.endswith(".map") or "json" in e.mime


def _redirect_target(e: HarEntry) -> str | None:
    if e.redirect and e.status and 300 <= e.status < 400:
        return clean_url(urllib.parse.urljoin(e.url, e.redirect))
    return None


class HarImport:
    def __init__(self, recorder: Recorder):
        self.recorder = recorder
        self.pending: dict[str, dict] = {}
        self.maps: dict[str, bytes] = {}
        self.scripts: list[HarEntry] = []

    def _record(self, e: HarEntry) -> None:
        tx = _transaction(e)
        prior = self.pending.pop(tx["url"], None)
        if prior is not None:
            tx["redirects"] = prior["redirects"] + [{"url": prior["url"], "status": prior["status"]}]
        target = _redirect_target(e)
        if target:
            self.pending[target] = tx
        else:
            self.recorder.add("http", tx)

    def _frames(self, e: HarEntry) -> None:
        for message in e.frames:
            if isinstance(message, dict):
                direction = "sent" if message.get("type") == "send" else "received"
                data = message.get("data")
                frame(self.recorder, e.url, direction, message.get("opcode", 1), data if isinstance(data, str) else "")

    def _document(self, e: HarEntry) -> None:
        if not (e.mime.startswith("text/html") and e.status and 200 <= e.status < 300):
            return
        self.recorder.navigated("document", e.url)
        text = (e.response_body or b"").decode("utf-8", "replace")
        for href in HREF.findall(text):
            self.recorder.discover(e.url, href)

    def _keep_body(self, e: HarEntry) -> None:
        if e.response_body is not None and _is_map(e):
            self.maps[e.url] = e.response_body
        if e.response_body is not None and _is_script(e):
            self.scripts.append(e)

    def entry(self, e: HarEntry | None) -> None:
        if e is None or not self.recorder.allows(_ws_as_http(e.url)):
            self.recorder.exclude()
            return
        self._record(e)
        self._frames(e)
        self._document(e)
        self._keep_body(e)

    def close(self, store: Scripts) -> None:
        for tx in self.pending.values():
            self.recorder.add("http", tx)
        for e in self.scripts:
            store.add(self.recorder, LoadedScript(e.url, e.response_body), self.maps.get)


def _opcode(value: object) -> int:
    return value if isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= 15 else 1


def _frame_payload(opcode: int, data: str) -> dict:
    text = data[:FRAME_LIMIT] if opcode == 1 else None
    return {"opcode": opcode, "data": text, "bytes": len(data.encode("utf-8", "surrogatepass")),
            "truncated": len(data) > FRAME_LIMIT}


def frame(recorder: Recorder, url: str, direction: str, opcode: object, data: str) -> None:
    payload = _frame_payload(_opcode(opcode), data)
    recorder.add("websocket", {"url": clean_url(url), "direction": direction, **payload, "redacted": True})


def import_har(out: Output, path: str, allow: cdp.Allowlist, origins: list[str]) -> dict:
    entries = _har_entries(read_json_input(path, INPUT_LIMIT, "input_invalid"))
    recorder = Recorder("har", origins, allow.allows, new_capture_id())
    har = HarImport(recorder)
    for raw in entries:
        har.entry(_har_entry(raw))
    har.close(Scripts(out.c, recorder.capture_id))
    return write_capture(out, recorder)


def _regular(name: str, dir_fd: int) -> bool:
    try:
        return stat.S_ISREG(os.stat(name, dir_fd=dir_fd, follow_symlinks=False).st_mode)
    except OSError:
        return False


def _open_dir(name, dir_fd: int | None) -> int:
    return os.open(name, DIR_FLAGS, dir_fd=dir_fd)


def _root_fd(root: Path) -> int:
    try:
        return _open_dir(root, None)
    except OSError:
        raise WebError("input_invalid", f"{root} is not a folder") from None


class Bundle:
    def __init__(self, root: Path):
        self.root = root
        self.fd = _root_fd(root)
        try:
            self.files = self._list()
        except BaseException:
            self.close()
            raise

    def _list(self) -> list[str]:
        found: list[str] = []
        for folder, dirs, names, dir_fd in os.fwalk(".", dir_fd=self.fd, follow_symlinks=False):
            dirs.sort()
            found += [posixpath.normpath(f"{folder}/{n}") for n in sorted(names) if _regular(n, dir_fd)]
            if len(found) > BUNDLE_FILES:
                raise WebError("input_too_large", f"the bundle holds more than {BUNDLE_FILES} files")
        return sorted(found)

    def _open(self, rel: str) -> int:
        parts = rel.split("/")
        fd = self.fd
        try:
            for part in parts[:-1]:
                fd = _replace_fd(fd, _open_dir(part, fd), self.fd)
            return os.open(parts[-1], READ_FLAGS, dir_fd=fd)
        finally:
            if fd != self.fd:
                os.close(fd)

    def read(self, rel: str, limit: int) -> bytes | None:
        try:
            return _read_regular(self._open(rel), limit)
        except (OSError, WebError):
            return None

    def close(self) -> None:
        os.close(self.fd)


def _replace_fd(old: int, new: int, keep: int) -> int:
    if old != keep:
        os.close(old)
    return new


def _bundle_ref(rel: str, text: str, maps: set[str]) -> str | None:
    ref = map_reference(text)
    if ref is None and rel + ".map" in maps:
        return rel.rsplit("/", 1)[-1] + ".map"
    return ref


def _bundle_entries(record: dict, rel: str) -> list[str]:
    table = record.get("modules") or {}
    if table.get("modules"):
        return [f"{rel}#{entry}" for entry in table["entries"]]
    return [rel]


class BundleMaps:
    def __init__(self, bundle: Bundle, recorder: Recorder):
        self.bundle = bundle
        self.recorder = recorder
        self.maps = {rel for rel in bundle.files if rel.endswith(".map")}
        self.spent = 0

    def fetch(self, url: str) -> bytes | None:
        rel = posixpath.normpath(url)
        if rel not in self.maps:
            return None
        data = self.bundle.read(rel, sourcemap.MAX_MAP_BYTES + 1)
        self.spent += len(data or b"")
        if self.spent > MAP_BUDGET:
            self.recorder.omit("map_budget")
            return None
        return data

    def ref(self, rel: str, text: str) -> str | None:
        return _bundle_ref(rel, text, self.maps)


def _bundle_script(store: Scripts, recorder: Recorder, rel: str, maps: BundleMaps) -> None:
    raw = maps.bundle.read(rel, SCRIPT_LIMIT + 1)
    if raw is None:
        recorder.omit("file_unreadable")
        return
    record = store.add(recorder, LoadedScript(rel, raw, None, maps.ref(rel, raw.decode("utf-8", "replace"))), maps.fetch)
    recorder.entries += _bundle_entries(record, rel) if record else []


def _bundle_scripts(store: Scripts, recorder: Recorder, bundle: Bundle) -> None:
    maps = BundleMaps(bundle, recorder)
    for rel in bundle.files:
        if rel.endswith(SCRIPT_SUFFIXES):
            _bundle_script(store, recorder, rel, maps)


def import_bundle(out: Output, folder: str) -> dict:
    bundle = Bundle(Path(folder))
    recorder = Recorder("bundle", [], None, new_capture_id())
    try:
        _bundle_scripts(Scripts(out.c, recorder.capture_id), recorder, bundle)
    finally:
        bundle.close()
    return write_capture(out, recorder)


def _field_error(where: str, message: str) -> WebError:
    return WebError("scenario_invalid", f"{where}: {message}")


def _typed(value, kind: type) -> bool:
    return isinstance(value, kind) and not (kind is int and isinstance(value, bool))


def _check_length(where: str, key: str, value) -> None:
    low = 0 if key in MAY_BE_EMPTY else 1
    if isinstance(value, str) and not low <= len(value) <= MAX_STRING:
        raise _field_error(where, f"must hold {low} to {MAX_STRING} characters")


def _check_bound(where: str, key: str, value) -> None:
    low, high = BOUNDS.get(key, (value, value))
    if not low <= value <= high:
        raise _field_error(where, f"must be from {low} to {high}")


def _check_field(where: str, key: str, value, kind: type) -> None:
    if not _typed(value, kind):
        raise _field_error(f"{where}.{key}", f"must be a {kind.__name__}")
    _check_length(f"{where}.{key}", key, value)
    if key in BOUNDS:
        _check_bound(f"{where}.{key}", key, value)


def _check_storage(where: str, value: dict) -> None:
    if set(value) - {"area", "key", "equals"} or value.get("area") not in ("local", "session"):
        raise _field_error(f"{where}.storage", "needs area local or session, a key, and an optional equals")
    for key in ("key", "equals"):
        if key in value or key == "key":
            _check_field(f"{where}.storage", key, value.get(key), str)


def _check_fields(where: str, action: str, step: dict) -> None:
    allowed = {**COMMON_FIELDS, **STEP_FIELDS[action]}
    for key, value in step.items():
        if key not in allowed:
            raise _field_error(f"{where}.{key}", f"is not a field of a {action} step")
        _check_field(where, key, value, allowed[key])


def _check_step(index: int, step) -> dict:
    where = f"steps[{index}]"
    action = step.get("action") if isinstance(step, dict) else None
    if not isinstance(action, str) or action not in STEP_FIELDS:
        raise _field_error(f"{where}.action", f"must be one of {', '.join(sorted(STEP_FIELDS))}")
    _check_fields(where, action, step)
    _check_presence(where, action, step)
    if "storage" in step:
        _check_storage(where, step["storage"])
    return step


def _check_presence(where: str, action: str, step: dict) -> None:
    missing = [key for key in REQUIRED.get(action, ()) if key not in step]
    if missing:
        raise _field_error(f"{where}.{missing[0]}", "is required")
    choices = ONE_OF.get(action, ())
    if choices and sum(key in step for key in choices) != 1:
        raise _field_error(where, f"a {action} step needs exactly 1 of {', '.join(choices)}")
    if choices:
        _check_mode(where, action, step)


def _check_mode(where: str, action: str, step: dict) -> None:
    mode = next(key for key in ONE_OF[action] if key in step)
    extra = sorted(set(step) - MODE_FIELDS[(action, mode)] - {mode} - set(COMMON_FIELDS))
    if extra:
        raise _field_error(f"{where}.{extra[0]}", f"is not a field of a {action} step with {mode}")


def _check_area(where: str, value) -> dict:
    if not isinstance(value, dict) or len(value) > MAX_SEED:
        raise _field_error(where, f"must be an object of at most {MAX_SEED} string values")
    if not all(isinstance(k, str) and isinstance(v, str) for k, v in value.items()):
        raise _field_error(where, "keys and values must be strings")
    return value


def check_seed(value, where: str = "storage_seed") -> dict:
    if not isinstance(value, dict) or set(value) - {"local", "session"}:
        raise _field_error(where, "must be an object with local and session only")
    return {area: _check_area(f"{where}.{area}", value.get(area, {})) for area in ("local", "session")}


def _check_navigations(steps: list[dict], allow: cdp.Allowlist) -> None:
    for index, step in enumerate(steps):
        if step["action"] == "navigate" and not allow.allows(step["url"]):
            raise WebError("origin_refused", f"steps[{index}].url is not in the origin allowlist")


def _check_shape(doc) -> None:
    if not isinstance(doc, dict) or set(doc) - {"name", "storage_seed", "steps"}:
        raise _field_error("scenario", "must be an object with name, steps and an optional storage_seed")
    if not isinstance(doc.get("name"), str) or not NAME.match(doc["name"]):
        raise _field_error("name", "must be 1 to 100 letters, digits, '.', '_' or '-'")


def _check_steps(steps) -> list[dict]:
    if not isinstance(steps, list) or not 0 < len(steps) <= MAX_STEPS:
        raise _field_error("steps", f"must be a list of 1 to {MAX_STEPS} steps")
    return [_check_step(i, step) for i, step in enumerate(steps)]


def check_scenario(doc, allow: cdp.Allowlist) -> tuple[str, list[dict], dict | None]:
    _check_shape(doc)
    checked = _check_steps(doc.get("steps"))
    _check_navigations(checked, allow)
    seed = check_seed(doc["storage_seed"]) if "storage_seed" in doc else None
    return doc["name"], checked, seed


def _remote_text(arg) -> str:
    if not isinstance(arg, dict):
        return ""
    if "value" in arg:
        value = arg["value"]
        return value if isinstance(value, str) else json.dumps(value)
    return str(arg.get("description") or arg.get("type") or "")


def _ws_as_http(url: object) -> str | None:
    if not isinstance(url, str):
        return None
    scheme, sep, rest = url.partition("://")
    return WS_SCHEMES.get(scheme.lower(), scheme) + sep + rest


def _children(node: dict, depth: int) -> list[tuple[dict, int]]:
    return [(child, depth + 1) for child in reversed(_list_at(node, "children")) if isinstance(child, dict)]


def _nodes(root: dict) -> tuple[list[dict], bool]:
    out: list[dict] = []
    stack = [(root, 0)]
    while stack and len(out) < DOM_NODES:
        node, depth = stack.pop()
        row = _node_row(node, depth)
        if row:
            out.append(row)
        stack.extend(_children(node, depth))
    return out, bool(stack)


def _element_row(node: dict, depth: int) -> dict:
    flat = _list_at(node, "attributes")
    attrs = {str(k): str(v) for k, v in zip(flat[::2], flat[1::2]) if k in KEPT_ATTRS}
    name = str(node.get("localName") or node.get("nodeName") or "").lower()
    return {"depth": depth, "name": name, "attrs": attrs, "text": None}


def _text_row(node: dict, depth: int) -> dict | None:
    text = str(node.get("nodeValue") or "").strip()
    return {"depth": depth, "name": "#text", "attrs": {}, "text": text[:NODE_TEXT]} if text else None


NODE_ROWS = {1: _element_row, 3: _text_row}


def _node_row(node: dict, depth: int) -> dict | None:
    row = NODE_ROWS.get(node.get("nodeType"))
    return row(node, depth) if row else None


def _new_transaction(request: dict) -> dict:
    post = request.get("postData")
    return {"method": str(request.get("method", ""))[:16], "url": clean_url(request["url"]), "status": None,
            "mime": None, "redirects": [], "request_headers": pairs(request.get("headers")), "response_headers": [],
            "request_body": body(post.encode("utf-8", "surrogatepass")) if isinstance(post, str) else None,
            "response_body": None, "redacted": True}


class Observer:
    HANDLERS = {
        "Network.requestWillBeSent": "_request", "Network.responseReceived": "_response",
        "Network.loadingFinished": "_finished", "Network.webSocketCreated": "_socket",
        "Network.webSocketFrameSent": "_sent", "Network.webSocketFrameReceived": "_received",
        "Runtime.consoleAPICalled": "_console", "Runtime.exceptionThrown": "_exception",
        "Page.frameNavigated": "_navigated", "Page.loadEventFired": "_load", "Debugger.scriptParsed": "_script",
    }

    def __init__(self, recorder: Recorder):
        self.recorder = recorder
        self.tx: dict[str, dict] = {}
        self.finished: list[str] = []
        self.sockets: dict[str, str] = {}
        self.parsed: list[dict] = []

    def event(self, event: dict) -> None:
        name = self.HANDLERS.get(event.get("method"))
        params = event.get("params")
        if name and isinstance(params, dict):
            getattr(self, name)(params)

    def _redirect(self, record: dict, params: dict, request: dict) -> None:
        hop = params["redirectResponse"]
        record["redirects"].append({"url": record["url"], "status": _status(hop.get("status"))})
        record.update(url=clean_url(request["url"]), method=str(request.get("method", ""))[:16],
                      request_headers=pairs(request.get("headers")))

    def _request(self, params: dict) -> None:
        request = _dict_at(params, "request")
        rid = params.get("requestId")
        if not self.recorder.allows(request.get("url")):
            self.recorder.exclude()
        elif rid in self.tx and isinstance(params.get("redirectResponse"), dict):
            self._redirect(self.tx[rid], params, request)
        else:
            self.tx[rid] = self.recorder.add("http", _new_transaction(request))

    def _response(self, params: dict) -> None:
        record = self.tx.get(params.get("requestId"))
        response = params.get("response")
        if record is not None and isinstance(response, dict):
            record.update(status=_status(response.get("status")), mime=response.get("mimeType") or None,
                          response_headers=pairs(response.get("headers")))

    def _finished(self, params: dict) -> None:
        if params.get("requestId") in self.tx:
            self.finished.append(params["requestId"])

    def _socket(self, params: dict) -> None:
        url = params.get("url")
        if self.recorder.allows(_ws_as_http(url)):
            self.sockets[params.get("requestId")] = url
        else:
            self.recorder.exclude()

    def _frame(self, params: dict, direction: str) -> None:
        url = self.sockets.get(params.get("requestId"))
        payload = params.get("response") if isinstance(params.get("response"), dict) else {}
        data = payload.get("payloadData")
        if url is not None:
            frame(self.recorder, url, direction, payload.get("opcode", 1), data if isinstance(data, str) else "")

    def _sent(self, params: dict) -> None:
        self._frame(params, "sent")

    def _received(self, params: dict) -> None:
        self._frame(params, "received")

    def _console(self, params: dict) -> None:
        args = params.get("args") if isinstance(params.get("args"), list) else []
        text = " ".join(_remote_text(arg) for arg in args)
        self.recorder.add("console", {"level": str(params.get("type", "log"))[:32], "source": "console",
                                      "text": text[:TEXT_LIMIT]})

    def _exception(self, params: dict) -> None:
        details = params.get("exceptionDetails") if isinstance(params.get("exceptionDetails"), dict) else {}
        thrown = details.get("exception") if isinstance(details.get("exception"), dict) else {}
        text = str(thrown.get("description") or details.get("text") or "")
        self.recorder.add("console", {"level": "error", "source": "exception", "text": text[:TEXT_LIMIT]})

    def _navigated(self, params: dict) -> None:
        frame_info = params.get("frame") if isinstance(params.get("frame"), dict) else {}
        if frame_info.get("parentId"):
            return
        url = frame_info.get("url")
        if self.recorder.allows(url):
            self.recorder.navigated("navigated", url)
        else:
            self.recorder.exclude()

    def _load(self, params: dict) -> None:
        self.recorder.navigated("load", None)

    def _script(self, params: dict) -> None:
        url = params.get("url")
        if not url:
            return
        if self.recorder.allows(url) and len(self.parsed) < MAX_RECORDS:
            self.parsed.append(params)
        else:
            self.recorder.exclude()


class ObservedTab(cdp.Tab):
    def __init__(self, conn: cdp.Connection, allowlist: cdp.Allowlist, timeout: float, observer: Observer):
        super().__init__(conn, allowlist, timeout)
        self.observer = observer

    def _observe(self, event: dict) -> None:
        super()._observe(event)
        self.observer.event(event)

    def pump(self) -> int:
        return self.recording()["dropped"]


def open_observed(ws_url: str, allowlist: cdp.Allowlist, timeout: float, observer: Observer) -> ObservedTab:
    tab = ObservedTab(cdp.connect(ws_url, timeout), allowlist, timeout, observer)
    try:
        tab._open()
        for domain in ("Runtime.enable", "Debugger.enable"):
            tab.send(domain)
    except BaseException:
        tab.close()
        raise
    return tab


def origin_of(origin: str) -> str:
    parts = urllib.parse.urlsplit(origin)
    host = parts.hostname or ""
    default = {"http": 80, "https": 443}.get(parts.scheme)
    port = "" if parts.port in (None, default) else f":{parts.port}"
    return f"{parts.scheme}://{host}{port}"


@dataclass
class LivePlan:
    out: Output
    ws_url: str
    allow: cdp.Allowlist
    origins: list[str]
    steps: list[dict]
    seed: dict | None
    timeout: float


def _storage_pairs(entries) -> list[dict]:
    rows = entries if isinstance(entries, list) else []
    return [{"name": str(e[0]), "value": str(e[1])} for e in rows if isinstance(e, list) and len(e) == 2]


class Session:
    def __init__(self, tab: ObservedTab, recorder: Recorder, observer: Observer, plan: LivePlan):
        self.tab = tab
        self.recorder = recorder
        self.observer = observer
        self.plan = plan
        self.shots = 0

    def seed(self, seed: dict) -> None:
        self.recorder.data["storage"]["seeded"] = {area: _storage_pairs(list(map(list, seed[area].items())))
                                                   for area in ("local", "session")}
        origins = [origin_of(o) for o in self.plan.origins]
        self.tab.send("Page.addScriptToEvaluateOnNewDocument",
                      {"source": SEED_JS % (json.dumps(seed), json.dumps(origins))})

    def _navigate(self, step: dict) -> None:
        self.tab.navigate(step["url"])

    def _click(self, step: dict) -> None:
        if self.tab.evaluate(CLICK_JS % json.dumps(step["selector"])) is not True:
            raise StepFailure("element_missing", f"no element matches {step['selector']}")

    def _input(self, step: dict) -> None:
        if self.tab.evaluate(INPUT_JS % (json.dumps(step["selector"]), json.dumps(step["value"]))) is not True:
            raise StepFailure("element_missing", f"no element matches {step['selector']}")

    def _wait(self, step: dict) -> None:
        if "ms" in step:
            time.sleep(step["ms"] / 1000)
            return
        deadline = time.monotonic() + step.get("timeout_ms", DEFAULT_WAIT_MS) / 1000
        while self.tab.evaluate(EXISTS_JS % json.dumps(step["selector"])) is not True:
            if time.monotonic() >= deadline:
                raise StepFailure("wait_timeout", f"{step['selector']} did not appear in time")
            time.sleep(POLL_SECONDS)

    def _assert_selector(self, step: dict) -> bool:
        text = self.tab.evaluate(TEXT_JS % json.dumps(step["selector"]))
        return isinstance(text, str) and step.get("text", "") in text

    def _assert_request(self, step: dict) -> bool:
        self.recorder.data["dropped"] = self.tab.pump()
        return any(step["request"] in tx["url"] and step.get("status", tx["status"]) == tx["status"]
                   for tx in self.recorder.data["http"])

    def _assert_storage(self, step: dict) -> bool:
        spec = step["storage"]
        value = self.tab.evaluate(ITEM_JS % (json.dumps(spec["area"]), json.dumps(spec["key"])))
        return value is not None and spec.get("equals", value) == value

    def _assert(self, step: dict) -> None:
        check = {"selector": self._assert_selector, "request": self._assert_request, "storage": self._assert_storage}
        kind = next(key for key in check if key in step)
        if not check[kind](step):
            raise StepFailure("assert_failed", f"the {kind} condition does not hold")

    def _location(self) -> str:
        url = self.tab.evaluate(LOCATION_JS)
        if not self.tab.allowlist.allows(url):
            raise StepFailure("origin_refused", "the page left the origin allowlist")
        return clean_url(url)

    def act(self, step: dict) -> None:
        actions = {"navigate": self._navigate, "click": self._click, "input": self._input, "wait": self._wait,
                   "assert": self._assert}
        actions[step["action"]](step)
        self._location()

    def dom(self) -> int:
        root = self.tab.send("DOM.getDocument", {"depth": -1, "pierce": False}).get("root")
        nodes, truncated = _nodes(root if isinstance(root, dict) else {})
        url = self._location()
        for node in nodes:
            if node["name"] == "a" and "href" in node["attrs"]:
                self.recorder.discover(url, node["attrs"]["href"])
        return self.recorder.add("dom", {"url": url, "nodes": nodes, "truncated": truncated})["seq"]

    def storage(self) -> int:
        found = self.tab.evaluate(STORAGE_JS)
        found = found if isinstance(found, dict) else {}
        cookies = self.tab.send("Network.getCookies").get("cookies")
        names = sorted({str(c.get("name")) for c in cookies if isinstance(c, dict)}) if isinstance(cookies, list) else []
        return self.recorder.snapshot({"local": _storage_pairs(found.get("local")),
                                       "session": _storage_pairs(found.get("session")), "cookie_names": names})["seq"]

    def _viewport(self) -> tuple[int, int]:
        view = self.tab.send("Page.getLayoutMetrics").get("cssLayoutViewport")
        view = view if isinstance(view, dict) else {}
        width = int(view.get("clientWidth") or DEFAULT_VIEWPORT[0])
        height = int(view.get("clientHeight") or DEFAULT_VIEWPORT[1])
        return width, min(height, MAX_SHOT_HEIGHT)

    def _shot_bytes(self) -> bytes:
        width, height = self._viewport()
        clip = {"x": 0, "y": 0, "width": width, "height": height, "scale": 1}
        data = self.tab.send("Page.captureScreenshot", {"format": "png", "clip": clip}).get("data")
        try:
            return base64.b64decode(data if isinstance(data, str) else "", validate=True)
        except (binascii.Error, ValueError):
            return b""

    def _store_shot(self, png: bytes) -> str:
        self.shots += 1
        rel = f"runs/{self.recorder.capture_id}/shots/{self.shots}.png"
        (self.plan.out.c / rel).parent.mkdir(parents=True, exist_ok=True)
        runner.write_under(self.plan.out.c, rel, png)
        return rel

    def screenshot(self) -> int:
        png = self._shot_bytes()
        try:
            width, height = png_size(png)
        except WebError as e:
            return self.recorder.add("screenshots", {**EMPTY_SHOT, "error": e.code})["seq"]
        shot = {"path": self._store_shot(png), "sha256": hashlib.sha256(png).hexdigest(), "width": width,
                "height": height}
        return self.recorder.add("screenshots", {**EMPTY_SHOT, **shot})["seq"]


def _since(records: list[dict], mark: int) -> list[int]:
    return [r["seq"] for r in records[mark:]]


def _marks(recorder: Recorder) -> dict[str, int]:
    return {key: len(recorder.data[key]) for key in ("http", "console", "navigations")}


def _empty_evidence() -> dict:
    return {"url": None, "http": [], "console": [], "navigations": [], "dom": None, "storage": None,
            "screenshot": None}


def _snapshots(session: Session, step: dict, evidence: dict) -> None:
    session.recorder.data["dropped"] = session.tab.pump()
    evidence["dom"] = session.dom()
    evidence["url"] = session.recorder.data["dom"][-1]["url"]
    evidence["storage"] = session.storage()
    if step.get("screenshot"):
        evidence["screenshot"] = session.screenshot()


def _evidence(session: Session, step: dict, marks: dict[str, int]) -> dict:
    evidence = _empty_evidence()
    try:
        _snapshots(session, step, evidence)
    except (cdp.CdpError, StepFailure):
        pass
    for key, mark in marks.items():
        evidence[key] = _since(session.recorder.data[key], mark)
    return evidence


def _target(step: dict) -> str | None:
    value = step.get("url") or step.get("selector") or step.get("request")
    return clean_url(value) if isinstance(value, str) else None


def _outcome(index: int, step: dict, status: str, error: dict | None, evidence: dict | None) -> dict:
    return {"index": index, "action": step["action"], "target": _target(step), "status": status, "error": error,
            "evidence": evidence}


def run_step(session: Session, index: int, step: dict) -> dict:
    session.recorder.step = index
    marks = _marks(session.recorder)
    error = None
    try:
        session.act(step)
    except (StepFailure, cdp.CdpError) as e:
        error = {"code": e.code, "message": str(e)[:TEXT_LIMIT]}
    evidence = _evidence(session, step, marks)
    return _outcome(index, step, "failed" if error else "passed", error, evidence)


def run_steps(session: Session, steps: list[dict]) -> list[dict]:
    results: list[dict] = []
    stopped = False
    for index, step in enumerate(steps):
        if stopped:
            results.append(_outcome(index, step, "cancelled", None, None))
            continue
        result = run_step(session, index, step)
        results.append(result)
        stopped = result["status"] == "failed" and step["action"] in ACTIONS
    return results


def _response_body(session: Session, rid: str) -> bytes | None:
    reply = session.tab.send("Network.getResponseBody", {"requestId": rid})
    text = reply.get("body")
    if not isinstance(text, str):
        return None
    if reply.get("base64Encoded"):
        return base64.b64decode(text)
    return text.encode("utf-8", "surrogatepass")


def _body_or_none(session: Session, rid: str) -> bytes | None:
    try:
        return _response_body(session, rid)
    except (cdp.CdpError, binascii.Error, ValueError):
        return None


def _collect_bodies(session: Session) -> dict[str, bytes]:
    raw: dict[str, bytes] = {}
    for rid in session.observer.finished[:MAX_RECORDS]:
        data = _body_or_none(session, rid)
        record = session.observer.tx[rid]
        record["response_body"] = body(data)
        if data is not None:
            raw[record["url"]] = data
    return raw


def _script_source(session: Session, params: dict) -> bytes | None:
    try:
        text = session.tab.send("Debugger.getScriptSource", {"scriptId": params.get("scriptId")}).get("scriptSource")
    except cdp.CdpError:
        return None
    return text.encode("utf-8", "surrogatepass") if isinstance(text, str) else None


def _collect_scripts(session: Session, store: Scripts, raw: dict[str, bytes]) -> None:
    for params in session.observer.parsed:
        source = _script_source(session, params)
        if source is not None:
            script = LoadedScript(params["url"], source, params.get("hash"), params.get("sourceMapURL"))
            store.add(session.recorder, script, raw.get)


def _final(session: Session, store: Scripts) -> None:
    try:
        session.recorder.step = None
        session.screenshot()
        _collect_scripts(session, store, _collect_bodies(session))
        session.recorder.data["dropped"] = session.tab.pump()
    except cdp.CdpError:
        pass


def _live_session(tab: ObservedTab, recorder: Recorder, observer: Observer, plan: LivePlan) -> list[dict]:
    session = Session(tab, recorder, observer, plan)
    if plan.seed:
        session.seed(plan.seed)
    results = run_steps(session, plan.steps)
    _final(session, Scripts(plan.out.c, recorder.capture_id))
    return results


@dataclass
class LiveResult:
    capture: dict
    steps: list[dict]
    disposed: bool


def observe_live(plan: LivePlan) -> LiveResult:
    recorder = Recorder("live", plan.origins, plan.allow.allows, new_capture_id())
    observer = Observer(recorder)
    tab = open_observed(plan.ws_url, plan.allow, plan.timeout, observer)
    with tab:
        steps = _live_session(tab, recorder, observer, plan)
    capture = write_capture(plan.out, recorder)
    return LiveResult(capture, steps, tab.disposed)


def scenario_record(plan: LivePlan, name: str, result: LiveResult) -> dict:
    capture = result.capture
    passed = all(step["status"] == "passed" for step in result.steps)
    data = {"scenario_id": capture["capture_id"], "task_id": plan.out.task_id, "name": name,
            "capture": f"runs/{capture['capture_id']}/capture.json", "created": task.now(),
            "status": "passed" if passed else "failed", "steps": result.steps,
            "teardown": {"disposed": result.disposed}, "coverage_unknowns": capture["coverage_unknowns"]}
    record = redacted(data, plan.out.declared)
    write_artifact(plan.out.c, f"runs/{capture['capture_id']}/scenario.json", record, "scenario")
    return record
