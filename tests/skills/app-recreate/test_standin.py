from __future__ import annotations

import ast
import copy
import hashlib
import http.client
import io
import json
import os
import signal
import subprocess
import sys
import threading
import time
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

from base import INTAKE_SCRIPTS, RECREATE, RecreateTestCase, bind, operator_decision
from intakelib import index, sandbox
from intakelib.recreate import app_domain, app_roles, authority, cmd_standin, standin, state
from intakelib.task import TaskError

TASK_ID = "20261207-090000-c4d5e6"
ORIGIN = "https://app.example.test"
SOURCE_URL = "https://github.com/acmeworks/widgetforge"
SOURCE_TEXT = (
    "export function computeCartTotal_v2(lineItems, discountTable) {\n"
    "  const subtotalInCents = lineItems.reduce((acc, row) => acc + row.unitPriceCents * row.quantity, 0);\n"
    "  return applyRegionalSurcharge(subtotalInCents, discountTable.regionCode, discountTable.tierLevel);\n"
    "}\n"
)
INVENTORY = {
    "task_id": TASK_ID,
    "source": {"kind": "git", "input": SOURCE_URL + ".git", "url": SOURCE_URL, "ref": None,
               "commit": "4f0c2e9d1b7a3c5e8f6d2a1b9c0e7f3a5d8b6c4e", "archive_sha256": None},
    "files": [{"path": "src/cart/totals.js", "bytes": 10, "sha256": None, "language": "javascript", "role": "source"}],
}
FINGERPRINTS = {
    "shingle_k": index.SHINGLE_K, "sample_mod": index.SAMPLE_MOD,
    "identifiers": sorted({n for n in index.IDENT_RE.findall(SOURCE_TEXT) if index.is_distinctive(n)}),
    "shingles": sorted(index.shingles(SOURCE_TEXT)),
    "coverage": {"complete": True, "truncated": False, "fingerprinted": ["runs/w-0123456789abcdef/capture.json", "runs/w-fedcba9876543210/capture.json"], "omitted": []},
}
TASK_MANIFEST = {"task_id": TASK_ID, "skill": "app-recreate", "created": "2026-12-07T09:00:00+00:00", "phase": "gate1"}
CAPTURE_REL = "runs/w-0123456789abcdef/capture.json"
SECOND_REL = "runs/w-fedcba9876543210/capture.json"
SCENARIO_REL = "runs/w-0123456789abcdef/scenario.json"
DRAFT_KEY = "D/standin/bundle.json"
CAPABILITY = "todos"
CLEAN_ID = "u-0123456789ab"
EVIDENCE = {"url": None, "http": [], "console": [], "navigations": [], "dom": None, "storage": None,
            "screenshot": None}
PRIVATE = "computeCartTotal_v2"
RECREATE_DIR = INTAKE_SCRIPTS / "intakelib" / "recreate"
STANDIN_NAMES = frozenset(("BUNDLE_REL", "STANDIN_BUNDLE"))
CAPTURE_GAPS = ["no-scenario-record", "no-checked-step"]

MILK = {"id": 1, "title": "Buy milk", "done": False}
DOG = {"id": 2, "title": "Walk dog", "done": True}
CREATED_AT = "2026-12-07T10:00:00Z"
REPORT = {"id": 3, "title": "Write report", "done": False, "createdAt": CREATED_AT}
REPORT_DONE = {**REPORT, "done": True}
NOT_FOUND = {"error": "not found"}
CONFIG_TEXT = '{"theme": "dark",  "pageSize": 20}'
PLAN = {"id": 3, "title": "Plan trip", "done": False, "createdAt": CREATED_AT}

EXPECTED_MODES = {
    ("GET", "/api/todos"): "stateful",
    ("POST", "/api/todos"): "stateful",
    ("GET", "/api/todos/{id}"): "stateful",
    ("PUT", "/api/todos/{id}"): "stateful",
    ("DELETE", "/api/todos/{id}"): "stateful",
    ("GET", "/api/config"): "static-replay",
    ("POST", "/api/feedback"): "static-replay",
    ("GET", "/api/avatar/{id}"): "unmodeled",
    ("OPTIONS", "/api/todos"): "unmodeled",
    ("GET", "/api/slow"): "unmodeled",
    ("WEBSOCKET", "/live"): "unmodeled",
}


def body(value, binary: bool = False, truncated: bool = False) -> dict | None:
    if value is None:
        return None
    text = value if isinstance(value, str) else json.dumps(value)
    return {"text": None if binary else text, "bytes": len(text), "truncated": truncated, "binary": binary}


def tx(seq: int, method: str, path: str, status: int | None, request=None, response=None,
       mime: str | None = "application/json", url: str | None = None, redirects=(), **flags) -> dict:
    return {
        "seq": seq, "step": None, "method": method, "url": url or ORIGIN + path, "status": status, "mime": mime,
        "redirects": list(redirects), "request_headers": [{"name": "Accept", "value": "application/json"}],
        "response_headers": [{"name": "Content-Type", "value": mime or "text/plain"}],
        "request_body": body(request), "response_body": body(response, **flags), "redacted": True,
    }


def crud_transactions() -> list[dict]:
    return [
        tx(1, "GET", "/api/todos", 200, response=[MILK, DOG]),
        tx(2, "POST", "/api/todos", 201, request={"title": "Write report", "done": False}, response=REPORT),
        tx(3, "GET", "/api/todos/3", 200, response=REPORT),
        tx(4, "PUT", "/api/todos/3", 200, request={"title": "Write report", "done": True}, response=REPORT_DONE),
        tx(5, "GET", "/api/todos/3", 200, response=REPORT_DONE),
        tx(6, "DELETE", "/api/todos/3", 204, mime=None),
        tx(7, "GET", "/api/todos/3", 404, response=NOT_FOUND),
        tx(8, "GET", "/api/todos", 200, response=[MILK, DOG]),
        tx(9, "GET", "/api/config", 200, response=CONFIG_TEXT),
        tx(10, "POST", "/api/feedback", 202, request={"text": "great"}, response={"queued": True}),
        tx(11, "GET", "/api/avatar/7", 200, response="PNG", mime="image/png", binary=True),
        tx(12, "OPTIONS", "/api/todos", 204, mime=None),
        tx(13, "GET", "/api/slow", None, mime=None),
        tx(14, "GET", "", 200, response="x", mime="text/plain", url="data:text/plain,x"),
    ]


def clean_transactions() -> list[dict]:
    return crud_transactions()[:10]


FRAME = {"seq": 15, "step": None, "url": "wss://app.example.test/live", "direction": "received",
         "opcode": 1, "data": "{}", "bytes": 2, "truncated": False, "redacted": True}


def capture(transactions: list[dict] | None = None, frames: bool | None = None) -> dict:
    return {
        "capture_id": "w-0123456789abcdef", "task_id": TASK_ID, "created": "2026-12-07T10:00:00Z", "source": "har",
        "origins": [ORIGIN], "redaction": {"redacted": True, "count": 0, "kinds": {}},
        "navigations": [], "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []},
        "http": crud_transactions() if transactions is None else transactions,
        "websocket": [dict(FRAME)] if (transactions is None if frames is None else frames) else [],
        "screenshots": [], "scripts": [], "routes": {"discovered": [], "reached": []},
        "coverage_unknowns": [], "excluded": 0, "dropped": 0,
    }


def scenario_record(capture_rel: str = CAPTURE_REL, name: str = CAPABILITY) -> dict:
    return {"scenario_id": "w-1111111111111111", "task_id": TASK_ID, "name": name, "capture": capture_rel,
            "created": "2026-12-07T10:00:00Z", "status": "passed",
            "steps": [{"index": 0, "action": "navigate", "target": "/", "status": "passed", "error": None,
                       "evidence": dict(EVIDENCE)}],
            "teardown": {"disposed": True}, "coverage_unknowns": [],
            "redaction": {"redacted": True, "count": 0, "kinds": {}}}


def har_side(body_value, mime: str | None) -> dict:
    if body_value is None:
        return {"mimeType": mime or ""}
    return {"mimeType": mime or "", "text": body_value["text"]}


def har_entry(t: dict) -> dict:
    request = {"method": t["method"], "url": t["url"], "headers": [{"name": "Content-Type",
                                                                    "value": "application/json"}]}
    if t["request_body"]:
        request["postData"] = har_side(t["request_body"], "application/json")
    return {"request": request, "response": {"status": t["status"], "headers": [],
                                             "content": har_side(t["response_body"], t["mime"])}}


def har(transactions: list[dict]) -> dict:
    return {"log": {"version": "1.2", "entries": [har_entry(t) for t in transactions]}}


def make(sources: list) -> dict:
    return standin.make_bundle(sources, "2026-12-07T10:00:00Z", cmd_standin.model_misses)


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")
    return path


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def modes(report: dict) -> dict:
    return {(e["method"], e["template"]): e["mode"] for e in report["coverage"]["endpoints"]}


def exclusions(report: dict) -> set:
    return {(x["seq"], x["reason"]) for x in report["coverage"]["exclusions"]}


def standin_paths() -> set[tuple[str, str]]:
    found = set()
    for path in sorted(RECREATE_DIR.glob("*.py")):
        tree = ast.parse(path.read_text(encoding="utf-8"))
        for fn in (n for n in ast.walk(tree) if isinstance(n, ast.FunctionDef)):
            if any(_clean_standin(n) for n in ast.walk(fn)):
                found.add((path.name, fn.name))
    return found


def _clean_standin(node) -> bool:
    if not (isinstance(node, ast.BinOp) and isinstance(node.op, ast.Div)):
        return False
    parts = list(ast.walk(node))
    on_k = any(isinstance(p, ast.Attribute) and p.attr == "k" for p in parts)
    return on_k and any(_names_standin(p) for p in parts)


def _names_standin(node) -> bool:
    if isinstance(node, ast.Constant):
        return node.value == "standin"
    if isinstance(node, ast.Name):
        return node.id in STANDIN_NAMES
    return isinstance(node, ast.Attribute) and node.attr in STANDIN_NAMES


class Server:
    def __init__(self, test: RecreateTestCase, bundle: Path) -> None:
        self.proc = subprocess.Popen([sys.executable, "-I", "-B", str(RECREATE), "standin", "serve", "--bundle",
                                      str(bundle)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        test.addCleanup(self.stop)
        line = self.proc.stdout.readline()
        test.assertTrue(line, self.proc.stderr.read() if self.proc.poll() is not None else "no address line")
        self.address = json.loads(line)
        self.port = self.address["port"]

    def stop(self) -> None:
        if self.proc.poll() is None:
            self.proc.terminate()
        self.proc.communicate(timeout=10)

    def call(self, method: str, target: str, payload=None, origin: str | None = None) -> tuple[int, str, bytes]:
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        data = None if payload is None else json.dumps(payload).encode()
        headers = {"Content-Type": "application/json"} if data is not None else {}
        if origin:
            headers["X-Standin-Origin"] = origin
        try:
            conn.request(method, target, body=data, headers=headers)
            r = conn.getresponse()
            return r.status, r.getheader("Content-Type") or "", r.read()
        finally:
            conn.close()

    def json(self, method: str, target: str, payload=None) -> tuple[int, object]:
        status, _, raw = self.call(method, target, payload)
        return status, json.loads(raw) if raw else None


class StandinTestCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        base = self.state / "app-recreate"
        self.c = base / "contaminated" / TASK_ID
        self.d = base / "drafts" / TASK_ID
        self.k = base / "clean" / TASK_ID
        for sub in (self.c / "runs", self.d / "drafts", self.k / "handoff"):
            sub.mkdir(parents=True)
        write(self.c / "task.json", TASK_MANIFEST)
        for name, data in (("inventory.json", INVENTORY), ("fingerprints.json", FINGERPRINTS)):
            bind(self.c, self.c / name, data)
        self.bundle_path = self.k / "standin" / "bundle.json"
        self.draft_path = self.d / "standin" / "bundle.json"
        self.approved = False
        self.ends = 0

    def task(self):
        return state.load(str(self.c))

    def build(self, data: dict | None = None, *extra: str) -> subprocess.CompletedProcess:
        bind(self.c, self.c / CAPTURE_REL, capture() if data is None else data)
        return self.run_recreate("standin", "build", "--task", str(self.c), "--capture",
                                 str(self.c / CAPTURE_REL), *extra)

    def report(self, data: dict | None = None, code: int = 0) -> dict:
        r = self.build(data)
        self.assertEqual(r.returncode, code, r.stdout + r.stderr)
        return json.loads(r.stdout)

    def capabilities(self) -> tuple[list, Path]:
        caps = [{"capability_id": CAPABILITY, "clean_id": CLEAN_ID, "depends_on": [], "wave": 1, "unknowns": []}]
        return caps, bind(self.c, self.c / "capabilities.json", {
            "schema_version": 1, "target": {"kind": "web"}, "unknowns": [], "capabilities": caps})

    def approve(self) -> None:
        if self.approved:
            return
        caps, listing = self.capabilities()
        packet = bind(self.c, self.c / "gate1-packet.json", {
            "status": "awaiting-operator", "capabilities": caps,
            "capability_list": {"sha256": sha256(listing.read_bytes())}})
        graph = bind(self.c, self.c / "graph.json", {"units": {"nodes": [
            {"capability_id": CAPABILITY, "depends_on": []}]}})
        operator_decision(self.c, {
            "proceed": True, "task_id": TASK_ID, "decided": "2026-12-07T10:00:00+00:00",
            "packet_sha256": sha256(packet.read_bytes()), "graph_sha256": sha256(graph.read_bytes()),
            "target_language": "python",
            "target_language_source": "operator", "destination_path": str(self.tmp / "dest"),
            "dependency_policy": "stdlib-only", "allowed_dependencies": [], "capabilities": {CAPABILITY: "build"},
            "acknowledged_findings": []})
        write(self.c / "task.json", {**TASK_MANIFEST, "gate1": "approved", "phase": "gate1-approved"})
        self.approved = True

    def sanitize(self, digest: str | None = None, end_state: str = "done") -> None:
        log = app_roles.log_path(self.task())
        log.parent.mkdir(parents=True, exist_ok=True)
        self.ends += 1
        rid = f"r-{self.ends}"
        start = {"kind": "start", "id": rid, "role": "sanitizer", "unit": "standin", "run_id": None, "fix": None,
                 "worker": "w", "brief": "b", "status_file": str(self.tmp / "status.json"), "snapshot": "s",
                 "started": "2026-12-07T10:00:00+00:00", "mode": "fleet"}
        end = {"kind": "end", "id": rid, "state": end_state, "at": "2026-12-07T10:05:00+00:00", "incidents": []}
        if end_state == "done":
            end["draft_sha256"] = {DRAFT_KEY: digest or sha256(self.draft_path.read_bytes())}
        with open(log, "a", encoding="utf-8") as f:
            f.write(json.dumps(start) + "\n" + json.dumps(end) + "\n")

    def publish(self, *extra: str) -> subprocess.CompletedProcess:
        return self.run_recreate("standin", "publish", "--task", str(self.c), *extra)

    def published(self) -> None:
        self.approve()
        self.sanitize()
        r = self.publish()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def built(self, data: dict | None = None) -> dict:
        report = self.report(data)
        self.published()
        return report

    def bundle(self) -> dict:
        return json.loads(self.bundle_path.read_text(encoding="utf-8"))

    def serve(self, data: dict | None = None) -> Server:
        self.built(data)
        return Server(self, self.bundle_path)

    def replay(self, path: Path | None = None) -> tuple[int, dict]:
        r = self.run_recreate("standin", "replay", "--bundle", str(path or self.bundle_path))
        return r.returncode, json.loads(r.stdout) if r.stdout else {"stderr": r.stderr}

    def assert_replays(self, rows: list[dict]) -> dict:
        report = self.built(capture(rows))
        code, result = self.replay()
        self.assertEqual(code, 1, result)
        scenario = result["scenarios"][0]
        self.assertEqual((scenario["status"], scenario["gaps"]), ("incomplete", CAPTURE_GAPS))
        self.assertEqual([s["match"] for s in scenario["steps"]], [True] * len(rows))
        return report

    def build_scenario(self, steps: list[dict], data: dict | None = None, name: str = CAPABILITY) -> dict:
        self.capabilities()
        bind(self.c, self.c / CAPTURE_REL, data or capture(clean_transactions()))
        record = {**scenario_record(name=name), "steps": steps}
        path = bind(self.c, self.c / SCENARIO_REL, record)
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--scenario", str(path))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        return json.loads(self.draft_path.read_text(encoding="utf-8"))

    def scenario_built(self, steps: list[dict]) -> dict:
        bundle = self.build_scenario(steps)
        self.published()
        return bundle

    def public_names(self, doc) -> None:
        path = state.operator_root(self.task()) / "public-names.json"
        state.private_root(path.parent)
        path.write_text(json.dumps(doc), encoding="utf-8")

    def hand_off(self, names: list[str], routes: tuple[str, ...] = ()) -> None:
        contract = [{"kind": "other", "name": n} for n in names] + [{"kind": "http-route", "name": r} for r in routes]
        spec = bind(self.c, self.k / "handoff" / CAPABILITY / "spec.json", {"public_contract": contract})
        bind(self.c, self.k / "handoff" / "package.json", {
            "task_id": TASK_ID, "created": "2026-12-07T10:00:00+00:00",
            "items": [{"unit_id": CAPABILITY, "file": f"{CAPABILITY}/spec.json",
                       "sha256": sha256(spec.read_bytes())}]})


class RefusalTest(StandinTestCase):
    def test_build_refuses_a_capture_that_is_not_redacted(self) -> None:
        unflagged = capture()
        unflagged["redaction"]["redacted"] = False
        raw_tx = capture()
        raw_tx["http"][2]["redacted"] = False
        raw_frame = capture()
        raw_frame["websocket"][0]["redacted"] = False
        suppressed = capture()
        suppressed["redaction"]["kinds"] = {"suppressed": 1}
        missing = capture()
        del missing["redaction"]
        for name, data in (("top", unflagged), ("transaction", raw_tx), ("frame", raw_frame),
                           ("suppressed", suppressed), ("missing", missing)):
            with self.subTest(name):
                r = self.build(data)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("redact", r.stderr)
                self.assertFalse(self.draft_path.exists())

    def test_build_refuses_a_capture_that_fails_the_capture_schema(self) -> None:
        data = capture()
        data["extra"] = 1
        r = self.build(data)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("web-capture.schema.json", r.stderr)
        self.assertFalse(self.draft_path.exists())

    def test_build_refuses_a_capture_of_another_task(self) -> None:
        data = capture()
        data["task_id"] = "20261207-090000-ffffff"
        r = self.build(data)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("task", r.stderr)
        self.assertFalse(self.draft_path.exists())

    def test_build_refuses_a_capture_that_is_a_symlink(self) -> None:
        real = write(self.c / "runs" / "real.json", capture())
        link = self.c / "runs" / "link.json"
        os.symlink(real, link)
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--capture", str(link))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertFalse(self.draft_path.exists())

    def test_build_refuses_a_scenario_that_is_not_redacted(self) -> None:
        bind(self.c, self.c / CAPTURE_REL, capture())
        record = scenario_record()
        record["redaction"]["redacted"] = False
        path = bind(self.c, self.c / SCENARIO_REL, record)
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--scenario", str(path))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("redact", r.stderr)
        self.assertFalse(self.draft_path.exists())

    def test_build_refuses_a_capture_outside_the_contaminated_side(self) -> None:
        outside = write(self.tmp / "capture.json", capture())
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--capture", str(outside))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertFalse(self.draft_path.exists())

    def test_build_reports_a_leak_and_writes_nothing_to_the_clean_side(self) -> None:
        leaks = {
            "identifiers": {"error": "failed in computeCartTotal_v2 at line 4"},
            "source-name": {"note": "served by widgetforge"},
            "secret": {"session": "ghp_" + "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8"},
            "source-path": {"trace": "read " + str(self.c / "quarantine" / "src" / "totals.js")},
        }
        for check, payload in leaks.items():
            with self.subTest(check):
                data = capture([*crud_transactions(), tx(16, "GET", "/api/status", 200, response=payload)])
                report = self.report(data, 1)
                self.assertIn(check, {f["check"] for f in report["findings"]})
                self.assertFalse(self.bundle_path.exists())

    def test_build_reports_a_declared_secret(self) -> None:
        secrets = write(self.tmp / "secrets.json", ["Walk dog"])
        r = self.build(None, "--secrets-file", str(secrets))
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("secret", {f["check"] for f in json.loads(r.stdout)["findings"]})
        self.assertFalse(self.bundle_path.exists())

    def test_a_credential_field_of_a_json_body_is_a_finding(self) -> None:
        payload = {"profile": {"name": "Ann", "session id": "q8Zr2mVxKp"}}
        data = capture([*clean_transactions(), tx(16, "GET", "/api/me", 200, response=payload)])
        report = self.report(data, 1)
        self.assertIn("secret", {f["check"] for f in report["findings"]})

    def test_a_json_body_that_does_not_parse_is_excluded(self) -> None:
        data = capture([*clean_transactions(), tx(16, "GET", "/api/me", 200, response='{"token": "q8Z')])
        report = self.report(data)
        self.assertIn((16, "malformed"), exclusions(report))
        self.assertNotIn("q8Z", self.draft_path.read_text(encoding="utf-8"))

    def test_a_private_identifier_in_a_key_needs_a_handed_off_public_name(self) -> None:
        data = capture([*clean_transactions(), tx(16, "GET", "/api/cart", 200, response={PRIVATE: 5})])
        report = self.report(data, 1)
        self.assertIn("identifiers", {f["check"] for f in report["findings"]})
        self.hand_off([PRIVATE], ("GET /api/cart",))
        self.assertEqual(self.report(data, 1)["findings"][0]["check"], "identifiers")
        self.public_names({"public_names": [PRIVATE]})
        self.assertEqual(self.report(data)["findings"], [])

    def test_a_public_name_clears_only_the_routes_of_its_unit(self) -> None:
        self.hand_off([PRIVATE], ("GET /api/cart",))
        self.public_names({"public_names": [PRIVATE]})
        for path in ("/api/orders", "/api/cart/extra"):
            with self.subTest(path):
                data = capture([*clean_transactions(), tx(16, "GET", path, 200, response={PRIVATE: 5})])
                self.assertIn("identifiers", {f["check"] for f in self.report(data, 1)["findings"]})

    def test_a_public_name_clears_only_the_exact_whole_name(self) -> None:
        self.hand_off([f"{PRIVATE} total"], ("GET /api/cart",))
        self.public_names({"public_names": [f"{PRIVATE} total"]})
        data = capture([*clean_transactions(), tx(16, "GET", "/api/cart", 200, response={PRIVATE: 5})])
        self.assertIn("identifiers", {f["check"] for f in self.report(data, 1)["findings"]})

    def test_a_damaged_public_names_file_is_a_finding(self) -> None:
        self.hand_off([PRIVATE], ("GET /api/cart",))
        self.public_names({"public_names": PRIVATE})
        data = capture([*clean_transactions(), tx(16, "GET", "/api/cart", 200, response={PRIVATE: 5})])
        report = self.report(data, 1)
        self.assertLessEqual({"public-names", "identifiers"}, checks(report))

    def test_a_public_name_does_not_clear_the_same_name_in_a_value(self) -> None:
        self.hand_off([PRIVATE], ("GET /api/cart",))
        self.public_names({"public_names": [PRIVATE]})
        data = capture([*clean_transactions(), tx(16, "GET", "/api/cart", 200, response={"note": PRIVATE})])
        report = self.report(data, 1)
        self.assertIn("identifiers", {f["check"] for f in report["findings"]})

    def test_build_refuses_a_bundle_larger_than_the_reader_limit(self) -> None:
        big = "x" * 200_000
        rows = [tx(n, "GET", f"/api/page{n}", 200, response={"text": big}) for n in range(1, 5)]
        r = self.build(capture(rows))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("1000000", r.stderr)
        self.assertFalse(self.draft_path.exists())

    def test_serve_refuses_a_bundle_that_fails_the_schema(self) -> None:
        bad = write(self.k / "standin" / "bad.json", {"format": "standin-bundle/1"})
        r = self.run_recreate("standin", "serve", "--bundle", str(bad))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("standin-bundle", r.stderr)

    def test_serve_refuses_a_stateful_route_that_cannot_answer(self) -> None:
        self.built()
        no_resource = self.bundle()
        no_resource["resources"] = []
        null_read = self.bundle()
        null_read["resources"][0]["operations"]["read"] = None
        for name, data in (("no-resource", no_resource), ("null-operation", null_read)):
            with self.subTest(name):
                path = write(self.k / "standin" / f"{name}.json", data)
                r = self.run_recreate("standin", "serve", "--bundle", str(path))
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("stateful", r.stderr)


class PublishTest(StandinTestCase):
    def test_build_writes_the_draft_side_only(self) -> None:
        report = self.report()
        self.assertEqual(report["draft"], str(self.draft_path))
        self.assertEqual(report["sha256"], sha256(self.draft_path.read_bytes()))
        self.assertFalse(self.bundle_path.exists())

    def test_publish_records_the_sanitized_draft_in_the_authority_root(self) -> None:
        self.report()
        self.published()
        self.assertEqual(self.bundle_path.read_bytes(), self.draft_path.read_bytes())
        self.assertEqual(authority.check(self.task(), self.bundle_path), self.draft_path.read_bytes())

    def test_publish_needs_a_done_sanitizer_on_the_same_draft(self) -> None:
        self.report()
        self.approve()
        cases = (("none", None), ("other-digest", "0" * 64), ("error", "error"))
        for name, how in cases:
            with self.subTest(name):
                if how == "error":
                    self.sanitize(end_state="error")
                elif how:
                    self.sanitize(how)
                r = self.publish()
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn("sanitizer", r.stderr)
                self.assertFalse(self.bundle_path.exists())

    def test_a_sanitizer_of_an_earlier_draft_does_not_count(self) -> None:
        self.report()
        self.approve()
        self.sanitize()
        self.report(capture(clean_transactions()))
        r = self.publish()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("sanitizer", r.stderr)

    def test_publish_needs_an_approved_gate1(self) -> None:
        self.report()
        self.sanitize()
        r = self.publish()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("GATE 1", r.stderr)
        self.assertFalse(self.bundle_path.exists())

    def test_publish_scans_the_draft_again(self) -> None:
        self.report()
        draft = json.loads(self.draft_path.read_text(encoding="utf-8"))
        draft["static"][0]["responses"][0]["body"] = json.dumps({"note": f"see {PRIVATE}"})
        self.draft_path.write_text(json.dumps(draft), encoding="utf-8")
        self.approve()
        self.sanitize()
        r = self.publish()
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("identifiers", {f["check"] for f in json.loads(r.stdout)["findings"]})
        self.assertFalse(self.bundle_path.exists())

    def test_publish_refuses_a_script_body_that_the_sanitizer_added(self) -> None:
        self.report()
        draft = json.loads(self.draft_path.read_text(encoding="utf-8"))
        draft["static"][0]["responses"][0].update(mime="text/html", body="<!DOCTYPE html><p>hi</p>")
        self.draft_path.write_text(json.dumps(draft), encoding="utf-8")
        self.approve()
        self.sanitize()
        r = self.publish()
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("source-body", {f["check"] for f in json.loads(r.stdout)["findings"]})

    def test_publish_refuses_after_a_task_incident(self) -> None:
        self.built()
        folder = app_domain.incident_folders(self.task(), None)[0]
        write(folder / "incident-1.json", {"checks": ["domain-snapshot"]})
        r = self.publish()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("task-level domain incident", r.stderr)
        self.assertFalse(self.bundle_path.exists())
        self.assertNotIn("K/standin/bundle.json", authority.recorded(self.task()))

    def test_a_failed_publish_removes_the_earlier_bundle(self) -> None:
        self.built()
        self.assertTrue(self.bundle_path.exists())
        draft = json.loads(self.draft_path.read_text(encoding="utf-8"))
        draft["static"][0]["responses"][0]["body"] = json.dumps({"note": PRIVATE})
        self.draft_path.write_text(json.dumps(draft), encoding="utf-8")
        self.sanitize()
        r = self.publish()
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertFalse(self.bundle_path.exists())
        self.assertNotIn("K/standin/bundle.json", authority.recorded(self.task()))

    def test_a_failed_build_removes_the_earlier_draft(self) -> None:
        self.report()
        bad = capture()
        bad["extra"] = 1
        self.assertEqual(self.build(bad).returncode, 2)
        self.assertFalse(self.draft_path.exists())

    def test_only_standin_publish_writes_the_clean_standin_path(self) -> None:
        writers = {("standin.py", "publish_path")}
        readers = {("app_roles.py", "_clean_reads"), ("app_roles.py", "_standin_section"),
                   ("gate2.py", "load_standin")}
        found = standin_paths()
        self.assertEqual(found - readers, writers)


class CoverageTest(StandinTestCase):
    def test_every_recorded_endpoint_has_its_mode(self) -> None:
        report = self.report()
        self.assertEqual(modes(report), EXPECTED_MODES)
        self.assertEqual(report["coverage"]["counts"], {"stateful": 5, "static-replay": 2, "unmodeled": 4})

    def test_unmodeled_endpoints_and_exclusions_carry_a_reason(self) -> None:
        coverage = self.report()["coverage"]
        reasons = {(e["method"], e["template"]): e["reason"] for e in coverage["endpoints"]}
        self.assertEqual(reasons[("GET", "/api/avatar/{id}")], "binary-body")
        self.assertEqual(reasons[("OPTIONS", "/api/todos")], "unsupported-method")
        self.assertEqual(reasons[("GET", "/api/slow")], "no-response")
        self.assertIsNone(reasons[("GET", "/api/todos")])
        self.assertEqual(exclusions({"coverage": coverage}), {
            (11, "binary-body"), (12, "unsupported-method"), (13, "no-response"), (14, "bad-url"),
            (15, "websocket")})

    def test_every_stateful_endpoint_has_a_resource_route(self) -> None:
        self.built()
        bundle = self.bundle()
        resource = bundle["resources"][0]
        stateful = {(e["method"], e["template"]) for e in bundle["coverage"]["endpoints"] if e["mode"] == "stateful"}
        self.assertEqual(stateful, {("GET", resource["collection"]), ("POST", resource["collection"]),
                                    ("GET", resource["item"]), ("PUT", resource["item"]),
                                    ("DELETE", resource["item"])})
        self.assertNotIn(None, [resource["operations"][op] for op in ("list", "create", "read", "update", "delete")])
        self.assertNotIn("example.test", self.bundle_path.read_text(encoding="utf-8"))

    def test_initial_state_and_generated_fields_are_inferred(self) -> None:
        self.built()
        resource = self.bundle()["resources"][0]
        self.assertEqual((resource["collection"], resource["item"], resource["id_key"]),
                         ("/api/todos", "/api/todos/{id}", "id"))
        self.assertEqual(resource["initial"][0]["records"], [MILK, DOG])
        fields = {g["field"]: g for g in resource["generated"]}
        self.assertEqual(sorted(fields), ["createdAt", "id"])
        self.assertEqual(fields["id"]["kind"], "integer")
        self.assertEqual(fields["createdAt"]["observed"][0]["values"], [CREATED_AT])

    def test_build_reads_the_capture_that_a_scenario_names(self) -> None:
        bind(self.c, self.c / CAPTURE_REL, capture())
        path = bind(self.c, self.c / SCENARIO_REL, scenario_record())
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--scenario", str(path))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(modes(json.loads(r.stdout)), EXPECTED_MODES)

    def test_a_write_without_a_later_read_is_static(self) -> None:
        report = self.report(capture(crud_transactions()[:2]))
        self.assertEqual(modes(report)[("POST", "/api/todos")], "static-replay")
        self.assertEqual(modes(report)[("GET", "/api/todos")], "static-replay")

    def test_script_html_and_source_map_bodies_never_enter_the_bundle(self) -> None:
        script = "function computeTotals(){return 1}"
        rows = [*clean_transactions(),
                tx(16, "GET", "/static/app.js", 200, response=script, mime="application/javascript"),
                tx(17, "GET", "/static/app.js.map", 200, response={"version": 3, "sources": ["a.js"]}),
                tx(18, "GET", "/home", 200, response="<html><body>hi</body></html>", mime="text/html"),
                tx(19, "GET", "/legacy", 200, response="<!DOCTYPE html><p>x</p>", mime="text/plain")]
        report = self.report(capture(rows))
        self.assertTrue({(16, "source-body"), (17, "source-body"), (18, "source-body"),
                         (19, "source-body")} <= exclusions(report))
        for template in ("/static/app.js", "/static/app.js.map", "/home", "/legacy"):
            self.assertEqual(modes(report)[("GET", template)], "unmodeled")
        text = self.draft_path.read_text(encoding="utf-8")
        for leaked in ("computeTotals", '\\"sources\\"', "<html", "DOCTYPE"):
            self.assertNotIn(leaked, text)

    def test_an_exchange_that_did_not_complete_is_excluded(self) -> None:
        loading = {**tx(16, "GET", "/api/feed", 200, response={"rows": []}), "failure": {"stage": "loading",
                                                                                         "code": "net_reset"}}
        no_body = {**tx(17, "GET", "/api/feed", 200, response={"rows": []}), "failure": {"stage": "body",
                                                                                         "code": "evicted"}}
        found = standin.survey([capture([*clean_transactions(), loading, no_body])], ["scenario-1"])
        self.assertEqual({(x["seq"], x["reason"]) for x in found.exclusions}, {(16, "failure"), (17, "failure")})
        self.assertNotIn("/api/feed", {x.target for x in found.exchanges})

    def test_contradictory_step_and_screenshot_records_are_refused(self) -> None:
        good = {"index": 0, "action": "navigate", "target": "/", "status": "passed", "error": None,
                "evidence": {"seq": [1]}}
        failed_shot = {"seq": 1, "step": 0, "path": None, "sha256": None, "width": None, "height": None,
                       "error": "screenshot_invalid"}
        steps = {
            "passed-with-error": {**good, "error": {"code": "x"}},
            "cancelled-with-evidence": {**good, "status": "cancelled"},
            "cancelled-with-error": {**good, "status": "cancelled", "error": {"code": "x"}, "evidence": None},
            "failed-without-error": {**good, "status": "failed"},
        }
        shots = {
            "screenshot-file-and-error": {**failed_shot, "path": "runs/w-1/shots/1.png"},
            "screenshot-file-without-digest": {**failed_shot, "path": "runs/w-1/shots/1.png", "error": None},
        }
        for name, step in steps.items():
            with self.subTest(name):
                self.assertIsNotNone(standin.record_problem({"steps": [step]}, "scenario"))
        for name, shot in shots.items():
            with self.subTest(name):
                self.assertIsNotNone(standin.record_problem({"screenshots": [shot]}, "web-capture"))
        self.assertIsNone(standin.record_problem({"steps": [good]}, "scenario"))
        self.assertIsNone(standin.record_problem({"screenshots": [failed_shot]}, "web-capture"))

    def test_build_refuses_a_schema_valid_scenario_that_the_emitter_refuses(self) -> None:
        bind(self.c, self.c / CAPTURE_REL, capture())
        cancelled = {**scenario_record()["steps"][0], "status": "cancelled", "error": {"code": "x", "message": "x"},
                     "evidence": None}
        path = bind(self.c, self.c / SCENARIO_REL, {**scenario_record(), "steps": [cancelled]})
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--scenario", str(path))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("wrong error or evidence", r.stderr)

    def test_the_control_namespace_is_reserved(self) -> None:
        rows = [*clean_transactions(), tx(16, "GET", "/__standin/coverage", 200, response={"app": 1})]
        report = self.report(capture(rows))
        self.assertIn((16, "reserved-path"), exclusions(report))
        self.assertEqual(modes(report)[("GET", "/__standin/coverage")], "unmodeled")

    def test_redirects_are_reported_as_unmodeled(self) -> None:
        hop = [{"url": ORIGIN + "/old-config", "status": 301, "method": "GET"}]
        rows = [*clean_transactions(), tx(16, "GET", "/api/config", 200, response=CONFIG_TEXT, redirects=hop),
                tx(17, "GET", "/go", 302, mime=None)]
        report = self.report(capture(rows))
        self.assertEqual(modes(report)[("GET", "/old-config")], "unmodeled")
        self.assertEqual(modes(report)[("GET", "/go")], "unmodeled")
        self.assertTrue({(16, "redirect"), (17, "redirect")} <= exclusions(report))


class InferenceTest(StandinTestCase):
    def test_an_item_only_history_starts_from_the_first_read(self) -> None:
        rows = [tx(1, "GET", "/api/todos/1", 200, response=MILK),
                tx(2, "PATCH", "/api/todos/1", 200, request={"done": True}, response={**MILK, "done": True}),
                tx(3, "GET", "/api/todos/1", 200, response={**MILK, "done": True})]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("PATCH", "/api/todos/{id}")], "stateful")
        self.assertEqual(self.bundle()["resources"][0]["initial"][0]["records"], [MILK])

    def test_a_delete_with_no_known_earlier_state_stays_static(self) -> None:
        rows = [tx(1, "DELETE", "/api/todos/2", 204, mime=None),
                tx(2, "GET", "/api/todos/2", 404, response=NOT_FOUND),
                tx(3, "GET", "/api/todos", 200, response=[MILK])]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("DELETE", "/api/todos/{id}")], "static-replay")

    def test_a_queried_list_replays_its_recorded_responses(self) -> None:
        rows = [tx(1, "GET", "/api/todos?active=1", 200, response=[]),
                tx(2, "POST", "/api/todos", 201, request={"title": "Write report", "done": False}, response=REPORT),
                tx(3, "GET", "/api/todos/3", 200, response=REPORT),
                tx(4, "PATCH", "/api/todos/3", 200, request={"done": True}, response=REPORT_DONE),
                tx(5, "GET", "/api/todos/3", 200, response=REPORT_DONE),
                tx(6, "GET", "/api/todos?active=1", 200, response=[])]
        self.assert_replays(rows)

    def test_put_and_patch_keep_their_own_status(self) -> None:
        milk_done = {**MILK, "done": True}
        dog_open = {**DOG, "done": False}
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK, DOG]),
                tx(2, "PUT", "/api/todos/1", 204, request={"title": "Buy milk", "done": True}, mime=None),
                tx(3, "GET", "/api/todos/1", 200, response=milk_done),
                tx(4, "PATCH", "/api/todos/2", 200, request={"done": False}, response=dog_open),
                tx(5, "GET", "/api/todos/2", 200, response=dog_open)]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("PUT", "/api/todos/{id}")], "stateful")
        self.assertEqual(modes(report)[("PATCH", "/api/todos/{id}")], "stateful")

    def test_a_failed_create_keeps_the_resource_static(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK, DOG]),
                tx(2, "POST", "/api/todos", 409, request={"title": "Buy milk"}, response={"error": "duplicate"}),
                tx(3, "POST", "/api/todos", 201, request={"title": "Write report", "done": False}, response=REPORT),
                tx(4, "GET", "/api/todos/3", 200, response=REPORT)]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("POST", "/api/todos")], "static-replay")

    def test_a_create_that_returns_an_existing_item_is_not_a_create(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK, DOG]),
                tx(2, "POST", "/api/todos", 200, request={"title": "Buy milk"}, response=MILK),
                tx(3, "GET", "/api/todos/1", 200, response=MILK)]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("POST", "/api/todos")], "static-replay")

    def test_a_failed_read_does_not_confirm_a_delete(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK, DOG]),
                tx(2, "DELETE", "/api/todos/1", 204, mime=None),
                tx(3, "GET", "/api/todos/1", 503, response={"error": "busy"})]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("DELETE", "/api/todos/{id}")], "static-replay")

    def test_a_read_after_the_next_write_does_not_confirm(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK, DOG]),
                tx(2, "PATCH", "/api/todos/1", 200, request={"done": True}, response={**MILK, "done": True}),
                tx(3, "DELETE", "/api/todos/1", 204, mime=None),
                tx(4, "GET", "/api/todos", 200, response=[DOG])]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("PATCH", "/api/todos/{id}")], "static-replay")
        self.assertEqual(modes(report)[("DELETE", "/api/todos/{id}")], "stateful")

    def test_a_change_of_list_shape_keeps_the_resource_static(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK]),
                tx(2, "POST", "/api/todos", 201, request={"title": "Write report", "done": False}, response=REPORT),
                tx(3, "GET", "/api/todos", 200, response={"items": [MILK, REPORT], "total": 2})]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("GET", "/api/todos")], "static-replay")


class ReplayTest(StandinTestCase):
    def test_server_listens_on_loopback_only(self) -> None:
        server = self.serve()
        self.assertEqual(server.address["host"], "127.0.0.1")
        self.assertEqual(server.address["url"], f"http://127.0.0.1:{server.port}")
        listener = cmd_standin.make_server(self.bundle(), True)
        self.addCleanup(listener.server_close)
        self.assertEqual(listener.server_address[0], "127.0.0.1")
        self.assertGreater(listener.server_address[1], 0)

    def probe_test(self, *options: str, no_sandbox: bool = False) -> subprocess.CompletedProcess:
        self.built()
        probe = (f"import os, sys\n"
                 f"if 'STANDIN_PROBE_SECRET' in os.environ or 'RECREATE_STANDIN_URL' not in os.environ: sys.exit(3)\n"
                 f"try:\n    open({str(self.c / 'task.json')!r}).read()\nexcept OSError:\n    sys.exit(0)\n"
                 f"sys.exit(4)\n")
        env = {"STANDIN_PROBE_SECRET": "1", **({"SKILL_INTAKE_NO_SANDBOX": "1"} if no_sandbox else {})}
        return self.run_recreate("standin", "test", "--bundle", str(self.bundle_path), *options, "--",
                                 sys.executable, "-I", "-c", probe, env=env)

    @unittest.skipUnless(sandbox.kind() == "sandbox-exec", "the host cannot start sandbox-exec")
    def test_the_test_command_runs_in_seatbelt_with_a_scrubbed_environment(self) -> None:
        r = self.probe_test()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["sandbox"], "sandbox-exec")
        self.assertNotIn("WARNING", r.stderr)

    def test_the_test_command_is_refused_without_a_sandbox(self) -> None:
        r = self.probe_test(no_sandbox=True)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("no OS sandbox", r.stderr)
        self.assertIn("--no-sandbox", r.stderr)
        self.assertEqual(r.stdout, "")

    def test_no_sandbox_runs_with_a_scrubbed_environment_and_a_warning(self) -> None:
        r = self.probe_test("--no-sandbox", no_sandbox=True)
        self.assertEqual(r.returncode, 4, r.stderr)
        self.assertIsNone(json.loads(r.stdout)["sandbox"])
        self.assertIn("WARNING", r.stderr)

    def test_create_read_update_delete_read_is_stateful(self) -> None:
        server = self.serve()
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG]))
        status, created = server.json("POST", "/api/todos", {"title": "Plan trip", "done": False})
        self.assertEqual((status, created), (201, PLAN))
        self.assertEqual(server.json("GET", "/api/todos/3"), (200, created))
        status, updated = server.json("PUT", "/api/todos/3", {"title": "Plan trip", "done": True})
        self.assertEqual((status, updated), (200, {**created, "done": True}))
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG, updated]))
        self.assertEqual(server.call("DELETE", "/api/todos/3")[0], 204)
        self.assertEqual(server.json("GET", "/api/todos/3"), (404, NOT_FOUND))
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG]))

    def test_reset_restores_the_initial_state(self) -> None:
        server = self.serve()
        self.assertEqual(server.json("POST", "/api/todos", {"title": "One", "done": False}),
                         (201, {"id": 3, "title": "One", "done": False, "createdAt": CREATED_AT}))
        self.assertEqual(server.call("DELETE", "/api/todos/1")[0], 204)
        self.assertEqual(server.json("GET", "/api/todos")[1], [DOG, {**PLAN, "title": "One"}])
        self.assertEqual(server.json("POST", "/__standin/reset"), (200, {"reset": True, "scenario": None}))
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG]))
        self.assertEqual(server.json("POST", "/api/todos", {"title": "One", "done": False}),
                         (201, {"id": 3, "title": "One", "done": False, "createdAt": CREATED_AT}))

    def test_static_and_unmodeled_endpoints(self) -> None:
        server = self.serve()
        self.assertEqual(server.call("GET", "/api/config"), (200, "application/json", CONFIG_TEXT.encode()))
        self.assertEqual(server.json("POST", "/api/feedback", {"text": "other"}), (202, {"queued": True}))
        status, error = server.json("GET", "/api/avatar/7")
        self.assertEqual((status, error["error"]), (501, "unmodeled"))
        status, error = server.json("GET", "/api/nowhere")
        self.assertEqual((status, error["error"]), (404, "not_recorded"))

    def test_bad_input_is_a_caller_mistake(self) -> None:
        server = self.serve()
        status, _, raw = server.call("POST", "/api/todos", None)
        self.assertEqual((status, json.loads(raw)["error"]), (400, "invalid_json"))
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG]))

    def test_replay_passes_and_repeats_identically(self) -> None:
        self.scenario_built([scenario_step(0, HTTP_ASSERT)])
        runs = [self.run_recreate("standin", "replay", "--bundle", str(self.bundle_path)) for _ in range(2)]
        for r in runs:
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        report = json.loads(runs[0].stdout)
        self.assertEqual([(s["status"], s["units"]) for s in report["scenarios"]], [("passed", [CLEAN_ID])])
        self.assertEqual(len(report["scenarios"][0]["steps"]), 10)
        self.assertEqual(runs[0].stdout, runs[1].stdout)

    def test_a_capture_without_a_scenario_record_is_incomplete(self) -> None:
        self.built()
        code, result = self.replay()
        self.assertEqual(code, 1, result)
        scenario = result["scenarios"][0]
        self.assertEqual((scenario["status"], scenario["gaps"], scenario["units"]), ("incomplete", CAPTURE_GAPS, []))
        self.assertEqual(len(scenario["steps"]), 10)
        self.assertTrue(all(s["match"] for s in scenario["steps"]))

    def test_a_scenario_with_no_step_is_incomplete(self) -> None:
        self.built(capture([tx(1, "GET", "/api/slow", None, mime=None)]))
        code, result = self.replay()
        self.assertEqual(code, 1, result)
        self.assertEqual(result["scenarios"][0]["status"], "incomplete")
        self.assertEqual((result["scenarios"][0]["steps"], result["scenarios"][0]["gaps"]), ([], CAPTURE_GAPS))

    def test_replay_fails_on_a_changed_status_or_mime(self) -> None:
        self.built(capture(clean_transactions()))
        for name, change in (("status", {"status": 500}), ("mime", {"mime": "text/html"})):
            with self.subTest(name):
                bundle = self.bundle()
                bundle["scenarios"][0]["steps"][8]["expect"].update(change)
                code, result = self.replay(write(self.k / "standin" / f"{name}.json", bundle))
                self.assertEqual(code, 1, result)
                self.assertEqual(result["scenarios"][0]["status"], "failed")
                self.assertFalse(result["scenarios"][0]["steps"][8]["match"])

    def test_json_comparison_keeps_the_type(self) -> None:
        self.assertTrue(cmd_standin.same_body('{"a": true, "b": 1}', '{"b": 1, "a": true}'))
        self.assertFalse(cmd_standin.same_body('{"a": true}', '{"a": 1}'))
        self.assertFalse(cmd_standin.same_body('{"a": 1}', '{"a": 1.0}'))

    def test_a_har_import_of_recreate_web_replays_offline(self) -> None:
        script = tx(9, "GET", "/app.js", 200, response="console.log(1);", mime="application/javascript")
        crud = [t for t in crud_transactions() if t["seq"] <= 8] + [script]
        har_path = write(self.c / "imports" / "crud.har", har(crud))
        imported = self.run_recreate("web", "har", "--task", str(self.c), "--har", str(har_path),
                                     "--allow-origin", ORIGIN)
        self.assertEqual(imported.returncode, 0, imported.stderr)
        capture_path = self.c / json.loads(imported.stdout)["capture"]
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--capture", str(capture_path))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(modes(json.loads(r.stdout)), {
            **{k: v for k, v in EXPECTED_MODES.items() if k[1].startswith("/api/todos") and k[0] != "OPTIONS"},
            ("GET", "/app.js"): "unmodeled"})
        self.published()
        self.assertNotIn("console.log", self.bundle_path.read_text(encoding="utf-8"))
        code, result = self.replay()
        self.assertEqual(code, 1, result)
        scenario = result["scenarios"][0]
        self.assertEqual((scenario["status"], scenario["gaps"], len(scenario["steps"])),
                         ("incomplete", CAPTURE_GAPS, 8))
        self.assertTrue(all(s["match"] for s in scenario["steps"]))

    def two_captures(self) -> None:
        second = copy.deepcopy(capture([]))
        second["capture_id"] = "w-fedcba9876543210"
        nap = {"id": 9, "title": "Nap", "done": False, "createdAt": "2026-12-08T08:00:00Z"}
        second["http"] = [tx(1, "GET", "/api/todos", 200, response=[MILK]),
                          tx(2, "POST", "/api/todos", 201, request={"title": "Nap", "done": False}, response=nap),
                          tx(3, "GET", "/api/todos", 200, response=[MILK, nap])]
        bind(self.c, self.c / SECOND_REL, second)
        bind(self.c, self.c / CAPTURE_REL, capture(clean_transactions()))
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--capture", str(self.c / CAPTURE_REL),
                              "--capture", str(self.c / SECOND_REL))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.published()

    def test_two_captures_each_replay_from_their_own_state(self) -> None:
        self.two_captures()
        code, result = self.replay()
        self.assertEqual(code, 1, result)
        self.assertEqual([s["status"] for s in result["scenarios"]], ["incomplete", "incomplete"])
        self.assertTrue(all(s["match"] for c in result["scenarios"] for s in c["steps"]))

    def test_a_named_reset_never_takes_a_response_of_another_scenario(self) -> None:
        self.two_captures()
        server = Server(self, self.bundle_path)
        self.assertEqual(server.call("GET", "/api/config")[0], 200)
        self.assertEqual(server.json("POST", "/__standin/reset?scenario=scenario-2")[0], 200)
        status, error = server.json("GET", "/api/config")
        self.assertEqual((status, error["error"]), (404, "not_recorded"))


def scenario_step(index: int, inputs: dict, action: str = "assert", status: str = "passed", http=()) -> dict:
    evidence = {**EVIDENCE, "http": list(http)} if status == "passed" else None
    return {"index": index, "action": action, "target": None, "inputs": inputs, "status": status,
            "error": {"code": "x", "message": "x"} if status == "failed" else None, "evidence": evidence}


HTTP_ASSERT = {"request": "/api/todos/3", "status": 404}
DOM_ASSERT = {"selector": "#title", "text": "Buy milk"}


def rows_of(checks: list[dict]) -> list[tuple]:
    return [(c["state"], c["reason"]) for c in checks]


class ScenarioCheckTest(StandinTestCase):
    def checks_of(self, steps: list[dict], transactions: list[dict] | None = None) -> list:
        source = standin.Source(capture(transactions or clean_transactions()), steps)
        return make([source])["scenarios"][0]["checks"]

    def test_an_http_assert_is_checked_and_a_dom_assert_without_an_exchange_is_missing(self) -> None:
        bundle = self.build_scenario([scenario_step(0, HTTP_ASSERT), scenario_step(1, DOM_ASSERT)])
        self.assertEqual(bundle["scenarios"][0]["checks"], [
            {"index": 0, "action": "assert", "state": "checked", "reason": None, "check": {"step": 6, "status": 404}},
            {"index": 1, "action": "assert", "state": "missing", "reason": "not-recorded", "check": None}])
        code, result = self.replay(self.draft_path)
        self.assertEqual(code, 1, result)
        scenario = result["scenarios"][0]
        self.assertEqual((scenario["status"], scenario["missing"], scenario["excluded"]), ("incomplete", [1], 0))
        self.assertEqual(scenario["checks"], [{"index": 0, "step": 6, "status": 404, "match": True}])

    def test_only_the_6_browser_actions_without_an_exchange_are_excluded(self) -> None:
        actions = ("navigate", "click", "input", "wait", "save", "a11y")
        steps = [scenario_step(n, {"selector": "#a"}, action=a) for n, a in enumerate(actions)]
        self.assertEqual(rows_of(self.checks_of([*steps, scenario_step(6, DOM_ASSERT)])),
                         [("excluded", "browser-action")] * 6 + [("missing", "not-recorded")])

    def test_a_scenario_with_request_save_and_a11y_steps_builds_a_draft(self) -> None:
        steps = [scenario_step(0, {"url": "/api/todos/3"}, action="request", http=[6]),
                 scenario_step(1, {"name": "id", "json": "/id"}, action="save"),
                 {**scenario_step(2, {}, action="a11y", status="failed"), "evidence": {**EVIDENCE, "http": []}}]
        bundle = self.build_scenario(steps)
        self.assertEqual([(c["action"], c["state"]) for c in bundle["scenarios"][0]["checks"]],
                         [("request", "checked"), ("save", "excluded"), ("a11y", "missing")])

    def test_a_scenario_with_no_checked_step_does_not_pass(self) -> None:
        self.build_scenario([scenario_step(0, {"url": ORIGIN + "/"}, action="navigate"),
                             scenario_step(1, {"storage": {"area": "local", "key": "k", "equals": "v"}})])
        code, result = self.replay(self.draft_path)
        self.assertEqual(code, 1, result)
        scenario = result["scenarios"][0]
        self.assertEqual((scenario["status"], scenario["missing"], scenario["excluded"]), ("incomplete", [1], 1))
        self.assertEqual((scenario["checks"], scenario["gaps"]), ([], ["no-checked-step"]))

    def test_a_scenario_whose_every_step_is_checked_passes(self) -> None:
        self.build_scenario([scenario_step(0, HTTP_ASSERT)])
        code, result = self.replay(self.draft_path)
        self.assertEqual(code, 0, result)
        self.assertEqual((result["scenarios"][0]["status"], result["scenarios"][0]["missing"]), ("passed", []))

    def test_a_missing_step_stops_a_pass_and_an_excluded_step_does_not(self) -> None:
        self.build_scenario([scenario_step(0, HTTP_ASSERT), scenario_step(1, {"request": "/api/gone", "status": 200})])
        code, result = self.replay(self.draft_path)
        self.assertEqual(code, 1, result)
        self.assertEqual((result["scenarios"][0]["status"], result["scenarios"][0]["missing"]), ("incomplete", [1]))

    def test_a_browser_action_with_a_replayed_exchange_is_checked(self) -> None:
        click = scenario_step(0, {"selector": "#add"}, action="click", http=[2])
        self.assertEqual(self.checks_of([click])[0]["check"], {"step": 1, "status": 201})
        self.assertEqual(rows_of(self.checks_of([click])), [("checked", None)])

    def test_a_step_whose_exchange_the_wall_removes_is_excluded(self) -> None:
        rows = [*clean_transactions(), tx(11, "GET", "/home", 200, response="<html></html>", mime="text/html"),
                tx(12, "GET", "/notes", 200, response="plain words", mime="text/plain")]
        navigate = scenario_step(0, {"url": ORIGIN + "/home"}, action="navigate", http=[11])
        notes = scenario_step(1, {"request": "/notes", "status": 200})
        self.assertEqual(rows_of(self.checks_of([navigate, notes], rows)),
                         [("excluded", "source-body"), ("excluded", "unclassified-body")])

    def test_a_step_whose_exchange_is_lost_is_missing(self) -> None:
        slow = [*clean_transactions(), tx(11, "GET", "/api/slow", None, mime=None)]
        wait = scenario_step(0, {"ms": 5}, action="wait", http=[11])
        self.assertEqual(rows_of(self.checks_of([wait], slow)), [("missing", "no-response")])

    def test_a_step_that_did_not_pass_or_lost_evidence_is_missing(self) -> None:
        lost = scenario_step(1, HTTP_ASSERT)
        lost["evidence"]["failures"] = [{"what": "dom", "code": "timeout"}]
        failed = scenario_step(0, HTTP_ASSERT, status="failed")
        self.assertEqual(rows_of(self.checks_of([failed, lost])),
                         [("missing", "step-not-passed"), ("missing", "evidence-lost")])

    def test_capture_loss_makes_the_replay_incomplete(self) -> None:
        for key, value, gap in (("dropped", 1, "capture-dropped"), ("lost", 2, "capture-lost"),
                                ("failures", [{"what": "body", "code": "evicted"}], "capture-failures")):
            with self.subTest(key):
                data = capture(clean_transactions())
                data[key] = value
                bundle = self.build_scenario([scenario_step(0, HTTP_ASSERT)], data)
                code, result = self.replay(self.draft_path)
                self.assertEqual(code, 1, result)
                self.assertEqual((result["scenarios"][0]["status"], result["scenarios"][0]["gaps"]),
                                 ("incomplete", [gap]))
                self.assertGreater(bundle["scenarios"][0]["capture"][key if key != "failures" else "failures"], 0)

    def test_a_scenario_names_the_unit_of_its_capability(self) -> None:
        bundle = self.build_scenario([scenario_step(0, HTTP_ASSERT)])
        self.assertEqual(bundle["scenarios"][0]["units"], [CLEAN_ID])
        other = self.build_scenario([scenario_step(0, HTTP_ASSERT)], name="unlisted")
        self.assertEqual(other["scenarios"][0]["units"], [])

    def test_a_check_row_with_the_wrong_check_or_reason_fails_the_schema(self) -> None:
        bundle = self.build_scenario([scenario_step(0, HTTP_ASSERT)])
        for change in ({"check": None}, {"reason": "not-recorded"}, {"state": "missing"}):
            with self.subTest(change):
                broken = copy.deepcopy(bundle)
                broken["scenarios"][0]["checks"][0].update(change)
                self.assertTrue(standin.schema_errors(broken))

    def test_a_check_with_another_status_fails_the_replay(self) -> None:
        bundle = self.build_scenario([scenario_step(0, HTTP_ASSERT)])
        bundle["scenarios"][0]["checks"][0]["check"]["status"] = 200
        code, result = self.replay(write(self.d / "standin" / "changed.json", bundle))
        self.assertEqual(code, 1, result)
        self.assertEqual(result["scenarios"][0]["status"], "failed")
        self.assertFalse(result["scenarios"][0]["checks"][0]["match"])

    def test_only_a_passed_assert_with_a_recorded_request_and_status_is_a_check(self) -> None:
        slow = [*clean_transactions(), tx(11, "GET", "/api/slow", None, mime=None)]
        cases = {
            "other status": ([scenario_step(0, {"request": "/api/todos/3", "status": 500})], None,
                             ("missing", "not-recorded")),
            "no status": ([scenario_step(0, {"request": "/api/todos/3"})], None, ("missing", "not-recorded")),
            "failed step": ([scenario_step(0, HTTP_ASSERT, status="failed")], None, ("missing", "step-not-passed")),
            "lost exchange": ([scenario_step(0, {"request": "/api/slow", "status": 200})], slow,
                              ("missing", "not-recorded")),
            "not an assert": ([scenario_step(0, {"url": ORIGIN + "/api/todos/3"}, action="navigate")], None,
                              ("excluded", "browser-action")),
        }
        for name, (steps, transactions, row) in cases.items():
            with self.subTest(name):
                found = self.checks_of(steps, transactions)[0]
                self.assertEqual(((found["state"], found["reason"]), found["check"]), (row, None))
        self.assertEqual(self.checks_of([scenario_step(0, {"request": "/api/todos", "status": 201})])[0]["check"],
                         {"step": 1, "status": 201})

    def test_a_capture_without_a_scenario_has_no_checks(self) -> None:
        bundle = make([standin.Source(capture(clean_transactions()))])
        self.assertEqual((bundle["scenarios"][0]["checks"], bundle["scenarios"][0]["units"]), ([], []))

    def test_a_check_that_names_no_replay_step_fails_the_schema(self) -> None:
        bundle = self.build_scenario([scenario_step(0, HTTP_ASSERT)])
        bundle["scenarios"][0]["checks"][0]["check"]["step"] = 99
        self.assertTrue(standin.schema_errors(bundle))


def checks(report: dict) -> set:
    return {f["check"] for f in report["findings"]}


def alive(pid: int, wait: float) -> bool:
    end = time.monotonic() + wait
    while time.monotonic() < end:
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return False
        time.sleep(0.1)
    return True


def publish_pid(pid_file: Path, expression: str) -> str:
    part = f"{pid_file}.part"
    return (f"with open({part!r}, 'w') as f:\n    f.write(str({expression}))\n"
            f"os.replace({part!r}, {str(pid_file)!r})\n")


def stop(pid: int) -> None:
    try:
        os.kill(pid, signal.SIGKILL)
    except ProcessLookupError:
        return


class FakeChild:
    def __init__(self) -> None:
        self.ended = False
        self.returncode = None

    def wait(self, timeout: float | None = None) -> int:
        if not self.ended:
            raise subprocess.TimeoutExpired("fake child", timeout)
        self.returncode = -signal.SIGKILL
        return self.returncode


def hangup_ends_the_command(signum, frame) -> None:
    raise RuntimeError("standin test did not take SIGHUP; the default action ends the command and leaves the child")


class StopProbe:
    def __init__(self, test: unittest.TestCase, point: str, sigs: tuple, fake: FakeChild | None = None,
                 status: str = "clean") -> None:
        self.test, self.sigs, self.fake, self.status = test, sigs, fake, status
        self.todo = [point]
        self.started, self.ended = [], []
        self.real = (cmd_standin._start, cmd_standin.runner.teardown, cmd_standin._end_children,
                     cmd_standin.run_marks, subprocess.Popen)

    def deliver(self, name: str) -> None:
        if self.todo == [name]:
            self.todo.clear()
            for sig in self.sigs:
                os.kill(os.getpid(), sig)

    def run_marks(self, folder: str) -> tuple[str, str]:
        self.deliver("before-start")
        return self.real[3](folder)

    def popen(self, *args, **kwargs) -> subprocess.Popen:
        proc = self.real[4](*args, **kwargs)
        if self.todo == ["running"]:
            timer = threading.Timer(0.3, self.deliver, ("running",))
            timer.start()
            self.test.addCleanup(timer.cancel)
        self.deliver("while-start")
        return proc

    def start(self, *args):
        proc = self.fake or self.real[0](*args)
        self.started.append(proc)
        if self.fake is None:
            self.test.addCleanup(stop, proc.pid)
        self.deliver("after-start")
        return proc

    def end_children(self, *args) -> None:
        self.deliver("cleanup-entry")
        return self.real[2](*args)

    def teardown(self, proc, marks: tuple[str, str]) -> dict:
        self.ended.append(proc)
        self.deliver("inside-cleanup")
        if self.fake is None:
            return self.real[1](proc, marks)
        self.fake.ended = self.status != "failed"
        return {"status": self.status, "signals": [], "swept": 0, "survivors": int(not self.fake.ended),
                "error": None}

    def run(self, args) -> int:
        for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
            self.test.addCleanup(signal.signal, sig, signal.getsignal(sig))
        with mock.patch.object(cmd_standin.sandbox, "kind", return_value=None), \
                mock.patch.object(cmd_standin, "run_marks", side_effect=self.run_marks), \
                mock.patch.object(cmd_standin.subprocess, "Popen", new=self.popen), \
                mock.patch.object(cmd_standin, "_start", side_effect=self.start), \
                mock.patch.object(cmd_standin, "_end_children", side_effect=self.end_children), \
                mock.patch.object(cmd_standin.runner, "teardown", side_effect=self.teardown):
            return cmd_standin._test(args)


class WallTest(StandinTestCase):
    def test_a_rejected_build_keeps_its_bytes_in_c_and_writes_no_draft(self) -> None:
        data = capture([*clean_transactions(), tx(16, "GET", "/api/x", 200, response={"n": PRIVATE})])
        report = self.report(data, 1)
        self.assertFalse(self.draft_path.exists())
        self.assertIsNone(report["draft"])
        rejected = self.c / "standin" / "rejected-bundle.json"
        self.assertEqual((report["rejected"], sha256(rejected.read_bytes())), (str(rejected), report["sha256"]))

    def test_publish_needs_the_declared_secrets_of_the_build(self) -> None:
        secrets = write(self.tmp / "secrets.json", ["q8Zr2mVxKp"])
        self.assertEqual(self.build(None, "--secrets-file", str(secrets)).returncode, 0)
        self.approve()
        self.sanitize()
        r = self.publish()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("same declared secrets", r.stderr)
        self.assertEqual(self.publish("--secrets-file", str(secrets)).returncode, 0)

    def test_a_complete_endpoint_path_is_scanned_as_a_source_path(self) -> None:
        data = capture([*clean_transactions(), tx(16, "GET", "/api/src/cart/totals.js", 200, response={})])
        self.assertIn("source-path", checks(self.report(data, 1)))

    def test_a_mime_parameter_is_scanned(self) -> None:
        mime = f"application/json; profile={PRIVATE}"
        data = capture([*clean_transactions(), tx(16, "GET", "/api/me", 200, response={}, mime=mime)])
        self.assertIn("identifiers", checks(self.report(data, 1)))

    def test_a_formatted_json_body_gets_the_structured_scan(self) -> None:
        body_text = '\n  {"profile": {"session id": "q8Zr2mVxKp"}}'
        rows = {"response": tx(16, "GET", "/api/me", 200, response=body_text),
                "request": tx(16, "POST", "/api/me", 200, request=body_text, response={})}
        for side, row in rows.items():
            with self.subTest(side):
                report = self.report(capture([*clean_transactions(), row]), 1)
                self.assertIn("secret", checks(report))

    def test_a_body_without_a_data_format_is_excluded(self) -> None:
        rows = [*clean_transactions(),
                tx(16, "GET", "/api/boot", 200, response="window.init=function(){return 1}", mime="text/plain"),
                tx(17, "GET", "/api/meta", 200, response={"version": 3, "sources": ["a"], "mappings": "AAAA"}),
                tx(18, "POST", "/api/form", 200, request="a=1&b=2", response={})]
        rows[-1]["request_headers"] = [{"name": "Content-Type", "value": "application/x-www-form-urlencoded"}]
        report = self.report(capture(rows))
        self.assertTrue({(16, "unclassified-body"), (17, "source-body")} <= exclusions(report))
        self.assertEqual(modes(report)[("POST", "/api/form")], "static-replay")
        self.assertNotIn("window.init", self.draft_path.read_text(encoding="utf-8"))

    def test_publish_refuses_a_body_without_a_data_format(self) -> None:
        for name, change in (("text", {"mime": "text/plain", "body": "window.init=1"}),
                             ("broken-json", {"body": '{"a": '})):
            with self.subTest(name):
                self.report()
                draft = json.loads(self.draft_path.read_text(encoding="utf-8"))
                draft["static"][0]["responses"][0].update(change)
                self.draft_path.write_text(json.dumps(draft), encoding="utf-8")
                self.approve()
                self.sanitize()
                r = self.publish()
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertIn("source-body", checks(json.loads(r.stdout)))

    def test_the_form_exception_holds_only_for_a_form_encoded_request(self) -> None:
        form = [{"name": "Content-Type", "value": "application/x-www-form-urlencoded"}]
        rows = [*clean_transactions(),
                tx(16, "GET", "/api/boot", 200, response="window.init=function(){return 1}", mime=standin.FORM_MIME),
                tx(17, "POST", "/api/form", 200, request="a=(function(){})", response={})]
        rows[-1]["request_headers"] = form
        report = self.report(capture(rows))
        self.assertTrue({(16, "unclassified-body"), (17, "unclassified-body")} <= exclusions(report))
        self.assertFalse(standin.data_body("a=1&b=2", standin.FORM_MIME))
        self.assertTrue(standin.data_body("a=1&b=2", standin.FORM_MIME, True))

    def test_publish_refuses_a_response_text_that_claims_form_data(self) -> None:
        self.report()
        draft = json.loads(self.draft_path.read_text(encoding="utf-8"))
        draft["static"][0]["responses"][0].update(mime=standin.FORM_MIME, body="window.init=1")
        self.draft_path.write_text(json.dumps(draft), encoding="utf-8")
        self.approve()
        self.sanitize()
        r = self.publish()
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("source-body", checks(json.loads(r.stdout)))

    def test_a_json_body_with_a_repeated_member_is_malformed(self) -> None:
        text = '{"note": "' + PRIVATE + '", "note": "fine"}'
        data = capture([*clean_transactions(), tx(16, "GET", "/api/me", 200, response=text)])
        report = self.report(data)
        self.assertIn((16, "malformed"), exclusions(report))
        self.assertNotIn(PRIVATE, self.draft_path.read_text(encoding="utf-8"))

    def test_publish_and_the_authority_reader_agree_on_valid_json(self) -> None:
        cases = {"repeated-member": lambda raw: raw.replace(b'{\n  "format"', b'{\n  "format": "x",\n  "format"', 1),
                 "not-utf8": lambda raw: raw.replace(b'"created": "', b'"created": "\xff', 1)}
        for name, change in cases.items():
            with self.subTest(name):
                self.report()
                raw = change(self.draft_path.read_bytes())
                self.assertNotEqual(raw, self.draft_path.read_bytes())
                self.draft_path.write_bytes(raw)
                self.approve()
                self.sanitize()
                r = self.publish()
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn("repeated member", r.stderr)
                self.assertFalse(self.bundle_path.exists())
                with self.assertRaises(TaskError):
                    authority._object("D/standin/bundle.json", raw)

    def test_a_response_with_no_recorded_body_is_excluded(self) -> None:
        rows = [*clean_transactions(), tx(16, "GET", "/api/feed", 200, response=None)]
        self.assertIn((16, "no-body"), exclusions(self.report(capture(rows))))


class RebuildTest(StandinTestCase):
    def assert_withdrawn(self) -> None:
        self.assertFalse(self.bundle_path.exists())
        self.assertNotIn("K/standin/bundle.json", authority.recorded(self.task()))

    def test_a_rejected_rebuild_withdraws_the_earlier_publication(self) -> None:
        self.built()
        self.report(capture([*clean_transactions(), tx(16, "GET", "/api/x", 200, response={"n": PRIVATE})]), 1)
        self.assert_withdrawn()
        r = self.publish()
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("rejected", r.stderr)

    def test_a_failed_rebuild_withdraws_the_earlier_publication(self) -> None:
        self.built()
        bad = capture()
        bad["extra"] = 1
        self.assertEqual(self.build(bad).returncode, 2)
        self.assert_withdrawn()
        self.assertEqual(self.publish().returncode, 2)

    def test_a_missing_secrets_file_withdraws_the_publication(self) -> None:
        self.built()
        r = self.publish("--secrets-file", str(self.tmp / "none.json"))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assert_withdrawn()

    def test_a_build_while_a_role_runs_is_refused_and_changes_nothing(self) -> None:
        self.built()
        self.capabilities()
        log = app_roles.log_path(self.task())
        log.write_text(log.read_text(encoding="utf-8") + json.dumps({
            "kind": "start", "id": "r-writer", "role": "writer", "unit": CLEAN_ID, "run_id": None, "fix": None,
            "worker": "w", "brief": "b", "status_file": str(self.tmp / "writer.json"), "snapshot": "s",
            "started": "2026-12-07T10:10:00+00:00", "mode": "fleet"}) + "\n", encoding="utf-8")
        record = standin.build_record(self.task())
        before = (self.bundle_path.read_bytes(), self.draft_path.read_bytes())
        r = self.build(capture(clean_transactions()))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("1 active role", r.stderr)
        self.assertEqual((self.bundle_path.read_bytes(), self.draft_path.read_bytes()), before)
        self.assertEqual(standin.build_record(self.task()), record)
        self.assertIsNotNone(authority.trusted(self.task(), self.bundle_path))

    def test_a_failed_withdrawal_step_still_revokes_the_publication(self) -> None:
        self.built()
        self.draft_path.unlink()
        self.draft_path.mkdir()
        self.assertNotEqual(self.build().returncode, 0)
        self.assert_withdrawn()
        with self.assertRaises(TaskError):
            authority.trusted(self.task(), self.bundle_path)


class ModelTest(StandinTestCase):
    def test_a_later_item_read_does_not_change_an_earlier_list(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK]),
                tx(2, "GET", "/api/todos/2", 200, response=DOG),
                tx(3, "DELETE", "/api/todos/1", 204, mime=None),
                tx(4, "GET", "/api/todos", 200, response=[])]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("DELETE", "/api/todos/{id}")], "static-replay")

    def test_a_static_write_falls_back_for_its_resource(self) -> None:
        milk_done, dog2 = {**MILK, "done": True}, {**DOG, "title": "Walk cat"}
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK, DOG]),
                tx(2, "PATCH", "/api/todos/1", 200, request={"done": True}, response=milk_done),
                tx(3, "GET", "/api/todos/1", 200, response=milk_done),
                tx(4, "PUT", "/api/todos/2", 200, request={"title": "Walk cat", "done": True}, response=dog2),
                tx(5, "PATCH", "/api/todos/2", 200, request={"done": False}, response={**dog2, "done": False}),
                tx(6, "GET", "/api/todos/2", 200, response={**dog2, "done": False})]
        self.assert_replays(rows)

    def test_different_missing_outcomes_fall_back(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK, DOG]),
                tx(2, "GET", "/api/todos/5", 404, response=NOT_FOUND),
                tx(3, "DELETE", "/api/todos/1", 204, mime=None),
                tx(4, "GET", "/api/todos/1", 410, response={"error": "gone"}),
                tx(5, "GET", "/api/todos", 200, response=[DOG])]
        self.assert_replays(rows)

    def test_changing_envelope_metadata_falls_back(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response={"items": [MILK], "total": 1}),
                tx(2, "POST", "/api/todos", 201, request={"title": "Write report", "done": False}, response=REPORT),
                tx(3, "GET", "/api/todos", 200, response={"items": [MILK, REPORT], "total": 2})]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("POST", "/api/todos")], "static-replay")

    def test_an_update_that_changes_nothing_stays_static(self) -> None:
        rows = [tx(1, "GET", "/api/todos/1", 200, response=MILK),
                tx(2, "PATCH", "/api/todos/1", 200, request={"done": False}, response=MILK),
                tx(3, "GET", "/api/todos/1", 200, response=MILK)]
        report = self.assert_replays(rows)
        self.assertEqual(modes(report)[("PATCH", "/api/todos/{id}")], "static-replay")

    def test_a_failed_read_is_no_view_and_the_window_ends_at_the_next_write(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK]),
                tx(2, "PATCH", "/api/todos/1", 200, request={"done": True}, response={**MILK, "done": True}),
                tx(3, "PATCH", "/api/todos/1", 200, request={"title": "X"}, response={**MILK, "done": True,
                                                                                      "title": "X"}),
                tx(4, "GET", "/api/todos/1", 200, response={**MILK, "done": True, "title": "X"}),
                tx(5, "GET", "/api/todos/1", 503, response={"error": "busy"})]
        found = standin.survey([capture(rows)], ["scenario-1"])
        res = standin.Resource("origin-1", "/api/todos", found.exchanges)
        first, read = found.exchanges[1], found.exchanges[3]
        self.assertFalse(standin.confirmed(res, "update", first, found.exchanges[2:]))
        self.assertTrue(standin.confirmed(res, "update", first, [read]))
        self.assertIsNone(standin._item_view(found.exchanges[4]))

    def test_a_queried_variant_of_a_stateful_endpoint_counts_its_static_replays(self) -> None:
        rows = [tx(1, "GET", "/api/todos", 200, response=[MILK]),
                tx(2, "GET", "/api/todos?done=1", 200, response=[]),
                tx(3, "POST", "/api/todos", 201, request={"title": "Write report", "done": False}, response=REPORT),
                tx(4, "GET", "/api/todos", 200, response=[MILK, REPORT])]
        report = self.assert_replays(rows)
        found = {(e["method"], e["template"]): (e["mode"], e["static_replays"]) for e in report["coverage"]["endpoints"]}
        self.assertEqual(found[("GET", "/api/todos")], ("stateful", 1))


class ContractTest(StandinTestCase):
    def test_a_resource_that_cannot_answer_its_routes_fails_the_schema(self) -> None:
        self.built()
        cases = {"no-envelope": {"list_key": "items", "envelope": None},
                 "wrong-respond": {"operations": {**self.bundle()["resources"][0]["operations"],
                                                  "list": {"status": 200, "mime": None, "respond": "body",
                                                           "body": ""}}}}
        for name, change in cases.items():
            with self.subTest(name):
                bundle = self.bundle()
                bundle["resources"][0].update(change)
                path = write(self.k / "standin" / f"{name}.json", bundle)
                r = self.run_recreate("standin", "serve", "--bundle", str(path))
                self.assertEqual(r.returncode, 2, r.stderr)

    def test_a_static_entry_must_name_its_endpoint(self) -> None:
        self.built()
        bundle = self.bundle()
        bundle["static"][0]["method"] = "DELETE"
        self.assertTrue(standin.schema_errors(bundle))

    def test_the_validator_refuses_conflicting_references(self) -> None:
        self.built()
        cases = {
            "static-path": lambda b: b["static"][0].update(target="/api/other"),
            "scenario-id": lambda b: b["scenarios"].append(copy.deepcopy(b["scenarios"][0])),
            "scenario-ref": lambda b: b["static"][0]["responses"][0].update(scenario="scenario-9"),
            "origin-ref": lambda b: b["scenarios"][0]["steps"][0].update(origin="origin-9"),
        }
        for name, change in cases.items():
            with self.subTest(name):
                bundle = self.bundle()
                self.assertEqual(standin.schema_errors(bundle), [])
                change(bundle)
                self.assertTrue(standin.schema_errors(bundle))

    def test_an_endpoint_reason_is_a_known_code(self) -> None:
        self.built()
        bundle = self.bundle()
        bundle["coverage"]["endpoints"][0]["reason"] = "orders-v2-private-slug"
        self.assertTrue(standin.schema_errors(bundle))

    def test_a_redirect_hop_keeps_its_own_method(self) -> None:
        hops = [{"url": ORIGIN + "/submit", "status": 303, "method": "POST"}]
        old = [{"url": ORIGIN + "/older", "status": 301}]
        rows = [*clean_transactions(), tx(16, "GET", "/done", 200, response={}, redirects=hops),
                tx(17, "GET", "/now", 200, response={}, redirects=old)]
        report = self.report(capture(rows))
        self.assertEqual(modes(report)[("POST", "/submit")], "unmodeled")
        self.assertEqual(modes(report)[("UNKNOWN", "/older")], "unmodeled")
        self.assertNotIn(("GET", "/submit"), modes(report))

    def test_a_target_with_a_leading_double_slash_builds_and_replays(self) -> None:
        report = self.assert_replays([tx(1, "GET", "//api/config", 200, response=CONFIG_TEXT)])
        self.assertEqual(modes(report), {("GET", "/api/config"): "static-replay"})
        self.assertEqual(self.bundle()["scenarios"][0]["steps"][0]["target"], "/api/config")
        self.assertEqual(standin.request_target("//api//x?q=//y"), ("/api//x", "q=//y"))
        bundle = self.bundle()
        bundle["scenarios"][0]["steps"][0]["target"] = "//api/config"
        self.assertTrue(standin.schema_errors(bundle))

    def test_replay_refuses_a_bundle_with_no_scenario(self) -> None:
        self.built()
        bundle = self.bundle()
        bundle.update(scenarios=[], static=[], resources=[])
        bundle["coverage"].update(endpoints=[], exclusions=[], withheld=[])
        code, result = self.replay(write(self.k / "standin" / "empty.json", bundle))
        self.assertEqual(code, 2, result)
        self.assertIn("no scenario", result["stderr"])

    def test_text_compares_by_bytes_and_charset(self) -> None:
        self.assertFalse(cmd_standin.same_body('{"a": 1}', '{"a":1}', "text/plain"))
        self.assertTrue(cmd_standin.same_body('{"a": 1}', '{"a":1}', "application/json"))
        self.assertFalse(cmd_standin.same_mime("text/plain; charset=utf-8", "text/plain; charset=latin-1"))
        self.assertTrue(cmd_standin.same_mime("text/plain; charset=UTF-8", 'text/plain;charset="utf-8"'))

    def test_a_reader_refuses_records_that_the_emitter_refuses(self) -> None:
        self.assertIsNotNone(standin.record_problem({"steps": [{"status": "passed", "error": None,
                                                                "evidence": None}]}, "scenario"))
        no_file = {"path": None, "sha256": None, "width": None, "height": None, "error": None}
        self.assertIsNotNone(standin.record_problem({"screenshots": [no_file]}, "web-capture"))


class EvidenceTest(StandinTestCase):
    def build_from(self, *args: str) -> subprocess.CompletedProcess:
        return self.run_recreate("standin", "build", "--task", str(self.c), *args)

    def test_build_refuses_a_capture_or_scenario_without_its_authority_record(self) -> None:
        bind(self.c, self.c / CAPTURE_REL, capture())
        path = bind(self.c, self.c / SCENARIO_REL, scenario_record())
        changed = {**scenario_record(), "steps": []}
        cases = {"capture-changed": (self.c / CAPTURE_REL, capture(clean_transactions()), "--capture"),
                 "scenario-changed": (path, changed, "--scenario")}
        for name, (target, data, flag) in cases.items():
            with self.subTest(name):
                before = target.read_bytes()
                write(target, data)
                r = self.build_from(flag, str(target))
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn("authority record", r.stderr)
                self.assertFalse(self.draft_path.exists())
                target.write_bytes(before)
        unrecorded = write(self.c / "runs" / "w-2222222222222222" / "capture.json", capture())
        r = self.build_from("--capture", str(unrecorded))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("no record in the authority root", r.stderr)

    def test_a_scenario_capture_outside_the_contaminated_side_is_refused(self) -> None:
        draft = bind(self.c, self.d / "standin" / "capture.json", capture())
        path = bind(self.c, self.c / SCENARIO_REL, {**scenario_record(), "capture": str(draft)})
        r = self.build_from("--scenario", str(path))
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertFalse(self.draft_path.exists())

    def test_publish_refuses_a_draft_that_changes_the_scenario_claims(self) -> None:
        def drop_unit(bundle: dict) -> None:
            bundle["scenarios"][0]["units"] = []

        def hide_loss(bundle: dict) -> None:
            bundle["scenarios"][0]["capture"]["dropped"] = 0

        def check_a_missing_step(bundle: dict) -> None:
            bundle["scenarios"][0]["checks"][1].update(state="checked", reason=None,
                                                       check={"step": 0, "status": 200})

        lossy = capture(clean_transactions())
        lossy["dropped"] = 1
        for change in (drop_unit, hide_loss, check_a_missing_step):
            with self.subTest(change.__name__):
                self.build_scenario([scenario_step(0, HTTP_ASSERT), scenario_step(1, DOM_ASSERT)], lossy)
                draft = json.loads(self.draft_path.read_text(encoding="utf-8"))
                change(draft)
                self.assertEqual(standin.schema_errors(draft), [])
                self.draft_path.write_text(json.dumps(draft), encoding="utf-8")
                self.approve()
                self.sanitize()
                r = self.publish()
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn("standin build recorded", r.stderr)
                self.assertFalse(self.bundle_path.exists())

    def sanitized_target(self, target: str) -> subprocess.CompletedProcess:
        bundle = self.build_scenario([scenario_step(0, HTTP_ASSERT)])
        check = bundle["scenarios"][0]["checks"][0]["check"]
        self.assertEqual(bundle["scenarios"][0]["steps"][check["step"]]["target"], "/api/todos/3")
        bundle["scenarios"][0]["steps"][check["step"]]["target"] = target
        self.assertEqual(standin.schema_errors(bundle), [])
        self.draft_path.write_text(json.dumps(bundle), encoding="utf-8")
        self.approve()
        self.sanitize()
        return self.publish()

    def test_publish_refuses_a_checked_step_that_calls_another_endpoint(self) -> None:
        for target in ("/api/config", "/api/unrecorded"):
            with self.subTest(target):
                r = self.sanitized_target(target)
                self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
                self.assertIn("standin build recorded", r.stderr)
                self.assertFalse(self.bundle_path.exists())

    def test_publish_accepts_a_sanitizer_change_of_an_identifier_in_the_target(self) -> None:
        r = self.sanitized_target("/api/todos/99")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_publish_accepts_a_sanitizer_change_of_wire_data(self) -> None:
        self.build_scenario([scenario_step(0, HTTP_ASSERT)])
        draft = json.loads(self.draft_path.read_text(encoding="utf-8"))
        draft["static"][0]["responses"][0]["body"] = json.dumps({"theme": "light"})
        self.draft_path.write_text(json.dumps(draft), encoding="utf-8")
        self.published()
        self.assertEqual(self.bundle()["static"][0]["responses"][0]["body"], '{"theme": "light"}')


class IsolationTest(StandinTestCase):
    def test_hidden_paths_cover_the_state_base_of_the_bundle(self) -> None:
        self.built()
        hidden = cmd_standin.hidden_paths(str(self.bundle_path))
        base = self.state / "app-recreate"
        for side in ("contaminated", "drafts", "authority", "operator"):
            self.assertIn(os.path.realpath(base / side), hidden)

    def test_a_caller_sandbox_is_not_trusted_as_isolation(self) -> None:
        with mock.patch.object(cmd_standin.sandbox, "kind", return_value=None):
            with self.assertRaisesRegex(TaskError, "caller sandbox does not count"):
                cmd_standin.allowed_isolation(False)
            self.assertIsNone(cmd_standin.allowed_isolation(True))

    def test_each_sandboxed_run_has_its_own_cleanup_marks(self) -> None:
        seen = []
        run = cmd_standin.TestRun([sys.executable, "-c", "pass"], "sandbox-exec", [str(self.c)], 10.0,
                                   cmd_standin.Stop())
        profiles = []
        original = cmd_standin._wrapped

        def keep(proc, marks) -> dict:
            seen.append((marks, [os.path.isfile(m) for m in marks]))
            return {"status": "clean"}

        def wrapped(run, tmp, port, marks) -> list[str]:
            profiles.append(original(run, tmp, port, marks)[2])
            return run.argv

        with mock.patch.object(cmd_standin, "_wrapped", side_effect=wrapped), \
                mock.patch.object(cmd_standin.runner, "teardown", side_effect=keep):
            for _ in range(2):
                cmd_standin._run_test(run, 1)
        (first, made), (second, _) = seen
        self.assertEqual(made, [True, True])
        self.assertEqual([os.path.basename(m) for m in first], list(cmd_standin.runner.MARKS))
        self.assertNotEqual(os.path.dirname(first[0]), os.path.dirname(second[0]))
        self.assertEqual(os.path.dirname(first[0]), os.path.dirname(first[1]))
        self.assertNotIn(str(self.c), first + second)
        self.assertIn(f'(deny file-read-data (literal "{first[0]}"))', profiles[0])
        self.assertIn(f'(allow file-read-data (literal "{first[1]}"))', profiles[0])
        self.assertNotIn(first[0], profiles[1])

    def test_sigterm_to_standin_test_ends_the_test_command(self) -> None:
        self.built()
        pid_file = self.tmp / "child.pid"
        script = f"import os, time\n{publish_pid(pid_file, 'os.getpid()')}time.sleep(60)\n"
        env = {**self.child_env(), "SKILL_INTAKE_NO_SANDBOX": "1"}
        cli = subprocess.Popen([sys.executable, "-I", "-B", str(RECREATE), "standin", "test", "--bundle",
                                str(self.bundle_path), "--no-sandbox", "--", sys.executable, "-c", script],
                               env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        self.addCleanup(cli.kill)
        deadline = time.monotonic() + 20
        while not pid_file.exists() and time.monotonic() < deadline:
            time.sleep(0.1)
        pid = int(pid_file.read_text())
        self.addCleanup(stop, pid)
        cli.send_signal(signal.SIGTERM)
        _, err = cli.communicate(timeout=20)
        self.assertEqual(cli.returncode, 143, err)
        self.assertFalse(alive(pid, 5.0))

    def stop_args(self, timeout: float) -> mock.Mock:
        return mock.Mock(bundle=str(self.bundle_path), no_sandbox=True, timeout=timeout,
                         argv=["--", sys.executable, "-c", "import time; time.sleep(60)"])

    def assert_stopped(self, probe: StopProbe, code: int, children: int) -> None:
        self.assertEqual(code, cmd_standin.TERMINATED_EXIT)
        self.assertEqual(len(probe.started), children)
        self.assertEqual(len(probe.ended), children)
        self.assertEqual([p.returncode is None for p in probe.started], [False] * children)

    def test_sigterm_while_the_test_command_starts_or_ends_leaves_no_child(self) -> None:
        self.built()
        term, twice = (signal.SIGTERM,), (signal.SIGTERM, signal.SIGTERM)
        cases = (("before-start", term, 30.0, 0), ("while-start", term, 30.0, 1), ("after-start", term, 30.0, 1),
                 ("running", term, 30.0, 1), ("cleanup-entry", term, 1.0, 1), ("inside-cleanup", term, 1.0, 1),
                 ("before-start", twice, 30.0, 0), ("while-start", twice, 30.0, 1),
                 ("cleanup-entry", twice, 1.0, 1), ("inside-cleanup", twice, 1.0, 1),
                 ("cleanup-entry", (signal.SIGINT, signal.SIGTERM), 1.0, 1))
        for point, sigs, timeout, children in cases:
            with self.subTest(point=point, signals=len(sigs)):
                probe = StopProbe(self, point, sigs)
                self.assert_stopped(probe, probe.run(self.stop_args(timeout)), children)

    def test_sighup_while_the_test_command_starts_or_ends_leaves_no_child(self) -> None:
        self.built()
        self.addCleanup(signal.signal, signal.SIGHUP, signal.getsignal(signal.SIGHUP))
        signal.signal(signal.SIGHUP, hangup_ends_the_command)
        hup = (signal.SIGHUP,)
        cases = (("before-start", hup, 30.0, 0), ("while-start", hup, 30.0, 1), ("after-start", hup, 30.0, 1),
                 ("running", hup, 30.0, 1), ("cleanup-entry", hup, 1.0, 1), ("inside-cleanup", hup, 1.0, 1),
                 ("cleanup-entry", (signal.SIGHUP, signal.SIGTERM), 1.0, 1))
        for point, sigs, timeout, children in cases:
            with self.subTest(point=point, signals=len(sigs)):
                probe = StopProbe(self, point, sigs)
                self.assert_stopped(probe, probe.run(self.stop_args(timeout)), children)

    def test_a_stop_at_cleanup_entry_ends_and_reaps_the_child(self) -> None:
        self.built()
        for sigs in ((signal.SIGTERM,), (signal.SIGINT,), (signal.SIGTERM, signal.SIGTERM)):
            with self.subTest(signals=sigs):
                probe = StopProbe(self, "cleanup-entry", sigs, FakeChild())
                self.assert_stopped(probe, probe.run(self.stop_args(0.2)), 1)

    def test_a_teardown_that_cannot_confirm_the_group_is_gone_is_an_error(self) -> None:
        self.built()
        for point, sigs in (("none", ()), ("cleanup-entry", (signal.SIGTERM,))):
            with self.subTest(point):
                probe = StopProbe(self, point, sigs, FakeChild(), "failed")
                with self.assertRaisesRegex(TaskError, "could not confirm that the process group"):
                    probe.run(self.stop_args(0.2))
                self.assertEqual(len(probe.ended), 1)

    def test_two_stops_while_serve_runs_and_closes_end_it_with_exit_zero(self) -> None:
        self.built()
        for sig in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
            self.addCleanup(signal.signal, sig, signal.getsignal(sig))
        made = cmd_standin.make_server

        def make(*args):
            server = made(*args)
            close = server.server_close

            def server_close() -> None:
                os.kill(os.getpid(), signal.SIGTERM)
                close()

            server.server_close = server_close
            timer = threading.Timer(0.3, os.kill, (os.getpid(), signal.SIGTERM))
            timer.start()
            self.addCleanup(timer.cancel)
            return server

        err = io.StringIO()
        with mock.patch.object(cmd_standin, "make_server", side_effect=make), \
                redirect_stdout(io.StringIO()), redirect_stderr(err):
            code = cmd_standin._serve(mock.Mock(bundle=str(self.bundle_path)))
        self.assertEqual(code, 0)
        self.assertIn("stand-in stopped", err.getvalue())

    def test_a_timed_out_test_command_leaves_no_child(self) -> None:
        self.built()
        pid_file = self.tmp / "child.pid"
        script = ("import os, subprocess, sys, time\n"
                  "child = subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'],\n"
                  "                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)\n"
                  f"{publish_pid(pid_file, 'child.pid')}"
                  "time.sleep(60)\n")
        r = self.run_recreate("standin", "test", "--bundle", str(self.bundle_path), "--timeout", "2", "--no-sandbox",
                              "--", sys.executable, "-c", script, env={"SKILL_INTAKE_NO_SANDBOX": "1"})
        self.assertEqual(r.returncode, 124, r.stderr)
        pid = int(pid_file.read_text())
        self.addCleanup(stop, pid)
        self.assertFalse(alive(pid, 5.0))


if __name__ == "__main__":
    unittest.main()
