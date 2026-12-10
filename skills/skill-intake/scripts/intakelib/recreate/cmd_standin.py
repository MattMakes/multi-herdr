from __future__ import annotations

import argparse
import hashlib
import http.client
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import traceback
from collections import deque
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs

from .. import sandbox
from ..task import SIDES, TaskError
from . import runner, scenario_compare, standin, state

HELP = "build a stand-in backend draft, publish it to K, serve it on loopback, or replay its scenarios"
HOST = "127.0.0.1"
DEFAULT_ORIGIN = "origin-1"
BUNDLE_LIMIT = standin.BUNDLE_LIMIT
BODY_LIMIT = 1 << 20
CONTROL = standin.CONTROL
ORIGIN_HEADER = "X-Standin-Origin"
MODE_HEADER = "X-Standin-Mode"
CLIENT_TIMEOUT = 10
HANDLER_TIMEOUT = 30
JSON_MIME = "application/json"
UNPARSED = standin.UNPARSED
STANDIN_ENV = "RECREATE_STANDIN_URL"
TEST_TIMEOUT = 300.0
TEST_TIMEOUT_EXIT = 124
HIDDEN_SIDES = ("contaminated", "drafts", state.AUTHORITY, state.OPERATOR)
TERMINATED_EXIT = 143
STOP_SIGNALS = tuple(getattr(signal, name) for name in ("SIGTERM", "SIGINT", "SIGHUP") if hasattr(signal, name))
STOP_POLL = 0.05


@dataclass
class Reply:
    status: int
    mime: str | None
    body: bytes
    mode: str


def _encode(value) -> bytes:
    return json.dumps(value, ensure_ascii=False).encode("utf-8")


def _error(status: int, code: str, detail: str, mode: str = "error") -> Reply:
    return Reply(status, JSON_MIME, _encode({"error": code, "detail": detail}), mode)


_parsed = standin.parsed


def _copy(value):
    return json.loads(json.dumps(value))


def _shape(template: str, seed: str) -> str:
    stream = hashlib.sha256(seed.encode()).hexdigest() * (len(template) // 64 + 1)
    out = []
    for ch, h in zip(template, stream):
        n = int(h, 16)
        out.append(str(n % 10) if ch.isdigit() else "abcdef"[n % 6] if ch.islower() else
                   "ABCDEF"[n % 6] if ch.isupper() else ch)
    return "".join(out)


def _ints(values) -> list[int]:
    return [v for v in values if isinstance(v, int) and not isinstance(v, bool)]


def observed_values(entry: dict, scenario: str | None) -> list:
    return [v for o in entry["observed"] if scenario in (None, o["scenario"]) for v in o["values"]]


class Field:
    def __init__(self, entry: dict, scenario: str | None) -> None:
        self.entry = entry
        every = observed_values(entry, None)
        self.queue = deque(observed_values(entry, scenario))
        self.last = every[-1] if every else None
        self.high = max(_ints(every), default=0)
        self.issued = 0

    def _integer(self, records: list[dict]) -> int:
        self.high = max([self.high, *_ints(r.get(self.entry["field"]) for r in records)]) + 1
        return self.high

    def _string(self, records: list[dict]) -> str:
        return _shape(self.entry["shape"] or "", f"{self.entry['field']}:{self.issued}")

    def _value(self, records: list[dict]):
        return _copy(self.last)

    def next(self, records: list[dict]):
        if self.queue:
            return self.queue.popleft()
        self.issued += 1
        return {"integer": self._integer, "string": self._string}.get(self.entry["kind"], self._value)(records)


def _key(resource: dict, record) -> str | None:
    value = record.get(resource["id_key"]) if isinstance(record, dict) else None
    return None if value is None or isinstance(value, (dict, list, bool)) else str(value)


def initial_records(resource: dict, scenario: str | None) -> list[dict]:
    lists = [i["records"] for i in resource["initial"] if scenario is None or i["scenario"] == scenario]
    merged: dict[str, dict] = {}
    for record in (r for records in lists for r in records):
        merged.setdefault(_key(resource, record) or str(len(merged)), record)
    return _copy(list(merged.values()))


def _fields(resource: dict, op: str, scenario: str | None) -> dict[str, Field]:
    return {g["field"]: Field(g, scenario) for g in resource["generated"] if g["operation"] == op}


def _pattern(template: str) -> re.Pattern:
    parts = ("[^/]+" if seg.startswith("{id") and seg.endswith("}") else re.escape(seg) for seg in template.split("/"))
    return re.compile("/".join(parts))


class Routes:
    def __init__(self, bundle: dict) -> None:
        endpoints = sorted(bundle["coverage"]["endpoints"], key=lambda e: e["template"].count("{id"))
        self.endpoints = [(e, _pattern(e["template"])) for e in endpoints]
        modes = {(e["origin"], e["method"], e["template"]): e["mode"] for e in endpoints}
        self.stateful = {k: v for k, v in standin.route_map(bundle).items() if modes.get(k) == "stateful"}

    def find(self, origin: str, method: str, path: str) -> dict | None:
        found = (e for e, rx in self.endpoints if e["origin"] == origin and e["method"] == method and rx.fullmatch(path))
        return next(found, None)


class Store:
    def __init__(self, bundle: dict) -> None:
        self.bundle = bundle
        self.lock = threading.Lock()
        self.routes = Routes(bundle)
        self.scenarios = [s["scenario_id"] for s in bundle["scenarios"]]
        self.reset(None)

    def reset(self, scenario: str | None) -> None:
        resources = self.bundle["resources"]
        self.records = {r["resource_id"]: initial_records(r, scenario) for r in resources}
        self.fields = {(r["resource_id"], op): _fields(r, op, scenario) for r in resources for op in ("create", "update")}
        queues = {(s["origin"], s["method"], s["target"]): self._responses(s, scenario) for s in self.bundle["static"]}
        self.static = {key: queue for key, queue in queues.items() if queue}

    @staticmethod
    def _responses(entry: dict, scenario: str | None) -> deque:
        return deque(r for r in entry["responses"] if scenario in (None, r["scenario"]))

    def control(self, method: str, target: str) -> Reply:
        path, query = standin.request_target(target)
        if (method, path) == ("POST", CONTROL + "reset"):
            return self._reset(parse_qs(query).get("scenario", [None])[-1])
        if (method, path) == ("GET", CONTROL + "coverage"):
            return Reply(200, JSON_MIME, _encode(self.bundle["coverage"]), "control")
        return _error(404, "unknown_control", f"no control endpoint {method} {path}", "control")

    def _reset(self, scenario: str | None) -> Reply:
        if scenario is not None and scenario not in self.scenarios:
            return _error(400, "unknown_scenario", f"the bundle has no scenario {scenario!r}", "control")
        self.reset(scenario)
        return Reply(200, JSON_MIME, _encode({"reset": True, "scenario": scenario}), "control")

    def request(self, method: str, origin: str, target: str, body: bytes) -> Reply:
        with self.lock:
            if target.startswith(CONTROL):
                return self.control(method, target)
            return self._route(method, origin, target, body)

    def _route(self, method: str, origin: str, target: str, body: bytes) -> Reply:
        parts = standin.request_target(target)
        endpoint = self.routes.find(origin, method, parts.path)
        if endpoint and endpoint["mode"] == "stateful" and not parts.query:
            return self._stateful(endpoint, parts.path, body)
        return self._recorded((origin, method, target), endpoint)

    def _stateful(self, endpoint: dict, path: str, body: bytes) -> Reply:
        resource, op = self.routes.stateful[(endpoint["origin"], endpoint["method"], endpoint["template"])]
        return Operation(self, resource, endpoint["method"], path, body).run(op)

    def _recorded(self, key: tuple[str, str, str], endpoint: dict | None) -> Reply:
        if key in self.static:
            return self._static(key)
        if endpoint and endpoint["mode"] == "unmodeled":
            return _error(501, "unmodeled", f"{endpoint['endpoint_id']} is unmodeled: {endpoint['reason']}", "unmodeled")
        return _error(404, "not_recorded", f"no recorded exchange for {key[1]} {key[2]} on {key[0]}", "not-recorded")

    def _static(self, key: tuple[str, str, str]) -> Reply:
        queue = self.static[key]
        response = queue.popleft() if len(queue) > 1 else queue[0]
        return Reply(response["status"], response["mime"], response["body"].encode("utf-8"), "static-replay")


class Operation:
    def __init__(self, store: Store, resource: dict, method: str, path: str, body: bytes) -> None:
        self.store, self.resource, self.method, self.body = store, resource, method, body
        self.records = store.records[resource["resource_id"]]
        self.ident = path.rsplit("/", 1)[-1]
        self.ops = resource["operations"]

    def run(self, op: str) -> Reply:
        actions = {"list": self._list, "read": self._read, "create": self._create, "update": self._update,
                   "delete": self._delete}
        return actions[op]()

    def _spec(self, name: str) -> dict:
        own = self.ops.get("methods", {}).get(self.method) if name == "update" else None
        return own or self.ops[name]

    def _reply(self, name: str, record=None) -> Reply:
        spec = self._spec(name)
        payloads = {"record": lambda: _encode(record), "records": self._listing,
                    "body": lambda: spec["body"].encode("utf-8")}
        return Reply(spec["status"], spec["mime"], payloads[spec["respond"]](), "stateful")

    def _listing(self) -> bytes:
        key = self.resource["list_key"]
        return _encode(self.records if key is None else {**self.resource["envelope"], key: self.records})

    def _find(self) -> int | None:
        return next((i for i, r in enumerate(self.records) if _key(self.resource, r) == self.ident), None)

    def _object(self) -> dict | None:
        value = _parsed(standin.utf8(self.body))
        return value if isinstance(value, dict) else None

    def _generate(self, op: str, record: dict) -> None:
        for name, source in self.store.fields[(self.resource["resource_id"], op)].items():
            record[name] = source.next(self.records)

    def _list(self) -> Reply:
        return self._reply("list")

    def _read(self) -> Reply:
        at = self._find()
        return self._reply("missing") if at is None else self._reply("read", self.records[at])

    def _create(self) -> Reply:
        body = self._object()
        if body is None:
            return _error(400, "invalid_json", "a create needs a JSON object body", "stateful")
        self._generate("create", body)
        self.records.append(body)
        return self._reply("create", body)

    def _update(self) -> Reply:
        at, body = self._find(), self._object()
        if at is None:
            return self._reply("missing")
        if body is None:
            return _error(400, "invalid_json", "an update needs a JSON object body", "stateful")
        record = {**self.records[at], **body, self.resource["id_key"]: self.records[at][self.resource["id_key"]]}
        self._generate("update", record)
        self.records[at] = record
        return self._reply("update", record)

    def _delete(self) -> Reply:
        at = self._find()
        if at is None:
            return self._reply("missing")
        del self.records[at]
        return self._reply("delete")


class Handler(BaseHTTPRequestHandler):
    server_version = "standin"
    timeout = HANDLER_TIMEOUT

    def log_message(self, format, *args) -> None:
        if not self.server.quiet:
            super().log_message(format, *args)

    def _target(self) -> str:
        path, query = standin.request_target(self.path)
        return path + (f"?{query}" if query else "")

    def _body(self) -> bytes | Reply:
        raw = self.headers.get("Content-Length") or "0"
        if not raw.isdigit():
            return _error(400, "bad_length", "Content-Length is not a number")
        if int(raw) > BODY_LIMIT:
            return _error(413, "too_large", f"the body is larger than {BODY_LIMIT} bytes")
        return self.rfile.read(int(raw))

    def _reply(self) -> Reply:
        body = self._body()
        if isinstance(body, Reply):
            return body
        origin = self.headers.get(ORIGIN_HEADER) or DEFAULT_ORIGIN
        try:
            return self.server.store.request(self.command, origin, self._target(), body)
        except Exception:
            traceback.print_exc(file=sys.stderr)
            return _error(500, "standin_bug", "the stand-in failed on this request; its stderr has the trace")

    def _dispatch(self) -> None:
        reply = self._reply()
        self.send_response(reply.status)
        if reply.mime:
            self.send_header("Content-Type", reply.mime)
        self.send_header("Content-Length", str(len(reply.body)))
        self.send_header(MODE_HEADER, reply.mode)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(reply.body)

    do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = do_HEAD = do_OPTIONS = _dispatch


def make_server(bundle: dict, quiet: bool) -> ThreadingHTTPServer:
    server = ThreadingHTTPServer((HOST, 0), Handler)
    server.daemon_threads = True
    server.store = Store(bundle)
    server.quiet = quiet
    return server


def _read_capped(path: str) -> bytes:
    try:
        with open(path, "rb") as f:
            return f.read(BUNDLE_LIMIT + 1)
    except OSError as e:
        raise TaskError(f"refused {path}: {e.strerror}") from e


def _bundle_errors(data) -> list[str]:
    if data is UNPARSED:
        return [f"it is not UTF-8 JSON of at most {BUNDLE_LIMIT} bytes without a repeated member"]
    return standin.schema_errors(data)


def load_bundle(path: str) -> dict:
    raw = _read_capped(path)
    data = _parsed(standin.utf8(raw)) if len(raw) <= BUNDLE_LIMIT else UNPARSED
    errors = _bundle_errors(data)
    if errors:
        raise TaskError(f"refused {path}: it fails {standin.SCHEMA}.schema.json: {'; '.join(errors[:5])}")
    return data


def _headers(step: dict) -> dict:
    headers = {"Content-Type": step["mime"]} if step.get("mime") else {}
    if step.get("origin", DEFAULT_ORIGIN) != DEFAULT_ORIGIN:
        headers[ORIGIN_HEADER] = step["origin"]
    return headers


def _payload(step: dict) -> bytes | None:
    return step["body"].encode("utf-8") if step.get("body") is not None else None


def call(port: int, step: dict) -> tuple[int, str | None, str]:
    conn = http.client.HTTPConnection(HOST, port, timeout=CLIENT_TIMEOUT)
    try:
        conn.request(step["method"], step["target"], body=_payload(step), headers=_headers(step))
        response = conn.getresponse()
        return response.status, response.getheader("Content-Type"), response.read().decode("utf-8", "replace")
    finally:
        conn.close()


def _canonical(value) -> str:
    return json.dumps(value, sort_keys=True)


def same_body(expected: str, got: str, mime: str | None = JSON_MIME) -> bool:
    if expected == got:
        return True
    if "json" not in standin.media(mime):
        return False
    a, b = _parsed(expected), _parsed(got)
    return a is not UNPARSED and b is not UNPARSED and _canonical(a) == _canonical(b)


def _charset(mime: str | None) -> str | None:
    params = (p.partition("=") for p in (mime or "").split(";")[1:])
    found = [v.strip().strip('"').lower() for k, _, v in params if k.strip().lower() == "charset"]
    return found[0] if found else None


def same_mime(expected: str | None, got: str | None) -> bool:
    if expected is None:
        return True
    return standin.media(expected) == standin.media(got) and _charset(expected) == _charset(got)


def _matches(expect: dict, got: tuple[int, str | None, str]) -> bool:
    return (got[0] == expect["status"] and same_mime(expect["mime"], got[1])
            and same_body(expect["body"], got[2], expect["mime"]))


def _step_reply(store: Store, step: dict) -> Reply:
    return store.request(step["method"], step["origin"], step["target"], _payload(step) or b"")


def _resource_of(store: Store, step: dict) -> tuple[str, str]:
    endpoint = store.routes.find(step["origin"], step["method"], standin.request_target(step["target"])[0])
    resource, _ = store.routes.stateful[(endpoint["origin"], endpoint["method"], endpoint["template"])]
    return resource["origin"], resource["collection"]


def _step_miss(store: Store, step: dict) -> set[tuple[str, str]]:
    reply = _step_reply(store, step)
    got = (reply.status, reply.mime, reply.body.decode("utf-8", "replace"))
    return set() if reply.mode != "stateful" or _matches(step["expect"], got) else {_resource_of(store, step)}


def model_misses(bundle: dict) -> set[tuple[str, str]]:
    store, missed = Store(bundle), set()
    for scenario in bundle["scenarios"]:
        store.reset(scenario["scenario_id"])
        for step in scenario["steps"]:
            missed |= _step_miss(store, step)
    return missed


def _check(port: int, index: int, step: dict) -> dict:
    got = call(port, step)
    return {"index": index, "method": step["method"], "target": step["target"],
            "expected_status": step["expect"]["status"], "status": got[0], "match": _matches(step["expect"], got)}


def _scenario_check(entry: dict, steps: list[dict]) -> dict:
    step, status = entry["check"]["step"], entry["check"]["status"]
    return {"index": entry["index"], "step": step, "status": status, "match": steps[step]["status"] == status}


def _scenario_checks(scenario: dict, steps: list[dict]) -> list[dict]:
    return [_scenario_check(c, steps) for c in scenario["checks"] if c["state"] == standin.CHECKED]


def _rows(scenario: dict, state_: str) -> list[int]:
    return [c["index"] for c in scenario["checks"] if c["state"] == state_]


LOSSES = (("capture-dropped", "dropped"), ("capture-lost", "lost"), ("capture-failures", "failures"))


def gaps(scenario: dict) -> list[str]:
    found = [] if scenario["checks"] else ["no-scenario-record"]
    found += [name for name, key in LOSSES if scenario["capture"][key]]
    return found + ([] if _rows(scenario, standin.CHECKED) else ["no-checked-step"])


def _verdict(result: dict) -> str:
    if not all(s["match"] for s in result["steps"] + result["checks"]):
        return "failed"
    return "passed" if not result["missing"] and not result["gaps"] else "incomplete"


def _reset_to(port: int, sid: str) -> None:
    status = call(port, {"method": "POST", "target": f"{CONTROL}reset?scenario={sid}", "body": None})[0]
    if status != 200:
        raise TaskError(f"the stand-in refused the reset of {sid} with status {status}")


def _page_gaps(scenario: dict, proven: set[int]) -> list[str]:
    return [g for g in gaps(scenario) if not (proven and g == "no-checked-step")]


def _page_fields(scenario: dict, pages: scenario_compare.Pages | None) -> dict:
    rows = (pages or scenario_compare.Pages()).rows(scenario)
    proven = {r["index"] for r in rows if r["state"] == standin.CHECKED}
    return {"pages": rows, "missing": [i for i in _rows(scenario, standin.MISSING) if i not in proven],
            "gaps": _page_gaps(scenario, proven)}


def replay_scenario(port: int, scenario: dict, pages: scenario_compare.Pages | None = None) -> dict:
    _reset_to(port, scenario["scenario_id"])
    steps = [_check(port, i, step) for i, step in enumerate(scenario["steps"])]
    result = {"scenario_id": scenario["scenario_id"], "units": scenario["units"], "status": "",
              "excluded": len(_rows(scenario, standin.EXCLUDED)), "steps": steps,
              "checks": _scenario_checks(scenario, steps), **_page_fields(scenario, pages)}
    result["status"] = _verdict(result)
    return result


def _chosen(bundle: dict, names: list[str] | None) -> list[dict]:
    known = {s["scenario_id"]: s for s in bundle["scenarios"]}
    missing = sorted(set(names or []) - set(known))
    if missing:
        raise TaskError(f"the bundle has no scenario {', '.join(missing)}; it has {', '.join(known) or 'none'}")
    return [known[n] for n in names] if names else list(known.values())


def replay_all(bundle: dict, scenarios: list[dict], pages: scenario_compare.Pages | None = None) -> list[dict]:
    server = make_server(bundle, True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        port = server.server_address[1]
        return [replay_scenario(port, s, pages) for s in scenarios]
    finally:
        server.shutdown()
        server.server_close()


def _print_replay(results: list[dict]) -> int:
    counts = {k: [r["scenario_id"] for r in results if r["status"] == k] for k in ("passed", "failed", "incomplete")}
    print(json.dumps({"scenarios": results, **{k: len(v) for k, v in counts.items()}}, indent=2))
    print(f"replayed {len(results)} scenario(s); failed: {', '.join(counts['failed']) or 'none'}; "
          f"incomplete: {', '.join(counts['incomplete']) or 'none'}", file=sys.stderr)
    return 0 if len(counts["passed"]) == len(results) else 1


def _replay(args) -> int:
    bundle = load_bundle(args.bundle)
    if not bundle["scenarios"]:
        raise TaskError(f"refused {args.bundle}: the bundle has no scenario to replay, so nothing is proven")
    return _print_replay(replay_all(bundle, _chosen(bundle, args.scenario), _pages(args.task)))


def _pages(task_dir: str | None) -> scenario_compare.Pages | None:
    if task_dir is None:
        return None
    pages = scenario_compare.page_verdicts(state.load(task_dir))
    for line in pages.refused:
        print(f"recreate standin replay: page checks skip a record: {line}", file=sys.stderr)
    return pages


def _test_argv(args) -> list[str]:
    argv = args.argv[1:] if args.argv[:1] == ["--"] else args.argv
    if not argv:
        raise TaskError("give the test command after --")
    if shutil.which(argv[0]) is None:
        raise TaskError(f"the test command {argv[0]} does not exist")
    return argv


def allowed_isolation(no_sandbox: bool) -> str | None:
    kind = "sandbox-exec" if sandbox.kind() == "sandbox-exec" else None
    if kind is None and not no_sandbox:
        raise TaskError("refused: no OS sandbox can isolate the test command on this host; a caller sandbox does "
                        "not count, because standin test cannot verify its read and network rules; run standin test "
                        "where sandbox-exec starts, or pass --no-sandbox to run it with only a scrubbed environment")
    return kind


def state_base(bundle: str) -> Path | None:
    real = Path(os.path.realpath(bundle))
    return next((p.parent for p in real.parents if p.name in SIDES and p.parent.name), None)


def hidden_paths(bundle: str) -> list[str]:
    bases = {state.default_base(), state_base(bundle)} - {None}
    paths = [b / side for b in bases for side in HIDDEN_SIDES] + [Path.home() / d for d in sandbox.CREDENTIAL_DIRS]
    return sorted({os.path.realpath(p) for p in paths if p.exists()})


def _mark_rules(marks: tuple[str, str]) -> str:
    deny, allow = (path.replace("\\", "\\\\").replace('"', '\\"') for path in marks)
    return f'(deny file-read-data (literal "{deny}"))\n(allow file-read-data (literal "{allow}"))\n'


def _wrapped(run: "TestRun", tmp: str, port: int, marks: tuple[str, str]) -> list[str]:
    if run.kind != "sandbox-exec":
        return run.argv
    profile = sandbox.profile(run.hidden, [tmp]) + _mark_rules(marks)
    profile += f'(allow network-outbound (remote ip "localhost:{int(port)}"))\n'
    return [sandbox.SANDBOX_EXEC, "-p", profile, *run.argv]


def _test_env(url: str, tmp: str) -> dict:
    env = {k: os.environ[k] for k in sandbox.PASS_ENV if k in os.environ}
    env.update(HOME=tmp, TMPDIR=tmp, PYTHONDONTWRITEBYTECODE="1", PIP_NO_INDEX="1", npm_config_offline="true")
    env[STANDIN_ENV] = url
    return env


class Stop:
    def __init__(self) -> None:
        self.arrived = False

    def handle(self, signum, frame) -> None:
        self.arrived = True

    def install(self) -> "Stop":
        for sig in STOP_SIGNALS:
            signal.signal(sig, self.handle)
        return self

    def wait(self) -> None:
        while not self.arrived:
            time.sleep(STOP_POLL)


@dataclass
class TestRun:
    argv: list[str]
    kind: str | None
    hidden: list[str]
    timeout: float
    stop: Stop


def _start(run: TestRun, tmp: str, port: int, marks: tuple[str, str]) -> subprocess.Popen:
    try:
        return subprocess.Popen(_wrapped(run, tmp, port, marks),
                                env=_test_env(f"http://{HOST}:{port}", tmp), stdin=subprocess.DEVNULL,
                                start_new_session=True)
    except FileNotFoundError as e:
        raise TaskError(f"the test command {run.argv[0]} does not exist") from e


def _wait(proc: subprocess.Popen, run: TestRun) -> int:
    deadline = time.monotonic() + run.timeout
    while not run.stop.arrived:
        try:
            return proc.wait(timeout=STOP_POLL)
        except subprocess.TimeoutExpired:
            if time.monotonic() >= deadline:
                return TEST_TIMEOUT_EXIT
    return TERMINATED_EXIT


def run_marks(folder: str) -> tuple[str, str]:
    real = os.path.realpath(folder)
    deny, allow = (os.path.join(real, name) for name in runner.MARKS)
    for mark in (deny, allow):
        os.close(os.open(mark, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600))
    return deny, allow


def _end_children(procs: list[subprocess.Popen], marks: tuple[str, str]) -> None:
    for proc in procs:
        report = runner.teardown(proc, marks)
        if report["status"] == "failed":
            raise TaskError(f"could not confirm that the process group of the test command is gone "
                            f"({report['survivors']} survivor(s), error: {report['error'] or 'none'}); "
                            f"look for its processes before you trust this host")
        proc.wait()


def _run_child(run: TestRun, tmp: str, port: int, marks: tuple[str, str]) -> int:
    procs = []
    try:
        if run.stop.arrived:
            return TERMINATED_EXIT
        procs.append(_start(run, tmp, port, marks))
        return _wait(procs[0], run)
    finally:
        _end_children(procs, marks)


def _run_test(run: TestRun, port: int) -> int:
    with tempfile.TemporaryDirectory(prefix="standin-test-") as tmp, \
            tempfile.TemporaryDirectory(prefix="standin-marks-") as folder:
        return _run_child(run, os.path.realpath(tmp), port, run_marks(folder))


def _serve_for(bundle: dict, run: TestRun) -> tuple[str, int]:
    server = make_server(bundle, True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    address = _address(server)
    try:
        return address["url"], _run_test(run, address["port"])
    finally:
        server.shutdown()
        server.server_close()


def _test_run(args, stop: Stop) -> TestRun:
    argv, hidden = _test_argv(args), hidden_paths(args.bundle)
    return TestRun(argv, allowed_isolation(args.no_sandbox), hidden, args.timeout, stop)


def _print_test(run: TestRun, url: str, code: int) -> None:
    print(json.dumps({"url": url, "argv": run.argv, "exit_code": code, "sandbox": run.kind}))
    if run.kind is None:
        print("stand-in test: WARNING no OS sandbox isolates the test command; only the environment is scrubbed",
              file=sys.stderr)
    print(f"stand-in test: the test command ends with exit code {code}", file=sys.stderr)


def _test(args) -> int:
    stop = Stop().install()
    bundle = load_bundle(args.bundle)
    run = _test_run(args, stop)
    url, code = _serve_for(bundle, run)
    if stop.arrived:
        print("stand-in test: stopped; the test command and its process group are ended", file=sys.stderr)
        return TERMINATED_EXIT
    _print_test(run, url, code)
    return code


def _address(server: ThreadingHTTPServer) -> dict:
    port = server.server_address[1]
    return {"host": HOST, "port": port, "url": f"http://{HOST}:{port}"}


def _serve(args) -> int:
    stop = Stop().install()
    server = make_server(load_bundle(args.bundle), False)
    print(json.dumps(_address(server)), flush=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    stop.wait()
    server.shutdown()
    server.server_close()
    print("stand-in stopped", file=sys.stderr)
    return 0


def _build_summary(report: dict) -> str:
    counts = report["coverage"]["counts"]
    where = report["bundle"] or (f"the draft {report['draft']}" if report["draft"] else
                                 f"no draft; the rejected bundle stays in {report['rejected']}")
    leaks = f"; {len(report['findings'])} leak finding(s) block the publication" if report["findings"] else ""
    return (f"stand-in: {counts['stateful']} stateful, {counts['static-replay']} static-replay, "
            f"{counts['unmodeled']} unmodeled endpoint(s); wrote {where}{leaks}")


def _print_report(report: dict) -> None:
    print(json.dumps(report, indent=2, ensure_ascii=True))
    print(_build_summary(report), file=sys.stderr)


def _inputs(args) -> tuple[list[str], list[str]]:
    if not (args.capture or args.scenario):
        raise TaskError("give at least 1 --capture or --scenario")
    return args.capture or [], args.scenario or []


def _build(args) -> int:
    t = state.load(args.task)
    code, report = standin.build(t, _inputs(args), args.secrets_file, model_misses)
    _print_report(report)
    return code


def _publish(args) -> int:
    t = state.load(args.task)
    code, report = standin.publish(t, args.secrets_file)
    _print_report(report)
    return code


ACTIONS = {"build": _build, "publish": _publish, "serve": _serve, "replay": _replay, "test": _test}


def _task_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task folder (C) that recreate acquire printed")
    p.add_argument("--secrets-file", help="declared secrets: a JSON list of strings, or 1 per line")


def _build_arguments(p) -> None:
    _task_arguments(p)
    p.add_argument("--capture", action="append", help="a redacted capture.json inside C; repeat it")
    p.add_argument("--scenario", action="append",
                   help="a scenario.json of recreate web scenario inside C; its capture is read; repeat it")


def _bundle_argument(p) -> None:
    p.add_argument("--bundle", required=True, help="the bundle, normally K/standin/bundle.json")


def _replay_arguments(p) -> None:
    _bundle_argument(p)
    p.add_argument("--scenario", action="append", help="a scenario id to replay; repeat it; default all")
    p.add_argument("--task", help="the task folder (C); a DOM assert step is checked by its scenario-compare record")


def _test_arguments(p) -> None:
    _bundle_argument(p)
    p.add_argument("--timeout", type=float, default=TEST_TIMEOUT, help="seconds for the test command")
    p.add_argument("--no-sandbox", action="store_true",
                   help="run the test command with only a scrubbed environment when no OS sandbox is usable")
    p.add_argument("argv", nargs=argparse.REMAINDER, help="-- then the test command; it gets RECREATE_STANDIN_URL")


SUBCOMMANDS = (
    ("build", "infer a stand-in bundle from redacted captures and write the draft to D/standin/", _build_arguments),
    ("publish", "copy the sanitized draft to K/standin/ after GATE 1 and the leakage scan", _task_arguments),
    ("serve", "serve a stand-in bundle on 127.0.0.1 at a free port until stopped", _bundle_argument),
    ("replay", "replay the recorded scenarios of a bundle against a loopback stand-in", _replay_arguments),
    ("test", "serve a stand-in bundle on 127.0.0.1 for 1 test command, then stop", _test_arguments),
)


def add_arguments(p) -> None:
    sub = p.add_subparsers(dest="action", metavar="<action>", required=True)
    for name, text, arguments in SUBCOMMANDS:
        arguments(sub.add_parser(name, help=text))


def run(args) -> int:
    return ACTIONS[args.action](args)
