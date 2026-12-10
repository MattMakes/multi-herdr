from __future__ import annotations

import hashlib
import http.client
import json
import re
import threading
from collections import Counter
from dataclasses import dataclass
from operator import attrgetter, itemgetter

from .. import task
from ..task import Task, TaskError
from . import authority, cmd_standin, runner, standin

FORMAT = "standin-probe/1"
SCHEMA = "standin-probe"
RECORD_REL = "standin/probe.json"
MAX_PROBES = 16
MAX_BUILT = 256
MAX_EXCHANGES = 2000
MAX_IDS = 10000
MAX_PATHS = 50
MAX_PATH_CHARS = 256
AGREES, DIFFERS, NOT_SERVED = "agrees", "differs", "not-served"
VERDICTS = (AGREES, DIFFERS, NOT_SERVED)
SERVED = frozenset(("stateful", "static-replay"))
UNKNOWN_ORIGIN = "unknown-origin"
CLOCK = re.compile(r"\d{4}-\d{2}-\d{2}(?:[T ]\d{2}:\d{2}(?::\d{2}(?:\.\d{1,9})?)?)?(?:Z|[+-]\d{2}:?\d{2})?", re.ASCII)
DIGIT = re.compile(r"[0-9]", re.ASCII)
NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]*", re.ASCII)
IDS_FULL = "the id map is full at {n} ids; a later id is not mapped and compares by value"


def record_path(t: Task):
    return t.c / RECORD_REL


def is_id_key(key) -> bool:
    return isinstance(key, str) and (key == "id" or key.endswith(("_id", "Id", "ID")))


def _scalar(value) -> bool:
    return isinstance(value, (str, int, float)) and not isinstance(value, bool)


def is_clock(value) -> bool:
    return isinstance(value, str) and CLOCK.fullmatch(value) is not None


def _canon(value) -> str:
    return json.dumps(value, sort_keys=True)


def _json(text):
    value = standin.parsed(text) if isinstance(text, str) else standin.UNPARSED
    return None if value is standin.UNPARSED else value


def require_count(kind: str, inputs: tuple[list[str], list[str]], limit: int) -> None:
    given = len(inputs[0]) + len(inputs[1])
    if not 1 <= given <= limit:
        raise TaskError(f"refused: give 1 to {limit} --{kind}-capture or --{kind}-scenario inputs; {given} given")


def load_bundle(t: Task) -> tuple[dict, str]:
    path = standin.publish_path(t)
    if not path.exists():
        raise TaskError(f"refused: no {path.name} in {path.parent}; run recreate standin publish first")
    data = authority.check(t, path)
    bundle = standin.parsed(standin.utf8(data)) if len(data) <= standin.BUNDLE_LIMIT else standin.UNPARSED
    errors = ["it is not UTF-8 JSON in the size limit"] if bundle is standin.UNPARSED else standin.schema_errors(bundle)
    if errors:
        raise TaskError(f"refused {path}: it fails {standin.SCHEMA}.schema.json: {'; '.join(errors[:5])}")
    return bundle, hashlib.sha256(data).hexdigest()


def _capture_ids(sources: list[standin.Source]) -> set[str]:
    return {s.capture["capture_id"] for s in sources}


def require_separate(probes: list[standin.Source], built: list[standin.Source]) -> None:
    shared = sorted(_capture_ids(probes) & _capture_ids(built))
    if shared:
        raise TaskError(f"refused: capture {', '.join(shared)} built the stand-in; a probe must be a recording that "
                        "standin build did not read")


def _bundle_keys(bundle: dict) -> dict:
    return {e["endpoint_id"]: (e["origin"], e["method"], e["template"]) for e in bundle["coverage"]["endpoints"]}


def origin_labels(bundle: dict, built: list[standin.Source]) -> dict[str, str]:
    names = [f"scenario-{n}" for n in range(1, len(built) + 1)]
    found = standin.survey([s.capture for s in built], names)
    if {ep.endpoint_id: key for key, ep in found.endpoints.items()} != _bundle_keys(bundle):
        raise TaskError("refused: the --built-capture and --built-scenario inputs do not give the endpoints of the "
                        "published bundle; give the exact inputs of the last standin build, captures and scenarios "
                        "in the same order")
    return dict(found.origins)


@dataclass
class Probe:
    rel: str
    capture_id: str
    sent: list[tuple[str | None, standin.Exchange]]
    skipped: dict[str, int]


class Probed:
    def __init__(self, found: standin.Survey, labels: dict) -> None:
        self.found = found
        self.labels = {label: labels.get(origin) for origin, label in found.origins.items()}

    def sent(self, name: str) -> list[tuple[str | None, standin.Exchange]]:
        own = sorted((x for x in self.found.exchanges if x.scenario == name), key=attrgetter("seq"))
        return [(self.labels[x.origin], x) for x in own]

    def skipped(self, name: str) -> dict[str, int]:
        return dict(Counter(e["reason"] for e in self.found.exclusions if e["scenario"] == name))

    def probe(self, name: str, rel: str, source: standin.Source) -> Probe:
        return Probe(rel, source.capture["capture_id"], self.sent(name), self.skipped(name))


def probes_of(sources: list[standin.Source], rels: list[str], labels: dict) -> list[Probe]:
    names = [f"probe-{n}" for n in range(1, len(sources) + 1)]
    found = standin.survey([s.capture for s in sources], names)
    if len(found.exchanges) > MAX_EXCHANGES:
        raise TaskError(f"refused: the probes hold {len(found.exchanges)} usable exchanges; the limit is "
                        f"{MAX_EXCHANGES}")
    probed = Probed(found, labels)
    return [probed.probe(*row) for row in zip(names, rels, sources)]


def input_rels(t: Task, inputs: tuple[list[str], list[str]]) -> list[str]:
    return [runner.relative_to(t.c, p) for p in inputs[0] + inputs[1]]


class IdMap:
    def __init__(self) -> None:
        self.ids: dict[str, object] = {}
        self.taken: set[str] = set()
        self.full = False

    def add(self, live, got) -> None:
        key, value = str(live), _canon(got)
        if key in self.ids or value in self.taken:
            return
        if len(self.ids) >= MAX_IDS:
            self.full = True
            return
        self.ids[key] = got
        self.taken.add(value)

    def agrees(self, live, got) -> bool:
        expected = self.ids.get(str(live), live)
        return type(expected) is type(got) and expected == got

    def segment(self, text: str) -> str:
        return str(self.ids[text]) if text in self.ids else text

    def _query_part(self, part: str) -> str:
        name, eq, value = part.partition("=")
        return name + eq + self.segment(value) if eq else part

    def target(self, target: str) -> str:
        path, query = standin.request_target(target)
        path = "/".join(map(self.segment, path.split("/")))
        query = "&".join(map(self._query_part, query.split("&"))) if query else ""
        return path + (f"?{query}" if query else "")

    def _field(self, key, value):
        if is_id_key(key) and _scalar(value) and str(value) in self.ids:
            return self.ids[str(value)]
        return self.swap(value)

    def swap(self, node):
        if isinstance(node, dict):
            return {k: self._field(k, v) for k, v in node.items()}
        return [self.swap(v) for v in node] if isinstance(node, list) else node

    def body(self, text: str | None) -> str | None:
        value = _json(text)
        swapped = self.swap(value)
        return text if swapped == value else json.dumps(swapped)

    def pair(self, live, got) -> None:
        for a, b in record_pairs(live, got):
            for key in (k for k in a if is_id_key(k) and _scalar(a[k]) and _scalar(b.get(k))):
                self.add(a[key], b[key])


def _is_record(value) -> bool:
    return isinstance(value, dict) and any(map(is_id_key, value))


def _records(value) -> list[dict]:
    shape = standin.list_shape(value)
    if shape is None:
        return []
    return value if shape[0] is None else value[shape[0]]


def _plain(value) -> bool:
    return _scalar(value) and not is_clock(value)


def _unique_plain(records: list[dict], key: str) -> bool:
    values = [r[key] for r in records]
    return all(map(_plain, values)) and len(set(map(_canon, values))) == len(values)


def _candidates(records: list[dict]) -> set[str]:
    common = set.intersection(*(set(r) for r in records))
    return {k for k in common if not is_id_key(k) and _unique_plain(records, k)}


def _values(records: list[dict], key: str) -> set[str]:
    return {_canon(r[key]) for r in records}


def natural_key(a: list[dict], b: list[dict]) -> str | None:
    scored = [(len(_values(a, k) & _values(b, k)), k) for k in sorted(_candidates(a) & _candidates(b))]
    best = max(scored, key=itemgetter(0), default=(0, None))
    return best[1] if best[0] else None


def natural_pairs(a: list[dict], b: list[dict]) -> list[tuple[dict, dict]]:
    key = natural_key(a, b)
    if key is None:
        return []
    by_value = {_canon(r[key]): r for r in b}
    return [(r, by_value[_canon(r[key])]) for r in a if _canon(r[key]) in by_value]


def record_pairs(live, got) -> list[tuple[dict, dict]]:
    if _is_record(live) and _is_record(got):
        return [(live, got)]
    a, b = _records(live), _records(got)
    return natural_pairs(a, b) if a and b else []


def _step(at: str, key: str) -> str:
    return (at + (f".{key}" if NAME.fullmatch(key) else f"[{json.dumps(key)}]"))[:MAX_PATH_CHARS]


def _index(at: str, n) -> str:
    return f"{at}[{n}]"[:MAX_PATH_CHARS]


def leaf_agrees(ids: IdMap, key, a, b) -> bool:
    if is_id_key(key) and _scalar(a) and _scalar(b):
        return ids.agrees(a, b)
    if is_clock(a) and is_clock(b):
        return DIGIT.sub("9", a) == DIGIT.sub("9", b)
    return type(a) is type(b) and a == b


class Diff:
    def __init__(self, ids: IdMap) -> None:
        self.ids = ids
        self.paths: list[str] = []

    def walk(self, at: str, a, b, key=None) -> list[str]:
        if isinstance(a, dict) and isinstance(b, dict):
            self._dict(at, a, b)
        elif isinstance(a, list) and isinstance(b, list):
            self._list(at, a, b, key)
        elif not leaf_agrees(self.ids, key, a, b):
            self.paths.append(at)
        return self.paths

    def _dict(self, at: str, a: dict, b: dict) -> None:
        for key in sorted(a.keys() | b.keys()):
            if key in a and key in b:
                self.walk(_step(at, key), a[key], b[key], key)
            else:
                self.paths.append(_step(at, key))

    def _list(self, at: str, a: list, b: list, key) -> None:
        for n, pair in enumerate(zip(a, b)):
            self.walk(_index(at, n), *pair, key)
        if len(a) != len(b):
            self.paths.append(_index(at, "#"))


@dataclass
class Reply:
    status: int
    mime: str | None
    text: str
    mode: str


def body_paths(x: standin.Exchange, reply: Reply, ids: IdMap) -> list[str]:
    live, got = standin.parsed(x.response), standin.parsed(reply.text)
    if "json" in standin.media(x.mime) and standin.UNPARSED not in (live, got):
        return Diff(ids).walk("$", live, got)
    return [] if x.response == reply.text else ["body"]


def differences(x: standin.Exchange, reply: Reply, ids: IdMap) -> list[str]:
    found = [] if x.status == reply.status else ["status"]
    found += [] if cmd_standin.same_mime(x.mime, reply.mime) else ["mime"]
    return found + body_paths(x, reply, ids)


def _headers(label: str, x: standin.Exchange) -> dict:
    return {cmd_standin.ORIGIN_HEADER: label, **({"Content-Type": x.request_mime} if x.request_mime else {})}


def _encoded(payload: str | None) -> bytes | None:
    return None if payload is None else payload.encode("utf-8")


def _reply(conn: http.client.HTTPConnection) -> Reply:
    r = conn.getresponse()
    text = r.read().decode("utf-8", "replace")
    return Reply(r.status, r.getheader("Content-Type"), text, r.getheader(cmd_standin.MODE_HEADER) or "error")


@dataclass(frozen=True)
class Standin:
    port: int
    routes: cmd_standin.Routes

    def endpoint(self, label: str, method: str, target: str) -> dict | None:
        return self.routes.find(label, method, standin.request_target(target).path)

    def send(self, label: str, x: standin.Exchange, target: str, payload: str | None) -> Reply:
        conn = http.client.HTTPConnection(cmd_standin.HOST, self.port, timeout=cmd_standin.CLIENT_TIMEOUT)
        try:
            conn.request(x.method, target, body=_encoded(payload), headers=_headers(label, x))
            return _reply(conn)
        finally:
            conn.close()


@dataclass
class Outcome:
    identity: dict
    verdict: str
    paths: list[str]
    reason: str | None


def identity(endpoint: dict | None, label: str | None, x: standin.Exchange) -> dict:
    if endpoint:
        return {k: endpoint[k] for k in ("endpoint_id", "origin", "method", "template", "mode")}
    return {"endpoint_id": None, "origin": label, "method": x.method, "template": x.template, "mode": None}


def _served(reply: Reply, found: dict, x: standin.Exchange, ids: IdMap) -> Outcome:
    if reply.mode not in SERVED:
        return Outcome(found, NOT_SERVED, [], reply.mode if reply.mode in ("not-recorded", "unmodeled") else "error")
    ids.pair(_json(x.response), _json(reply.text))
    paths = differences(x, reply, ids)
    return Outcome(found, DIFFERS if paths else AGREES, paths, None)


def judge(server: Standin, ids: IdMap, label: str | None, x: standin.Exchange) -> Outcome:
    if label is None:
        return Outcome(identity(None, None, x), NOT_SERVED, [], UNKNOWN_ORIGIN)
    target = ids.target(x.target)
    reply = server.send(label, x, target, ids.body(x.request))
    return _served(reply, identity(server.endpoint(label, x.method, target), label, x), x, ids)


def _empty_row(found: dict) -> dict:
    return {**found, "status": "", "counts": dict.fromkeys(VERDICTS, 0), "paths": [], "paths_omitted": 0,
            "reasons": []}


def row_status(counts: dict) -> str:
    if counts[DIFFERS]:
        return DIFFERS
    if not counts[NOT_SERVED]:
        return AGREES
    return "partial" if counts[AGREES] else NOT_SERVED


class Tally:
    def __init__(self) -> None:
        self.rows: dict[tuple, dict] = {}
        self.unknowns: list[str] = []

    def add(self, outcome: Outcome) -> None:
        row = self.rows.setdefault(tuple(outcome.identity.values()), _empty_row(outcome.identity))
        row["counts"][outcome.verdict] += 1
        self._paths(row, outcome.paths)
        if outcome.reason and outcome.reason not in row["reasons"]:
            row["reasons"].append(outcome.reason)

    @staticmethod
    def _paths(row: dict, paths: list[str]) -> None:
        for path in (p for p in paths if p not in row["paths"]):
            if len(row["paths"]) < MAX_PATHS:
                row["paths"].append(path)
            else:
                row["paths_omitted"] += 1

    def endpoints(self) -> list[dict]:
        return [{**row, "status": row_status(row["counts"])} for row in self.rows.values()]


def _reset(port: int) -> None:
    status = cmd_standin.call(port, {"method": "POST", "target": f"{standin.CONTROL}reset", "body": None})[0]
    if status != 200:
        raise TaskError(f"the stand-in refused its state reset with status {status}")


def _replay_probe(server: Standin, probe: Probe, tally: Tally) -> None:
    _reset(server.port)
    ids = IdMap()
    for sent in probe.sent:
        tally.add(judge(server, ids, *sent))
    if ids.full:
        tally.unknowns.append(f"probe {probe.rel}: " + IDS_FULL.format(n=MAX_IDS))


def replay(bundle: dict, probes: list[Probe]) -> Tally:
    server = cmd_standin.make_server(bundle, True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        tally, standin_server = Tally(), Standin(server.server_address[1], cmd_standin.Routes(bundle))
        for probe in probes:
            _replay_probe(standin_server, probe, tally)
        return tally
    finally:
        server.shutdown()
        server.server_close()


def _counts(endpoints: list[dict], probes: list[Probe]) -> dict:
    counts = {v: sum(e["counts"][v] for e in endpoints) for v in VERDICTS}
    return {"exchanges": sum(counts.values()), **counts, "skipped": sum(sum(p.skipped.values()) for p in probes)}


def overall(counts: dict) -> str:
    if not counts["exchanges"]:
        return "empty"
    return AGREES if counts[AGREES] == counts["exchanges"] else DIFFERS


def _probe_entry(probe: Probe) -> dict:
    return {"input": probe.rel, "capture_id": probe.capture_id, "replayed": len(probe.sent), "skipped": probe.skipped}


def unprobed(bundle: dict, endpoints: list[dict]) -> list[str]:
    probed = {e["endpoint_id"] for e in endpoints}
    return [k for k in _bundle_keys(bundle) if k not in probed]


def header(t: Task, digest: str) -> dict:
    return {"format": FORMAT, "task_id": t.id, "created": task.now(), "bundle_sha256": digest}


def results(bundle: dict, probes: list[Probe], tally: Tally) -> dict:
    endpoints = tally.endpoints()
    counts = _counts(endpoints, probes)
    return {"status": overall(counts), "counts": counts, "probes": list(map(_probe_entry, probes)),
            "endpoints": endpoints, "unprobed": unprobed(bundle, endpoints), "unknowns": tally.unknowns}


Inputs = tuple[list[str], list[str]]


def _sources(t: Task, probe_inputs: Inputs, built_inputs: Inputs) -> tuple[list, list]:
    built = standin.load_captures(t, *built_inputs)
    sources = standin.load_captures(t, *probe_inputs)
    require_separate(sources, built)
    return sources, built


def _probes(t: Task, bundle: dict, probe_inputs: Inputs, built_inputs: Inputs) -> list[Probe]:
    sources, built = _sources(t, probe_inputs, built_inputs)
    return probes_of(sources, input_rels(t, probe_inputs), origin_labels(bundle, built))


def measure(t: Task, probe_inputs: Inputs, built_inputs: Inputs) -> dict:
    require_count("probe", probe_inputs, MAX_PROBES)
    require_count("built", built_inputs, MAX_BUILT)
    bundle, digest = load_bundle(t)
    probes = _probes(t, bundle, probe_inputs, built_inputs)
    return {**header(t, digest), **results(bundle, probes, replay(bundle, probes))}
