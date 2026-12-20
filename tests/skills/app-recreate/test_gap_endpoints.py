from __future__ import annotations

import argparse
import hashlib
import io
import json
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, bind
from intakelib.recreate import authority, cmd_endpoints, endpoints, state
from intakelib.task import TaskError

TASK_ID = "20261209-100000-a1b2c3"
ORIGIN = "https://shop.example.test"
CAPTURE_ID = "w-00112233445566aa"
CAPTURE_REL = f"runs/{CAPTURE_ID}/capture.json"
TASK_MANIFEST = {"task_id": TASK_ID, "skill": "app-recreate", "created": "2026-12-09T10:00:00+00:00",
                 "phase": "acquired"}
API_TEXT = (
    "export async function loadItems() {\n"
    "  const r = await fetch(\"/api/items?limit=20\");\n"
    "  return r.json();\n"
    "}\n"
    "export function saveItem(item) {\n"
    "  return fetch(`/api/items/${item.id}`, { method: \"PUT\", body: JSON.stringify(item) });\n"
    "}\n"
    "export function removeItem(id) {\n"
    "  return client.delete(\"/api/items/\" + id);\n"
    "}\n"
    "export function report(path) {\n"
    "  return fetch(path);\n"
    "}\n"
    "export function stats() {\n"
    "  return client.get(\"https://metrics.example.test/v1/stats\");\n"
    "}\n"
)
TEST_TEXT = "it('loads', () => fetch('/api/only-in-tests'));\n"
SCRIPT_TEXT = "var x = new XMLHttpRequest();\nx.open(\"POST\", \"/api/feedback\");\n"


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def tx(seq: int, method: str, path: str, mime: str | None = "application/json", url: str | None = None) -> dict:
    return {"seq": seq, "step": None, "method": method, "url": url or ORIGIN + path, "status": 200, "mime": mime,
            "redirects": [], "request_headers": [], "response_headers": [], "request_body": None,
            "response_body": None, "redacted": True}


def recorded_rows() -> list[dict]:
    return [tx(1, "GET", "/api/items?limit=20"), tx(2, "PUT", "/api/items/7"), tx(3, "GET", "/api/profile"),
            tx(4, "GET", "/app.js", mime="application/javascript"), tx(5, "GET", "/api/users/42"),
            tx(6, "GET", "/api/users/43"), tx(7, "POST", "/api/feedback"), tx(8, "GET", "/logo.png", mime="image/png"),
            tx(9, "GET", "", url="data:text/plain,x")]


def script_entry(body: bytes) -> dict:
    digest = sha(body)
    return {"seq": 10, "step": None, "url": ORIGIN + "/app.js", "path": f"runs/{CAPTURE_ID}/scripts/{digest}.js",
            "sha256": digest, "bytes": len(body), "verified": True, "body_redacted": False, "cdp_hash": None,
            "source_map": {"status": "none", "url": None, "error": None, "summary": None},
            "modules": {"modules": [], "entries": []}, "originals": []}


def capture(rows: list[dict], scripts: list[dict], task_id: str = TASK_ID, capture_id: str = CAPTURE_ID) -> dict:
    return {"capture_id": capture_id, "task_id": task_id, "created": "2026-12-09T10:00:00Z", "source": "har",
            "origins": [ORIGIN], "redaction": {"redacted": True, "count": 0, "kinds": {}}, "navigations": [],
            "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []}, "http": rows, "websocket": [],
            "screenshots": [], "scripts": scripts, "routes": {"discovered": [], "reached": []},
            "coverage_unknowns": [], "excluded": 0, "dropped": 0}


def sites_of(text: str) -> tuple[list[dict], list[dict]]:
    return endpoints.call_sites(text, "a.js", "tree")


def keys(found: list[dict]) -> list[tuple]:
    return [(s["method"], s["base"], s["origin"], s["template"]) for s in found]


class CallSiteTest(unittest.TestCase):
    def test_fetch_without_a_method_key_is_get_and_drops_the_query(self):
        found, unresolved = sites_of('fetch("/api/items?limit=2#top")')
        self.assertEqual(keys(found), [("GET", "root", None, "/api/items")])
        self.assertEqual(unresolved, [])

    def test_fetch_takes_a_literal_method_of_its_init(self):
        found, _ = sites_of("fetch('/api/items', {\n  headers: {},\n  method: 'post'\n})")
        self.assertEqual(keys(found), [("POST", "root", None, "/api/items")])

    def test_fetch_with_a_method_that_is_not_a_literal_has_no_method(self):
        found, _ = sites_of("fetch('/api/items', { method: verb })")
        self.assertEqual(keys(found), [(None, "root", None, "/api/items")])

    def test_a_method_key_after_the_call_does_not_count(self):
        found, _ = sites_of("fetch('/a'); send({ method: 'DELETE' })")
        self.assertEqual(keys(found), [("GET", "root", None, "/a")])

    def test_xhr_open_takes_the_method_and_the_url(self):
        found, _ = sites_of('req.open("patch", "/api/items/1")')
        self.assertEqual(keys(found), [("PATCH", "root", None, "/api/items/1")])

    def test_xhr_open_with_another_first_argument_is_not_a_site(self):
        self.assertEqual(sites_of('window.open("/help", "_blank")'), ([], []))

    def test_client_shape_takes_the_method_from_its_name(self):
        found, _ = sites_of('api.post("/v1/items"); this.http.delete("https://x.example.test/v1/a")')
        self.assertEqual(keys(found), [("POST", "root", None, "/v1/items"),
                                       ("DELETE", "origin", "https://x.example.test", "/v1/a")])

    def test_client_shape_needs_a_url_shaped_literal(self):
        self.assertEqual(sites_of('cache.get(key); map.get("key"); m.delete("a/b")'), ([], []))

    def test_config_shape_takes_url_and_method_or_type(self):
        found, _ = sites_of("axios({ url: '/v1/a', method: 'put' }); $.ajax({ type: 'POST', url: '/v1/b' })")
        self.assertEqual(keys(found), [("PUT", "root", None, "/v1/a"), ("POST", "root", None, "/v1/b")])

    def test_config_shape_without_a_method_is_get(self):
        found, _ = sites_of("axios({ url: '/v1/a' })")
        self.assertEqual(keys(found), [("GET", "root", None, "/v1/a")])

    def test_config_shape_without_a_literal_url_is_unresolved(self):
        found, unresolved = sites_of("axios({ url: target })")
        self.assertEqual(found, [])
        self.assertEqual([u["reason"] for u in unresolved], ["url-not-literal"])

    def test_template_and_concatenation_give_parameters(self):
        found, _ = sites_of('fetch(`/a/${id}/b/${n}?x=${q}`); fetch("/c/" + id); fetch("/d?id=" + id)')
        self.assertEqual([s["template"] for s in found], ["/a/{param}/b/{param}", "/c/{param}", "/d"])

    def test_a_url_variable_is_unresolved_and_not_a_guess(self):
        found, unresolved = sites_of("fetch(path);\nfetch(`${url}`)")
        self.assertEqual(found, [])
        self.assertEqual([(u["line"], u["shape"], u["reason"]) for u in unresolved],
                         [(1, "fetch", "url-not-literal"), (2, "fetch", "url-is-dynamic")])

    def test_relative_and_variable_base_paths_have_an_unknown_base(self):
        found, _ = sites_of("fetch('items/list'); fetch(`${API}/v1/items`)")
        self.assertEqual(keys(found), [("GET", "unknown", None, "items/list"), ("GET", "unknown", None, "{param}/v1/items")])

    def test_each_site_names_its_file_line_shape_and_source(self):
        found, _ = endpoints.call_sites("\n\nfetch('/a')", "src/x.js", "script")
        self.assertEqual(found[0]["site"], {"file": "src/x.js", "line": 3, "shape": "fetch", "source": "script"})


def row(seq: int, method: str, path: str, mime: str | None = "application/json", origin: str = ORIGIN) -> tuple:
    return CAPTURE_REL, tx(seq, method, path, mime=mime, url=origin + path)


def by_template(result: dict) -> dict:
    return {(e["method"], e["template"]): e for e in result["endpoints"]}


class PairingTest(unittest.TestCase):
    def pair(self, text: str, rows: list[tuple]) -> dict:
        found, _ = sites_of(text)
        return endpoints.pair(found, rows)

    def test_exact_and_template_matches(self):
        result = self.pair("fetch('/api/items'); fetch(`/api/items/${id}`)",
                           [row(1, "GET", "/api/items?x=1"), row(2, "GET", "/api/items/9")])
        found = by_template(result)
        self.assertEqual([(m["seq"], m["how"]) for m in found[("GET", "/api/items")]["matches"]], [(1, "exact")])
        self.assertEqual([(m["seq"], m["how"]) for m in found[("GET", "/api/items/{param}")]["matches"]],
                         [(2, "template")])
        self.assertEqual({e["status"] for e in result["endpoints"]}, {"paired"})

    def test_a_parameter_matches_one_segment_only(self):
        result = self.pair("fetch(`/api/items/${id}`)", [row(1, "GET", "/api/items/9/parts")])
        self.assertEqual(result["endpoints"][0]["status"], "static_only")

    def test_another_method_does_not_pair(self):
        result = self.pair("api.delete('/api/items')", [row(1, "GET", "/api/items")])
        self.assertEqual(result["endpoints"][0]["status"], "static_only")
        self.assertEqual(len(result["recorded_only"]), 1)

    def test_a_null_method_pairs_with_any_method(self):
        result = self.pair("fetch('/api/items', { method: verb })", [row(1, "POST", "/api/items")])
        self.assertEqual(result["endpoints"][0]["status"], "paired")

    def test_an_absolute_url_needs_the_same_origin(self):
        text = "api.get('https://a.example.test/v1/x')"
        self.assertEqual(self.pair(text, [row(1, "GET", "/v1/x")])["endpoints"][0]["status"], "static_only")
        paired = self.pair(text, [row(1, "GET", "/v1/x", origin="https://a.example.test")])
        self.assertEqual(paired["endpoints"][0]["matches"][0]["how"], "exact")

    def test_an_unknown_base_matches_the_end_of_the_path_at_a_segment_border(self):
        text = "fetch(`${API}/v1/items`)"
        hit = self.pair(text, [row(1, "GET", "/svc/v1/items")])
        self.assertEqual(hit["endpoints"][0]["matches"][0]["how"], "template")
        miss = self.pair("fetch('items')", [row(1, "GET", "/v1/myitems")])
        self.assertEqual(miss["endpoints"][0]["status"], "static_only")

    def test_recorded_only_rows_group_by_id_template_and_assets_are_counted(self):
        result = self.pair("fetch('/x')", [row(1, "GET", "/api/users/42"), row(2, "GET", "/api/users/43"),
                                           row(3, "GET", "/app.css", mime="text/css"),
                                           row(4, "GET", "/a.png", mime="image/png"),
                                           (CAPTURE_REL, tx(5, "GET", "", url="blob:x"))])
        self.assertEqual([(r["method"], r["origin"], r["template"], r["count"]) for r in result["recorded_only"]],
                         [("GET", ORIGIN, "/api/users/{id}", 2)])
        self.assertEqual(result["recorded_excluded"], 2)

    def test_matches_stop_at_the_limit_and_keep_the_full_count(self):
        rows = [row(n, "GET", "/api/items") for n in range(1, endpoints.MAX_MATCHES + 6)]
        found = self.pair("fetch('/api/items')", rows)["endpoints"][0]
        self.assertEqual(len(found["matches"]), endpoints.MAX_MATCHES)
        self.assertEqual(found["match_count"], endpoints.MAX_MATCHES + 5)

    def test_two_sites_of_one_endpoint_are_one_endpoint(self):
        found, _ = sites_of("fetch('/a');\nfetch('/a')")
        result = endpoints.pair(found, [])
        self.assertEqual(len(result["endpoints"]), 1)
        self.assertEqual([s["line"] for s in result["endpoints"][0]["sites"]], [1, 2])


class EndpointsCommandTest(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        base = self.state / "app-recreate"
        self.c = base / "contaminated" / TASK_ID
        (self.c / "runs" / CAPTURE_ID / "scripts").mkdir(parents=True)
        (self.c / "task.json").write_text(json.dumps(TASK_MANIFEST), encoding="utf-8")
        self.files = {"app/api.js": API_TEXT.encode(), "app/api.test.js": TEST_TEXT.encode()}
        for rel, data in self.files.items():
            (self.c / "quarantine" / "src" / rel).parent.mkdir(parents=True, exist_ok=True)
            (self.c / "quarantine" / "src" / rel).write_bytes(data)
        self.bind_inventory()
        self.script = SCRIPT_TEXT.encode()
        entry = script_entry(self.script)
        (self.c / entry["path"]).write_bytes(self.script)
        self.capture = bind(self.c, self.c / CAPTURE_REL, capture(recorded_rows(), [entry]))

    def inventory(self) -> dict:
        roles = {"app/api.js": "source", "app/api.test.js": "test"}
        return {"task_id": TASK_ID, "files": [
            {"path": rel, "bytes": len(data), "sha256": sha(data), "language": "javascript", "role": roles[rel]}
            for rel, data in self.files.items()]}

    def bind_inventory(self, doc: dict | None = None) -> None:
        bind(self.c, self.c / "inventory.json", doc or self.inventory())

    def run_cmd(self, *captures: Path, full: bool = False) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        args = argparse.Namespace(task=str(self.c), capture=[str(p) for p in captures], json=full)
        with redirect_stdout(out), redirect_stderr(err):
            code = cmd_endpoints.run(args)
        return code, out.getvalue(), err.getvalue()

    def refused(self, *captures: Path) -> str:
        with self.assertRaises(TaskError) as caught:
            self.run_cmd(*captures)
        self.assertFalse((self.c / "endpoints.json").exists())
        return str(caught.exception)

    def record(self) -> dict:
        t = state.load(str(self.c))
        return json.loads(authority.check(t, self.c / "endpoints.json"))

    def test_the_record_pairs_code_endpoints_with_the_recording(self):
        code, out, _ = self.run_cmd(self.capture)
        self.assertEqual(code, 0)
        doc = self.record()
        self.assertEqual(self.schema_errors(doc, "endpoints"), [])
        status = {(e["method"], e["template"]): e["status"] for e in doc["endpoints"]}
        self.assertEqual(status, {("GET", "/api/items"): "paired", ("PUT", "/api/items/{param}"): "paired",
                                  ("DELETE", "/api/items/{param}"): "static_only",
                                  ("GET", "/v1/stats"): "static_only", ("POST", "/api/feedback"): "paired"})
        feedback = next(e for e in doc["endpoints"] if e["template"] == "/api/feedback")
        self.assertEqual(feedback["sites"][0]["source"], "script")
        self.assertEqual([(u["file"], u["line"]) for u in doc["unresolved"]], [("app/api.js", 12)])
        self.assertEqual([r["template"] for r in doc["recorded_only"]], ["/api/profile", "/api/users/{id}"])
        self.assertEqual(doc["captures"], [{"path": CAPTURE_REL, "sha256": sha(self.capture.read_bytes())}])
        self.assertNotIn("only-in-tests", json.dumps(doc))
        self.assertEqual(json.loads(out)["static_only"], 2)

    def test_the_full_record_prints_with_json(self):
        code, out, _ = self.run_cmd(self.capture, full=True)
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out), self.record())

    def test_with_no_capture_every_endpoint_is_static_only_and_says_why(self):
        self.assertEqual(self.run_cmd()[0], 0)
        doc = self.record()
        self.assertEqual({e["status"] for e in doc["endpoints"]}, {"static_only"})
        self.assertIn(endpoints.NO_CAPTURE, doc["unknowns"])

    def test_the_cli_writes_the_record(self):
        r = self.run_recreate("endpoints", "--task", str(self.c), "--capture", str(self.capture))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(self.record()["summary"]["paired"], 3)

    def test_the_cli_refuses_a_missing_task_with_exit_2(self):
        r = self.run_recreate("endpoints", "--task", str(self.tmp / "nothing"))
        self.assertEqual(r.returncode, 2)

    def test_refuses_without_an_inventory_record(self):
        authority.record(state.load(str(self.c)), self.c / "inventory.json", None)
        self.assertIn("inventory.json", self.refused())

    def test_refuses_an_inventory_changed_after_its_record(self):
        (self.c / "inventory.json").write_text(json.dumps({"task_id": TASK_ID, "files": []}), encoding="utf-8")
        self.assertIn("inventory.json", self.refused())

    def test_refuses_a_damaged_inventory(self):
        bind(self.c, self.c / "inventory.json", b"{\"files\": [")
        self.assertIn("inventory.json", self.refused())

    def test_refuses_an_inventory_without_a_file_list(self):
        bind(self.c, self.c / "inventory.json", {"task_id": TASK_ID})
        self.assertIn("inventory.json", self.refused())

    def test_refuses_an_inventory_that_nests_too_deep(self):
        deep: list = []
        for _ in range(200):
            deep = [deep]
        bind(self.c, self.c / "inventory.json", {"task_id": TASK_ID, "files": [], "x": deep})
        self.assertIn("inventory.json", self.refused())

    def test_refuses_a_source_file_that_differs_from_the_inventory(self):
        (self.c / "quarantine" / "src" / "app" / "api.js").write_text("fetch('/other')\n", encoding="utf-8")
        self.assertIn("app/api.js", self.refused())

    def test_refuses_a_capture_changed_after_its_record(self):
        self.capture.write_text(json.dumps(capture([], [])), encoding="utf-8")
        self.assertIn("capture.json", self.refused(self.capture))

    def test_refuses_a_damaged_capture(self):
        bind(self.c, self.capture, b"not json")
        self.assertIn("capture.json", self.refused(self.capture))

    def test_refuses_a_capture_of_another_task(self):
        bind(self.c, self.capture, capture(recorded_rows(), [], task_id="20261209-100000-ffffff"))
        self.assertIn("task", self.refused(self.capture))

    def test_refuses_a_capture_outside_the_task(self):
        outside = self.tmp / "capture.json"
        outside.write_text(json.dumps(capture([], [])), encoding="utf-8")
        self.assertIn("refused", self.refused(outside))

    def test_refuses_a_script_body_that_differs_from_its_capture(self):
        (self.c / script_entry(self.script)["path"]).write_bytes(b"x.open('GET', '/changed')")
        self.assertIn("scripts", self.refused(self.capture))

    def test_refuses_more_captures_than_the_limit(self):
        self.assertIn(str(endpoints.MAX_CAPTURES), self.refused(*[self.capture] * (endpoints.MAX_CAPTURES + 1)))

    def test_a_source_file_over_the_limit_is_unread_not_guessed(self):
        with mock.patch.object(endpoints, "MAX_FILE_BYTES", 10):
            self.assertEqual(self.run_cmd(self.capture)[0], 0)
        doc = self.record()
        self.assertIn({"file": "app/api.js", "source": "tree", "reason": "too-large"}, doc["unread"])
        self.assertTrue(any("not read" in u for u in doc["unknowns"]))

    def test_a_file_without_a_digest_is_unread(self):
        inv = self.inventory()
        inv["files"][0]["sha256"] = None
        self.bind_inventory(inv)
        self.assertEqual(self.run_cmd()[0], 0)
        self.assertIn({"file": "app/api.js", "source": "tree", "reason": "no-digest"}, self.record()["unread"])

    def test_text_past_the_total_limit_is_unread(self):
        with mock.patch.object(endpoints, "MAX_TOTAL_BYTES", len(API_TEXT)):
            self.assertEqual(self.run_cmd(self.capture)[0], 0)
        unread = self.record()["unread"]
        self.assertEqual([(u["source"], u["reason"]) for u in unread], [("script", "total-limit")])

    def test_call_sites_past_the_limit_are_dropped_with_an_unknown(self):
        with mock.patch.object(endpoints, "MAX_SITES", 2):
            self.assertEqual(self.run_cmd(self.capture)[0], 0)
        doc = self.record()
        self.assertEqual(sum(len(e["sites"]) for e in doc["endpoints"]) + len(doc["unresolved"]), 2)
        self.assertTrue(doc["summary"]["sites_truncated"])
        self.assertTrue(any("limit" in u for u in doc["unknowns"]))

    def test_a_schema_failure_writes_nothing_and_exits_1(self):
        with mock.patch.object(cmd_endpoints, "SCHEMA", "import-graph"):
            code, _, err = self.run_cmd(self.capture)
        self.assertEqual(code, 1)
        self.assertIn("internal error", err)
        self.assertFalse((self.c / "endpoints.json").exists())

    def test_the_record_refuses_a_later_change(self):
        self.run_cmd(self.capture)
        (self.c / "endpoints.json").write_text("{}", encoding="utf-8")
        with self.assertRaises(TaskError):
            self.record()


if __name__ == "__main__":
    unittest.main()
