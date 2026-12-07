from __future__ import annotations

import hashlib
import json
import re
from collections import Counter
from dataclasses import dataclass, field
from functools import cached_property, partial
from urllib.parse import urlsplit

from .. import index, schema, task
from ..scan import Finding
from ..task import Task, TaskError
from . import app_scan, redact, runner, state

FORMAT = "standin-bundle/1"
SCHEMA = "standin-bundle"
CAPTURE_SCHEMA = "web-capture"
SCENARIO_SCHEMA = "scenario"
CAPTURE_LIMIT = 64 << 20
BUNDLE_REL = "standin/bundle.json"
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
OPS = {("GET", False): "list", ("POST", False): "create", ("GET", True): "read", ("PUT", True): "update",
       ("PATCH", True): "update", ("DELETE", True): "delete"}
WEBSOCKET = "WEBSOCKET"
MIME_LIMIT = 256
STATIC_REASON = "no confirmed write models this endpoint; recorded responses replay in order"
NOT_FOUND = {"status": 404, "mime": "application/json", "respond": "body", "body": '{"error": "not_found"}'}


def _json(text):
    try:
        return json.loads(text)
    except (TypeError, ValueError, RecursionError):
        return None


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

    @property
    def path(self) -> str:
        return urlsplit(self.target).path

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


def _read_valid(t: Task, rel: str, kind: str, flag) -> dict:
    data = _json(runner.read_under(t.c, rel, CAPTURE_LIMIT))
    problem = flag(data)
    if problem:
        raise TaskError(f"refused {rel}: it is not redacted ({problem}); run recreate redact on it first")
    errors = schema.validate(data, state.load_schema(kind))
    if errors:
        raise TaskError(f"refused {rel}: it fails {kind}.schema.json: {'; '.join(errors[:5])}")
    return data


def _load_capture(t: Task, given: str) -> dict:
    return _read_valid(t, runner.relative_to(t.c, given), CAPTURE_SCHEMA, unresolved_flag)


def _scenario_flag(scenario) -> str | None:
    return None if not _not_redacted(scenario) else "the scenario has no redaction record with redacted: true"


def _scenario_capture(t: Task, given: str) -> dict:
    scenario = _read_valid(t, runner.relative_to(t.c, given), SCENARIO_SCHEMA, _scenario_flag)
    return _read_valid(t, scenario["capture"], CAPTURE_SCHEMA, unresolved_flag)


def load_captures(t: Task, captures: list[str], scenarios: list[str]) -> list[dict]:
    return [_load_capture(t, p) for p in captures] + [_scenario_capture(t, p) for p in scenarios]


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
    return Url(f"{SCHEMES[parts.scheme.lower()]}://{host}", parts.path or "/", parts.query)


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


def _unusable(row: dict, method: str) -> str | None:
    if method not in METHODS:
        return "unsupported-method"
    if not _status_ok(row.get("status")):
        return "no-response"
    problems = (_body_problem(row.get(k)) for k in ("request_body", "response_body"))
    return next((p for p in problems if p), None)


def _seq(row: dict, position: int) -> int:
    seq = row.get("seq")
    return seq if isinstance(seq, int) and not isinstance(seq, bool) and seq >= 1 else position


def _method(row: dict) -> str | None:
    method = row.get("method")
    upper = method.upper() if isinstance(method, str) else ""
    return upper if METHOD_RE.match(upper) else None


def _mime(value) -> str | None:
    return value[:MIME_LIMIT] if isinstance(value, str) else None


class Survey:
    def __init__(self, ids: frozenset[str]) -> None:
        self.ids = ids
        self.scenario = ""
        self.origins: dict[str, str] = {}
        self.endpoints: dict[tuple[str, str, str], Endpoint] = {}
        self.exclusions: list[dict] = []
        self.exchanges: list[Exchange] = []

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
            self.exclude(seq, method or "", "malformed" if method is None else "bad-url")
            return
        self._add_request(seq, method, url, row)

    def _add_request(self, seq: int, method: str, url: Url, row: dict) -> None:
        reason = _unusable(row, method)
        self.endpoint(method, url).tally(reason)
        if reason:
            self.exclude(seq, method, reason)
        else:
            self.exchanges.append(self._exchange(seq, method, url, row))

    def _exchange(self, seq: int, method: str, url: Url, row: dict) -> Exchange:
        return Exchange(self.scenario, seq, method, self.origins[url.origin], url.target, template(url.path, self.ids),
                        row["status"], _mime(row.get("mime")), _header(row.get("request_headers"), "content-type"),
                        _body_text(row.get("request_body")), _body_text(row.get("response_body")) or "")

    def add_frame(self, position: int, row: dict) -> None:
        url = split_url(row.get("url"), WS_SCHEMES)
        if url is None:
            self.exclude(_seq(row, position), WEBSOCKET, "bad-url")
        else:
            self.endpoint(WEBSOCKET, url).reasons["websocket"] += 1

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
    found = {(x.origin, _base(x)): None for x in exchanges if _base(x)}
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
        self.shape = self._shape()
        self.id_key = self._id_key()

    def owns(self, x: Exchange) -> bool:
        return x.origin == self.origin and x.template in (self.collection, self.item)

    def op(self, x: Exchange) -> str | None:
        return OPS.get((x.method, x.template == self.item))

    def _shape(self) -> tuple[str | None, dict | None] | None:
        reads = (x for x in self.mine if self.op(x) == "list" and x.status < 400)
        shapes = (list_shape(x.response_json) for x in reads)
        return next((s for s in shapes if s is not None), None)

    def records(self, x: Exchange) -> list[dict] | None:
        value = x.response_json
        if self.shape is None or list_shape(value) is None:
            return None
        return value if self.shape[0] is None else value.get(self.shape[0])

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


def _list_view(res: Resource, ident: str, x: Exchange) -> tuple[bool, object] | None:
    records = res.records(x)
    if records is None:
        return None
    match = [r for r in records if res.key_of(r) == ident]
    return bool(match), (match[0] if match else None)


def _view(res: Resource, ident: str, x: Exchange) -> tuple[bool, object] | None:
    op = res.op(x)
    if op == "list":
        return _list_view(res, ident, x)
    return (x.status < 400, x.response_json) if op == "read" and x.item_id() == ident else None


def _views(res: Resource, ident: str, later: list[Exchange]) -> list[tuple[bool, object]]:
    return [v for v in (_view(res, ident, x) for x in later) if v is not None]


def _has_body(record, body) -> bool:
    return isinstance(record, dict) and isinstance(body, dict) and all(record.get(k) == v for k, v in body.items())


def _created_seen(views: list, x: Exchange) -> bool:
    return any(present for present, _ in views)


def _updated_seen(views: list, x: Exchange) -> bool:
    return any(present and _has_body(record, x.request_json) for present, record in views)


def _deleted_seen(views: list, x: Exchange) -> bool:
    return any(not present for present, _ in views)


CONFIRMS = {"create": _created_seen, "update": _updated_seen, "delete": _deleted_seen}


def confirmed(res: Resource, op: str, x: Exchange, later: list[Exchange]) -> bool:
    ident = res.key_of(x.response_json) if op == "create" else x.item_id()
    if ident is None or x.status >= 400:
        return False
    return CONFIRMS[op](_views(res, ident, later), x)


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
        self.confirmed: set[tuple[str, str]] = set()
        self.generated: dict[tuple[str, str], Generated] = {}
        self.initial: list[dict] = []

    def _list_reads(self, steps: list[Exchange]) -> list[int]:
        return [i for i, x in enumerate(steps) if self.res.op(x) == "list" and self.res.records(x) is not None]

    def _first_write(self, steps: list[Exchange]) -> int:
        return next((i for i, x in enumerate(steps) if self.res.op(x) in WRITES), len(steps))

    def _without_created(self, steps: list[Exchange], at: int) -> list[dict]:
        created = {self.res.key_of(x.response_json) for x in steps[:at] if self.res.op(x) == "create"}
        return [r for r in self.res.records(steps[at]) if self.res.key_of(r) not in created]

    def initial_records(self, steps: list[Exchange]) -> list[dict]:
        lists = self._list_reads(steps)
        if not lists:
            return []
        if lists[0] < self._first_write(steps):
            return list(self.res.records(steps[lists[0]]))
        return self._without_created(steps, lists[0])

    def note(self, op: str, scenario: str, fields: dict) -> None:
        for name, value in fields.items():
            self.generated.setdefault((op, name), Generated()).add(scenario, value)

    def _create(self, store: dict, x: Exchange) -> None:
        ident = self.res.key_of(x.response_json)
        if ident is not None:
            store[ident] = x.response_json
        if ident is not None and isinstance(x.request_json, dict):
            self.note("create", x.scenario, _new_fields(x.request_json, x.response_json))

    def _updated(self, prev: dict, body: dict, x: Exchange) -> dict:
        if self.res.key_of(x.response_json) is None:
            return {**prev, **body}
        self.note("update", x.scenario, _changed_fields(prev, body, x.response_json))
        return x.response_json

    def _update(self, store: dict, x: Exchange) -> None:
        prev, body = store.get(x.item_id()), x.request_json
        if prev is not None and isinstance(body, dict):
            store[x.item_id()] = self._updated(prev, body, x)

    def _delete(self, store: dict, x: Exchange) -> None:
        store.pop(x.item_id(), None)

    def _step(self, store: dict, steps: list[Exchange], i: int) -> None:
        x = steps[i]
        op = self.res.op(x)
        if op not in WRITES:
            return
        if confirmed(self.res, op, x, steps[i + 1:]):
            self.confirmed.add((x.method, x.template))
        if x.status < 400:
            {"create": self._create, "update": self._update, "delete": self._delete}[op](store, x)

    def scenario(self, scenario: str, steps: list[Exchange]) -> None:
        records = self.initial_records(steps)
        self.initial.append({"scenario": scenario, "records": records})
        store = {self.res.key_of(r): r for r in records}
        for i in range(len(steps)):
            self._step(store, steps, i)


def _ok(res: Resource, x: Exchange) -> bool:
    return x.status < 400


def _failed(res: Resource, x: Exchange) -> bool:
    return x.status >= 400


def _listed(res: Resource, x: Exchange) -> bool:
    return x.status < 400 and res.records(x) is not None


def _object_ok(res: Resource, x: Exchange) -> bool:
    return x.status < 400 and isinstance(x.response_json, dict)


def _record_ok(res: Resource, x: Exchange) -> bool:
    return x.status < 400 and res.key_of(x.response_json) is not None


OPERATION_RULES = (("list", "list", _listed, "records"), ("read", "read", _object_ok, "record"),
                   ("create", "create", _record_ok, "record"), ("update", "update", _ok, None),
                   ("delete", "delete", _ok, "body"), ("missing", "read", _failed, "body"))


def _respond(res: Resource, x: Exchange, respond: str | None) -> str:
    return respond or ("record" if res.key_of(x.response_json) is not None else "body")


def _operation(res: Resource, op: str, ok, respond: str | None) -> dict | None:
    x = next((x for x in res.mine if res.op(x) == op and ok(res, x)), None)
    if x is None:
        return None
    kind = _respond(res, x, respond)
    return {"status": x.status, "mime": x.mime, "respond": kind, "body": x.response if kind == "body" else ""}


def operations(res: Resource) -> dict:
    ops = {name: _operation(res, op, ok, respond) for name, op, ok, respond in OPERATION_RULES}
    ops["missing"] = ops["missing"] or dict(NOT_FOUND)
    return ops


@dataclass
class Model:
    resource: dict
    stateful: set


def _scenarios(exchanges: list[Exchange]) -> dict[str, list[Exchange]]:
    grouped: dict[str, list[Exchange]] = {}
    for x in exchanges:
        grouped.setdefault(x.scenario, []).append(x)
    return grouped


def _stateful_keys(res: Resource, ops: dict, walk: Walk) -> set:
    keys = set(walk.confirmed)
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


def model(res: Resource, scenarios: dict[str, list[Exchange]], names: list[str]) -> Model | None:
    if res.id_key is None:
        return None
    walk = _walk_all(res, scenarios, names)
    if not walk.confirmed:
        return None
    ops = operations(res)
    return Model(_resource_entry(res, walk, ops), _stateful_keys(res, ops, walk))


def models(found: Survey, names: list[str]) -> list[Model]:
    scenarios = _scenarios(found.exchanges)
    built = (model(Resource(o, c, found.exchanges), scenarios, names) for o, c in collections(found.exchanges))
    kept = [m for m in built if m is not None]
    for n, m in enumerate(kept, 1):
        m.resource["resource_id"] = f"r{n}"
    return kept


def _mode(found: Endpoint, key: tuple, stateful: set) -> tuple[str, str | None]:
    if key in stateful:
        return "stateful", None
    if found.usable:
        return "static-replay", STATIC_REASON
    return "unmodeled", found.reasons.most_common(1)[0][0] if found.reasons else "malformed"


def _endpoint_entry(key: tuple[str, str, str], found: Endpoint, stateful: set) -> dict:
    mode, reason = _mode(found, key, stateful)
    return {"endpoint_id": found.endpoint_id, "origin": key[0], "method": key[1], "template": key[2],
            "mode": mode, "transactions": found.count, "reason": reason}


def coverage(found: Survey, stateful: set) -> dict:
    endpoints = [_endpoint_entry(key, ep, stateful) for key, ep in found.endpoints.items()]
    counts = Counter(e["mode"] for e in endpoints)
    return {"endpoints": endpoints, "exclusions": found.exclusions, "counts": {m: counts[m] for m in MODES}}


def _static_entry(entries: dict, found: Survey, x: Exchange) -> dict:
    return entries.setdefault((x.origin, x.method, x.target), {
        "endpoint": found.endpoints[x.endpoint_key].endpoint_id, "origin": x.origin, "method": x.method,
        "target": x.target, "responses": []})


def _static_response(x: Exchange) -> dict:
    return {"scenario": x.scenario, "status": x.status, "mime": x.mime, "body": x.response}


def static_entries(found: Survey, stateful: set) -> list[dict]:
    entries: dict[tuple[str, str, str], dict] = {}
    for x in (x for x in found.exchanges if x.endpoint_key not in stateful):
        _static_entry(entries, found, x)["responses"].append(_static_response(x))
    return list(entries.values())


def _step(x: Exchange) -> dict:
    return {"origin": x.origin, "method": x.method, "target": x.target, "mime": x.request_mime, "body": x.request,
            "expect": {"status": x.status, "mime": x.mime, "body": x.response}}


def _scenario_entries(found: Survey, names: list[str]) -> list[dict]:
    grouped = _scenarios(found.exchanges)
    return [{"scenario_id": n, "steps": [_step(x) for x in grouped.get(n, [])]} for n in names]


def make_bundle(captures: list[dict], created: str) -> dict:
    names = [f"scenario-{n}" for n in range(1, len(captures) + 1)]
    found = survey(captures, names)
    kept = models(found, names)
    stateful = set().union(*(m.stateful for m in kept))
    return {"format": FORMAT, "created": created, "origins": list(found.origins.values()) or ["origin-1"],
            "resources": [m.resource for m in kept], "static": static_entries(found, stateful),
            "coverage": coverage(found, stateful), "scenarios": _scenario_entries(found, names)}


def serialize(bundle: dict) -> bytes:
    return (json.dumps(bundle, indent=2, ensure_ascii=True) + "\n").encode("ascii")


def schema_errors(bundle) -> list[str]:
    return schema.validate(bundle, state.load_schema(SCHEMA))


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


def redaction_leaks(bundle: dict, declared: list[str]) -> bool:
    plain = _strip(bundle)
    result = redact.Redactor(declared).json(plain)
    return result.suppressed or _differs(plain, result.data)


def _embedded_keys(text: str) -> set[str]:
    return {k for inner in _walk(_json(text)) if isinstance(inner, dict) for k in inner}


def _node_names(node) -> set[str]:
    if isinstance(node, dict):
        return set(node)
    return _embedded_keys(node) if isinstance(node, str) and node[:1] in ("{", "[") else set()


def wire_names(bundle: dict) -> frozenset[str]:
    found = set().union(*map(_node_names, _walk(bundle)))
    found |= {s for e in bundle["coverage"]["endpoints"] for s in e["template"].split("/") if s}
    words = {w for n in found for w in index.IDENT_RE.findall(n)}
    return frozenset(x.casefold() for x in found | words)


def leak_findings(t: Task, bundle: dict, declared: list[str]) -> list[Finding]:
    scan = app_scan.Scan(app_scan.load_wall(t), wire_names(bundle))
    scan.data(bundle)
    found = scan.findings()
    if redaction_leaks(bundle, declared):
        found.append(Finding("secret", "the redaction engine still finds a secret in the bundle", "block"))
    return found


def _write(root, data: bytes) -> str:
    (root / BUNDLE_REL).parent.mkdir(mode=0o700, exist_ok=True)
    runner.write_under(root, BUNDLE_REL, data)
    return str(root / BUNDLE_REL)


def _valid(bundle: dict) -> dict:
    errors = schema_errors(bundle)
    if errors:
        raise state.SchemaFailure(f"the stand-in bundle fails {SCHEMA}.schema.json: {'; '.join(errors[:5])}")
    return bundle


def _report(draft: str, data: bytes, bundle: dict, findings: list[Finding]) -> dict:
    return {"draft": draft, "bundle": None, "sha256": hashlib.sha256(data).hexdigest(),
            "coverage": bundle["coverage"], "findings": [{"check": f.check, "detail": f.detail} for f in findings]}


def build(t: Task, captures: list[dict], declared: list[str]) -> tuple[int, dict]:
    bundle = _valid(make_bundle(captures, task.now()))
    data = serialize(bundle)
    report = _report(_write(t.c, data), data, bundle, leak_findings(t, bundle, declared))
    if report["findings"]:
        return 1, report
    report["bundle"] = _write(t.k, data)
    return 0, report
