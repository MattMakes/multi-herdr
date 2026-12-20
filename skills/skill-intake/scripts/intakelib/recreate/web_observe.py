from __future__ import annotations

import base64
import binascii
import functools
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
from collections import Counter
from dataclasses import dataclass, field
from operator import itemgetter
from pathlib import Path

from .. import schema, task
from ..task import Task, TaskError
from . import acquire_app, app_scan, authority, cdp, redact, runner, sourcemap, state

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
CAPTURE_BUDGET = 48 << 20
ARTIFACT_LIMIT = 64 << 20
ROW_LIMIT = 20000
DOM_DEPTH = 64
FINAL_ROUNDS = 3
FETCH_PATTERNS = [{"urlPattern": "*", "resourceType": "Document", "requestStage": "Request"}]
HASH_ROUTES = ("/", "!/")
MAP_REASON = "the page did not request this source map; the observer does not fetch it"
REDIRECT_REASON = "the HAR file does not show which request followed this redirect"
PRINT_GAPS = ("script_too_large", "script_limit", "script_source", "anonymous_script", "file_unreadable",
              "map_budget", "late_event")
SAME_METHOD = (307, 308)
REFUSED = {"what": "origin", "code": "origin_refused"}
FINGERPRINTS = "fingerprints.json"
CAPTURE_RECORD = re.compile(r"^C/runs/([^/]+)/capture\.json$")
CAPTURE_PREFIX = "w-"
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
ACTIONS = frozenset({"navigate", "click", "input", "wait", "request", "save"})
EVIDENCE_CODES = (None, "evidence_missing", "events_lost")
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
REQUEST_JS = ("(function(u,m,h,b,n){return fetch(u,{method:m,headers:h,body:b,credentials:'same-origin'})"
              ".then(function(r){return r.text().then(function(t){"
              "return {status:r.status,size:t.length,body:t.slice(0,n)}})})})(%s,%s,%s,%s,%s)")
INDEX_TOKEN = re.compile(r"0|[1-9][0-9]*")
ITEM_JS ="(function(a,k){return (a==='local'?localStorage:sessionStorage).getItem(k)})(%s,%s)"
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
    "request": {"url": str, "method": str, "headers": dict, "body": str, "status": int},
    "save": {"name": str, "json": str, "selector": str},
    "a11y": {},
}
COMMON_FIELDS = {"action": str, "screenshot": bool}
REQUIRED = {"navigate": ("url",), "click": ("selector",), "input": ("selector", "value"), "request": ("url",),
            "save": ("name",)}
ONE_OF = {"wait": ("selector", "ms"), "assert": ("selector", "request", "storage"), "save": ("json", "selector")}
MODE_FIELDS = {
    ("wait", "selector"): {"action", "screenshot", "selector", "timeout_ms"},
    ("wait", "ms"): {"action", "screenshot", "ms"},
    ("assert", "selector"): {"action", "screenshot", "selector", "text"},
    ("assert", "request"): {"action", "screenshot", "request", "status"},
    ("assert", "storage"): {"action", "screenshot", "storage"},
    ("save", "json"): {"action", "screenshot", "name", "json"},
    ("save", "selector"): {"action", "screenshot", "name", "selector"},
}
MAY_BE_EMPTY = frozenset({"value", "equals", "body", "json"})
BOUNDS = {"ms": (0, 10000), "timeout_ms": (1, 30000), "status": (100, 599)}
LONG_FIELDS = {"body": 65536}
METHODS = ("GET", "HEAD", "POST", "PUT", "PATCH", "DELETE")
NO_BODY = frozenset({"GET", "HEAD"})
MAX_HEADERS = 32
HEADER_NAME = re.compile(r"^[!#$%&'*+.^_`|~0-9A-Za-z-]{1,256}$")
SAVE_NAME = re.compile(r"^[A-Za-z_][A-Za-z0-9_]{0,63}$")
REFERENCE = re.compile(r"\{\{([A-Za-z_][A-Za-z0-9_]{0,63})\}\}")
NO_REFERENCE = frozenset({"action", "name", "json", "method"})
SHOWN_PROBLEMS = 20
URL_ACTIONS = ("navigate", "request")
MAX_STEPS = 200
MAX_STRING = 2048
MAX_SEED = 1000
DEFAULT_WAIT_MS = 5000


class WebError(TaskError):
    def __init__(self, code: str, message: str):
        super().__init__(f"{code}: {message}")
        self.code = code
        self.detail = message

    @property
    def caller_mistake(self) -> bool:
        return self.code in CALLER_CODES


@dataclass(frozen=True)
class Output:
    task: Task
    declared: list[str]

    @property
    def c(self) -> Path:
        return self.task.c

    @property
    def task_id(self) -> str:
        return self.task.id


@dataclass(frozen=True)
class LoadedScript:
    url: str
    raw: bytes
    cdp_hash: object = None
    ref: str | None = None
    anonymous: bool = False


class StepFailure(Exception):
    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code


def new_capture_id() -> str:
    return CAPTURE_PREFIX + secrets.token_hex(8)


def clean_url(url: str) -> str:
    return cdp.strip_userinfo(url)


def split_url(url: str) -> urllib.parse.SplitResult | None:
    try:
        return urllib.parse.urlsplit(url)
    except ValueError:
        return None


def join_url(base: str, ref: str) -> str | None:
    try:
        return urllib.parse.urljoin(base, ref)
    except ValueError:
        return None


def url_path(url: str) -> str:
    parts = split_url(url)
    return parts.path if parts else ""


def route(url: object) -> str | None:
    parts = split_url(clean_url(url)) if isinstance(url, str) else None
    if parts is None or parts.scheme not in ("http", "https") or not parts.netloc:
        return None
    tail = f"#{parts.fragment}" if parts.fragment.startswith(HASH_ROUTES) else ""
    return f"{parts.scheme}://{parts.netloc}{parts.path or '/'}{tail}"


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


def body(clean: bytes, size: int, limit: int = BODY_LIMIT) -> dict:
    truncated = len(clean) > limit
    text = _text(clean[:limit], truncated)
    return {"text": text, "bytes": size, "truncated": truncated, "binary": text is None}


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


def _map_bytes(ref: str, script_url: str, fetch) -> tuple[str | None, bytes | None]:
    if ref.startswith("data:"):
        try:
            return "inline", _data_url(ref)
        except (binascii.Error, ValueError):
            return "inline", b""
    resolved = join_url(script_url, ref)
    return resolved, fetch(resolved) if resolved else None


def _decoded(shown: str, data: bytes, text: str) -> tuple[dict, list[tuple[str, str]]]:
    try:
        decoded = sourcemap.parse(data)
    except sourcemap.SourceMapError as e:
        return {**_no_map(), "status": "error", "url": shown, "error": e.code}, []
    contents = [(s.name, s.content) for s in decoded.sources if s.content is not None]
    return {**_no_map(), "status": "decoded", "url": shown, "summary": sourcemap.summary(decoded, text)}, contents


def map_record(ref: str | None, script_url: str, text: str, fetch) -> tuple[dict, list[tuple[str, str]]]:
    if not ref:
        return _no_map(), []
    return _fetched_map(*_map_bytes(ref, script_url, fetch), text)


def _fetched_map(shown: str | None, data: bytes | None, text: str) -> tuple[dict, list[tuple[str, str]]]:
    if shown is None:
        return {**_no_map(), "status": "error", "error": "url_invalid"}, []
    if data is None:
        return {**_no_map(), "status": "unavailable", "url": shown}, []
    return _decoded(shown, data, text)


class TextRedaction:
    def __init__(self, declared: list[str]):
        self.redactor = redact.Redactor(declared)
        self.kinds: Counter = Counter()
        self.echo: Counter = Counter()

    def _apply(self, data: bytes, kinds: Counter) -> bytes:
        return self.redactor.apply(data, redact.Pass(kinds, redact.Budget()))

    def _kept(self, text: str | None) -> None:
        if text:
            self._apply(text.encode("utf-8", "surrogatepass"), self.echo)

    def body(self, raw: bytes | None) -> dict | None:
        if raw is None:
            return None
        shown = body(self._apply(raw, self.kinds), len(raw))
        self._kept(shown["text"])
        return shown

    def clip(self, text: str, limit: int) -> str:
        clean = self._apply(text.encode("utf-8", "surrogatepass"), self.kinds)
        kept = clean.decode("utf-8", "replace")[:limit]
        self._kept(kept)
        return kept


def _capture_data(source: str, origins: list[str]) -> dict:
    return {"source": source, "origins": sorted(origins), "navigations": [], "dom": [], "console": [],
            "storage": {"seeded": None, "snapshots": []}, "http": [], "websocket": [], "screenshots": [],
            "scripts": [], "excluded": 0, "dropped": 0, "omitted": {}, "lost": 0, "failures": []}


class Coverage:
    def __init__(self):
        self.discovered: set[str] = set()
        self.reached: set[str] = set()
        self.entries: list[str] = []
        self.unknowns: list[dict] = []

    def as_json(self) -> dict:
        routes = sorted(self.discovered - self.reached)
        unknowns = [{"kind": "route", "value": r, "reason": ROUTE_REASON} for r in routes]
        unknowns += [{"kind": "entry", "value": e, "reason": ENTRY_REASON} for e in sorted(self.entries)]
        unknowns += sorted(self.unknowns, key=itemgetter("kind", "value"))
        return {"routes": {"discovered": sorted(self.discovered | self.reached), "reached": sorted(self.reached)},
                "coverage_unknowns": unknowns}


def _route_size(found: str) -> int:
    return len(json.dumps(found)) + len(json.dumps({"kind": "route", "value": found, "reason": ROUTE_REASON}))


class Recorder:
    def __init__(self, source: str, origins: list[str], allow, capture_id: str, declared: list[str]):
        self.allow = allow
        self.capture_id = capture_id
        self.text = TextRedaction(declared)
        self.step: int | None = None
        self._seq = itertools.count(1)
        self.cover = Coverage()
        self.spent = 0
        self.data = _capture_data(source, origins)

    def allows(self, url: object) -> bool:
        return self.allow is None or self.allow(url)

    def omit(self, reason: str) -> None:
        omitted = self.data["omitted"]
        omitted[reason] = omitted.get(reason, 0) + 1
        self.data["dropped"] += 1

    def fits(self, rows: list, size: int) -> bool:
        if len(rows) >= ROW_LIMIT or self.spent + size > CAPTURE_BUDGET:
            self.omit("capture_budget")
            return False
        self.spent += size
        return True

    def charge(self, size: int) -> bool:
        return self.fits([], size)

    def _cover(self, found: str | None, target: set[str]) -> None:
        if found and found not in target and self.charge(_route_size(found)):
            target.add(found)

    def _append(self, rows: list, record: dict) -> dict | None:
        record = {"seq": next(self._seq), "step": self.step, **record}
        if not self.fits(rows, len(json.dumps(record))):
            return None
        rows.append(record)
        return record

    def add(self, key: str, record: dict) -> dict | None:
        return self._append(self.data[key], record)

    def snapshot(self, record: dict) -> dict | None:
        return self._append(self.data["storage"]["snapshots"], record)

    def reach(self, url: str) -> None:
        self._cover(route(url), self.cover.reached)

    def unknown(self, kind: str, value: str, reason: str) -> None:
        row = {"kind": kind, "value": value, "reason": reason}
        if self.charge(len(json.dumps(row))):
            self.cover.unknowns.append(row)

    def exclude(self) -> None:
        self.data["excluded"] += 1

    def navigated(self, kind: str, url: str | None) -> None:
        if url:
            self.reach(url)
        self.add("navigations", {"kind": kind, "url": clean_url(url) if url else None})

    def discover(self, base: str, href: str) -> None:
        found = route(join_url(base, href))
        if found and self.allows(found):
            self._cover(found, self.cover.discovered)


class Scripts:
    def __init__(self, c: Path, capture_id: str):
        self.c = c
        self.folder = f"runs/{capture_id}/scripts"
        self.written: dict[str, bool] = {}
        self.prints = acquire_app.Fingerprints()
        self.paths: set[str] = set()
        self.map_errors = 0
        self.named: Counter = Counter()

    def _stored(self, raw: bytes, suffix: str) -> dict:
        digest = hashlib.sha256(raw).hexdigest()
        rel = f"{self.folder}/{digest}{suffix}"
        if rel not in self.written:
            self.written[rel] = self._write(rel, raw, digest)
        return {"path": rel, "sha256": digest, "bytes": len(raw), "verified": self.written[rel]}

    def _write(self, rel: str, raw: bytes, digest: str) -> bool:
        (self.c / self.folder).mkdir(parents=True, exist_ok=True)
        runner.write_under(self.c, rel, raw)
        return hashlib.sha256(runner.read_under(self.c, rel, len(raw) + 1)).hexdigest() == digest

    def _provenance(self, raw: bytes, cdp_hash: object) -> dict:
        return {**self._stored(raw, ".js"), "body_redacted": False,
                "cdp_hash": cdp_hash if isinstance(cdp_hash, str) else None}

    def _originals(self, url: str, contents: list[tuple[str, str]]) -> list[dict]:
        encoded = ((name, content, content.encode("utf-8")) for name, content in contents)
        return [{"name": name, **self._stored(raw, ".src")} for name, content, raw in encoded
                if self.prints.add(f"{url}#{name}", content, len(raw))]

    def add(self, recorder: Recorder, script: LoadedScript, fetch) -> dict:
        refused = _script_refusal(recorder, script)
        if refused:
            recorder.omit(refused)
            self.prints.omit(clean_url(script.url), refused)
            self.named[refused] += 1
            return {}
        return recorder.add("scripts", self._record(script, fetch)) or {}

    def _record(self, script: LoadedScript, fetch) -> dict:
        url = clean_url(script.url)
        text = script.raw.decode("utf-8", "replace")
        found, contents = _analysis(url, text, script.ref, fetch)
        self.prints.add(url, text, len(script.raw))
        self._remember(url, found["source_map"])
        return {"url": url, **self._provenance(script.raw, script.cdp_hash), "anonymous": script.anonymous, **found,
                "originals": self._originals(url, contents)}

    def _remember(self, url: str, source_map: dict) -> None:
        rows = (source_map.get("summary") or {}).get("sources", [])
        self.paths.update(row["name"] for row in rows)
        self.paths.add(_script_path(url))
        self.map_errors += source_map["status"] == "error"

    def _gaps(self, recorder: Recorder) -> None:
        rel = f"runs/{recorder.capture_id}/capture.json"
        reasons = [r for r in PRINT_GAPS if recorder.data["omitted"].get(r, 0) > self.named[r]]
        reasons += ["map_error"] if self.map_errors else []
        for reason in reasons + (["events_lost"] if recorder.data["lost"] else []):
            self.prints.omit(rel, reason)

    def fingerprints(self, t: Task, recorder: Recorder) -> bytes:
        self._gaps(recorder)
        prior = _trusted_prints(t, t.c / FINGERPRINTS)
        for rel in _unmerged_captures(t, prior):
            self._reprint(t, rel)
        self.prints.fingerprinted.append(f"runs/{recorder.capture_id}/capture.json")
        return _prints_body(self._merged(prior))

    def _reprint(self, t: Task, rel: str) -> None:
        self.prints.fingerprinted.append(rel)
        try:
            capture = authority.trusted(t, t.c / rel).doc
        except TaskError:
            return self.prints.omit(rel, "file_unreadable")
        for reason in _capture_gaps(capture):
            self.prints.omit(rel, reason)
        self._reread_scripts(t, capture["scripts"])
        self._reread_unnamed(t, f"{rel.rsplit('/', 1)[0]}/scripts", capture["scripts"])

    def _reread_scripts(self, t: Task, rows: list[dict]) -> None:
        for row in rows:
            self._reread(t, row["url"], row)
            self._remember(row["url"], row["source_map"])
            for original in row["originals"]:
                self._reread(t, f"{row['url']}#{original['name']}", original)

    def _reread_unnamed(self, t: Task, folder: str, rows: list[dict]) -> None:
        named = {stored["path"] for row in rows for stored in (row, *row["originals"])}
        stored = (t.c / folder).iterdir() if (t.c / folder).is_dir() else []
        for path in sorted({f"{folder}/{p.name}" for p in stored} - named):
            self._reread_file(t, path)

    def _reread_file(self, t: Task, path: str) -> None:
        try:
            raw = runner.read_under(t.c, path, SCRIPT_LIMIT)
        except (OSError, TaskError):
            return self.prints.omit(path, "file_unreadable")
        self.prints.add(path, raw.decode("utf-8", "replace"), len(raw))

    def _reread(self, t: Task, name: str, stored: dict) -> None:
        try:
            raw = runner.read_under(t.c, stored["path"], stored["bytes"])
        except (OSError, TaskError):
            raw = b""
        if hashlib.sha256(raw).hexdigest() != stored["sha256"]:
            return self.prints.omit(name, "file_unreadable")
        self.prints.add(name, raw.decode("utf-8", "replace"), len(raw))

    def _merged(self, doc: dict) -> dict:
        for key, found in (("identifiers", self.prints.identifiers), ("shingles", self.prints.shingles),
                           ("paths", self.paths - {""})):
            doc[key] = sorted(set(_strings(doc.get(key))) | found)
        if isinstance(doc.get("coverage"), dict):
            doc["coverage"] = _merged_coverage(doc["coverage"], self.prints.coverage())
        return doc


def _prints_body(doc: dict) -> bytes:
    body = (json.dumps(doc, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    if len(body) > authority.MAX_BYTES:
        raise WebError("fingerprints_too_large", f"the merged C/{FINGERPRINTS} would hold {len(body)} bytes; the "
                       f"authority root reads at most {authority.MAX_BYTES}; nothing was written")
    return body


def _unmerged_captures(t: Task, prior: dict) -> list[str]:
    coverage = prior.get("coverage")
    merged = set(_strings(coverage.get("fingerprinted"))) if isinstance(coverage, dict) else set()
    rels = (rel.split("/", 1)[1] for rel in authority.recorded(t) if CAPTURE_RECORD.match(rel))
    return [rel for rel in rels if rel not in merged]


def _capture_gaps(capture: dict) -> list[str]:
    reasons = [r for r in PRINT_GAPS if capture["omitted"].get(r, 0)]
    reasons += ["map_error"] if any(row["source_map"]["status"] == "error" for row in capture["scripts"]) else []
    return reasons + (["events_lost"] if capture["lost"] else [])


def _script_path(url: str) -> str:
    return "" if "://" in url else url


def _merged_coverage(prior: dict, mine: dict) -> dict:
    return {"complete": prior.get("complete") is True and mine["complete"],
            "truncated": prior.get("truncated") is True or mine["truncated"],
            "fingerprinted": sorted(set(_strings(prior.get("fingerprinted"))) | set(mine["fingerprinted"])),
            "omitted": _dicts(prior.get("omitted")) + mine["omitted"]}


def _script_refusal(recorder: Recorder, script: LoadedScript) -> str | None:
    if len(script.raw) > SCRIPT_LIMIT:
        return "script_too_large"
    return "script_limit" if len(recorder.data["scripts"]) >= MAX_RECORDS else None


def _strings(value) -> list[str]:
    return [v for v in value if isinstance(v, str)] if isinstance(value, list) else []


def _dicts(value) -> list[dict]:
    return [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []


def _trusted_prints(t: Task, path: Path) -> dict:
    if f"C/{FINGERPRINTS}" not in authority.recorded(t):
        return acquire_app.Fingerprints().as_json()
    try:
        return authority.trusted(t, path, retry=True).doc
    except authority.AuthorityRefused as e:
        raise WebError("fingerprints_refused", str(e)) from None


def _analysis(url: str, text: str, ref: str | None, fetch) -> tuple[dict, list[tuple[str, str]]]:
    source_map, contents = map_record(ref or map_reference(text), url, text, fetch)
    return {"source_map": source_map, "modules": sourcemap.module_table(text)}, contents


def write_capture(out: Output, recorder: Recorder, store: Scripts) -> dict:
    data = {"capture_id": recorder.capture_id, "task_id": out.task_id, "created": task.now(), **recorder.data,
            **recorder.cover.as_json()}
    capture = redacted(data, out.declared, recorder.text.kinds, recorder.text.echo)
    rel = f"runs/{recorder.capture_id}/capture.json"
    _record_capture(out.task, rel, checked_artifact(rel, capture, "web-capture"), store, recorder)
    return capture


def _record_capture(t: Task, rel: str, body: bytes, store: Scripts, recorder: Recorder) -> None:
    with state.transition(t):
        _withdraw_lost_captures(t)
        prints = store.fingerprints(t, recorder)
        authority.record(t, t.c / rel, body)
        authority.record(t, t.c / FINGERPRINTS, prints)


def _withdraw_lost_captures(t: Task) -> None:
    for rel in authority.recorded(t):
        path = t.c / rel.split("/", 1)[1]
        if CAPTURE_RECORD.match(rel) and not os.path.lexists(path):
            authority.record(t, path, None)


def redacted(data: dict, declared: list[str], early: Counter, echo: Counter) -> dict:
    result = redact.Redactor(declared).json(data)
    if result.suppressed:
        raise WebError("redaction_suppressed", "redaction would reconstruct a declared secret; nothing was written")
    kinds = dict(sorted((result.kinds + early - echo).items()))
    return {**result.data, "redaction": {"redacted": True, "count": sum(kinds.values()), "kinds": kinds}}


def _step_problems(steps: list) -> list[str]:
    wanted = {"passed": (False, True), "failed": (True, True), "cancelled": (False, False)}
    return [f"steps[{i}]: a {s['status']} step has the wrong error or evidence"
            for i, s in enumerate(steps) if ((s["error"] is not None), (s["evidence"] is not None)) != wanted[s["status"]]]


def _shot_problems(shots: list) -> list[str]:
    fields = ("path", "sha256", "width", "height")
    return [f"screenshots[{i}]: a screenshot needs a file and no error, or an error and no file"
            for i, s in enumerate(shots) if {s[k] is None for k in fields} != {s["error"] is not None}]


def _tree_problems(steps: list) -> list[str]:
    return [f"steps[{i}]: a passed a11y step has no a11y evidence" for i, s in enumerate(steps)
            if s.get("action") == "a11y" and s["status"] == "passed" and "a11y" not in (s["evidence"] or {})]


INVARIANTS = {"scenario": lambda d: _step_problems(d["steps"]) + _tree_problems(d["steps"]),"web-capture": lambda d: _shot_problems(d["screenshots"])}


def checked_artifact(rel: str, data: dict, kind: str) -> bytes:
    errors = schema.validate(data, state.load_schema(kind))
    errors = errors or INVARIANTS[kind](data)
    if errors:
        raise state.SchemaFailure(f"{rel} fails {kind}.schema.json: {'; '.join(errors[:5])}")
    body = redact.serialize(data)
    if len(body) > ARTIFACT_LIMIT:
        raise WebError("capture_too_large", f"{rel} would hold {len(body)} bytes; the limit is {ARTIFACT_LIMIT}")
    return body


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
        doc = json.loads(read_input(path, limit))
        app_scan.require_shallow(doc)
        return doc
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
    body_failure: str | None = None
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


def _har_failure(content: dict, data: bytes | None) -> str | None:
    if data is not None:
        return None
    if isinstance(content.get("text"), str):
        return "body_invalid"
    return "body_missing" if _status(content.get("size")) else None


def _har_response(response: dict) -> dict:
    content = _dict_at(response, "content")
    data = _har_body(content)
    return {"status": _status(response.get("status")), "mime": str(content.get("mimeType") or ""),
            "response_headers": pairs(response.get("headers")), "response_body": data,
            "redirect": _string_or_none(response.get("redirectURL")), "body_failure": _har_failure(content, data)}


def _string_or_none(value) -> str | None:
    return value if isinstance(value, str) and value else None


def _har_entry(entry: dict) -> HarEntry | None:
    request = _dict_at(entry, "request")
    if not isinstance(request.get("url"), str) or not isinstance(entry.get("response"), dict):
        return None
    response = _har_response(entry["response"])
    return HarEntry(**_har_request(request), **response, frames=_list_at(entry, "_webSocketMessages"))


def _transaction(recorder: Recorder, e: HarEntry) -> dict:
    return {"method": e.method, "url": clean_url(e.url), "status": e.status, "mime": e.mime or None,
            "redirects": [], "request_headers": e.request_headers, "response_headers": e.response_headers,
            "request_body": recorder.text.body(e.request_body), "response_body": recorder.text.body(e.response_body),
            "failure": {"stage": "body", "code": e.body_failure} if e.body_failure else None, "redacted": True}


def hop(tx: dict) -> dict:
    return {"url": tx["url"], "status": tx["status"], "method": tx["method"]}


def next_method(method: str, status: int | None) -> str:
    if status in SAME_METHOD:
        return method
    if (status == 303 and method != "HEAD") or (status in (301, 302) and method == "POST"):
        return "GET"
    return method


def _follows(waiting: list[dict], tx: dict) -> bool:
    return len(waiting) == 1 and next_method(waiting[0]["method"], waiting[0]["status"]) == tx["method"]


def _is_script(e: HarEntry) -> bool:
    return "javascript" in e.mime or url_path(e.url).endswith(SCRIPT_SUFFIXES)


def _is_map(e: HarEntry) -> bool:
    return url_path(e.url).endswith(".map") or "json" in e.mime


def _redirect_target(e: HarEntry) -> str | None:
    target = join_url(e.url, e.redirect) if e.redirect and e.status and 300 <= e.status < 400 else None
    return clean_url(target) if target else None


class HarImport:
    def __init__(self, recorder: Recorder):
        self.recorder = recorder
        self.pending: dict[str, list[dict]] = {}
        self.joined: dict[str, tuple[dict, dict]] = {}
        self.maps: dict[str, bytes] = {}
        self.scripts: list[HarEntry] = []

    def _chain(self, tx: dict) -> dict | None:
        waiting = self.pending.get(tx["url"], [])
        if _follows(waiting, tx):
            del self.pending[tx["url"]]
            tx["redirects"] = waiting[0]["redirects"] + [hop(waiting[0])]
            return waiting[0]
        if len(waiting) > 1:
            self._unresolved(tx["url"], self.pending.pop(tx["url"]))
        return None

    def _separate(self, tx: dict) -> None:
        row, prior = self.joined.get(tx["url"], (None, None))
        if row is not None and row["method"] == tx["method"]:
            del self.joined[tx["url"]]
            row["redirects"] = []
            self._unresolved(tx["url"], [prior])

    def _unresolved(self, target: str, waiting: list[dict]) -> None:
        self.recorder.unknown("redirect", target, REDIRECT_REASON)
        for prior in waiting:
            self.recorder.add("http", prior)

    def _record(self, e: HarEntry) -> None:
        tx = _transaction(self.recorder, e)
        self._separate(tx)
        prior = self._chain(tx)
        target = _redirect_target(e)
        if target:
            self.pending.setdefault(target, []).append(tx)
            return
        row = self.recorder.add("http", tx)
        if row is not None and prior is not None:
            self.joined[tx["url"]] = (row, prior)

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
        if _is_script(e):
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
        for target, waiting in self.pending.items():
            self._unresolved(target, waiting)
        for e in self.scripts:
            if e.response_body is not None:
                store.add(self.recorder, LoadedScript(e.url, e.response_body), self.maps.get)
            elif e.body_failure:
                store.prints.omit(clean_url(e.url), e.body_failure)


def _opcode(value: object) -> int:
    return value if isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= 15 else 1


def _frame_payload(recorder: Recorder, opcode: int, data: str) -> dict:
    clean = recorder.text.clip(data, len(data) + 1)
    text = clean[:FRAME_LIMIT] if opcode == 1 else None
    return {"opcode": opcode, "data": text, "bytes": len(data.encode("utf-8", "surrogatepass")),
            "truncated": len(clean) > FRAME_LIMIT}


def frame(recorder: Recorder, url: str, direction: str, opcode: object, data: str) -> None:
    payload = _frame_payload(recorder, _opcode(opcode), data)
    recorder.add("websocket", {"url": clean_url(url), "direction": direction, **payload, "redacted": True})


def import_har(out: Output, path: str, allow: cdp.Allowlist, origins: list[str]) -> dict:
    entries = _har_entries(read_json_input(path, INPUT_LIMIT, "input_invalid"))
    recorder = Recorder("har", origins, allow.allows, new_capture_id(), out.declared)
    har = HarImport(recorder)
    for raw in entries:
        har.entry(_har_entry(raw))
    store = Scripts(out.c, recorder.capture_id)
    har.close(store)
    return write_capture(out, recorder, store)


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
            for name in sorted(names):
                _add_file(found, folder, name, dir_fd)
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


def _add_file(found: list[str], folder: str, name: str, dir_fd: int) -> None:
    if not _regular(name, dir_fd):
        return
    found.append(posixpath.normpath(f"{folder}/{name}"))
    if len(found) > BUNDLE_FILES:
        raise WebError("input_too_large", f"the bundle holds more than {BUNDLE_FILES} files")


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
        return self._read(rel) if rel in self.maps else None

    def _read(self, rel: str) -> bytes | None:
        left = MAP_BUDGET - self.spent
        data = self.bundle.read(rel, min(sourcemap.MAX_MAP_BYTES, left) + 1) if left > 0 else None
        if left <= 0 or len(data or b"") > left:
            return self._over()
        self.spent += len(data or b"")
        return data

    def _over(self) -> None:
        self.spent = MAP_BUDGET
        self.recorder.omit("map_budget")

    def ref(self, rel: str, text: str) -> str | None:
        return _bundle_ref(rel, text, self.maps)


def _bundle_script(store: Scripts, recorder: Recorder, rel: str, maps: BundleMaps) -> None:
    raw = maps.bundle.read(rel, SCRIPT_LIMIT + 1)
    if raw is None:
        recorder.omit("file_unreadable")
        return
    record = store.add(recorder, LoadedScript(rel, raw, None, maps.ref(rel, raw.decode("utf-8", "replace"))), maps.fetch)
    recorder.cover.entries += _bundle_entries(record, rel) if record else []


def _bundle_scripts(store: Scripts, recorder: Recorder, bundle: Bundle) -> None:
    maps = BundleMaps(bundle, recorder)
    for rel in bundle.files:
        if rel.endswith(SCRIPT_SUFFIXES):
            _bundle_script(store, recorder, rel, maps)


def import_bundle(out: Output, folder: str) -> dict:
    bundle = Bundle(Path(folder))
    recorder = Recorder("bundle", [], None, new_capture_id(), out.declared)
    store = Scripts(out.c, recorder.capture_id)
    try:
        _bundle_scripts(store, recorder, bundle)
    finally:
        bundle.close()
    return write_capture(out, recorder, store)


def _field_error(where: str, message: str) -> WebError:
    return WebError("scenario_invalid", f"{where}: {message}")


def _typed(value, kind: type) -> bool:
    return isinstance(value, kind) and not (kind is int and isinstance(value, bool))


def _check_length(where: str, key: str, value) -> None:
    low = 0 if key in MAY_BE_EMPTY else 1
    high = LONG_FIELDS.get(key, MAX_STRING)
    if isinstance(value, str) and not low <= len(value) <= high:
        raise _field_error(where, f"must hold {low} to {high} characters")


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
    _check_details(where, action, step)
    return step


def _check_details(where: str, action: str, step: dict) -> None:
    if "storage" in step:
        _check_storage(where, step["storage"])
    if action in KIND_CHECKS:
        KIND_CHECKS[action](where, step)


def _check_headers(where: str, value: dict) -> None:
    if len(value) > MAX_HEADERS:
        raise _field_error(f"{where}.headers", f"must hold at most {MAX_HEADERS} headers")
    for name, text in value.items():
        if not HEADER_NAME.fullmatch(name) or not isinstance(text, str) or len(text) > MAX_STRING:
            raise _field_error(f"{where}.headers", f"needs header names and string values of at most {MAX_STRING} characters")


def _check_request(where: str, step: dict) -> None:
    method = step.get("method", "GET")
    if method not in METHODS:
        raise _field_error(f"{where}.method", f"must be one of {', '.join(METHODS)}")
    if "body" in step and method in NO_BODY:
        raise _field_error(f"{where}.body", "is not allowed on a GET or HEAD request")
    if "headers" in step:
        _check_headers(where, step["headers"])


def _check_save(where: str, step: dict) -> None:
    if not SAVE_NAME.fullmatch(step["name"]):
        raise _field_error(f"{where}.name", "must be a letter or '_', then up to 63 letters, digits or '_'")
    if "json" in step and not (step["json"] == "" or step["json"].startswith("/")):
        raise _field_error(f"{where}.json", "must be an RFC 6901 pointer: empty, or starting with '/'")


KIND_CHECKS = {"request": _check_request, "save": _check_save}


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
    extra = sorted(set(step) - MODE_FIELDS[(action, mode)])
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


def _refuse(code: str, problems: list[str]) -> None:
    shown = "; ".join(problems[:SHOWN_PROBLEMS])
    more = len(problems) - SHOWN_PROBLEMS
    raise WebError(code, f"{len(problems)} problem(s): {shown}" + (f"; and {more} more" if more > 0 else ""))


def step_urls(steps: list[dict]) -> list[str]:
    return [REFERENCE.sub("x", step["url"]) for step in steps if step["action"] in URL_ACTIONS]


def _check_navigations(steps: list[dict], allow: cdp.Allowlist) -> None:
    problems = [f"steps[{index}].url is not in the origin allowlist" for index, step in enumerate(steps)
                if step["action"] in URL_ACTIONS and not allow.allows(REFERENCE.sub("x", step["url"]))]
    if problems:
        _refuse("origin_refused", problems)


def _texts(step: dict) -> list[tuple[str, str]]:
    rows: list[tuple[str, str]] = []
    for key, value in step.items():
        if key in NO_REFERENCE:
            continue
        if isinstance(value, dict):
            rows += [(f"{key}.{inner}", text) for inner, text in value.items() if isinstance(text, str)]
        elif isinstance(value, str):
            rows.append((key, value))
    return rows


@dataclass
class Seen:
    actions: set = field(default_factory=set)
    saved: set = field(default_factory=set)

    def note(self, step: dict) -> None:
        self.actions.add(step["action"])
        if step["action"] == "save":
            self.saved.add(step["name"])


def _reference_problems(where: str, step: dict, saved: set) -> list[str]:
    return [f"{where}.{key}: {{{{{name}}}}} is not saved by an earlier save step"
            for key, text in _texts(step) for name in REFERENCE.findall(text) if name not in saved]


def _missing_before(step: dict, actions: set) -> str | None:
    if step["action"] == "request" and "navigate" not in actions:
        return "a request step needs an earlier navigate step"
    if step["action"] == "save" and "json" in step and "request" not in actions:
        return "a save step with json needs an earlier request step"
    return None


def _order_problems(where: str, step: dict, seen: Seen) -> list[str]:
    problems = _reference_problems(where, step, seen.saved)
    missing = _missing_before(step, seen.actions)
    seen.note(step)
    return problems + ([f"{where}: {missing}"] if missing else [])


def _problems_of(index: int, step, seen: Seen) -> list[str]:
    try:
        _check_step(index, step)
    except WebError as e:
        return [e.detail]
    return _order_problems(f"steps[{index}]", step, seen)


def _check_shape(doc) -> None:
    if not isinstance(doc, dict) or set(doc) - {"name", "storage_seed", "steps"}:
        raise _field_error("scenario", "must be an object with name, steps and an optional storage_seed")
    if not isinstance(doc.get("name"), str) or not NAME.fullmatch(doc["name"]):
        raise _field_error("name", "must be 1 to 100 letters, digits, '.', '_' or '-'")


def _check_steps(steps) -> list[dict]:
    if not isinstance(steps, list) or not 0 < len(steps) <= MAX_STEPS:
        raise _field_error("steps", f"must be a list of 1 to {MAX_STEPS} steps")
    seen = Seen()
    problems = [problem for i, step in enumerate(steps) for problem in _problems_of(i, step, seen)]
    if problems:
        _refuse("scenario_invalid", problems)
    return steps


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


def _cut_below(node: dict) -> bool:
    count = node.get("childNodeCount")
    return isinstance(count, int) and count > len(_list_at(node, "children"))


def _visit(root: dict):
    stack = [(root, 0)]
    while stack:
        node, depth = stack.pop()
        yield node, depth
        stack.extend(_children(node, depth))


def _nodes(root: dict, clip) -> tuple[list[dict], bool]:
    out: list[dict] = []
    cut = False
    for node, depth in _visit(root):
        if len(out) >= DOM_NODES:
            return out, True
        row = _node_row(node, depth, clip)
        out += [row] if row else []
        cut = cut or _cut_below(node)
    return out, cut


def _element_row(node: dict, depth: int) -> dict:
    flat = _list_at(node, "attributes")
    attrs = {str(k): str(v) for k, v in zip(flat[::2], flat[1::2]) if k in KEPT_ATTRS}
    name = str(node.get("localName") or node.get("nodeName") or "").lower()
    return {"depth": depth, "name": name, "attrs": attrs, "text": None}


def _text_row(node: dict, depth: int, clip) -> dict | None:
    text = str(node.get("nodeValue") or "").strip()
    return {"depth": depth, "name": "#text", "attrs": {}, "text": clip(text, NODE_TEXT)} if text else None


def _node_row(node: dict, depth: int, clip) -> dict | None:
    kind = node.get("nodeType")
    if kind == 1:
        return _element_row(node, depth)
    return _text_row(node, depth, clip) if kind == 3 else None


def _new_transaction(recorder: Recorder, request: dict) -> dict:
    post = request.get("postData")
    return {"method": str(request.get("method", ""))[:16], "url": clean_url(request["url"]), "status": None,
            "mime": None, "redirects": [], "request_headers": pairs(request.get("headers")), "response_headers": [],
            "request_body": recorder.text.body(post.encode("utf-8", "surrogatepass")) if isinstance(post, str) else None,
            "response_body": None, "failure": None, "redacted": True}


class Observer:
    HANDLERS = {
        "Network.requestWillBeSent": "_request", "Network.responseReceived": "_response",
        "Network.loadingFinished": "_finished", "Network.webSocketCreated": "_socket",
        "Network.webSocketFrameSent": "_sent", "Network.webSocketFrameReceived": "_received",
        "Runtime.consoleAPICalled": "_console", "Runtime.exceptionThrown": "_exception",
        "Page.frameNavigated": "_navigated", "Page.loadEventFired": "_load", "Debugger.scriptParsed": "_script",
        "Network.loadingFailed": "_failed", "Page.navigatedWithinDocument": "_within",
        "Runtime.executionContextCreated": "_context", "Fetch.requestPaused": "_paused",
    }

    def __init__(self, recorder: Recorder):
        self.recorder = recorder
        self.tx: dict[str, dict] = {}
        self.finished: list[str] = []
        self.sockets: dict[str, str] = {}
        self.parsed: list[dict] = []
        self.contexts: dict = {}
        self.main_frames: set = set()
        self.refused: list[str] = []
        self.documents = 0

    def event(self, event: dict) -> None:
        name = self.HANDLERS.get(event.get("method"))
        params = event.get("params")
        if name and isinstance(params, dict):
            getattr(self, name)(params)

    def _charged(self, record: dict, update: dict, stage: str) -> bool:
        if self.recorder.charge(len(json.dumps(update))):
            record.update(update)
            return True
        record["failure"] = {"stage": stage, "code": "capture_budget"}
        return False

    def _redirect(self, rid, request: dict, response: dict) -> None:
        record = self.tx[rid]
        hops = record["redirects"] + [{**hop(record), "status": _status(response.get("status"))}]
        fresh = _new_transaction(self.recorder, request)
        update = {key: fresh[key] for key in ("url", "method", "request_headers", "request_body")}
        if not self._charged(record, {**update, "redirects": hops}, "loading"):
            self.tx.pop(rid)

    def _retire(self, rid: str, response: dict) -> None:
        record = self.tx.pop(rid)
        record["status"] = _status(response.get("status"))
        self._charged(record, {"response_headers": pairs(response.get("headers"))}, "body")

    def _open(self, rid, request: dict) -> None:
        record = self.recorder.add("http", _new_transaction(self.recorder, request))
        if record is not None:
            self.tx[rid] = record

    def _hop(self, rid, request: dict, response: dict) -> None:
        if self.recorder.allows(request.get("url")):
            self._redirect(rid, request, response)
            return
        self.recorder.exclude()
        self._retire(rid, response)

    def _request(self, params: dict) -> None:
        request = _dict_at(params, "request")
        rid = params.get("requestId")
        response = params.get("redirectResponse")
        if rid in self.tx and isinstance(response, dict):
            self._hop(rid, request, response)
        elif self.recorder.allows(request.get("url")):
            self._open(rid, request)
        else:
            self.recorder.exclude()

    def _admitted(self, rid, response: dict) -> bool:
        if "url" not in response or self.recorder.allows(response["url"]):
            return True
        self.tx.pop(rid)
        self.recorder.exclude()
        return False

    def _response(self, params: dict) -> None:
        rid = params.get("requestId")
        response = params.get("response")
        if rid not in self.tx or not isinstance(response, dict) or not self._admitted(rid, response):
            return
        record = self.tx[rid]
        record["status"] = _status(response.get("status"))
        self._charged(record, {"mime": response.get("mimeType") or None,
                               "response_headers": pairs(response.get("headers"))}, "body")

    def _finished(self, params: dict) -> None:
        if params.get("requestId") in self.tx:
            self.finished.append(params["requestId"])

    def _failed(self, params: dict) -> None:
        record = self.tx.pop(params.get("requestId"), None)
        if record is not None:
            code = self.recorder.text.clip(str(params.get("errorText") or "failed"), 200)
            record["failure"] = {"stage": "loading", "code": code or "failed"}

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
                                      "text": self.recorder.text.clip(text, TEXT_LIMIT)})

    def _exception(self, params: dict) -> None:
        details = params.get("exceptionDetails") if isinstance(params.get("exceptionDetails"), dict) else {}
        thrown = details.get("exception") if isinstance(details.get("exception"), dict) else {}
        text = str(thrown.get("description") or details.get("text") or "")
        self.recorder.add("console", {"level": "error", "source": "exception",
                                      "text": self.recorder.text.clip(text, TEXT_LIMIT)})

    def _main(self, kind: str, url) -> None:
        if self.recorder.allows(url):
            self.recorder.navigated(kind, url)
        else:
            self.recorder.exclude()

    def _navigated(self, params: dict) -> None:
        frame_info = params.get("frame") if isinstance(params.get("frame"), dict) else {}
        if frame_info.get("parentId"):
            return
        self.documents += 1
        self.main_frames.add(frame_info.get("id"))
        self._main("navigated", frame_info.get("url"))

    def _within(self, params: dict) -> None:
        if params.get("frameId") in self.main_frames:
            self._main("same_document", params.get("url"))

    def _load(self, params: dict) -> None:
        self.recorder.navigated("load", None)

    def _context(self, params: dict) -> None:
        context = _dict_at(params, "context")
        self.contexts[context.get("id")] = context.get("origin")

    def _paused(self, params: dict) -> None:
        url = _dict_at(params, "request").get("url")
        main = params.get("resourceType") == "Document" and params.get("frameId") in self.main_frames
        if main and not self.recorder.allows(url):
            self.refused.append(clean_url(url) if isinstance(url, str) else "")

    def _script(self, params: dict) -> None:
        url = params.get("url")
        if url:
            self._keep(params, url)
            return
        origin = self.contexts.get(params.get("executionContextId"))
        if isinstance(origin, str) and origin:
            self._keep({**params, "url": origin, "anonymous": True}, origin)
        else:
            self.recorder.omit("anonymous_script")

    def _keep(self, params: dict, url: str) -> None:
        if not self.recorder.allows(url):
            self.recorder.exclude()
        elif len(self.parsed) >= MAX_RECORDS:
            self.recorder.omit("script_limit")
        else:
            self.parsed.append(params)


class ObservedTab(cdp.Tab):
    def __init__(self, conn: cdp.Connection, allowlist: cdp.Allowlist, timeout: float, observer: Observer):
        super().__init__(conn, allowlist, timeout)
        self.observer = observer

    def _observe(self, event: dict) -> None:
        self.observer.event(event)

    def start(self) -> None:
        self._open()
        self.refuse_open_popups()
        self.observer.main_frames.add(self.target_id)
        self.send("Fetch.enable", {"patterns": FETCH_PATTERNS})
        for domain in ("Runtime.enable", "Debugger.enable"):
            self.send(domain)


def open_observed(ws_url: str, allowlist: cdp.Allowlist, timeout: float, observer: Observer) -> ObservedTab:
    tab = ObservedTab(cdp.connect(ws_url, timeout), allowlist, timeout, observer)
    try:
        tab.start()
    except BaseException:
        tab.close()
        raise
    return tab


def origin_of(origin: str) -> str:
    found = cdp.canonical_origin(origin)
    if found is None:
        raise WebError("origin_refused", "the URL has no http or https origin with a plain host")
    return found


@dataclass
class LivePlan:
    out: Output
    ws_url: str
    allow: cdp.Allowlist
    origins: list[str]
    steps: list[dict]
    seed: dict | None
    timeout: float


@dataclass(frozen=True)
class Response:
    status: int
    body: str
    cut: bool


@dataclass(frozen=True)
class Tree:
    rel: str
    body: bytes
    nodes: int
    truncated: bool

    @property
    def summary(self) -> dict:
        return {"path": self.rel, "sha256": hashlib.sha256(self.body).hexdigest(), "nodes": self.nodes,
                "truncated": self.truncated}


def _response(reply) -> Response:
    reply = reply if isinstance(reply, dict) else {}
    status, text, size = reply.get("status"), reply.get("body"), reply.get("size")
    if not (_typed(status, int) and isinstance(text, str) and _typed(size, int)):
        raise StepFailure("request_failed", "the page returned no usable response")
    return Response(status, text, size > len(text))


def _child(node, token: str):
    if isinstance(node, dict) and token in node:
        return node[token]
    if isinstance(node, list) and INDEX_TOKEN.fullmatch(token) and int(token) < len(node):
        return node[int(token)]
    raise StepFailure("save_failed", "the response has no value at the pointer")


def _pointed(doc, pointer: str):
    node = doc
    for token in pointer.split("/")[1:]:
        node = _child(node, token.replace("~1", "/").replace("~0", "~"))
    return node


def _usable(value) -> str:
    if isinstance(value, bool) or not isinstance(value, (str, int, float)):
        raise StepFailure("save_failed", "the value is not a string or a number")
    text = value if isinstance(value, str) else json.dumps(value)
    if not 0 < len(text) <= MAX_STRING:
        raise StepFailure("save_failed", f"the value must hold 1 to {MAX_STRING} characters")
    return text


def _filled(text: str, saved: dict[str, str], encode: bool) -> str:
    quote = functools.partial(urllib.parse.quote, safe="") if encode else str
    return REFERENCE.sub(lambda m: quote(saved[m.group(1)]), text)


def _filled_field(key: str, value, saved: dict[str, str]):
    if key in NO_REFERENCE:
        return value
    if isinstance(value, dict):
        return {inner: _filled(text, saved, False) if isinstance(text, str) else text for inner, text in value.items()}
    return _filled(value, saved, key == "url") if isinstance(value, str) else value


def _with_values(step: dict, saved: dict[str, str]) -> dict:
    return {key: _filled_field(key, value, saved) for key, value in step.items()}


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
        self.reported = False
        self.lost_at = 0
        self.blocked = 0
        self.saved: dict[str, str] = {}
        self.response: Response | None = None
        self.trees: dict[int, Tree] = {}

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

    def pump(self) -> None:
        record = self.tab.recording()
        self.recorder.data["lost"] = record["dropped"]
        self.blocked = record["blocked"]

    def refused(self) -> bool:
        return bool(self.observer.refused) or self.blocked > 0

    def refusal(self) -> dict | None:
        self.pump()
        if not self.refused():
            return None
        self.reported = True
        if not self.observer.refused:
            return {"code": "origin_refused", "message": "the observer blocked a page load outside the origin allowlist; "
                    "the client dropped the event that names it"}
        shown = self.recorder.text.clip(self.observer.refused[0], TEXT_LIMIT)
        return {"code": "origin_refused", "message": f"the observer blocked a page load of {shown}: it is outside the origin allowlist"}

    def _assert_request(self, step: dict) -> bool:
        self.pump()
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

    def location(self) -> str:
        url = self.tab.evaluate(LOCATION_JS)
        if not self.tab.allowlist.allows(url):
            raise StepFailure("origin_refused", "the page left the origin allowlist")
        self.recorder.reach(url)
        return clean_url(url)

    def loss(self) -> dict | None:
        if self.recorder.data["lost"] == self.lost_at:
            return None
        return {"code": "events_lost", "message": "the browser client dropped events during the step; its evidence is not complete"}

    def _fetch(self, step: dict):
        args = (step["url"], step.get("method", "GET"), step.get("headers", {}), step.get("body"), BODY_LIMIT)
        try:
            return self.tab.evaluate(REQUEST_JS % tuple(json.dumps(arg) for arg in args))
        except cdp.CdpError as e:
            if e.code != "script":
                raise
            raise StepFailure("request_failed", "the page could not send the request") from None

    def _request(self, step: dict) -> None:
        self.response = found = _response(self._fetch(step))
        wanted = step.get("status", found.status)
        if wanted != found.status:
            raise StepFailure("status_mismatch", f"the response status is {found.status}, not {wanted}")

    def _save(self, step: dict) -> None:
        found = self._json_value(step["json"]) if "json" in step else self._element_text(step["selector"])
        self.saved[step["name"]] = _usable(found)

    def _json_value(self, pointer: str):
        if self.response is None or self.response.cut:
            raise StepFailure("save_failed", "the last request step has no complete response body")
        try:
            doc = json.loads(self.response.body)
            app_scan.require_shallow(doc)
        except (ValueError, RecursionError):
            raise StepFailure("save_failed", "the response body is not JSON") from None
        return _pointed(doc, pointer)

    def _element_text(self, selector: str) -> str:
        text = self.tab.evaluate(TEXT_JS % json.dumps(selector))
        if not isinstance(text, str):
            raise StepFailure("element_missing", f"no element matches {selector}")
        return text.strip()

    def _ax_nodes(self) -> list:
        try:
            nodes = self.tab.send("Accessibility.getFullAXTree", {"depth": DOM_DEPTH}).get("nodes")
        except cdp.CdpError:
            raise StepFailure("a11y_failed", "the browser did not return the accessibility tree") from None
        return nodes if isinstance(nodes, list) else []

    def _ax_rows(self) -> list[dict]:
        found = (row for row in map(self._ax_row, self._ax_nodes()) if row)
        return list(itertools.islice(found, DOM_NODES + 1))

    def _a11y(self, step: dict) -> None:
        rows = self._ax_rows()
        doc = {"url": self.location(), "nodes": rows[:DOM_NODES], "truncated": len(rows) > DOM_NODES}
        rel = f"runs/{self.recorder.capture_id}/a11y/{self.recorder.step}.json"
        self.trees[self.recorder.step] = Tree(rel, redact.serialize(doc), len(doc["nodes"]), doc["truncated"])

    def _ax_text(self, value) -> str | None:
        text = value.get("value") if isinstance(value, dict) else None
        return self.recorder.text.clip(text, NODE_TEXT) if isinstance(text, str) else None

    def _ax_row(self, node) -> dict | None:
        if not isinstance(node, dict) or node.get("ignored") is True or not isinstance(node.get("nodeId"), str):
            return None
        parent = node.get("parentId")
        return {"id": node["nodeId"][:64], "parent": parent[:64] if isinstance(parent, str) else None,
                "role": self._ax_text(node.get("role")), "name": self._ax_text(node.get("name"))}

    def act(self, step: dict) -> None:
        self.lost_at = self.recorder.data["lost"]
        actions = {"navigate": self._navigate, "click": self._click, "input": self._input, "wait": self._wait,
                   "assert": self._assert, "request": self._request, "save": self._save, "a11y": self._a11y}
        actions[step["action"]](_with_values(step, self.saved))
        self.location()

    def _document(self) -> dict:
        root = self.tab.send("DOM.getDocument", {"depth": DOM_DEPTH, "pierce": False}).get("root")
        return root if isinstance(root, dict) else {}

    def dom(self) -> tuple[int, str]:
        root = self._document()
        nodes, truncated = _nodes(root, self.recorder.text.clip)
        url = self.location()
        _same_document(root, url)
        for node in nodes:
            if node["name"] == "a" and "href" in node["attrs"]:
                self.recorder.discover(url, node["attrs"]["href"])
        return _require(self.recorder.add("dom", {"url": url, "nodes": nodes, "truncated": truncated}), "DOM"), url

    def storage(self) -> int:
        found = self.tab.evaluate(STORAGE_JS)
        found = found if isinstance(found, dict) else {}
        cookies = self.tab.send("Network.getCookies").get("cookies")
        names = sorted({str(c.get("name")) for c in cookies if isinstance(c, dict)}) if isinstance(cookies, list) else []
        return _require(self.recorder.snapshot({"local": _storage_pairs(found.get("local")),
                                                "session": _storage_pairs(found.get("session")),
                                                "cookie_names": names}), "storage")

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

    def screenshot(self) -> tuple[int, str | None]:
        png = self._shot_bytes()
        try:
            width, height = png_size(png)
        except WebError as e:
            return _require(self.recorder.add("screenshots", {**EMPTY_SHOT, "error": e.code}), "screenshot"), e.code
        shot = {"path": self._store_shot(png), "sha256": hashlib.sha256(png).hexdigest(), "width": width,
                "height": height}
        return _require(self.recorder.add("screenshots", {**EMPTY_SHOT, **shot}), "screenshot"), None


def _same_document(root: dict, url: str) -> None:
    shown = root.get("documentURL")
    if isinstance(shown, str) and clean_url(shown) != url:
        raise StepFailure("document_changed", "the document changed during the DOM snapshot")


def _require(record: dict | None, what: str) -> int:
    if record is None:
        raise StepFailure("capture_budget", f"the capture budget omitted the {what} record")
    return record["seq"]


def _since(records: list[dict], mark: int) -> list[int]:
    return [r["seq"] for r in records[mark:]]


def _marks(recorder: Recorder) -> dict[str, int]:
    return {key: len(recorder.data[key]) for key in ("http", "console", "navigations")}


def _empty_evidence() -> dict:
    return {"url": None, "http": [], "console": [], "navigations": [], "dom": None, "storage": None,
            "screenshot": None, "failures": []}


def _dom_evidence(session: Session, evidence: dict) -> None:
    evidence["dom"], evidence["url"] = session.dom()


def _storage_evidence(session: Session, evidence: dict) -> None:
    evidence["storage"] = session.storage()
    if evidence["url"] is not None and session.location() != evidence["url"]:
        raise StepFailure("document_changed", "the document changed between the DOM and the storage snapshot")


def _shot_evidence(session: Session, evidence: dict) -> None:
    evidence["screenshot"], error = session.screenshot()
    if error:
        raise StepFailure(error, "the screenshot is not a usable PNG")


PAGE_EVIDENCE = (("dom", _dom_evidence), ("storage", _storage_evidence))
SHOT_EVIDENCE = (("screenshot", _shot_evidence),)


def _collect(session: Session, evidence: dict, what: str, collector) -> dict | None:
    try:
        collector(session, evidence)
    except (cdp.CdpError, StepFailure) as e:
        return {"what": what, "code": e.code}
    return None


def _snapshots(session: Session, step: dict, evidence: dict) -> list[dict]:
    documents = session.observer.documents
    failures = _collected(session, step, evidence)
    return failures + _document_change(session, documents)


def _collected(session: Session, step: dict, evidence: dict) -> list[dict]:
    wanted = PAGE_EVIDENCE + (SHOT_EVIDENCE if step.get("screenshot") else ())
    found = (_collect(session, evidence, what, collector) for what, collector in wanted)
    return [failure for failure in found if failure]


def _document_change(session: Session, documents: int) -> list[dict]:
    session.pump()
    if session.observer.documents == documents:
        return []
    return [{"what": "document", "code": "document_changed"}]


def _evidence(session: Session, step: dict, marks: dict[str, int], page: bool) -> dict:
    evidence = _empty_evidence()
    if page:
        evidence["failures"] = _snapshots(session, step, evidence)
    for key, mark in marks.items():
        evidence[key] = _since(session.recorder.data[key], mark)
    return evidence


def _target(step: dict) -> str | None:
    value = step.get("url") or step.get("selector") or step.get("request")
    return clean_url(value) if isinstance(value, str) else None


def _inputs(step: dict) -> dict:
    found = {key: value for key, value in step.items() if key not in COMMON_FIELDS}
    if "url" in found:
        found["url"] = clean_url(found["url"])
    return found


def _outcome(index: int, step: dict, status: str, error: dict | None, evidence: dict | None) -> dict:
    return {"index": index, "action": step["action"], "target": _target(step), "inputs": _inputs(step),
            "status": status, "error": error, "evidence": evidence}


def _act(session: Session, step: dict) -> dict | None:
    try:
        session.act(step)
    except StepFailure as e:
        return {"code": e.code, "message": session.recorder.text.clip(str(e), TEXT_LIMIT)}
    except cdp.CdpError as e:
        return {"code": e.code, "message": f"the browser command failed with {e.code}"}
    return None


def _missing(evidence: dict) -> dict | None:
    if not evidence["failures"]:
        return None
    names = ", ".join(f"{f['what']} ({f['code']})" for f in evidence["failures"])
    return {"code": "evidence_missing", "message": f"the step ran, but this evidence is missing: {names}"}


def _judged(session: Session, step: dict, marks: dict[str, int]) -> tuple[dict | None, dict]:
    error = _act(session, step)
    evidence, refused = _refusal_and_evidence(session, step, marks)
    return refused or error or session.loss() or _missing(evidence), evidence


def _refusal_and_evidence(session: Session, step: dict, marks: dict[str, int]) -> tuple[dict, dict | None]:
    refused = session.refusal()
    evidence = _evidence(session, step, marks, refused is None)
    return evidence, refused or session.refusal()


def run_step(session: Session, index: int, step: dict) -> dict:
    session.recorder.step = index
    error, evidence = _judged(session, step, _marks(session.recorder))
    if index in session.trees:
        evidence["a11y"] = session.trees[index].summary
    return _outcome(index, step, "failed" if error else "passed", error, evidence)


def _stops(step: dict, error: dict | None) -> bool:
    code = error["code"] if error else None
    return code == "origin_refused" or (step["action"] in ACTIONS and code not in EVIDENCE_CODES)


def run_steps(session: Session, steps: list[dict]) -> list[dict]:
    results: list[dict] = []
    stopped = False
    for index, step in enumerate(steps):
        if stopped:
            results.append(_outcome(index, step, "cancelled", None, None))
            continue
        result = run_step(session, index, step)
        results.append(result)
        stopped = _stops(step, result["error"])
    return results


def _decoded_body(reply: dict) -> tuple[bytes | None, str | None]:
    text = reply.get("body")
    if not isinstance(text, str):
        return None, "body_missing"
    return _base64_body(text) if reply.get("base64Encoded") else (text.encode("utf-8", "surrogatepass"), None)


def _base64_body(text: str) -> tuple[bytes | None, str | None]:
    data = _base64_or_none(text)
    return data, None if data is not None else "body_invalid"


def _response_body(session: Session, rid: str) -> tuple[bytes | None, str | None]:
    try:
        reply = session.tab.send("Network.getResponseBody", {"requestId": rid})
    except cdp.CdpError as e:
        return None, e.code
    return _decoded_body(reply)


def _script_source(session: Session, params: dict) -> bytes | None:
    try:
        text = session.tab.send("Debugger.getScriptSource", {"scriptId": params.get("scriptId")}).get("scriptSource")
    except cdp.CdpError:
        return None
    return text.encode("utf-8", "surrogatepass") if isinstance(text, str) else None


def _map_candidate(record: dict) -> bool:
    path = urllib.parse.urlsplit(record["url"]).path
    return path.endswith(".map") or "json" in (record.get("mime") or "")


class Collector:
    def __init__(self, session: Session, store: Scripts):
        self.session = session
        self.recorder = session.recorder
        self.store = store
        self.bodies = 0
        self.scripts = 0
        self.maps: dict[str, bytes] = {}
        self.spent = 0

    def round(self) -> bool:
        new = self._bodies() + self._scripts()
        return new > 0

    def _bodies(self) -> int:
        rids = self.session.observer.finished[self.bodies:]
        self.bodies += len(rids)
        for rid in rids:
            self._body(rid)
        return len(rids)

    def _shown(self, rid: str) -> tuple[bytes | None, dict | None, str | None]:
        data, code = _response_body(self.session, rid)
        shown = self.recorder.text.body(data)
        if code is None and not self.recorder.fits([], len(json.dumps(shown))):
            code = "capture_budget"
        return data, shown, code

    def _body(self, rid: str) -> None:
        record = self.session.observer.tx[rid]
        if record["failure"] is not None:
            return
        data, shown, code = self._shown(rid)
        if code is not None:
            record["failure"] = {"stage": "body", "code": code}
            return
        record["response_body"] = shown
        if _map_candidate(record):
            self._keep_map(record["url"], data)

    def _keep_map(self, url: str, data: bytes) -> None:
        if self.spent + len(data) > MAP_BUDGET:
            self.recorder.omit("map_budget")
            return
        self.maps[url] = data
        self.spent += len(data)

    def _scripts(self) -> int:
        parsed = self.session.observer.parsed[self.scripts:]
        self.scripts += len(parsed)
        for params in parsed:
            self._script(params)
        return len(parsed)

    def _script(self, params: dict) -> None:
        source = _script_source(self.session, params)
        if source is None:
            self.recorder.omit("script_source")
            return
        script = LoadedScript(params["url"], source, params.get("hash"), params.get("sourceMapURL"),
                              params.get("anonymous", False))
        found = self.store.add(self.recorder, script, self.maps.get).get("source_map", {})
        if found.get("status") == "unavailable":
            self.recorder.unknown("source_map", found["url"], MAP_REASON)

    def late(self) -> None:
        observer = self.session.observer
        for rid in observer.finished[self.bodies:]:
            self.recorder.omit("late_event")
            _unresolved(observer.tx[rid], "body", "late_event")
        for _ in observer.parsed[self.scripts:]:
            self.recorder.omit("late_event")
        _mark_unfinished(observer)


def _mark_unfinished(observer: Observer) -> None:
    done = set(observer.finished)
    for rid, record in observer.tx.items():
        if rid not in done:
            _unresolved(record, "loading", "unfinished")


def _unresolved(record: dict, stage: str, code: str) -> None:
    if record["failure"] is None:
        record["failure"] = {"stage": stage, "code": code}


def _final_shot(session: Session) -> None:
    if session.refused():
        return
    failure = _collect(session, {}, "final_screenshot", _shot_evidence)
    if failure:
        session.recorder.data["failures"].append(failure)


def _final(session: Session, store: Scripts) -> None:
    session.recorder.step = None
    _final_shot(session)
    collector = Collector(session, store)
    for _ in range(FINAL_ROUNDS):
        session.pump()
        if not collector.round():
            break
    session.pump()
    collector.late()
    _late_refusal(session)


def _late_refusal(session: Session) -> None:
    if session.refused() and not session.reported:
        session.recorder.data["failures"].append(dict(REFUSED))


def _live_session(session: Session, store: Scripts) -> list[dict]:
    if session.plan.seed:
        session.seed(session.plan.seed)
    results = run_steps(session, session.plan.steps)
    _final(session, store)
    return results


@dataclass
class LiveResult:
    capture: dict
    steps: list[dict]
    disposed: bool
    trees: list[Tree] = field(default_factory=list)


def passed(capture: dict, steps: list[dict]) -> bool:
    return not capture["failures"] and not capture["lost"] and all(step["status"] == "passed" for step in steps)


def observe_live(plan: LivePlan) -> LiveResult:
    recorder = Recorder("live", plan.origins, plan.allow.allows, new_capture_id(), plan.out.declared)
    store = Scripts(plan.out.c, recorder.capture_id)
    session = _open_session(plan, recorder)
    with session.tab:
        steps = _live_session(session, store)
    capture = write_capture(plan.out, recorder, store)
    return LiveResult(capture, steps, session.tab.disposed, list(session.trees.values()))


def _open_session(plan: LivePlan, recorder: Recorder) -> Session:
    observer = Observer(recorder)
    tab = open_observed(plan.ws_url, plan.allow, plan.timeout, observer)
    return Session(tab, recorder, observer, plan)


def scenario_record(plan: LivePlan, name: str, result: LiveResult) -> dict:
    capture = result.capture
    data = {"scenario_id": capture["capture_id"], "task_id": plan.out.task_id, "name": name,
            "capture": f"runs/{capture['capture_id']}/capture.json", "created": task.now(),
            "status": "passed" if passed(capture, result.steps) else "failed", "steps": result.steps,
            "teardown": {"disposed": result.disposed}, "coverage_unknowns": capture["coverage_unknowns"]}
    record = redacted(data, plan.out.declared, Counter(), Counter())
    _record_scenario(plan.out, f"runs/{capture['capture_id']}/scenario.json", record, result.trees)
    return record


def _record_scenario(out: Output, rel: str, record: dict, trees: list[Tree]) -> None:
    body = checked_artifact(rel, record, "scenario")
    with state.transition(out.task):
        for tree in trees:
            authority.record(out.task, out.c / tree.rel, tree.body)
        authority.record(out.task, out.c / rel, body)
