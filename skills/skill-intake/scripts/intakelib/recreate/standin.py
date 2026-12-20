from __future__ import annotations

import hashlib
import json
import os
import re
from collections import Counter
from dataclasses import dataclass, field
from functools import cached_property, partial
from itertools import chain
from operator import attrgetter, itemgetter
from typing import NamedTuple
from urllib.parse import urlsplit

from .. import schema, task
from ..scan import Finding
from ..task import Task, TaskError
from . import app_domain, app_handoff, app_roles, app_scan, authority, redact, runner, state, web_observe

FORMAT = "standin-bundle/1"
SCHEMA = "standin-bundle"
CAPTURE_SCHEMA = "web-capture"
SCENARIO_SCHEMA = "scenario"
CAPTURE_LIMIT = 64 << 20
BUNDLE_LIMIT = app_scan.MAX_ARTIFACT_BYTES
BUNDLE_REL = "standin/bundle.json"
REJECTED_REL = "standin/rejected-bundle.json"
BUILD_RECORD = "standin-build.json"
DRAFT_KEY = f"D/{BUNDLE_REL}"
SANITIZER_UNIT = "standin"
CONTROL = "/__standin/"
METHODS = frozenset(("GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"))
METHOD_RE = re.compile(r"^[A-Z]{1,16}$")
SCHEMES = {"http": "http", "https": "https", "ws": "http", "wss": "https"}
HTTP_SCHEMES = frozenset(("http", "https"))
WS_SCHEMES = frozenset(("ws", "wss"))
ID_SEGMENT = re.compile(r"^(?:[0-9]+|[0-9a-fA-F]{12,}|[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12})$")
MARKER = re.compile(r"\[REDACTED(?::[^\]\s]{0,64})?\]")
MODES = ("stateful", "static-replay", "unmodeled")
WRITES = ("create", "update", "delete")
WRITE_METHODS = frozenset(("PUT", "PATCH", "DELETE"))
UPDATE_METHODS = ("PUT", "PATCH")
OPS = {("GET", False): "list", ("POST", False): "create", ("GET", True): "read", ("PUT", True): "update",
       ("PATCH", True): "update", ("DELETE", True): "delete"}
ROUTES = (("GET", "collection", "list"), ("POST", "collection", "create"), ("GET", "item", "read"),
          ("PUT", "item", "update"), ("PATCH", "item", "update"), ("DELETE", "item", "delete"))
ITEM_OPS = ("read", "update", "delete")
GONE = (404, 410)
WEBSOCKET = "WEBSOCKET"
MIME_LIMIT = 256
SOURCE_MIMES = ("javascript", "ecmascript", "html", "css", "sourcemap", "typescript", "jsx", "wasm")
SOURCE_SUFFIXES = (".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx", ".map", ".html", ".htm", ".css", ".wasm")
MARKUP = ("<!doctype", "<html", "<script")
STATIC_REASON = "no confirmed write models this endpoint; recorded responses replay in order"
NOT_FOUND = {"status": 404, "mime": "application/json", "respond": "body", "body": '{"error": "not_found"}'}
UNPARSED = object()
FORM_MIME = "application/x-www-form-urlencoded"
EMPTY_STATUSES = (204, 205)
SOURCE_MAP_KEYS = ("mappings", "sourcesContent")
UNKNOWN_METHOD = "UNKNOWN"
BROWSER_ACTION = "browser-action"
BROWSER_ACTIONS = frozenset(("navigate", "click", "input", "wait", "save", "a11y"))
FORM_RE = re.compile(r"[\w.~%+*\-]+(?:=[\w.~%+*\-]*)?(?:&[\w.~%+*\-]+(?:=[\w.~%+*\-]*)?)*", re.ASCII)
WALL_REASONS = ("source-body", "unclassified-body")
WRITE_VERBS = frozenset(("POST", "PUT", "PATCH", "DELETE"))
WITHHELD = {
    "unusable": ("other", "record this write again so that its exchange is complete; the endpoint reason names "
                          "what was missing"),
    "contradicted": ("contradicted", "a later read shows the opposite of this write; record the flow again and "
                                     "check that the write succeeds before the read"),
    "side-effect": ("side-effect", "this write changes another path, and the stand-in does not model that change; "
                                   "record a read of the written record after the write"),
    "replay-mismatch": ("other", "the built model did not replay the recorded responses of this resource; record "
                                 "the flow again with 1 read after each write"),
    "no-id-key": ("other", "no response of this resource has an id field; record a list or a create response that "
                           "returns each record with its id"),
    "mixed-shape": ("other", "the list responses of this resource have 2 shapes; record the list with the same "
                             "filters in each scenario"),
    "mixed-status": ("other", "1 operation of this resource answers with 2 success statuses; record each scenario "
                              "with the same kind of request"),
    "unknown-state": ("other", "a write or a read names a record that the recording never showed; record a read of "
                               "the collection before the first write"),
    "create-existing": ("other", "a create returns no id, or the id of a record that exists; record a create of a "
                                 "new record"),
    "error-branch": ("other", "the recording holds a failed write or read of a present record; record the failure "
                              "in a scenario of its own"),
    "not-shown": ("unconfirmed", "later reads show the record but not the change; record a read of the item path "
                                 "after the write"),
    "no-change": ("unconfirmed", "the update sends only values that the record already holds; record an update "
                                 "that changes a value, then a read"),
    "no-observation": ("no-observation", "no later read shows the record; record a read of the item path or of the "
                                         "collection after the write"),
    "failed": ("other", "every recorded write of this endpoint failed; record a write that succeeds, then a read"),
    "queried": ("other", "every recorded write of this endpoint has a query string; record a write without a query "
                         "string"),
    "no-collection": ("other", "the path is not a collection, and not an item path that ends in an id; the stand-in "
                               "replays its recorded responses in order"),
}
CONFIRMED = "confirmed"
CHECKED, EXCLUDED, MISSING = "checked", "excluded", "missing"


def _unique_members(pairs: list) -> dict:
    out: dict = {}
    for key, value in pairs:
        if key in out:
            raise ValueError("a repeated member")
        out[key] = value
    return out


def parsed(text):
    try:
        value = json.loads(text, object_pairs_hook=_unique_members)
        app_scan.require_shallow(value)
        return value
    except (TypeError, ValueError, RecursionError):
        return UNPARSED


def utf8(data: bytes) -> str | None:
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        return None


def _json(text):
    value = parsed(text)
    return None if value is UNPARSED else value


def media(mime) -> str:
    return mime.split(";", 1)[0].strip().lower() if isinstance(mime, str) else ""


def source_map(value) -> bool:
    keys = set(value) if isinstance(value, dict) else set()
    return bool(keys & set(SOURCE_MAP_KEYS)) or {"version", "sources"} <= keys


def _form(text: str, mime) -> bool:
    return media(mime) == FORM_MIME and FORM_RE.fullmatch(text) is not None


def data_body(text, mime, request: bool = False) -> bool:
    if text is None or text == "":
        return True
    value = parsed(text)
    if value is UNPARSED:
        return request and _form(text, mime)
    return not source_map(value)


class Target(NamedTuple):
    path: str
    query: str


def request_target(target: str) -> Target:
    path, _, query = target.partition("?")
    return Target("/" + path.lstrip("/"), query)


@dataclass(frozen=True)
class Url:
    origin: str
    path: str
    query: str

    @property
    def target(self) -> str:
        return self.path + (f"?{self.query}" if self.query else "")


@dataclass
class Exchange:
    scenario: str
    seq: int
    method: str
    origin: str
    target: str
    template: str
    status: int
    mime: str | None
    request_mime: str | None
    request: str | None
    response: str
    url: str

    @property
    def path(self) -> str:
        return request_target(self.target)[0]

    @property
    def queried(self) -> bool:
        return "?" in self.target

    @property
    def endpoint_key(self) -> tuple[str, str, str]:
        return self.origin, self.method, self.template

    def item_id(self) -> str:
        return self.path.rsplit("/", 1)[-1]

    @cached_property
    def request_json(self):
        return _json(self.request)

    @cached_property
    def response_json(self):
        return _json(self.response)


@dataclass
class Endpoint:
    endpoint_id: str
    count: int = 0
    usable: int = 0
    reasons: Counter = field(default_factory=Counter)

    def tally(self, reason: str | None) -> None:
        if reason:
            self.reasons[reason] += 1
        else:
            self.usable += 1


def _list(data: dict, key: str) -> list:
    value = data.get(key)
    return value if isinstance(value, list) else []


def _redaction(capture) -> dict | None:
    value = capture.get("redaction") if isinstance(capture, dict) else None
    return value if isinstance(value, dict) else None


def _not_redacted(capture) -> bool:
    return (_redaction(capture) or {}).get("redacted") is not True


def _suppressed(capture) -> bool:
    kinds = _redaction(capture).get("kinds")
    return not isinstance(kinds, dict) or redact.SUPPRESSED_KIND in kinds


def _row_unflagged(row) -> bool:
    return not isinstance(row, dict) or row.get("redacted") is not True


def _rows_unflagged(capture) -> bool:
    return any(map(_row_unflagged, _list(capture, "http") + _list(capture, "websocket")))


FLAG_CHECKS = (
    (_not_redacted, "the capture has no redaction record with redacted: true"),
    (_suppressed, "the redaction record suppressed output or has no kinds map"),
    (_rows_unflagged, "a transaction or a frame does not carry redacted: true"),
)


def unresolved_flag(capture) -> str | None:
    return next((message for check, message in FLAG_CHECKS if check(capture)), None)


def record_problem(data: dict, kind: str) -> str | None:
    problems = web_observe.INVARIANTS[kind](data)
    return problems[0] if problems else None


def _recorded(t: Task, rel: str) -> dict:
    path = t.c / rel
    runner.relative_to(t.c, str(path))
    found = authority.trusted(t, path)
    if len(found.body) > CAPTURE_LIMIT:
        raise TaskError(f"refused: {rel} is larger than {CAPTURE_LIMIT} bytes")
    return found.doc


def _read_valid(t: Task, rel: str, kind: str, flag) -> dict:
    data = _recorded(t, rel)
    problem = flag(data)
    if problem:
        raise TaskError(f"refused {rel}: it is not redacted ({problem}); run recreate redact on it first")
    errors = schema.validate(data, state.load_schema(kind))
    if errors:
        raise TaskError(f"refused {rel}: it fails {kind}.schema.json: {'; '.join(errors[:5])}")
    return _own(t, rel, data, kind)


def _own(t: Task, rel: str, data: dict, kind: str) -> dict:
    if data.get("task_id") != t.id:
        raise TaskError(f"refused {rel}: it belongs to task {data.get('task_id')}, not to task {t.id}")
    problem = record_problem(data, kind)
    if problem:
        raise TaskError(f"refused {rel}: {problem}")
    return data


@dataclass(frozen=True)
class Source:
    capture: dict
    steps: list | None = None
    units: tuple[str, ...] = ()


def _load_capture(t: Task, given: str) -> Source:
    return Source(_read_valid(t, runner.relative_to(t.c, given), CAPTURE_SCHEMA, unresolved_flag))


def _scenario_flag(scenario) -> str | None:
    return None if not _not_redacted(scenario) else "the scenario has no redaction record with redacted: true"


def _scenario_capture(t: Task, units: dict, given: str) -> Source:
    scenario = _read_valid(t, runner.relative_to(t.c, given), SCENARIO_SCHEMA, _scenario_flag)
    capture = _read_valid(t, scenario["capture"], CAPTURE_SCHEMA, unresolved_flag)
    unit = units.get(scenario["name"])
    return Source(capture, scenario["steps"], (unit,) if unit else ())


def unit_names(t: Task) -> dict:
    return app_roles.unit_names(t) if os.path.lexists(t.c / "capabilities.json") else {}


def load_captures(t: Task, captures: list[str], scenarios: list[str]) -> list[Source]:
    units = unit_names(t) if scenarios else {}
    return [_load_capture(t, p) for p in captures] + [_scenario_capture(t, units, p) for p in scenarios]


def _is_id_key(key: str) -> bool:
    return key == "id" or key.endswith(("_id", "Id", "ID"))


def _walk(value):
    stack = [value]
    while stack:
        node = stack.pop()
        yield node
        if isinstance(node, dict):
            stack.extend(node.values())
        elif isinstance(node, list):
            stack.extend(node)


def _id_pairs(node: dict) -> set[str]:
    return {str(v) for k, v in node.items() if _is_id_key(k) and isinstance(v, (str, int))}


def _id_values(node) -> set[str]:
    return set().union(*(_id_pairs(v) for v in _walk(node) if isinstance(v, dict)))


def _body_text(body) -> str | None:
    return body.get("text") if isinstance(body, dict) and isinstance(body.get("text"), str) else None


def _row_ids(row: dict) -> set[str]:
    return _id_values(_json(_body_text(row.get("request_body")))) | _id_values(_json(_body_text(row.get("response_body"))))


def _capture_ids(capture: dict) -> set[str]:
    return set().union(*(_row_ids(r) for r in _list(capture, "http") if isinstance(r, dict)))


def _param(n: int) -> str:
    return "{id}" if n == 1 else f"{{id{n}}}"


def _is_param(seg: str, ids: frozenset[str]) -> bool:
    return bool(seg) and (bool(ID_SEGMENT.match(seg)) or seg in ids)


def template(path: str, ids: frozenset[str]) -> str:
    parts, n = [], 0
    for seg in path.split("/")[1:]:
        n += _is_param(seg, ids)
        parts.append(_param(n) if _is_param(seg, ids) else seg)
    return "/" + "/".join(parts)


def _parse_url(url):
    try:
        return urlsplit(url) if isinstance(url, str) else None
    except ValueError:
        return None


def split_url(url, schemes: frozenset[str]) -> Url | None:
    parts = _parse_url(url)
    if parts is None or parts.scheme.lower() not in schemes or not parts.hostname:
        return None
    host = parts.netloc.rsplit("@", 1)[-1].lower()
    return Url(f"{SCHEMES[parts.scheme.lower()]}://{host}", request_target(parts.path)[0], parts.query)


def _header(pairs, name: str) -> str | None:
    rows = pairs if isinstance(pairs, list) else []
    found = [p.get("value") for p in rows if isinstance(p, dict) and str(p.get("name", "")).lower() == name]
    return _mime(found[0]) if found else None


def _is_binary(body: dict) -> bool:
    return bool(body.get("binary")) or (body.get("text") is None and bool(body.get("bytes")))


def _body_problem(body) -> str | None:
    if not isinstance(body, (dict, type(None))):
        return "malformed"
    if body and _is_binary(body):
        return "binary-body"
    return "truncated-body" if body and body.get("truncated") else None


def _status_ok(status) -> bool:
    return isinstance(status, int) and not isinstance(status, bool) and 100 <= status <= 599


def source_body(mime, path: str, text) -> bool:
    kind = mime.lower() if isinstance(mime, str) else ""
    start = text.lstrip()[:16].lower() if isinstance(text, str) else ""
    return any(p in kind for p in SOURCE_MIMES) or path.lower().endswith(SOURCE_SUFFIXES) or start.startswith(MARKUP)


def _unsupported(row: dict, method: str, url: Url) -> bool:
    return method not in METHODS


def _reserved(row: dict, method: str, url: Url) -> bool:
    return url.path.startswith(CONTROL)


def _no_response(row: dict, method: str, url: Url) -> bool:
    return not _status_ok(row.get("status"))


def _incomplete(row: dict, method: str, url: Url) -> bool:
    return row.get("failure") is not None


def _redirected(row: dict, method: str, url: Url) -> bool:
    return 300 <= row["status"] < 400


def _bodiless(row: dict, method: str, url: Url) -> bool:
    status = row["status"]
    expects = 200 <= status < 300 and status not in EMPTY_STATUSES and method != "HEAD"
    return expects and row.get("response_body") is None


def _request_mime(row: dict) -> str | None:
    return _header(row.get("request_headers"), "content-type")


def _source(row: dict, method: str, url: Url) -> bool:
    response = source_body(row.get("mime"), url.path, _body_text(row.get("response_body")))
    return response or source_body(_request_mime(row), "", _body_text(row.get("request_body")))


def _source_shaped(row: dict, method: str, url: Url) -> bool:
    texts = (_body_text(row.get("response_body")), _body_text(row.get("request_body")))
    return any(source_map(parsed(text)) for text in texts if text)


def _unparsed(row: dict, method: str, url: Url) -> bool:
    text = _body_text(row.get("response_body"))
    return "json" in media(row.get("mime")) and bool(text) and parsed(text) is UNPARSED


def _unclassified(row: dict, method: str, url: Url) -> bool:
    return not (data_body(_body_text(row.get("response_body")), row.get("mime"))
                and data_body(_body_text(row.get("request_body")), _request_mime(row), True))


HEAD_CHECKS = ((_unsupported, "unsupported-method"), (_reserved, "reserved-path"), (_no_response, "no-response"),
               (_incomplete, "failure"), (_redirected, "redirect"), (_bodiless, "no-body"))
BODY_CHECKS = ((_source, "source-body"), (_source_shaped, "source-body"), (_unparsed, "malformed"),
               (_unclassified, "unclassified-body"))


def _first(checks: tuple, row: dict, method: str, url: Url) -> str | None:
    return next((reason for check, reason in checks if check(row, method, url)), None)


def _unusable(row: dict, method: str, url: Url) -> str | None:
    problems = (_body_problem(row.get(k)) for k in ("request_body", "response_body"))
    return (_first(HEAD_CHECKS, row, method, url) or next((p for p in problems if p), None)
            or _first(BODY_CHECKS, row, method, url))


def _seq(row: dict, position: int) -> int:
    seq = row.get("seq")
    return seq if isinstance(seq, int) and not isinstance(seq, bool) and seq >= 1 else position


def _method(row: dict) -> str | None:
    method = row.get("method")
    upper = method.upper() if isinstance(method, str) else ""
    return upper if METHOD_RE.match(upper) else None


def _mime(value) -> str | None:
    return value[:MIME_LIMIT] if isinstance(value, str) else None


def _hop_url(hop) -> Url | None:
    return split_url(hop.get("url"), HTTP_SCHEMES) if isinstance(hop, dict) else None


@dataclass(frozen=True)
class Fate:
    seq: int
    step: object
    url: str
    status: object
    reason: str | None
    position: int | None


class Survey:
    def __init__(self, ids: frozenset[str]) -> None:
        self.ids = ids
        self.scenario = ""
        self.origins: dict[str, str] = {}
        self.endpoints: dict[tuple[str, str, str], Endpoint] = {}
        self.exclusions: list[dict] = []
        self.exchanges: list[Exchange] = []
        self.fates: dict[str, list[Fate]] = {}

    def fate(self, seq: int, row: dict, reason: str | None) -> None:
        kept = self.fates.setdefault(self.scenario, [])
        position = sum(1 for f in kept if f.reason is None) if reason is None else None
        url = row.get("url") if isinstance(row.get("url"), str) else ""
        kept.append(Fate(seq, row.get("step"), url, row.get("status"), reason, position))

    def label(self, origin: str) -> str:
        return self.origins.setdefault(origin, f"origin-{len(self.origins) + 1}")

    def endpoint(self, method: str, url: Url) -> Endpoint:
        key = (self.label(url.origin), method, template(url.path, self.ids))
        found = self.endpoints.setdefault(key, Endpoint(f"e{len(self.endpoints) + 1}"))
        found.count += 1
        return found

    def exclude(self, seq: int, method: str, reason: str) -> None:
        self.exclusions.append({"scenario": self.scenario, "seq": seq, "method": method[:16], "reason": reason})

    def add_http(self, position: int, row: dict) -> None:
        seq, method = _seq(row, position), _method(row)
        url = split_url(row.get("url"), HTTP_SCHEMES)
        if method is None or url is None:
            reason = "malformed" if method is None else "bad-url"
            self.exclude(seq, method or "", reason)
            self.fate(seq, row, reason)
            return
        self._add_hops(seq, row)
        self._add_request(seq, method, url, row)

    def _add_hops(self, seq: int, row: dict) -> None:
        for hop in _list(row, "redirects"):
            url = _hop_url(hop)
            if url is not None:
                method = _method(hop) or UNKNOWN_METHOD
                self.endpoint(method, url).tally("redirect")
                self.exclude(seq, method, "redirect")

    def _add_request(self, seq: int, method: str, url: Url, row: dict) -> None:
        reason = _unusable(row, method, url)
        self.endpoint(method, url).tally(reason)
        self.fate(seq, row, reason)
        if reason:
            self.exclude(seq, method, reason)
        else:
            self.exchanges.append(self._exchange(seq, method, url, row))

    def _exchange(self, seq: int, method: str, url: Url, row: dict) -> Exchange:
        return Exchange(self.scenario, seq, method, self.origins[url.origin], url.target, template(url.path, self.ids),
                        row["status"], _mime(row.get("mime")), _header(row.get("request_headers"), "content-type"),
                        _body_text(row.get("request_body")), _body_text(row.get("response_body")) or "", row["url"])

    def add_frame(self, position: int, row: dict) -> None:
        url = split_url(row.get("url"), WS_SCHEMES)
        if url is None:
            self.exclude(_seq(row, position), WEBSOCKET, "bad-url")
            return
        self.endpoint(WEBSOCKET, url).reasons["websocket"] += 1
        self.exclude(_seq(row, position), WEBSOCKET, "websocket")

    def add_capture(self, scenario: str, capture: dict) -> None:
        self.scenario = scenario
        for position, row in enumerate(_list(capture, "http"), 1):
            self.add_http(position, row)
        for position, row in enumerate(_list(capture, "websocket"), 1):
            self.add_frame(position, row)


def survey(captures: list[dict], names: list[str]) -> Survey:
    found = Survey(frozenset(set().union(*map(_capture_ids, captures)) - {""}))
    for name, capture in zip(names, captures):
        found.add_capture(name, capture)
    return found


def _base(x: Exchange) -> str | None:
    if x.method == "POST":
        return x.template
    head, _, last = x.template.rpartition("/")
    return head if x.method in WRITE_METHODS and head and last.startswith("{id") else None


def collections(exchanges: list[Exchange]) -> list[tuple[str, str]]:
    found = {(x.origin, _base(x)): None for x in exchanges if _base(x) and not x.queried}
    return list(found)


def _objects(value) -> list[dict]:
    if isinstance(value, dict):
        return [value]
    return [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []


def _is_record_list(value) -> bool:
    return isinstance(value, list) and all(isinstance(v, dict) for v in value)


def _envelope_key(value) -> str | None:
    keys = [k for k, v in value.items() if _is_record_list(v)] if isinstance(value, dict) else []
    return keys[0] if len(keys) == 1 else None


def list_shape(value) -> tuple[str | None, dict | None] | None:
    if _is_record_list(value):
        return None, None
    key = _envelope_key(value)
    return None if key is None else (key, {**value, key: []})


def _id_score(objects: list[dict], paths: set[str], key: str) -> tuple[int, bool]:
    return len(paths & {str(o.get(key)) for o in objects}), key == "id"


class Resource:
    def __init__(self, origin: str, collection: str, exchanges: list[Exchange]) -> None:
        self.origin, self.collection = origin, collection
        self.item = f"{collection}/{_param(collection.count('{id') + 1)}"
        self.mine = [x for x in exchanges if self.owns(x)]
        shapes = self._shapes()
        self.shape = shapes[0] if shapes else None
        self.mixed = len({s[0] for s in shapes}) > 1
        self.id_key = self._id_key()

    def owns(self, x: Exchange) -> bool:
        return x.origin == self.origin and not x.queried and x.template in (self.collection, self.item)

    def op(self, x: Exchange) -> str | None:
        return OPS.get((x.method, x.template == self.item))

    def _shapes(self) -> list[tuple[str | None, dict | None]]:
        reads = (x for x in self.mine if self.op(x) == "list" and x.status < 400)
        return [s for s in (list_shape(x.response_json) for x in reads) if s is not None]

    def records(self, x: Exchange) -> list[dict] | None:
        found = list_shape(x.response_json)
        if self.shape is None or found is None or found[0] != self.shape[0]:
            return None
        return x.response_json if found[0] is None else x.response_json[found[0]]

    def _objects_of(self, x: Exchange) -> list[dict]:
        return self.records(x) or _objects(x.response_json)

    def _id_key(self) -> str | None:
        objects = [o for x in self.mine for o in self._objects_of(x)]
        paths = {x.item_id() for x in self.mine if x.template == self.item}
        candidates = sorted({k for o in objects for k in o if _is_id_key(k)})
        return max(candidates, key=partial(_id_score, objects, paths), default=None)

    def key_of(self, record) -> str | None:
        value = record.get(self.id_key) if isinstance(record, dict) else None
        return str(value) if isinstance(value, (str, int)) and not isinstance(value, bool) else None

    def write_ident(self, x: Exchange) -> str | None:
        return self.key_of(x.response_json) if self.op(x) == "create" else x.item_id()


def _list_view(res: Resource, ident: str, x: Exchange) -> tuple[bool, object] | None:
    records = res.records(x) if x.status < 400 else None
    if records is None:
        return None
    match = [r for r in records if res.key_of(r) == ident]
    return bool(match), (match[0] if match else None)


def _item_view(x: Exchange) -> tuple[bool, object] | None:
    if x.status < 400:
        return True, x.response_json
    return (False, None) if x.status in GONE else None


def _view(res: Resource, ident: str, x: Exchange) -> tuple[bool, object] | None:
    op = res.op(x)
    if op == "list":
        return _list_view(res, ident, x)
    return _item_view(x) if op == "read" and x.item_id() == ident else None


def _touches(res: Resource, ident: str, x: Exchange) -> bool:
    return res.op(x) in WRITES and res.write_ident(x) == ident


def _window(res: Resource, ident: str, later: list[Exchange]) -> list[Exchange]:
    end = next((i for i, x in enumerate(later) if _touches(res, ident, x)), len(later))
    return later[:end]


def _views(res: Resource, ident: str, later: list[Exchange]) -> list[tuple[bool, object]]:
    return [v for v in (_view(res, ident, x) for x in _window(res, ident, later)) if v is not None]


def _has_body(record, body) -> bool:
    return isinstance(record, dict) and isinstance(body, dict) and all(record.get(k) == v for k, v in body.items())


def _created_seen(views: list, x: Exchange) -> bool:
    return any(present for present, _ in views)


def _updated_seen(views: list, x: Exchange) -> bool:
    return any(present and _has_body(record, x.request_json) for present, record in views)


def _deleted_seen(views: list, x: Exchange) -> bool:
    return any(not present for present, _ in views)


CONFIRMS = {"create": _created_seen, "update": _updated_seen, "delete": _deleted_seen}


def _item_gone(res: Resource, ident: str, window: list[Exchange]) -> bool:
    return any(res.op(y) == "read" and y.item_id() == ident and y.status in GONE for y in window)


def _conflicts(record, body) -> bool:
    return isinstance(record, dict) and isinstance(body, dict) and any(k in record and record[k] != v
                                                                         for k, v in body.items())


def _create_contradicted(res: Resource, ident: str, window: list[Exchange], x: Exchange) -> bool:
    return _item_gone(res, ident, window)


def _shown_conflict(views: list[tuple[bool, object]], body) -> bool:
    return any(present and _conflicts(record, body) for present, record in views)


def _update_contradicted(res: Resource, ident: str, window: list[Exchange], x: Exchange) -> bool:
    return _item_gone(res, ident, window) or _shown_conflict(_views(res, ident, window), x.request_json)


def _delete_contradicted(res: Resource, ident: str, window: list[Exchange], x: Exchange) -> bool:
    return any(present for present, _ in _views(res, ident, window))


CONTRADICTS = {"create": _create_contradicted, "update": _update_contradicted, "delete": _delete_contradicted}


def confirmed(res: Resource, op: str, x: Exchange, later: list[Exchange]) -> bool:
    ident = res.write_ident(x)
    if ident is None or x.status >= 400:
        return False
    return CONFIRMS[op](_views(res, ident, later), x)


def _read_problem(res: Resource, store: dict, x: Exchange) -> str | None:
    present = x.item_id() in store
    if x.status < 400:
        return None if present else "unknown-state"
    return None if x.status in GONE and not present else "error-branch"


def _create_problem(res: Resource, store: dict, x: Exchange) -> str | None:
    if x.status >= 400:
        return "error-branch"
    ident = res.key_of(x.response_json)
    return None if ident is not None and ident not in store else "create-existing"


def _write_problem(res: Resource, store: dict, x: Exchange) -> str | None:
    present = x.item_id() in store
    if x.status >= 400:
        return "error-branch" if present else None
    return None if present else "unknown-state"


def _unconfirmed(res: Resource, x: Exchange, window: list[Exchange]) -> str:
    if CONTRADICTS[res.op(x)](res, res.write_ident(x), window, x):
        return "contradicted"
    return "not-shown" if _views(res, res.write_ident(x), window) else "no-observation"


def observed(res: Resource, x: Exchange, later: list[Exchange]) -> str:
    if confirmed(res, res.op(x), x, later):
        return CONFIRMED
    return _unconfirmed(res, x, _window(res, res.write_ident(x), later))


PROBLEMS = {"read": _read_problem, "create": _create_problem, "update": _write_problem, "delete": _write_problem}


def _value_kind(value) -> str:
    if isinstance(value, bool) or not isinstance(value, (int, str)):
        return "value"
    return "integer" if isinstance(value, int) else "string"


@dataclass
class Generated:
    kinds: set = field(default_factory=set)
    observed: dict = field(default_factory=dict)
    last: object = None

    def add(self, scenario: str, value) -> None:
        self.observed.setdefault(scenario, []).append(value)
        self.kinds.add(_value_kind(value))
        self.last = value

    def kind(self) -> str:
        return next(iter(self.kinds)) if len(self.kinds) == 1 else "value"

    def entry(self, op: str, name: str) -> dict:
        kind = self.kind()
        return {"operation": op, "field": name, "kind": kind,
                "observed": [{"scenario": s, "values": v} for s, v in self.observed.items()],
                "shape": self.last if kind == "string" else None}


def _new_fields(body: dict, record: dict) -> dict:
    return {k: v for k, v in record.items() if k not in body}


def _changed_fields(prev: dict, body: dict, record: dict) -> dict:
    return {k: v for k, v in record.items() if k not in body and prev.get(k) != v}


class Walk:
    def __init__(self, res: Resource) -> None:
        self.res = res
        self.verdicts: dict[tuple[str, str, str], set[str]] = {}
        self.generated: dict[tuple[str, str], Generated] = {}
        self.initial: list[dict] = []
        self.problem: str | None = None

    def _read_records(self, x: Exchange) -> list:
        op = self.res.op(x)
        if x.status >= 400 or op not in ("list", "read"):
            return []
        if op == "list":
            return self.res.records(x) or []
        return [x.response_json] if self.res.key_of(x.response_json) == x.item_id() else []

    def _learn(self, known: dict, touched: set, x: Exchange) -> None:
        for record in self._read_records(x):
            key = self.res.key_of(record)
            if key is not None and key not in touched:
                known.setdefault(key, record)

    def initial_records(self, steps: list[Exchange]) -> list[dict]:
        known: dict[str, dict] = {}
        touched: set[str | None] = set()
        for x in steps:
            if self.res.op(x) in WRITES:
                touched.add(self.res.write_ident(x))
            else:
                self._learn(known, touched, x)
        return list(known.values())

    def note(self, op: str, scenario: str, fields: dict) -> None:
        for name, value in fields.items():
            self.generated.setdefault((op, name), Generated()).add(scenario, value)

    def _create(self, store: dict, x: Exchange) -> None:
        store[self.res.key_of(x.response_json)] = x.response_json
        if isinstance(x.request_json, dict):
            self.note("create", x.scenario, _new_fields(x.request_json, x.response_json))

    def _updated(self, prev: dict, body: dict, x: Exchange) -> dict:
        if self.res.key_of(x.response_json) is None:
            return {**prev, **body}
        self.note("update", x.scenario, _changed_fields(prev, body, x.response_json))
        return x.response_json

    def _update(self, store: dict, x: Exchange) -> None:
        if isinstance(x.request_json, dict):
            store[x.item_id()] = self._updated(store[x.item_id()], x.request_json, x)

    def _delete(self, store: dict, x: Exchange) -> None:
        store.pop(x.item_id(), None)

    def _judge(self, store: dict, op: str | None, x: Exchange) -> bool:
        if op in PROBLEMS:
            self.problem = self.problem or PROBLEMS[op](self.res, store, x)
        return op in WRITES and x.status < 400 and not self.problem

    def _changes(self, store: dict, op: str, x: Exchange) -> bool:
        if op != "update":
            return True
        prior, body = store.get(x.item_id()), x.request_json
        return isinstance(prior, dict) and isinstance(body, dict) and any(prior.get(k) != v for k, v in body.items())

    def verdict(self, x: Exchange, cause: str) -> None:
        self.verdicts.setdefault(x.endpoint_key, set()).add(cause)

    def _failed(self, op: str | None, x: Exchange) -> None:
        if op in WRITES and not self.problem:
            self.verdict(x, "failed")

    def _step(self, store: dict, steps: list[Exchange], i: int) -> None:
        x = steps[i]
        op = self.res.op(x)
        if not self._judge(store, op, x):
            self._failed(op, x)
            return
        changes = self._changes(store, op, x)
        self.verdict(x, observed(self.res, x, steps[i + 1:]) if changes else "no-change")
        getattr(self, f"_{op}")(store, x)

    def stateful_writes(self) -> set[tuple[str, str]]:
        return {(m, t) for (_, m, t), found in self.verdicts.items() if CONFIRMED in found
                and "contradicted" not in found}

    def scenario(self, scenario: str, steps: list[Exchange]) -> None:
        records = self.initial_records(steps)
        self.initial.append({"scenario": scenario, "records": records})
        store = {self.res.key_of(r): r for r in records}
        for i in range(len(steps)):
            self._step(store, steps, i)


def _ok(res: Resource, x: Exchange) -> bool:
    return x.status < 400


def _gone(res: Resource, x: Exchange) -> bool:
    return x.status in GONE


def _listed(res: Resource, x: Exchange) -> bool:
    return x.status < 400 and res.records(x) is not None


def _object_ok(res: Resource, x: Exchange) -> bool:
    return x.status < 400 and isinstance(x.response_json, dict)


def _record_ok(res: Resource, x: Exchange) -> bool:
    return x.status < 400 and res.key_of(x.response_json) is not None


OPERATION_RULES = (("list", "list", _listed, "records"), ("read", "read", _object_ok, "record"),
                   ("create", "create", _record_ok, "record"), ("update", "update", _ok, None),
                   ("delete", "delete", _ok, "body"), ("missing", "read", _gone, "body"))


def _respond(res: Resource, x: Exchange, respond: str | None) -> str:
    return respond or ("record" if res.key_of(x.response_json) is not None else "body")


def _operation(res: Resource, rule: tuple, methods: frozenset[str] = METHODS) -> dict | None:
    op, ok, respond = rule
    x = next((x for x in res.mine if res.op(x) == op and x.method in methods and ok(res, x)), None)
    if x is None:
        return None
    kind = _respond(res, x, respond)
    return {"status": x.status, "mime": x.mime, "respond": kind, "body": x.response if kind == "body" else ""}


def operations(res: Resource) -> dict:
    ops = {name: _operation(res, rule) for name, *rule in OPERATION_RULES}
    ops["missing"] = ops["missing"] or dict(NOT_FOUND)
    by_method = {m: _operation(res, ("update", _ok, None), frozenset((m,))) for m in UPDATE_METHODS}
    ops["methods"] = {m: spec for m, spec in by_method.items() if spec}
    return ops


def _mixed_status(res: Resource) -> bool:
    seen: dict[tuple[str, str | None], set] = {}
    for x in (x for x in res.mine if x.status < 400):
        seen.setdefault((x.method, res.op(x)), set()).add(x.status)
    return any(len(statuses) > 1 for statuses in seen.values())


@dataclass
class Model:
    resource: dict
    stateful: set


def _scenarios(exchanges: list[Exchange]) -> dict[str, list[Exchange]]:
    grouped: dict[str, list[Exchange]] = {}
    for x in exchanges:
        grouped.setdefault(x.scenario, []).append(x)
    return grouped


def _stateful_keys(res: Resource, ops: dict, writes: set[tuple[str, str]]) -> set:
    keys = set(writes)
    keys |= {("GET", res.collection)} if ops["list"] else set()
    keys |= {("GET", res.item)} if ops["read"] else set()
    return {(res.origin, m, t) for m, t in keys}


def _walk_all(res: Resource, scenarios: dict[str, list[Exchange]], names: list[str]) -> Walk:
    walk = Walk(res)
    for name in names:
        walk.scenario(name, [x for x in scenarios.get(name, []) if res.owns(x)])
    return walk


def _resource_entry(res: Resource, walk: Walk, ops: dict) -> dict:
    list_key, envelope = res.shape or (None, None)
    return {"resource_id": "", "origin": res.origin, "collection": res.collection, "item": res.item,
            "id_key": res.id_key, "list_key": list_key, "envelope": envelope, "initial": walk.initial,
            "operations": ops, "generated": [g.entry(op, name) for (op, name), g in walk.generated.items()]}


def _unmodelable(res: Resource) -> str | None:
    if res.id_key is None:
        return "no-id-key"
    if res.mixed:
        return "mixed-shape"
    return "mixed-status" if _mixed_status(res) else None


def _resource_cause(res: Resource, cause: str, verdicts: dict) -> dict:
    keys = {x.endpoint_key for x in res.mine if res.op(x) in WRITES} | set(verdicts)
    return {k: verdicts.get(k, set()) | {cause} for k in keys}


Causes = dict[tuple[str, str, str], set[str]]


def _modeled(res: Resource, walk: Walk) -> Model | None:
    writes = walk.stateful_writes()
    if not writes:
        return None
    ops = operations(res)
    return Model(_resource_entry(res, walk, ops), _stateful_keys(res, ops, writes))


def _walked(res: Resource, walk: Walk) -> tuple[Model | None, Causes]:
    if walk.problem:
        return None, _resource_cause(res, walk.problem, walk.verdicts)
    return _modeled(res, walk), walk.verdicts


def model(res: Resource, scenarios: dict[str, list[Exchange]], names: list[str]) -> tuple[Model | None, Causes]:
    cause = _unmodelable(res)
    if cause:
        return None, _resource_cause(res, cause, {})
    return _walked(res, _walk_all(res, scenarios, names))


def _numbered(kept: list[Model]) -> list[Model]:
    for n, m in enumerate(kept, 1):
        m.resource["resource_id"] = f"r{n}"
    return kept


def _merged(parts) -> Causes:
    merged: Causes = {}
    for part in parts:
        for key, found in part.items():
            merged.setdefault(key, set()).update(found)
    return merged


def _fit(res: Resource, scenarios: dict[str, list[Exchange]], names: list[str], dropped: set) -> tuple:
    built, causes = model(res, scenarios, names)
    if (res.origin, res.collection) in dropped:
        return None, _resource_cause(res, "replay-mismatch", causes)
    return built, causes


def models(found: Survey, names: list[str], dropped: set[tuple[str, str]]) -> tuple[list[Model], Causes]:
    scenarios = _scenarios(found.exchanges)
    fits = [_fit(Resource(*p, found.exchanges), scenarios, names, dropped) for p in collections(found.exchanges)]
    causes = _merged([side_effects(found.exchanges)] + [c for _, c in fits])
    return _numbered([m for m, _ in fits if m is not None]), causes


def _writes_ok(x: Exchange) -> bool:
    return x.method in WRITE_VERBS and x.status < 400


def _own_paths(x: Exchange) -> set[str]:
    base = _base(x) or x.template
    return {x.template, base, f"{base}/{_param(base.count('{id') + 1)}"}


class Effects:
    def __init__(self) -> None:
        self.last: dict[tuple[str, str], tuple[int, str]] = {}
        self.write: tuple[int, Exchange] | None = None
        self.found: Causes = {}

    def _changed(self, prior: tuple[int, str] | None, x: Exchange) -> bool:
        before = prior is not None and self.write is not None and prior[0] < self.write[0]
        return before and prior[1] != x.response

    def _blame(self, x: Exchange) -> None:
        write = self.write[1]
        if x.template not in _own_paths(write):
            self.found[write.endpoint_key] = {"side-effect"}

    def _read(self, i: int, x: Exchange) -> None:
        prior = self.last.get((x.origin, x.target))
        self.last[(x.origin, x.target)] = (i, x.response)
        if self._changed(prior, x):
            self._blame(x)

    def add(self, i: int, x: Exchange) -> None:
        if _writes_ok(x):
            self.write = (i, x)
        elif x.method == "GET" and x.status < 400:
            self._read(i, x)


def side_effects(exchanges: list[Exchange]) -> Causes:
    found: Causes = {}
    for steps in _scenarios(exchanges).values():
        effects = Effects()
        for i, x in enumerate(steps):
            effects.add(i, x)
        found = _merged([found, effects.found])
    return found


def _mode(found: Endpoint, key: tuple, stateful: set) -> tuple[str, str | None]:
    if key in stateful:
        return "stateful", None
    if found.usable:
        return "static-replay", STATIC_REASON
    return "unmodeled", found.reasons.most_common(1)[0][0] if found.reasons else "malformed"


def _endpoint_entry(key: tuple[str, str, str], found: Endpoint, stateful: set, replays: Counter) -> dict:
    mode, reason = _mode(found, key, stateful)
    return {"endpoint_id": found.endpoint_id, "origin": key[0], "method": key[1], "template": key[2],
            "mode": mode, "transactions": found.count, "static_replays": replays[key], "reason": reason}


def _cause(entry: dict, causes: Causes, plain: set) -> str:
    key = (entry["origin"], entry["method"], entry["template"])
    if entry["mode"] == "unmodeled":
        return "unusable"
    found = causes.get(key, set())
    first = next((c for c in WITHHELD if c in found), None)
    return first or ("no-collection" if key in plain else "queried")


def _withheld_entry(entry: dict, cause: str) -> dict:
    reason, hint = WITHHELD[cause]
    return {"endpoint": entry["endpoint_id"], "origin": entry["origin"], "method": entry["method"],
            "template": entry["template"], "reason": reason, "cause": cause, "hint": hint}


def _withholds(entry: dict) -> bool:
    return entry["method"] in WRITE_VERBS and entry["mode"] != "stateful"


def withheld(found: Survey, endpoints: list[dict], causes: Causes) -> list[dict]:
    plain = {x.endpoint_key for x in found.exchanges if not x.queried}
    return [_withheld_entry(e, _cause(e, causes, plain)) for e in endpoints if _withholds(e)]


def _endpoints(found: Survey, stateful: set) -> list[dict]:
    replays = Counter(x.endpoint_key for x in found.exchanges if x.endpoint_key not in stateful or x.queried)
    return [_endpoint_entry(key, ep, stateful, replays) for key, ep in found.endpoints.items()]


def coverage(found: Survey, stateful: set, causes: Causes) -> dict:
    endpoints = _endpoints(found, stateful)
    counts = Counter(e["mode"] for e in endpoints)
    return {"endpoints": endpoints, "exclusions": found.exclusions, "counts": {m: counts[m] for m in MODES},
            "withheld": withheld(found, endpoints, causes)}


def _static_entry(entries: dict, found: Survey, x: Exchange) -> dict:
    return entries.setdefault((x.origin, x.method, x.target), {
        "endpoint": found.endpoints[x.endpoint_key].endpoint_id, "origin": x.origin, "method": x.method,
        "target": x.target, "responses": []})


def _static_response(x: Exchange) -> dict:
    return {"scenario": x.scenario, "status": x.status, "mime": x.mime, "body": x.response}


def static_entries(found: Survey, stateful: set) -> list[dict]:
    entries: dict[tuple[str, str, str], dict] = {}
    for x in (x for x in found.exchanges if x.endpoint_key not in stateful or x.queried):
        _static_entry(entries, found, x)["responses"].append(_static_response(x))
    return list(entries.values())


def _step(x: Exchange) -> dict:
    return {"origin": x.origin, "method": x.method, "target": x.target, "mime": x.request_mime, "body": x.request,
            "expect": {"status": x.status, "mime": x.mime, "body": x.response}}


def _row(step: dict, state: str, reason: str | None = None, check: dict | None = None) -> dict:
    return {"index": step["index"], "action": step["action"], "state": state, "reason": reason, "check": check}


def _checked(step: dict, fate: Fate) -> dict:
    return _row(step, CHECKED, None, {"step": fate.position, "status": fate.status})


def _lost(fate: Fate) -> bool:
    return fate.reason is not None and fate.reason not in WALL_REASONS


def _replayed(fate: Fate) -> bool:
    return fate.reason is None


def _unreplayed(step: dict, fates: list[Fate], empty: tuple[str, str]) -> dict:
    return _row(step, *(empty if not fates else (EXCLUDED, fates[0].reason)))


def _judged(step: dict, fates: list[Fate], empty: tuple[str, str]) -> dict:
    blocked, kept = next(filter(_lost, fates), None), next(filter(_replayed, fates), None)
    if blocked is not None:
        return _row(step, MISSING, blocked.reason)
    return _checked(step, kept) if kept is not None else _unreplayed(step, fates, empty)


def _assert_fates(inputs: dict, fates: list[Fate]) -> list[Fate]:
    found = [f for f in fates if inputs["request"] in f.url and f.status == inputs["status"]]
    kept = [f for f in found if f.reason is None]
    return kept[:1] or found


def _http_row(step: dict, inputs: dict, fates: list[Fate]) -> dict:
    if "status" not in inputs:
        return _row(step, MISSING, "not-recorded")
    return _judged(step, _assert_fates(inputs, fates), (MISSING, "not-recorded"))


def _step_fates(step: dict, fates: list[Fate]) -> list[Fate]:
    seqs = set(((step.get("evidence") or {}).get("http") or []))
    return [f for f in fates if f.seq in seqs or f.step == step["index"]]


def _evidence_lost(step: dict) -> bool:
    return bool((step.get("evidence") or {}).get("failures"))


def _not_passed(step: dict) -> bool:
    return step["status"] != "passed"


STEP_PROBLEMS = ((_not_passed, "step-not-passed"), (_evidence_lost, "evidence-lost"))


def _http_inputs(step: dict) -> dict | None:
    inputs = step.get("inputs") or {}
    return inputs if step["action"] == "assert" and isinstance(inputs.get("request"), str) else None


def _classified(step: dict, fates: list[Fate]) -> dict:
    inputs = _http_inputs(step)
    if inputs is not None:
        return _http_row(step, inputs, fates)
    empty = (EXCLUDED, BROWSER_ACTION) if step["action"] in BROWSER_ACTIONS else (MISSING, "not-recorded")
    return _judged(step, _step_fates(step, fates), empty)


def classify(step: dict, fates: list[Fate]) -> dict:
    problem = next((reason for check, reason in STEP_PROBLEMS if check(step)), None)
    return _row(step, MISSING, problem) if problem else _classified(step, fates)


def _losses(capture: dict) -> dict:
    counts = {k: capture.get(k) for k in ("dropped", "lost")}
    found = {k: v if isinstance(v, int) and not isinstance(v, bool) and v > 0 else 0 for k, v in counts.items()}
    return {**found, "failures": len(_list(capture, "failures"))}


def _scenario_entry(name: str, source: Source, exchanges: list[Exchange], fates: list[Fate]) -> dict:
    checks = [classify(s, fates) for s in source.steps or []]
    return {"scenario_id": name, "units": sorted(set(source.units)), "capture": _losses(source.capture),
            "steps": [_step(x) for x in exchanges], "checks": checks}


def _scenario_entries(found: Survey, names: list[str], sources: list[Source]) -> list[dict]:
    grouped = _scenarios(found.exchanges)
    return [_scenario_entry(n, s, grouped.get(n, []), found.fates.get(n, [])) for n, s in zip(names, sources)]


@dataclass(frozen=True)
class Draft:
    found: Survey
    names: list[str]
    sources: list[Source]
    created: str

    def bundle(self, dropped: set[tuple[str, str]]) -> dict:
        (kept, causes), found = models(self.found, self.names, dropped), self.found
        stateful = set().union(*map(attrgetter("stateful"), kept))
        return {"format": FORMAT, "created": self.created, "origins": list(found.origins.values()) or ["origin-1"],
                "resources": list(map(attrgetter("resource"), kept)), "static": static_entries(found, stateful),
                "coverage": coverage(found, stateful, causes),
                "scenarios": _scenario_entries(found, self.names, self.sources)}


def _fitted(draft: Draft, misses) -> dict:
    dropped: set[tuple[str, str]] = set()
    while True:
        bundle = draft.bundle(dropped)
        missed = misses(bundle) - dropped
        if not missed:
            return bundle
        dropped |= missed


def make_bundle(sources: list[Source], created: str, misses) -> dict:
    names = [f"scenario-{n}" for n in range(1, len(sources) + 1)]
    return _fitted(Draft(survey(list(map(attrgetter("capture"), sources)), names), names, sources, created), misses)


def serialize(bundle: dict) -> bytes:
    return (json.dumps(bundle, indent=2, ensure_ascii=True) + "\n").encode("ascii")


def stateful_routes(resource: dict) -> list[tuple[str, str, str]]:
    return [(method, resource[part], op) for method, part, op in ROUTES]


def route_map(bundle: dict) -> dict[tuple[str, str, str], tuple[dict, str]]:
    return {(r["origin"], m, t): (r, op) for r in bundle["resources"] for m, t, op in stateful_routes(r)}


def _route_error(routes: dict, endpoint: dict) -> str | None:
    if endpoint["mode"] != "stateful":
        return None
    found = routes.get((endpoint["origin"], endpoint["method"], endpoint["template"]))
    if found is None:
        return f"endpoint {endpoint['endpoint_id']} is stateful but no resource serves it"
    resource, op = found
    needs = (op, "missing") if op in ITEM_OPS else (op,)
    absent = [n for n in needs if resource["operations"][n] is None]
    return f"endpoint {endpoint['endpoint_id']} is stateful but has no {absent[0]} operation" if absent else None


def _check_errors(scenario: dict) -> list[str]:
    targets = [c["check"]["step"] for c in scenario["checks"] if c["check"]]
    return [f"scenario {scenario['scenario_id']} has a check of step {n}, which it does not replay"
            for n in targets if n >= len(scenario["steps"])]


def _row_error(scenario: dict, row: dict) -> str | None:
    checked = row["state"] == CHECKED
    if checked == (row["check"] is not None) and checked == (row["reason"] is None):
        return None
    return f"scenario {scenario['scenario_id']} step {row['index']} is {row['state']} with the wrong check or reason"


def _row_errors(scenario: dict) -> list[str]:
    return [e for e in (_row_error(scenario, r) for r in scenario["checks"]) if e]


RESPONDS = {"list": ("records",), "read": ("record",), "create": ("record",), "update": ("record", "body"),
            "delete": ("body",), "missing": ("body",)}


def _operation_specs(resource: dict) -> list[tuple[str, dict]]:
    ops = resource["operations"]
    named = [(name, ops[name]) for name in RESPONDS if ops[name] is not None]
    return named + [("update", spec) for spec in (ops.get("methods") or {}).values() if spec is not None]


def _resource_errors(resource: dict) -> list[str]:
    rid = resource["resource_id"]
    errors = [f"resource {rid} has a list_key and no envelope, or an envelope and no list_key"
              ] if (resource["list_key"] is None) != (resource["envelope"] is None) else []
    return errors + [f"resource {rid} answers {name} with {spec['respond']}" for name, spec in _operation_specs(resource)
                     if spec["respond"] not in RESPONDS[name]]


def _serves(endpoint: dict | None, entry: dict) -> bool:
    if endpoint is None or (endpoint["origin"], endpoint["method"]) != (entry["origin"], entry["method"]):
        return False
    return _template_re(endpoint["template"]).fullmatch(_path(entry["target"])) is not None


def _static_error(endpoints: dict, entry: dict) -> str | None:
    if _serves(endpoints.get(entry["endpoint"]), entry):
        return None
    where = f"{entry['method']} {entry['target']}"
    return f"the static entry of {where} names no endpoint of its origin, method and path"


def _static_errors(bundle: dict) -> list[str]:
    endpoints = {e["endpoint_id"]: e for e in bundle["coverage"]["endpoints"]}
    return [e for e in (_static_error(endpoints, s) for s in bundle["static"]) if e]


def _repeated(kind: str, values) -> list[str]:
    return [f"the bundle repeats the {kind} {v}" for v, n in sorted(Counter(values).items()) if n > 1]


def _scenario_refs(bundle: dict) -> set:
    found = {r["scenario"] for s in bundle["static"] for r in s["responses"]}
    found |= {x["scenario"] for x in bundle["coverage"]["exclusions"]}
    found |= {i["scenario"] for r in bundle["resources"] for i in r["initial"]}
    return found | {o["scenario"] for r in bundle["resources"] for g in r["generated"] for o in g["observed"]}


def _origin_refs(bundle: dict) -> set:
    parts = (bundle["coverage"]["endpoints"], bundle["static"], bundle["resources"],
             [x for s in bundle["scenarios"] for x in s["steps"]])
    return {item["origin"] for part in parts for item in part}


def _identity_errors(bundle: dict) -> list[str]:
    ids = [s["scenario_id"] for s in bundle["scenarios"]]
    errors = _repeated("scenario id", ids) + _repeated("endpoint id", (e["endpoint_id"] for e in
                                                                       bundle["coverage"]["endpoints"]))
    errors += [f"the bundle names the unknown scenario {s}" for s in sorted(_scenario_refs(bundle) - set(ids))]
    return errors + [f"the bundle names the unknown origin {o}" for o in sorted(_origin_refs(bundle) -
                                                                                 set(bundle["origins"]))]


def _withheld_error(endpoints: dict, entry: dict) -> str | None:
    found = endpoints.get(entry["endpoint"])
    same = found is not None and all(found[k] == entry[k] for k in ("origin", "method", "template"))
    if same and _withholds(found) and WITHHELD[entry["cause"]] == (entry["reason"], entry["hint"]):
        return None
    return f"the withheld entry of endpoint {entry['endpoint']} does not match a withheld write or its cause"


def _listed_errors(endpoints: dict, entries: list[dict]) -> list[str]:
    errors = [e for e in (_withheld_error(endpoints, w) for w in entries) if e]
    return errors + _repeated("withheld endpoint", (w["endpoint"] for w in entries))


def _unlisted_errors(endpoints: dict, entries: list[dict]) -> list[str]:
    listed = {w["endpoint"] for w in entries}
    return [f"the withheld list lacks the write endpoint {i}" for i, e in endpoints.items()
            if _withholds(e) and i not in listed]


def _withheld_errors(coverage_: dict) -> list[str]:
    if "withheld" not in coverage_:
        return []
    endpoints = {e["endpoint_id"]: e for e in coverage_["endpoints"]}
    return _listed_errors(endpoints, coverage_["withheld"]) + _unlisted_errors(endpoints, coverage_["withheld"])


def reference_errors(bundle: dict) -> list[str]:
    errors = [e for e in map(partial(_route_error, route_map(bundle)), bundle["coverage"]["endpoints"]) if e]
    errors += _withheld_errors(bundle["coverage"])
    errors += [e for r in bundle["resources"] for e in _resource_errors(r)] + _static_errors(bundle)
    errors += _identity_errors(bundle)
    return errors + [e for s in bundle["scenarios"] for e in _check_errors(s) + _row_errors(s)]


def schema_errors(bundle) -> list[str]:
    return schema.validate(bundle, state.load_schema(SCHEMA)) or reference_errors(bundle)


def _strip(value):
    if isinstance(value, dict):
        return {MARKER.sub("", k): _strip(v) for k, v in value.items()}
    if isinstance(value, list):
        return [_strip(v) for v in value]
    return MARKER.sub("", value) if isinstance(value, str) else value


def _lists_differ(before: list, after: list) -> bool:
    return len(before) != len(after) or any(map(_differs, before, after))


def _dicts_differ(before: dict, after: dict) -> bool:
    return list(before) != list(after) or _lists_differ(list(before.values()), list(after.values()))


def _differs(before, after) -> bool:
    if isinstance(before, dict) and isinstance(after, dict):
        return _dicts_differ(before, after)
    if isinstance(before, list) and isinstance(after, list):
        return _lists_differ(before, after)
    return before != "" and before != after


def redaction_leaks(expanded: dict, declared: list[str]) -> bool:
    plain = _strip(expanded)
    result = redact.Redactor(declared).json(plain)
    return result.suppressed or _differs(plain, result.data)


def _decoded(text):
    value = parsed(text) if isinstance(text, str) and text.strip() else UNPARSED
    return text if value is UNPARSED else value


def expand(value):
    if isinstance(value, dict):
        return {k: _decoded(v) if k == "body" else expand(v) for k, v in value.items()}
    if isinstance(value, list):
        return [expand(v) for v in value]
    return value


def _keys(node) -> list[str]:
    return [k for n in _walk(node) if isinstance(n, dict) for k in n]


def _leaves(node) -> list:
    return [v for v in _walk(node) if not isinstance(v, (dict, list)) and v is not None]


def _query_only(entry: dict) -> dict:
    return {**entry, "target": request_target(entry["target"])[1]}


def value_view(expanded: dict) -> dict:
    endpoints = [{**e, "template": ""} for e in expanded["coverage"]["endpoints"]]
    return {**expanded, "coverage": {**expanded["coverage"], "endpoints": endpoints},
            "resources": [{**r, "collection": "", "item": ""} for r in expanded["resources"]],
            "static": list(map(_query_only, expanded["static"])),
            "scenarios": [{**c, "steps": list(map(_query_only, c["steps"]))} for c in expanded["scenarios"]]}


def _path(value: str) -> str:
    return request_target(value)[0]


@dataclass
class Scopes:
    groups: dict = field(default_factory=dict)

    def add(self, scope, texts) -> None:
        self.groups.setdefault(frozenset(scope), []).extend(t for t in texts if isinstance(t, str))


def _endpoint_of(bundle: dict, origin: str, method: str, path: str) -> set:
    found = (e for e in bundle["coverage"]["endpoints"] if (e["origin"], e["method"]) == (origin, method)
             and _template_re(e["template"]).fullmatch(path))
    return {(method, e["template"]) for e in found}


def _template_re(template: str) -> re.Pattern:
    parts = ("[^/]+" if seg.startswith("{id") and seg.endswith("}") else re.escape(seg) for seg in template.split("/"))
    return re.compile("/".join(parts))


def _endpoint_scopes(scopes: Scopes, expanded: dict) -> None:
    for e in expanded["coverage"]["endpoints"]:
        scopes.add({(e["method"], e["template"])}, [e["template"]])


def _resource_scopes(scopes: Scopes, expanded: dict) -> None:
    for resource in expanded["resources"]:
        routes = {(m, t) for m, t, _ in stateful_routes(resource)}
        names = [resource["collection"], resource["item"], resource["id_key"], resource["list_key"]]
        scopes.add(routes, names + [g["field"] for g in resource["generated"]] + _keys(resource))


def _static_scopes(scopes: Scopes, expanded: dict) -> None:
    endpoints = {e["endpoint_id"]: e for e in expanded["coverage"]["endpoints"]}
    for entry in expanded["static"]:
        found = endpoints[entry["endpoint"]]
        scopes.add({(found["method"], found["template"])}, [_path(entry["target"])] + _keys(entry["responses"]))


def _step_scopes(scopes: Scopes, expanded: dict) -> None:
    for step in (s for c in expanded["scenarios"] for s in c["steps"]):
        scope = _endpoint_of(expanded, step["origin"], step["method"], _path(step["target"]))
        scopes.add(scope, [_path(step["target"])] + _keys(step))


SCOPE_BUILDERS = (_endpoint_scopes, _resource_scopes, _static_scopes, _step_scopes)


def name_scopes(expanded: dict) -> Scopes:
    scopes = Scopes()
    for build_scopes in SCOPE_BUILDERS:
        build_scopes(scopes, expanded)
    return scopes


ROUTE_RE = re.compile(r"^(?:([A-Z]{1,16})\s+)?(/[^\s?#]*)")


def route_of(name: str) -> tuple[str | None, list[str]] | None:
    found = ROUTE_RE.match(name.strip())
    return (found.group(1), found.group(2).split("/")) if found else None


def _param_segment(seg: str) -> bool:
    return seg.startswith(("{", ":", "<")) or seg == "*"


def _segment_hits(declared: str, template: str) -> bool:
    return declared.casefold() == template.casefold() or (_param_segment(declared) and template.startswith("{id"))


def route_hits(route: tuple[str | None, list[str]], method: str, template: str) -> bool:
    parts = template.split("/")
    same = route[0] in (None, method) and len(route[1]) == len(parts)
    return same and all(map(_segment_hits, route[1], parts))


@dataclass(frozen=True)
class Approval:
    routes: tuple
    names: frozenset[str]

    def covers(self, scope: frozenset) -> bool:
        return any(route_hits(r, m, t) for r in self.routes for m, t in scope)


def _contract_items(spec) -> list[dict]:
    contract = spec.get("public_contract") if isinstance(spec, dict) else None
    return [i for i in contract if isinstance(i, dict)] if isinstance(contract, list) else []


def _route_item(item: dict) -> bool:
    return item.get("kind") == "http-route" and isinstance(item.get("name"), str)


def _routes(spec) -> tuple:
    found = (route_of(i["name"]) for i in _contract_items(spec) if _route_item(i))
    return tuple(r for r in found if r)


def _approval(spec) -> Approval:
    return Approval(_routes(spec), frozenset(app_scan.public_names(spec)))


def approvals(t: Task) -> list[Approval]:
    items = app_handoff.read_package(t).get("items") or []
    return [_approval(authority.trusted(t, t.k / "handoff" / item["file"]).doc) for item in items]


def declared_for(found: list[Approval], scope: frozenset) -> frozenset[str]:
    return frozenset().union(*(a.names for a in found if a.covers(scope)))


def _scope_findings(wall, declared: frozenset[str], approved: frozenset[str], texts: list[str]) -> list[Finding]:
    scan = app_scan.Scan(wall, frozenset(), declared & approved, declared - approved)
    scan.text("\n".join(sorted(set(texts))), app_scan.DATA_RULES, True)
    return scan.findings()


def _scoped_findings(wall, found: list[Approval], approved: frozenset[str], groups: dict) -> list[Finding]:
    return list(chain.from_iterable(_scope_findings(wall, declared_for(found, scope), approved, texts)
                                    for scope, texts in groups.items()))


def _name_findings(t: Task, wall, expanded: dict) -> list[Finding]:
    approved, problem = app_scan.approved_public_names(t)
    out = [Finding("public-names", problem, "block")] if problem else []
    return out + _scoped_findings(wall, approvals(t), approved, name_scopes(expanded).groups)


def _value_findings(wall, expanded: dict) -> list[Finding]:
    scan = app_scan.Scan(wall, frozenset())
    scan.data(_leaves(value_view(expanded)))
    for mapping in (n for n in _walk(expanded) if isinstance(n, dict)):
        scan.fields(mapping)
    return scan.findings()


def _carries_source(node) -> bool:
    if not (isinstance(node, dict) and "mime" in node and isinstance(node.get("body"), str)):
        return False
    return source_body(node["mime"], "", node["body"]) or not data_body(node["body"], node["mime"], "method" in node)


def _source_findings(bundle: dict) -> list[Finding]:
    paths = [_path(s["target"]) for s in bundle["static"]] + [_path(s["target"]) for c in bundle["scenarios"]
                                                               for s in c["steps"]]
    if any(map(_carries_source, _walk(bundle))) or any(p.lower().endswith(SOURCE_SUFFIXES) for p in paths):
        return [Finding("source-body", "a body of a script, style, HTML, source map or other non-JSON type is in the "
                        "bundle", "block")]
    return []


def _unique(findings: list[Finding]) -> list[Finding]:
    return list({f.check: f for f in reversed(findings)}.values())[::-1]


def _scan_findings(t: Task, expanded: dict) -> list[Finding]:
    wall = app_scan.load_wall(t)
    return _name_findings(t, wall, expanded) + _value_findings(wall, expanded)


def _redaction_findings(expanded: dict, declared: list[str]) -> list[Finding]:
    if redaction_leaks(expanded, declared):
        return [Finding("secret", "the redaction engine still finds a secret in the bundle", "block")]
    return []


def leak_findings(t: Task, bundle: dict, declared: list[str]) -> list[Finding]:
    expanded = expand(bundle)
    found = _scan_findings(t, expanded) + _source_findings(bundle)
    return _unique(found + _redaction_findings(expanded, declared))


def _valid(bundle) -> dict:
    errors = schema_errors(bundle)
    if errors:
        raise state.SchemaFailure(f"the stand-in bundle fails {SCHEMA}.schema.json: {'; '.join(errors[:5])}")
    return bundle


def _sized(data: bytes) -> bytes:
    if len(data) > BUNDLE_LIMIT:
        raise TaskError(f"refused: the stand-in bundle is {len(data)} bytes; every reader accepts at most "
                        f"{BUNDLE_LIMIT} bytes")
    return data


def draft_path(t: Task):
    return t.d / BUNDLE_REL


def publish_path(t: Task):
    return t.k / BUNDLE_REL


def rejected_path(t: Task):
    return t.c / REJECTED_REL


def _report(t: Task, data: bytes, bundle: dict, findings: list[Finding]) -> dict:
    where = {"draft": None, "rejected": str(rejected_path(t))} if findings else {"draft": str(draft_path(t)),
                                                                                  "rejected": None}
    return {**where, "bundle": None, "sha256": hashlib.sha256(data).hexdigest(), "coverage": bundle["coverage"],
            "findings": [{"check": f.check, "detail": f.detail} for f in findings]}


def _build_record_path(t: Task):
    return state.private_root(state.authority_root(t)) / BUILD_RECORD


def declared_sha256(declared: list[str]) -> str:
    return hashlib.sha256(json.dumps(sorted(set(declared))).encode("utf-8")).hexdigest()


def _step_claim(bundle: dict, step: dict) -> list:
    templates = sorted(t for _, t in _endpoint_of(bundle, step["origin"], step["method"], _path(step["target"])))
    return [step["origin"], step["method"], step["expect"]["status"], templates]


def _claim(bundle: dict, scenario: dict) -> dict:
    steps = [_step_claim(bundle, x) for x in scenario["steps"]]
    return {"scenario_id": scenario["scenario_id"], "units": scenario["units"], "capture": scenario["capture"],
            "checks": scenario["checks"], "steps": steps}


def claims_sha256(bundle: dict) -> str:
    claims = [_claim(bundle, s) for s in bundle["scenarios"]]
    return hashlib.sha256(json.dumps(claims, sort_keys=True).encode("utf-8")).hexdigest()


def _record_build(t: Task, status: str, declared: list[str] | None, bundle: dict | None = None) -> None:
    task.write_json(_build_record_path(t), {
        "state": status, "recorded": task.now(),
        "declared_sha256": None if declared is None else declared_sha256(declared),
        "claims_sha256": None if bundle is None else claims_sha256(bundle)})


def build_record(t: Task) -> dict:
    path = _build_record_path(t)
    doc = task.read_json(path) if path.is_file() and not path.is_symlink() else None
    return doc if isinstance(doc, dict) else {}


def withdraw(t: Task) -> None:
    authority.record(t, publish_path(t), None)
    _record_build(t, "pending", None)
    draft_path(t).unlink(missing_ok=True)
    rejected_path(t).unlink(missing_ok=True)


def _write(t: Task, root, rel: str, data: bytes) -> None:
    (root / rel).parent.mkdir(mode=0o700, exist_ok=True)
    runner.write_under(root, rel, data)


def _keep(t: Task, data: bytes, findings: list[Finding], declared: list[str], bundle: dict) -> None:
    if findings:
        _write(t, t.c, REJECTED_REL, data)
    else:
        _write(t, t.d, BUNDLE_REL, data)
    _record_build(t, "rejected" if findings else "built", declared, bundle)


def _build(t: Task, inputs: tuple[list[str], list[str]], secrets_file: str | None, misses) -> tuple[int, dict]:
    withdraw(t)
    declared = redact.load_secrets_file(secrets_file)
    bundle = _valid(make_bundle(load_captures(t, *inputs), task.now(), misses))
    data = _sized(serialize(bundle))
    report = _report(t, data, bundle, leak_findings(t, bundle, declared))
    _keep(t, data, report["findings"], declared, bundle)
    return (1 if report["findings"] else 0), report


def active_roles(workers: list[dict]) -> list[dict]:
    return [w for w in workers if w["state"] == "running"]


def _require_idle(t: Task) -> None:
    active = active_roles(app_roles.workers(t))
    if active:
        names = ", ".join(f"{w['role']} {w['id']}" for w in active)
        raise TaskError(f"refused: task {t.id} has {len(active)} active role(s): {names}; a build changes "
                        f"{DRAFT_KEY}, which a role result checks; wait until recreate status shows no active role, "
                        "then build again")


def build(t: Task, inputs: tuple[list[str], list[str]], secrets_file: str | None, misses) -> tuple[int, dict]:
    with state.transition(t), app_handoff.package_lock(t):
        _require_idle(t)
        return _build(t, inputs, secrets_file, misses)


def sanitized_digest(t: Task) -> str | None:
    ends = [w for w in app_roles.workers(t) if w.get("role") == "sanitizer" and w.get("unit") == SANITIZER_UNIT
            and w.get("state") == "done"]
    last = max(ends, key=itemgetter("ended_at"), default={})
    digests = last.get("draft_sha256")
    return digests.get(DRAFT_KEY) if isinstance(digests, dict) else None


def _parsed(data: bytes) -> dict:
    bundle = _json(utf8(data))
    if not isinstance(bundle, dict):
        raise TaskError(f"refused {DRAFT_KEY}: it is not a JSON object in UTF-8 without a repeated member")
    return _valid(bundle)


def _same_claims(t: Task, bundle: dict) -> dict:
    if build_record(t).get("claims_sha256") != claims_sha256(bundle):
        raise TaskError(f"refused {DRAFT_KEY}: it changes the units, capture losses, checks, or the origin, method, "
                        "status or endpoint template of a step of a scenario that standin build recorded; a sanitizer "
                        "changes wire data only, and a route rename needs a new capture; run standin build again")
    return bundle


def _checked_draft(t: Task) -> bytes:
    app_handoff.require_gate1_approved(t)
    data = runner.read_under(t.d, BUNDLE_REL, BUNDLE_LIMIT)
    if sanitized_digest(t) != hashlib.sha256(data).hexdigest():
        raise TaskError(f"refused {DRAFT_KEY}: no done sanitizer of unit {SANITIZER_UNIT} ended on these bytes; "
                        "run the sanitizer on the draft, then publish")
    return data


def _declared(t: Task, secrets_file: str | None) -> list[str]:
    record = build_record(t)
    if record.get("state") != "built":
        raise TaskError(f"refused {DRAFT_KEY}: the last standin build is {record.get('state') or 'not run'}, not "
                        "built; run recreate standin build again")
    declared = redact.load_secrets_file(secrets_file)
    if record.get("declared_sha256") != declared_sha256(declared):
        raise TaskError("refused: publish needs the same declared secrets as the last standin build; give the same "
                        "--secrets-file to both")
    return declared


def _commit(t: Task, data: bytes, report: dict) -> tuple[int, dict]:
    leaked = bool(report["findings"])
    authority.record(t, publish_path(t), None if leaked else data)
    return (1, report) if leaked else (0, {**report, "bundle": str(publish_path(t))})


def _publish(t: Task, secrets_file: str | None) -> tuple[int, dict]:
    if app_domain.halted(t):
        raise TaskError(f"refused: task {t.id} has an unresolved task-level domain incident in "
                        "C/contaminated/incidents/; recreate status shows the halt")
    declared = _declared(t, secrets_file)
    data = _checked_draft(t)
    bundle = _same_claims(t, _parsed(data))
    report = _report(t, data, bundle, leak_findings(t, bundle, declared))
    return _commit(t, data, {**report, "draft": str(draft_path(t)), "rejected": None})


def publish(t: Task, secrets_file: str | None) -> tuple[int, dict]:
    with state.transition(t), app_handoff.package_lock(t):
        try:
            return _publish(t, secrets_file)
        except (TaskError, state.SchemaFailure):
            authority.record(t, publish_path(t), None)
            raise
