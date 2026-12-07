from __future__ import annotations

import hashlib
import json
import re
from collections import Counter
from dataclasses import dataclass, field
from urllib.parse import urlsplit

from .. import index, schema, task
from ..scan import Finding
from ..task import Task, TaskError
from . import app_scan, redact, runner, state

FORMAT = "standin-bundle/1"
SCHEMA = "standin-bundle"
CAPTURE_LIMIT = 64 << 20
BUNDLE_REL = "standin/bundle.json"
METHODS = frozenset(("GET", "HEAD", "POST", "PUT", "PATCH", "DELETE"))
METHOD_RE = re.compile(r"^[A-Z]{1,16}$")
SCHEMES = {"http": "http", "https": "https", "ws": "http", "wss": "https"}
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


@dataclass
class Exchange:
    scenario: str
    seq: int
    method: str
    origin: str
    path: str
    target: str
    template: str
    status: int
    mime: str | None
    request_mime: str | None
    request: str | None
    response: str

    def item_id(self) -> str:
        return self.path.rsplit("/", 1)[-1]

    def request_json(self):
        return _json(self.request)

    def response_json(self):
        return _json(self.response)


@dataclass
class Endpoint:
    endpoint_id: str
    count: int = 0
    usable: int = 0
    reasons: Counter = field(default_factory=Counter)


def _json(text):
    try:
        return json.loads(text)
    except (TypeError, ValueError, RecursionError):
        return None


def _list(data: dict, key: str) -> list:
    value = data.get(key)
    return value if isinstance(value, list) else []


def _kinds_suppressed(redaction: dict) -> bool:
    kinds = redaction.get("kinds")
    return not isinstance(kinds, dict) or redact.SUPPRESSED_KIND in kinds


def _row_unflagged(row) -> bool:
    return not isinstance(row, dict) or row.get("redacted") is not True


def unresolved_flag(capture) -> str | None:
    redaction = capture.get("redaction") if isinstance(capture, dict) else None
    if not isinstance(redaction, dict) or redaction.get("redacted") is not True:
        return "the capture has no redaction record with redacted: true"
    if _kinds_suppressed(redaction):
        return "the redaction record suppressed output or has no kinds map"
    if any(map(_row_unflagged, _list(capture, "http") + _list(capture, "websocket"))):
        return "a transaction or a frame does not carry redacted: true"
    return None


def _load_capture(t: Task, given: str) -> dict:
    rel = runner.relative_to(t.c, given)
    data = _json(runner.read_under(t.c, rel, CAPTURE_LIMIT))
    problem = unresolved_flag(data)
    if problem:
        raise TaskError(f"refused {rel}: it is not a redacted capture ({problem}); run recreate redact on it first")
    return data


def load_captures(t: Task, paths: list[str]) -> list[dict]:
    return [_load_capture(t, given) for given in paths]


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


def _id_values(node) -> set[str]:
    found = set()
    for value in (v for v in _walk(node) if isinstance(v, dict)):
        found.update(str(v) for k, v in value.items() if _is_id_key(k) and isinstance(v, (str, int)))
    return found


def _body_text(body) -> str | None:
    return body.get("text") if isinstance(body, dict) and isinstance(body.get("text"), str) else None


def _capture_ids(capture: dict) -> set[str]:
    found = set()
    for row in (r for r in _list(capture, "http") if isinstance(r, dict)):
        for key in ("request_body", "response_body"):
            found |= _id_values(_json(_body_text(row.get(key))))
    return found


def _param(n: int) -> str:
    return "{id}" if n == 1 else f"{{id{n}}}"


def template(path: str, ids: frozenset[str]) -> str:
    parts, n = [], 0
    for seg in path.split("/")[1:]:
        if seg and (ID_SEGMENT.match(seg) or seg in ids):
            n += 1
            seg = _param(n)
        parts.append(seg)
    return "/" + "/".join(parts)


def _split_url(url, schemes) -> tuple[str, str, str] | None:
    try:
        parts = urlsplit(url) if isinstance(url, str) else None
    except ValueError:
        return None
    if parts is None or parts.scheme.lower() not in schemes or not parts.hostname:
        return None
    origin = f"{SCHEMES[parts.scheme.lower()]}://{parts.netloc.rsplit('@', 1)[-1].lower()}"
    return origin, parts.path or "/", parts.query


def _header(pairs, name: str) -> str | None:
    rows = pairs if isinstance(pairs, list) else []
    found = [p.get("value") for p in rows if isinstance(p, dict) and str(p.get("name", "")).lower() == name]
    return found[0][:MIME_LIMIT] if found and isinstance(found[0], str) else None


def _body_problem(body) -> str | None:
    if body is None:
        return None
    if not isinstance(body, dict):
        return "malformed"
    if body.get("binary") or (body.get("text") is None and body.get("bytes")):
        return "binary-body"
    return "truncated-body" if body.get("truncated") else None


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
        self.origins: dict[str, str] = {}
        self.endpoints: dict[tuple[str, str, str], Endpoint] = {}
        self.exclusions: list[dict] = []
        self.exchanges: list[Exchange] = []

    def label(self, origin: str) -> str:
        return self.origins.setdefault(origin, f"origin-{len(self.origins) + 1}")

    def endpoint(self, key: tuple[str, str, str]) -> Endpoint:
        found = self.endpoints.setdefault(key, Endpoint(f"e{len(self.endpoints) + 1}"))
        found.count += 1
        return found

    def exclude(self, scenario: str, seq: int, method: str, reason: str) -> None:
        self.exclusions.append({"scenario": scenario, "seq": seq, "method": method[:16], "reason": reason})

    def add_http(self, scenario: str, position: int, row: dict) -> None:
        seq, method = _seq(row, position), _method(row)
        target = _split_url(row.get("url"), ("http", "https"))
        if method is None or target is None:
            self.exclude(scenario, seq, method or "", "malformed" if method is None else "bad-url")
            return
        origin, path, query = target
        found = self.endpoint((self.label(origin), method, template(path, self.ids)))
        reason = _unusable(row, method)
        if reason:
            found.reasons[reason] += 1
            self.exclude(scenario, seq, method, reason)
            return
        found.usable += 1
        self.exchanges.append(self._exchange(scenario, seq, method, target, row))

    def _exchange(self, scenario: str, seq: int, method: str, target: tuple[str, str, str], row: dict) -> Exchange:
        origin, path, query = target
        return Exchange(scenario, seq, method, self.origins[origin], path, path + (f"?{query}" if query else ""),
                        template(path, self.ids), row["status"], _mime(row.get("mime")),
                        _header(row.get("request_headers"), "content-type"), _body_text(row.get("request_body")),
                        _body_text(row.get("response_body")) or "")

    def add_frame(self, scenario: str, position: int, row: dict) -> None:
        target = _split_url(row.get("url"), WS_SCHEMES)
        if target is None:
            self.exclude(scenario, _seq(row, position), WEBSOCKET, "bad-url")
            return
        self.endpoint((self.label(target[0]), WEBSOCKET, template(target[1], self.ids))).reasons["websocket"] += 1

    def add_capture(self, scenario: str, capture: dict) -> None:
        for position, row in enumerate(_list(capture, "http"), 1):
            self.add_http(scenario, position, row)
        for position, row in enumerate(_list(capture, "websocket"), 1):
            self.add_frame(scenario, position, row)


def survey(captures: list[dict]) -> Survey:
    ids = frozenset(set().union(*map(_capture_ids, captures)) - {""})
    found = Survey(ids)
    for n, capture in enumerate(captures, 1):
        found.add_capture(f"scenario-{n}", capture)
    return found


def _parent(tmpl: str) -> str | None:
    head, _, last = tmpl.rpartition("/")
    return head if head and last.startswith("{id") else None


def collections(exchanges: list[Exchange]) -> list[tuple[str, str]]:
    found: dict[tuple[str, str], None] = {}
    for x in exchanges:
        base = x.template if x.method == "POST" else _parent(x.template) if x.method in WRITE_METHODS else None
        if base:
            found.setdefault((x.origin, base), None)
    return list(found)


def _objects(value) -> list[dict]:
    if isinstance(value, dict):
        return [value]
    return [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []


def _envelope_key(value: dict) -> str | None:
    keys = [k for k, v in value.items() if isinstance(v, list)]
    return keys[0] if len(keys) == 1 else None


def list_shape(value) -> tuple[str | None, dict | None] | None:
    if isinstance(value, list) and all(isinstance(v, dict) for v in value):
        return None, None
    key = _envelope_key(value) if isinstance(value, dict) else None
    if key is None or not all(isinstance(v, dict) for v in value[key]):
        return None
    return key, {**value, key: []}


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
        shapes = (list_shape(x.response_json()) for x in reads)
        return next((s for s in shapes if s is not None), None)

    def records(self, x: Exchange) -> list[dict] | None:
        value = x.response_json()
        if self.shape is None or list_shape(value) is None:
            return None
        key = self.shape[0]
        return value if key is None else value.get(key) if isinstance(value, dict) else None

    def _id_key(self) -> str | None:
        objects = [o for x in self.mine for o in (self.records(x) or _objects(x.response_json()))]
        keys = Counter(k for o in objects for k in o if _is_id_key(k))
        paths = {x.item_id() for x in self.mine if x.template == self.item}
        scored = sorted(keys, key=lambda k: (-len(paths & {str(o.get(k)) for o in objects}), k != "id", k))
        return scored[0] if scored else None

    def key_of(self, record) -> str | None:
        value = record.get(self.id_key) if isinstance(record, dict) else None
        return str(value) if isinstance(value, (str, int)) and not isinstance(value, bool) else None


def _views(res: Resource, ident: str, later: list[Exchange]):
    for x in later:
        op = res.op(x)
        if op == "list" and res.records(x) is not None:
            match = [r for r in res.records(x) if res.key_of(r) == ident]
            yield bool(match), match[0] if match else None
        elif op == "read" and x.item_id() == ident:
            yield x.status < 400, x.response_json()


def _has_body(record, body) -> bool:
    return isinstance(record, dict) and isinstance(body, dict) and all(record.get(k) == v for k, v in body.items())


def _write_ident(res: Resource, op: str, x: Exchange) -> str | None:
    return res.key_of(x.response_json()) if op == "create" else x.item_id()


def confirmed(res: Resource, op: str, x: Exchange, later: list[Exchange]) -> bool:
    ident = _write_ident(res, op, x)
    if ident is None or x.status >= 400:
        return False
    views = list(_views(res, ident, later))
    if op == "create":
        return any(present for present, _ in views)
    if op == "update":
        return any(present and _has_body(record, x.request_json()) for present, record in views)
    return any(not present for present, _ in views)


@dataclass
class Generated:
    kinds: set = field(default_factory=set)
    observed: dict = field(default_factory=dict)
    last: object = None

    def add(self, scenario: str, value) -> None:
        self.observed.setdefault(scenario, []).append(value)
        self.kinds.add(_value_kind(value))
        self.last = value


def _value_kind(value) -> str:
    if isinstance(value, bool) or not isinstance(value, (int, str)):
        return "value"
    return "integer" if isinstance(value, int) else "string"


class Walk:
    def __init__(self, res: Resource) -> None:
        self.res = res
        self.confirmed: set[tuple[str, str]] = set()
        self.generated: dict[tuple[str, str], Generated] = {}
        self.initial: list[dict] = []

    def initial_records(self, steps: list[Exchange]) -> list[dict]:
        ops = [self.res.op(x) for x in steps]
        first_write = next((i for i, op in enumerate(ops) if op in WRITES), len(steps))
        lists = [i for i, op in enumerate(ops) if op == "list" and self.res.records(steps[i]) is not None]
        before = [i for i in lists if i < first_write]
        if before or not lists:
            return list(self.res.records(steps[before[0]])) if before else []
        created = {self._created(x) for x in steps[: lists[0]] if self.res.op(x) == "create"}
        return [r for r in self.res.records(steps[lists[0]]) if self.res.key_of(r) not in created]

    def _created(self, x: Exchange) -> str | None:
        return self.res.key_of(x.response_json())

    def note(self, op: str, scenario: str, fields: dict) -> None:
        for name, value in fields.items():
            self.generated.setdefault((op, name), Generated()).add(scenario, value)

    def _create(self, store: dict, x: Exchange) -> None:
        record, body = x.response_json(), x.request_json()
        ident = self.res.key_of(record)
        if ident is None:
            return
        store[ident] = record
        if isinstance(body, dict):
            self.note("create", x.scenario, {k: v for k, v in record.items() if k not in body})

    def _update(self, store: dict, x: Exchange) -> None:
        prev, body, record = store.get(x.item_id()), x.request_json(), x.response_json()
        if prev is None or not isinstance(body, dict):
            return
        if self.res.key_of(record) is None:
            store[x.item_id()] = {**prev, **body}
            return
        store[x.item_id()] = record
        self.note("update", x.scenario, {k: v for k, v in record.items() if k not in body and prev.get(k) != v})

    def apply(self, store: dict, op: str, x: Exchange) -> None:
        if x.status >= 400:
            return
        if op == "create":
            self._create(store, x)
        elif op == "update":
            self._update(store, x)
        else:
            store.pop(x.item_id(), None)

    def scenario(self, scenario: str, steps: list[Exchange]) -> None:
        records = self.initial_records(steps)
        self.initial.append({"scenario": scenario, "records": records})
        store = {self.res.key_of(r): r for r in records}
        for i, x in enumerate(steps):
            op = self.res.op(x)
            if op not in WRITES:
                continue
            if confirmed(self.res, op, x, steps[i + 1:]):
                self.confirmed.add((x.method, x.template))
            self.apply(store, op, x)


def _first(res: Resource, op: str, ok) -> Exchange | None:
    return next((x for x in res.mine if res.op(x) == op and ok(x)), None)


def _op(x: Exchange | None, respond: str) -> dict | None:
    if x is None:
        return None
    return {"status": x.status, "mime": x.mime, "respond": respond, "body": "" if respond != "body" else x.response}


def operations(res: Resource) -> dict:
    is_record = res.key_of
    update = _first(res, "update", lambda x: x.status < 400)
    return {
        "list": _op(_first(res, "list", lambda x: x.status < 400 and res.records(x) is not None), "records"),
        "read": _op(_first(res, "read", lambda x: x.status < 400 and isinstance(x.response_json(), dict)), "record"),
        "create": _op(_first(res, "create", lambda x: x.status < 400 and is_record(x.response_json())), "record"),
        "update": _op(update, "record" if update and is_record(update.response_json()) else "body"),
        "delete": _op(_first(res, "delete", lambda x: x.status < 400), "body"),
        "missing": _op(_first(res, "read", lambda x: x.status >= 400), "body") or NOT_FOUND,
    }


def _generated_entry(op: str, name: str, found: Generated) -> dict:
    kind = next(iter(found.kinds)) if len(found.kinds) == 1 else "value"
    observed = [{"scenario": s, "values": v} for s, v in found.observed.items()]
    return {"operation": op, "field": name, "kind": kind, "observed": observed,
            "shape": found.last if kind == "string" else None}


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
    keys = {(m, t) for m, t in walk.confirmed}
    keys |= {("GET", res.collection)} if ops["list"] else set()
    keys |= {("GET", res.item)} if ops["read"] else set()
    return {(res.origin, m, t) for m, t in keys}


def model(n: int, res: Resource, scenarios: dict[str, list[Exchange]], names: list[str]) -> Model | None:
    if res.id_key is None:
        return None
    walk = Walk(res)
    for name in names:
        walk.scenario(name, [x for x in scenarios.get(name, []) if res.owns(x)])
    if not walk.confirmed:
        return None
    ops = operations(res)
    generated = [_generated_entry(op, name, g) for (op, name), g in walk.generated.items()]
    return Model({"resource_id": f"r{n}", "origin": res.origin, "collection": res.collection, "item": res.item,
                  "id_key": res.id_key, "list_key": res.shape[0] if res.shape else None,
                  "envelope": res.shape[1] if res.shape else None, "initial": walk.initial, "operations": ops,
                  "generated": generated}, _stateful_keys(res, ops, walk))


def models(found: Survey, names: list[str]) -> list[Model]:
    scenarios = _scenarios(found.exchanges)
    built = (model(0, Resource(o, c, found.exchanges), scenarios, names) for o, c in collections(found.exchanges))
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


def coverage(found: Survey, stateful: set) -> dict:
    endpoints = []
    for key, ep in found.endpoints.items():
        mode, reason = _mode(ep, key, stateful)
        endpoints.append({"endpoint_id": ep.endpoint_id, "origin": key[0], "method": key[1], "template": key[2],
                          "mode": mode, "transactions": ep.count, "reason": reason})
    counts = Counter(e["mode"] for e in endpoints)
    return {"endpoints": endpoints, "exclusions": found.exclusions, "counts": {m: counts[m] for m in MODES}}


def static_entries(found: Survey, stateful: set) -> list[dict]:
    entries: dict[tuple[str, str, str], dict] = {}
    for x in (x for x in found.exchanges if (x.origin, x.method, x.template) not in stateful):
        ep = found.endpoints[(x.origin, x.method, x.template)]
        entry = entries.setdefault((x.origin, x.method, x.target), {
            "endpoint": ep.endpoint_id, "origin": x.origin, "method": x.method, "target": x.target, "responses": []})
        entry["responses"].append({"scenario": x.scenario, "status": x.status, "mime": x.mime, "body": x.response})
    return list(entries.values())


def _step(x: Exchange) -> dict:
    return {"origin": x.origin, "method": x.method, "target": x.target, "mime": x.request_mime, "body": x.request,
            "expect": {"status": x.status, "mime": x.mime, "body": x.response}}


def make_bundle(captures: list[dict], created: str) -> dict:
    found = survey(captures)
    names = [f"scenario-{n}" for n in range(1, len(captures) + 1)]
    kept = models(found, names)
    stateful = set().union(*(m.stateful for m in kept))
    grouped = _scenarios(found.exchanges)
    return {"format": FORMAT, "created": created, "origins": list(found.origins.values()) or ["origin-1"],
            "resources": [m.resource for m in kept], "static": static_entries(found, stateful),
            "coverage": coverage(found, stateful),
            "scenarios": [{"scenario_id": n, "steps": [_step(x) for x in grouped.get(n, [])]} for n in names]}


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


def _differs(before, after) -> bool:
    if isinstance(before, dict) and isinstance(after, dict):
        pairs = list(zip(before.items(), after.items()))
        return len(before) != len(after) or any(a[0] != b[0] or _differs(a[1], b[1]) for a, b in pairs)
    if isinstance(before, list) and isinstance(after, list):
        return len(before) != len(after) or any(_differs(a, b) for a, b in zip(before, after))
    return before != "" and before != after


def redaction_leaks(bundle: dict, declared: list[str]) -> bool:
    plain = _strip(bundle)
    result = redact.Redactor(declared).json(plain)
    return result.suppressed or _differs(plain, result.data)


def _keys_of(value, found: set[str]) -> None:
    for node in _walk(value):
        if isinstance(node, dict):
            found.update(node)
        elif isinstance(node, str) and node[:1] in ("{", "["):
            found.update(k for inner in _walk(_json(node)) if isinstance(inner, dict) for k in inner)


def wire_names(bundle: dict) -> frozenset[str]:
    found: set[str] = set()
    _keys_of(bundle, found)
    for entry in bundle["coverage"]["endpoints"]:
        found.update(s for s in entry["template"].split("/") if s)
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
    folder = root / BUNDLE_REL.split("/")[0]
    folder.mkdir(mode=0o700, exist_ok=True)
    runner.write_under(root, BUNDLE_REL, data)
    return str(root / BUNDLE_REL)


def build(t: Task, capture_paths: list[str], declared: list[str]) -> tuple[int, dict]:
    bundle = make_bundle(load_captures(t, capture_paths), task.now())
    errors = schema_errors(bundle)
    if errors:
        raise state.SchemaFailure(f"the stand-in bundle fails {SCHEMA}.schema.json: {'; '.join(errors[:5])}")
    data = serialize(bundle)
    report = {"draft": _write(t.c, data), "bundle": None, "sha256": hashlib.sha256(data).hexdigest(),
              "coverage": bundle["coverage"], "findings": []}
    findings = leak_findings(t, bundle, declared)
    report["findings"] = [{"check": f.check, "detail": f.detail} for f in findings]
    if findings:
        return 1, report
    report["bundle"] = _write(t.k, data)
    return 0, report
