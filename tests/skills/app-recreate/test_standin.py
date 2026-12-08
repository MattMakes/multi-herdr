from __future__ import annotations

import copy
import http.client
import json
import subprocess
import sys
import unittest
from pathlib import Path

from base import RECREATE, RecreateTestCase, bind
from intakelib import index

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
}
TASK_MANIFEST = {"task_id": TASK_ID, "skill": "app-recreate", "created": "2026-12-07T09:00:00+00:00", "phase": "gate1"}
CAPTURE_REL = "runs/w-0123456789abcdef/capture.json"

MILK = {"id": 1, "title": "Buy milk", "done": False}
DOG = {"id": 2, "title": "Walk dog", "done": True}
CREATED_AT = "2026-12-07T10:00:00Z"
REPORT = {"id": 3, "title": "Write report", "done": False, "createdAt": CREATED_AT}
REPORT_DONE = {**REPORT, "done": True}
NOT_FOUND = {"error": "not found"}
CONFIG_TEXT = '{"theme": "dark",  "pageSize": 20}'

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
       mime: str | None = "application/json", url: str | None = None, **flags) -> dict:
    return {
        "seq": seq, "step": None, "method": method, "url": url or ORIGIN + path, "status": status, "mime": mime,
        "redirects": [], "request_headers": [{"name": "Accept", "value": "application/json"}],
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


def capture(transactions: list[dict] | None = None) -> dict:
    return {
        "capture_id": "w-0123456789abcdef", "task_id": TASK_ID, "created": "2026-12-07T10:00:00Z", "source": "har",
        "origins": [ORIGIN], "redaction": {"redacted": True, "count": 0, "kinds": {}},
        "navigations": [], "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []},
        "http": crud_transactions() if transactions is None else transactions,
        "websocket": [{"seq": 15, "step": None, "url": "wss://app.example.test/live", "direction": "received",
                       "opcode": 1, "data": "{}", "bytes": 2, "truncated": False, "redacted": True}],
        "screenshots": [], "scripts": [], "routes": {"discovered": [], "reached": []},
        "coverage_unknowns": [], "excluded": 0, "dropped": 0,
    }


def scenario_record(capture_rel: str = CAPTURE_REL) -> dict:
    return {"scenario_id": "w-1111111111111111", "task_id": TASK_ID, "name": "crud", "capture": capture_rel,
            "created": "2026-12-07T10:00:00Z", "status": "passed",
            "steps": [{"index": 0, "action": "navigate", "target": "/", "status": "passed", "error": None,
                       "evidence": None}],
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


def write(path: Path, data) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")
    return path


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
        self.k = base / "clean" / TASK_ID
        for sub in (self.c / "runs", base / "drafts" / TASK_ID / "drafts", self.k / "handoff"):
            sub.mkdir(parents=True)
        write(self.c / "task.json", TASK_MANIFEST)
        for name, data in (("inventory.json", INVENTORY), ("fingerprints.json", FINGERPRINTS)):
            bind(self.c, self.c / name, data)
        self.bundle_path = self.k / "standin" / "bundle.json"

    def build(self, data: dict | None = None, *extra: str) -> subprocess.CompletedProcess:
        write(self.c / CAPTURE_REL, capture() if data is None else data)
        return self.run_recreate("standin", "build", "--task", str(self.c), "--capture",
                                 str(self.c / CAPTURE_REL), *extra)

    def built(self) -> dict:
        r = self.build()
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def bundle(self) -> dict:
        return json.loads(self.bundle_path.read_text(encoding="utf-8"))

    def serve(self) -> Server:
        self.built()
        return Server(self, self.bundle_path)


class RefusalTest(StandinTestCase):
    def test_build_refuses_a_capture_that_is_not_redacted(self) -> None:
        unflagged = capture()
        unflagged["redaction"]["redacted"] = False
        raw_tx = capture()
        raw_tx["http"][2]["redacted"] = False
        suppressed = capture()
        suppressed["redaction"]["kinds"] = {"suppressed": 1}
        missing = capture()
        del missing["redaction"]
        for name, data in (("top", unflagged), ("transaction", raw_tx), ("suppressed", suppressed),
                           ("missing", missing)):
            with self.subTest(name):
                r = self.build(data)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("redact", r.stderr)
                self.assertFalse(self.bundle_path.exists())

    def test_build_refuses_a_capture_that_fails_the_capture_schema(self) -> None:
        data = capture()
        data["extra"] = 1
        r = self.build(data)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("web-capture.schema.json", r.stderr)
        self.assertFalse(self.bundle_path.exists())

    def test_build_refuses_a_scenario_that_is_not_redacted(self) -> None:
        write(self.c / CAPTURE_REL, capture())
        record = scenario_record()
        record["redaction"]["redacted"] = False
        path = write(self.c / "runs" / "w-1111111111111111" / "scenario.json", record)
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--scenario", str(path))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("redact", r.stderr)
        self.assertFalse(self.bundle_path.exists())

    def test_build_refuses_a_capture_outside_the_contaminated_side(self) -> None:
        outside = write(self.tmp / "capture.json", capture())
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--capture", str(outside))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertFalse(self.bundle_path.exists())

    def test_build_refuses_a_leak_and_writes_nothing_to_the_clean_side(self) -> None:
        leaks = {
            "identifiers": {"error": "failed in computeCartTotal_v2 at line 4"},
            "source-name": {"note": "served by widgetforge"},
            "secret": {"session": "ghp_" + "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8"},
        }
        for check, payload in leaks.items():
            with self.subTest(check):
                data = capture([*crud_transactions(), tx(16, "GET", "/api/status", 200, response=payload)])
                r = self.build(data)
                self.assertEqual(r.returncode, 1, r.stderr)
                report = json.loads(r.stdout)
                self.assertIn(check, {f["check"] for f in report["findings"]})
                self.assertFalse(self.bundle_path.exists())

    def test_build_refuses_a_declared_secret(self) -> None:
        secrets = write(self.tmp / "secrets.json", ["Walk dog"])
        r = self.build(None, "--secrets-file", str(secrets))
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("secret", {f["check"] for f in json.loads(r.stdout)["findings"]})
        self.assertFalse(self.bundle_path.exists())

    def test_serve_refuses_a_bundle_that_fails_the_schema(self) -> None:
        bad = write(self.k / "standin" / "bad.json", {"format": "standin-bundle/1"})
        r = self.run_recreate("standin", "serve", "--bundle", str(bad))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("standin-bundle", r.stderr)


class CoverageTest(StandinTestCase):
    def test_every_recorded_endpoint_has_its_mode(self) -> None:
        report = self.built()
        modes = {(e["method"], e["template"]): e["mode"] for e in report["coverage"]["endpoints"]}
        self.assertEqual(modes, EXPECTED_MODES)
        self.assertEqual(report["coverage"]["counts"], {"stateful": 5, "static-replay": 2, "unmodeled": 4})

    def test_unmodeled_endpoints_and_exclusions_carry_a_reason(self) -> None:
        coverage = self.built()["coverage"]
        reasons = {(e["method"], e["template"]): e["reason"] for e in coverage["endpoints"]}
        self.assertEqual(reasons[("GET", "/api/avatar/{id}")], "binary-body")
        self.assertEqual(reasons[("OPTIONS", "/api/todos")], "unsupported-method")
        self.assertEqual(reasons[("GET", "/api/slow")], "no-response")
        self.assertIsNone(reasons[("GET", "/api/todos")])
        excluded = {(x["seq"], x["reason"]) for x in coverage["exclusions"]}
        self.assertEqual(excluded, {(11, "binary-body"), (12, "unsupported-method"), (13, "no-response"),
                                    (14, "bad-url")})

    def test_bundle_matches_its_schema_and_hides_the_origin(self) -> None:
        self.built()
        self.assertEqual(self.schema_errors(self.bundle(), "standin-bundle"), [])
        text = self.bundle_path.read_text(encoding="utf-8")
        self.assertNotIn("example.test", text)
        self.assertNotIn(str(self.c), text)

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
        write(self.c / CAPTURE_REL, capture())
        path = write(self.c / "runs" / "w-1111111111111111" / "scenario.json", scenario_record())
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--scenario", str(path))
        self.assertEqual(r.returncode, 0, r.stderr)
        modes = {(e["method"], e["template"]): e["mode"] for e in json.loads(r.stdout)["coverage"]["endpoints"]}
        self.assertEqual(modes, EXPECTED_MODES)

    def test_a_write_without_a_later_read_is_static(self) -> None:
        unconfirmed = [t for t in crud_transactions() if t["seq"] in (1, 2)]
        report = json.loads(self.build(capture(unconfirmed)).stdout)
        modes = {(e["method"], e["template"]): e["mode"] for e in report["coverage"]["endpoints"]}
        self.assertEqual(modes[("POST", "/api/todos")], "static-replay")
        self.assertEqual(modes[("GET", "/api/todos")], "static-replay")


class ReplayTest(StandinTestCase):
    def test_server_binds_an_ephemeral_loopback_port(self) -> None:
        server = self.serve()
        self.assertEqual(server.address["host"], "127.0.0.1")
        self.assertGreater(server.port, 0)
        self.assertEqual(server.address["url"], f"http://127.0.0.1:{server.port}")

    def test_create_read_update_delete_read_is_stateful(self) -> None:
        server = self.serve()
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG]))
        status, created = server.json("POST", "/api/todos", {"title": "Plan trip", "done": False})
        self.assertEqual((status, created), (201, {"id": 3, "title": "Plan trip", "done": False,
                                                   "createdAt": CREATED_AT}))
        self.assertEqual(server.json("GET", "/api/todos/3"), (200, created))
        status, updated = server.json("PUT", "/api/todos/3", {"title": "Plan trip", "done": True})
        self.assertEqual((status, updated), (200, {**created, "done": True}))
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG, updated]))
        self.assertEqual(server.call("DELETE", "/api/todos/3")[0], 204)
        self.assertEqual(server.json("GET", "/api/todos/3"), (404, NOT_FOUND))
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG]))

    def test_reset_restores_the_initial_state(self) -> None:
        server = self.serve()
        first = server.json("POST", "/api/todos", {"title": "One", "done": False})
        server.json("DELETE", "/api/todos/1")
        self.assertEqual(server.json("POST", "/__standin/reset"), (200, {"reset": True, "scenario": None}))
        self.assertEqual(server.json("GET", "/api/todos"), (200, [MILK, DOG]))
        self.assertEqual(server.json("POST", "/api/todos", {"title": "One", "done": False}), first)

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
        self.built()
        runs = [self.run_recreate("standin", "replay", "--bundle", str(self.bundle_path)) for _ in range(2)]
        for r in runs:
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        report = json.loads(runs[0].stdout)
        self.assertEqual([s["status"] for s in report["scenarios"]], ["passed"])
        self.assertEqual(len(report["scenarios"][0]["steps"]), 10)
        self.assertEqual(runs[0].stdout, runs[1].stdout)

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
        modes = {(e["method"], e["template"]): e["mode"] for e in json.loads(r.stdout)["coverage"]["endpoints"]}
        self.assertEqual(modes, {**{k: v for k, v in EXPECTED_MODES.items() if k[1].startswith("/api/todos")
                                    and k[0] != "OPTIONS"}, ("GET", "/app.js"): "static-replay"})
        replay = self.run_recreate("standin", "replay", "--bundle", str(self.bundle_path))
        self.assertEqual(replay.returncode, 0, replay.stdout)

    def test_two_captures_each_replay_from_their_own_state(self) -> None:
        second = copy.deepcopy(capture())
        second["capture_id"] = "w-fedcba9876543210"
        second["http"] = [tx(1, "GET", "/api/todos", 200, response=[MILK]),
                          tx(2, "POST", "/api/todos", 201, request={"title": "Nap", "done": False},
                             response={"id": 9, "title": "Nap", "done": False, "createdAt": "2026-12-08T08:00:00Z"}),
                          tx(3, "GET", "/api/todos", 200,
                             response=[MILK, {"id": 9, "title": "Nap", "done": False,
                                              "createdAt": "2026-12-08T08:00:00Z"}])]
        write(self.c / "runs" / "w-fedcba9876543210" / "capture.json", second)
        write(self.c / CAPTURE_REL, capture())
        r = self.run_recreate("standin", "build", "--task", str(self.c), "--capture", str(self.c / CAPTURE_REL),
                              "--capture", str(self.c / "runs" / "w-fedcba9876543210" / "capture.json"))
        self.assertEqual(r.returncode, 0, r.stderr)
        replay = self.run_recreate("standin", "replay", "--bundle", str(self.bundle_path))
        self.assertEqual(replay.returncode, 0, replay.stdout)
        self.assertEqual([s["status"] for s in json.loads(replay.stdout)["scenarios"]], ["passed", "passed"])


if __name__ == "__main__":
    unittest.main()
