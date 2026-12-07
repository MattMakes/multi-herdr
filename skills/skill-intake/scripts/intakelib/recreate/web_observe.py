from __future__ import annotations

import base64
import binascii
import hashlib
import itertools
import json
import os
import re
import secrets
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
MAX_SHOT_HEIGHT = 16384
DEFAULT_VIEWPORT = (1024, 768)
POLL_SECONDS = 0.1
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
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


def pairs(headers) -> list[dict]:
    items = headers.items() if isinstance(headers, dict) else ((h.get("name"), h.get("value")) for h in headers or ()
                                                               if isinstance(h, dict))
    rows = [{"name": str(k), "value": str(v)} for k, v in items if k is not None and v is not None]
    return sorted(rows, key=lambda r: (r["name"].lower(), r["value"]))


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


def png_size(data: bytes) -> tuple[int, int]:
    ok = data[:8] == PNG_SIGNATURE and data[8:16] == b"\x00\x00\x00\x0dIHDR" and len(data) >= 33
    if not ok or zlib.crc32(data[12:29]) != int.from_bytes(data[29:33], "big"):
        raise WebError("screenshot_invalid", "the screenshot is not a PNG with a valid IHDR chunk")
    width, height = int.from_bytes(data[16:20], "big"), int.from_bytes(data[20:24], "big")
    if not width or not height:
        raise WebError("screenshot_invalid", "the PNG has a zero width or height")
    if height > MAX_SHOT_HEIGHT:
        raise WebError("screenshot_too_tall", f"the PNG is {height} px tall; the cap is {MAX_SHOT_HEIGHT} px")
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


def map_record(ref: str | None, script_url: str, text: str, fetch) -> dict:
    if not ref:
        return _no_map()
    shown, data = _map_bytes(ref, script_url, fetch)
    if data is None:
        return {**_no_map(), "status": "unavailable", "url": shown}
    try:
        decoded = sourcemap.parse(data)
    except sourcemap.SourceMapError as e:
        return {**_no_map(), "status": "error", "url": shown, "error": e.code}
    return {**_no_map(), "status": "decoded", "url": shown, "summary": sourcemap.summary(decoded, text)}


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
                     "scripts": [], "excluded": 0, "dropped": 0}

    def allows(self, url: object) -> bool:
        return self.allow is None or self.allow(url)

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
            again = hashlib.sha256(runner.read_under(self.c, rel, SCRIPT_LIMIT)).hexdigest()
            self.written[digest] = again == digest
        return self.written[digest]

    def add(self, recorder: Recorder, url: str, raw: bytes, cdp_hash: object, ref: str | None, fetch) -> dict:
        if len(raw) > SCRIPT_LIMIT or len(recorder.data["scripts"]) >= MAX_RECORDS:
            recorder.data["dropped"] += 1
            return {}
        digest = hashlib.sha256(raw).hexdigest()
        text = raw.decode("utf-8", "replace")
        url = clean_url(url)
        return recorder.add("scripts", {
            "url": url, "path": f"{self.folder}/{digest}.js", "sha256": digest, "bytes": len(raw),
            "verified": self._store(raw, digest), "body_redacted": False,
            "cdp_hash": cdp_hash if isinstance(cdp_hash, str) else None,
            "source_map": map_record(ref or map_reference(text), url, text, fetch),
            "modules": sourcemap.module_table(text)})


def finish(recorder: Recorder, task_id: str, capture_id: str, declared: list[str]) -> dict:
    data = {"capture_id": capture_id, "task_id": task_id, "created": task.now(), **recorder.data,
            **recorder.coverage()}
    return redacted(data, declared)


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


def read_input(path: str, limit: int) -> bytes:
    if not os.path.isfile(path):
        raise WebError("input_invalid", f"{path} is not a regular file")
    try:
        with open(path, "rb") as f:
            data = f.read(limit + 1)
    except OSError as e:
        raise WebError("input_invalid", f"cannot read {path}: {e.strerror}") from None
    if len(data) > limit:
        raise WebError("input_too_large", f"{path} is larger than {limit} bytes")
    return data


def read_head(path: Path, limit: int) -> bytes:
    try:
        with open(path, "rb") as f:
            return f.read(limit)
    except OSError as e:
        raise WebError("input_invalid", f"cannot read {path}: {e.strerror}") from None


def read_json_input(path: str, limit: int, code: str):
    try:
        return json.loads(read_input(path, limit))
    except (ValueError, UnicodeDecodeError) as e:
        raise WebError(code, f"{path} is not JSON: {e}") from None


def _har_body(content: dict) -> bytes | None:
    text = content.get("text")
    if not isinstance(text, str):
        return None
    if content.get("encoding") == "base64":
        try:
            return base64.b64decode(text, validate=True)
        except (binascii.Error, ValueError):
            return None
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


def _har_entry(entry: dict) -> HarEntry | None:
    request, response = entry.get("request"), entry.get("response")
    if not isinstance(request, dict) or not isinstance(response, dict) or not isinstance(request.get("url"), str):
        return None
    url = request["url"]
    content = response.get("content") if isinstance(response.get("content"), dict) else {}
    post = request.get("postData") if isinstance(request.get("postData"), dict) else {}
    frames = entry.get("_webSocketMessages")
    return HarEntry(url, str(request.get("method", "GET"))[:16], _status(response.get("status")),
                    str(content.get("mimeType") or ""), pairs(request.get("headers")), pairs(response.get("headers")),
                    _har_body(post), _har_body(content), response.get("redirectURL") or None,
                    frames if isinstance(frames, list) else [])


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

    def entry(self, e: HarEntry) -> None:
        if not self.recorder.allows(_ws_as_http(e.url)):
            self.recorder.exclude()
            return
        self._record(e)
        self._frames(e)
        self._document(e)
        if e.response_body is not None and _is_map(e):
            self.maps[e.url] = e.response_body
        if e.response_body is not None and _is_script(e):
            self.scripts.append(e)

    def close(self, store: Scripts) -> None:
        for tx in self.pending.values():
            self.recorder.add("http", tx)
        for e in self.scripts:
            store.add(self.recorder, e.url, e.response_body, None, None, self.maps.get)


def frame(recorder: Recorder, url: str, direction: str, opcode: object, data: str) -> None:
    raw = data.encode("utf-8", "surrogatepass")
    text = data if opcode == 1 else None
    recorder.add("websocket", {"url": clean_url(url), "direction": direction,
                               "opcode": opcode if isinstance(opcode, int) else 1,
                               "data": text[:FRAME_LIMIT] if text is not None else None,
                               "bytes": len(raw), "truncated": len(data) > FRAME_LIMIT, "redacted": True})


def import_har(c: Path, task_id: str, path: str, allow: cdp.Allowlist, origins: list[str],
               declared: list[str]) -> dict:
    entries = _har_entries(read_json_input(path, INPUT_LIMIT, "input_invalid"))
    capture_id = new_capture_id()
    recorder = Recorder("har", origins, allow.allows, capture_id)
    har = HarImport(recorder)
    for raw in entries:
        e = _har_entry(raw)
        if e is None:
            recorder.exclude()
        else:
            har.entry(e)
    har.close(Scripts(c, capture_id))
    capture = finish(recorder, task_id, capture_id, declared)
    write_artifact(c, f"runs/{capture_id}/capture.json", capture, "web-capture")
    return capture


def _bundle_files(root: Path) -> list[tuple[str, Path]]:
    if root.is_symlink() or not root.is_dir():
        raise WebError("input_invalid", f"{root} is not a folder")
    found = []
    for folder, dirs, files in os.walk(root, followlinks=False):
        dirs.sort()
        for name in sorted(files):
            path = Path(folder) / name
            if not path.is_symlink() and path.is_file():
                found.append((path.relative_to(root).as_posix(), path))
    if len(found) > BUNDLE_FILES:
        raise WebError("input_too_large", f"the bundle holds more than {BUNDLE_FILES} files")
    return found


def _bundle_ref(rel: str, text: str, maps: dict[str, bytes]) -> str | None:
    ref = map_reference(text)
    if ref is None and rel + ".map" in maps:
        return rel.rsplit("/", 1)[-1] + ".map"
    return ref


def _bundle_entries(record: dict, rel: str) -> list[str]:
    table = record.get("modules") or {}
    if table.get("modules"):
        return [f"{rel}#{entry}" for entry in table["entries"]]
    return [rel]


def import_bundle(c: Path, task_id: str, folder: str, declared: list[str]) -> dict:
    files = _bundle_files(Path(folder))
    maps = {rel: read_head(p, sourcemap.MAX_MAP_BYTES + 1) for rel, p in files if rel.endswith(".map")}
    capture_id = new_capture_id()
    recorder = Recorder("bundle", [], None, capture_id)
    store = Scripts(c, capture_id)
    for rel, path in files:
        if rel.endswith(SCRIPT_SUFFIXES):
            raw = read_input(str(path), SCRIPT_LIMIT)
            record = store.add(recorder, rel, raw, None, _bundle_ref(rel, raw.decode("utf-8", "replace"), maps),
                               lambda url: maps.get(os.path.normpath(url)))
            recorder.entries += _bundle_entries(record, rel) if record else []
    capture = finish(recorder, task_id, capture_id, declared)
    write_artifact(c, f"runs/{capture_id}/capture.json", capture, "web-capture")
    return capture


def _field_error(where: str, message: str) -> WebError:
    return WebError("scenario_invalid", f"{where}: {message}")


def _typed(value, kind: type) -> bool:
    return isinstance(value, kind) and not (kind is int and isinstance(value, bool))


def _check_field(where: str, key: str, value, kind: type) -> None:
    if not _typed(value, kind):
        raise _field_error(f"{where}.{key}", f"must be a {kind.__name__}")
    if isinstance(value, str) and not 0 < len(value) <= MAX_STRING:
        raise _field_error(f"{where}.{key}", f"must hold 1 to {MAX_STRING} characters")
    low, high = BOUNDS.get(key, (None, None))
    if low is not None and not low <= value <= high:
        raise _field_error(f"{where}.{key}", f"must be from {low} to {high}")


def _check_storage(where: str, value: dict) -> None:
    if set(value) - {"area", "key", "equals"} or value.get("area") not in ("local", "session"):
        raise _field_error(f"{where}.storage", "needs area local or session, a key, and an optional equals")
    for key in ("key", "equals"):
        if key in value or key == "key":
            _check_field(f"{where}.storage", key, value.get(key), str)


def _check_step(index: int, step) -> dict:
    where = f"steps[{index}]"
    action = step.get("action") if isinstance(step, dict) else None
    if action not in STEP_FIELDS:
        raise _field_error(f"{where}.action", f"must be one of {', '.join(sorted(STEP_FIELDS))}")
    allowed = {**COMMON_FIELDS, **STEP_FIELDS[action]}
    for key, value in step.items():
        if key not in allowed:
            raise _field_error(f"{where}.{key}", f"is not a field of a {action} step")
        _check_field(where, key, value, allowed[key])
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


def check_scenario(doc, allow: cdp.Allowlist) -> tuple[str, list[dict], dict | None]:
    if not isinstance(doc, dict) or set(doc) - {"name", "storage_seed", "steps"}:
        raise _field_error("scenario", "must be an object with name, steps and an optional storage_seed")
    if not isinstance(doc.get("name"), str) or not NAME.match(doc["name"]):
        raise _field_error("name", "must be 1 to 100 letters, digits, '.', '_' or '-'")
    steps = doc.get("steps")
    if not isinstance(steps, list) or not 0 < len(steps) <= MAX_STEPS:
        raise _field_error("steps", f"must be a list of 1 to {MAX_STEPS} steps")
    checked = [_check_step(i, step) for i, step in enumerate(steps)]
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


def _nodes(root: dict) -> tuple[list[dict], bool]:
    out: list[dict] = []
    stack = [(root, 0)]
    while stack and len(out) < DOM_NODES:
        node, depth = stack.pop()
        row = _node_row(node, depth)
        if row:
            out.append(row)
        children = node.get("children") if isinstance(node.get("children"), list) else []
        stack.extend((child, depth + 1) for child in reversed(children) if isinstance(child, dict))
    return out, bool(stack)


def _node_row(node: dict, depth: int) -> dict | None:
    kind = node.get("nodeType")
    if kind == 1:
        flat = node.get("attributes") if isinstance(node.get("attributes"), list) else []
        attrs = {str(k): str(v) for k, v in zip(flat[::2], flat[1::2]) if k in KEPT_ATTRS}
        name = str(node.get("localName") or node.get("nodeName") or "").lower()
        return {"depth": depth, "name": name, "attrs": attrs, "text": None}
    text = str(node.get("nodeValue") or "").strip() if kind == 3 else ""
    return {"depth": depth, "name": "#text", "attrs": {}, "text": text[:NODE_TEXT]} if text else None


class Observer:
    def __init__(self, recorder: Recorder):
        self.recorder = recorder
        self.tx: dict[str, dict] = {}
        self.finished: list[str] = []
        self.sockets: dict[str, str] = {}
        self.parsed: list[dict] = []
        self.handlers = {
            "Network.requestWillBeSent": self._request, "Network.responseReceived": self._response,
            "Network.loadingFinished": self._finished, "Network.webSocketCreated": self._socket,
            "Network.webSocketFrameSent": self._sent, "Network.webSocketFrameReceived": self._received,
            "Runtime.consoleAPICalled": self._console, "Runtime.exceptionThrown": self._exception,
            "Page.frameNavigated": self._navigated, "Page.loadEventFired": self._load,
            "Debugger.scriptParsed": self._script,
        }

    def event(self, event: dict) -> None:
        handler = self.handlers.get(event.get("method"))
        params = event.get("params")
        if handler and isinstance(params, dict):
            handler(params)

    def _redirect(self, record: dict, params: dict, request: dict) -> None:
        hop = params["redirectResponse"]
        record["redirects"].append({"url": record["url"], "status": _status(hop.get("status"))})
        record.update(url=clean_url(request["url"]), method=str(request.get("method", ""))[:16],
                      request_headers=pairs(request.get("headers")))

    def _request(self, params: dict) -> None:
        request = params.get("request") if isinstance(params.get("request"), dict) else {}
        rid = params.get("requestId")
        if not self.recorder.allows(request.get("url")):
            self.recorder.exclude()
            return
        if rid in self.tx and isinstance(params.get("redirectResponse"), dict):
            self._redirect(self.tx[rid], params, request)
            return
        post = request.get("postData")
        self.tx[rid] = self.recorder.add("http", {
            "method": str(request.get("method", ""))[:16], "url": clean_url(request["url"]), "status": None,
            "mime": None, "redirects": [], "request_headers": pairs(request.get("headers")), "response_headers": [],
            "request_body": body(post.encode("utf-8", "surrogatepass")) if isinstance(post, str) else None,
            "response_body": None, "redacted": True})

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
    c: Path
    task_id: str
    ws_url: str
    allow: cdp.Allowlist
    origins: list[str]
    steps: list[dict]
    seed: dict | None
    timeout: float
    declared: list[str]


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

    def screenshot(self) -> int:
        empty = {"path": None, "sha256": None, "width": None, "height": None, "error": None}
        png = self._shot_bytes()
        try:
            width, height = png_size(png)
        except WebError as e:
            return self.recorder.add("screenshots", {**empty, "error": e.code})["seq"]
        self.shots += 1
        rel = f"runs/{self.recorder.capture_id}/shots/{self.shots}.png"
        (self.plan.c / rel).parent.mkdir(parents=True, exist_ok=True)
        runner.write_under(self.plan.c, rel, png)
        return self.recorder.add("screenshots", {**empty, "path": rel, "sha256": hashlib.sha256(png).hexdigest(),
                                                 "width": width, "height": height})["seq"]


def _since(records: list[dict], mark: int) -> list[int]:
    return [r["seq"] for r in records[mark:]]


def _marks(recorder: Recorder) -> dict[str, int]:
    return {key: len(recorder.data[key]) for key in ("http", "console", "navigations")}


def _empty_evidence() -> dict:
    return {"url": None, "http": [], "console": [], "navigations": [], "dom": None, "storage": None,
            "screenshot": None}


def _evidence(session: Session, step: dict, marks: dict[str, int]) -> dict:
    recorder = session.recorder
    evidence = _empty_evidence()
    try:
        recorder.data["dropped"] = session.tab.pump()
        evidence["dom"] = session.dom()
        evidence["url"] = recorder.data["dom"][-1]["url"]
        evidence["storage"] = session.storage()
        if step.get("screenshot"):
            evidence["screenshot"] = session.screenshot()
    except (cdp.CdpError, StepFailure):
        pass
    for key, mark in marks.items():
        evidence[key] = _since(recorder.data[key], mark)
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


def _collect_bodies(session: Session) -> dict[str, bytes]:
    raw: dict[str, bytes] = {}
    for rid in session.observer.finished[:MAX_RECORDS]:
        try:
            data = _response_body(session, rid)
        except (cdp.CdpError, binascii.Error, ValueError):
            continue
        record = session.observer.tx[rid]
        record["response_body"] = body(data)
        if data is not None:
            raw[record["url"]] = data
    return raw


def _collect_scripts(session: Session, store: Scripts, raw: dict[str, bytes]) -> None:
    session.recorder.step = None
    for params in session.observer.parsed:
        try:
            source = session.tab.send("Debugger.getScriptSource", {"scriptId": params.get("scriptId")})
        except cdp.CdpError:
            continue
        text = source.get("scriptSource")
        if isinstance(text, str):
            store.add(session.recorder, params["url"], text.encode("utf-8", "surrogatepass"), params.get("hash"),
                      params.get("sourceMapURL") or None, raw.get)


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
    _final(session, Scripts(plan.c, recorder.capture_id))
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
    capture = finish(recorder, plan.task_id, recorder.capture_id, plan.declared)
    write_artifact(plan.c, f"runs/{recorder.capture_id}/capture.json", capture, "web-capture")
    return LiveResult(capture, steps, tab.disposed)


def scenario_record(plan: LivePlan, name: str, result: LiveResult) -> dict:
    capture = result.capture
    passed = all(step["status"] == "passed" for step in result.steps)
    data = {"scenario_id": capture["capture_id"], "task_id": plan.task_id, "name": name,
            "capture": f"runs/{capture['capture_id']}/capture.json", "created": task.now(),
            "status": "passed" if passed else "failed", "steps": result.steps,
            "teardown": {"disposed": result.disposed}, "coverage_unknowns": capture["coverage_unknowns"]}
    record = redacted(data, plan.declared)
    write_artifact(plan.c, f"runs/{capture['capture_id']}/scenario.json", record, "scenario")
    return record
