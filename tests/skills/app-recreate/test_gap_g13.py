from __future__ import annotations

import json

from base import load_schema
from intakelib import schema
from intakelib.recreate import authority, state, web_observe
from test_cdp_client import ALLOWED
from test_web_observe import WebCase, WebMock

ITEM_ID = "item-4417"
API = ALLOWED + "/api/items"


class ApiMock(WebMock):
    def __init__(self, test: "WebCase"):
        super().__init__(test)
        self.fetches: list[list] = []
        self.answers: list[dict] = []
        self.fetch_error = False
        self.ax_nodes: list[dict] = [
            {"nodeId": "1", "ignored": False, "role": {"value": "RootWebArea"}, "name": {"value": "Shop"}},
            {"nodeId": "2", "ignored": False, "parentId": "1", "role": {"value": "button"},
             "name": {"value": "Save"}},
            {"nodeId": "3", "ignored": True, "parentId": "1", "role": {"value": "generic"}},
        ]

    def answer(self, status: int, body: str) -> None:
        self.answers.append({"status": status, "body": body})

    def on_Runtime_evaluate(self, peer, msg: dict) -> None:
        expression = msg["params"]["expression"]
        if "fetch(" not in expression:
            super().on_Runtime_evaluate(peer, msg)
            return
        args = json.loads("[" + expression[expression.rindex(")(") + 2:-1] + "]")
        self.fetches.append(args)
        if self.fetch_error:
            peer.reply(msg, {"exceptionDetails": {"text": "TypeError: Failed to fetch"}})
            return
        found = self.answers.pop(0) if self.answers else {"status": 200, "body": "{}"}
        rid = f"Q{len(self.fetches)}"
        self.bodies[rid] = found["body"]
        session = msg.get("sessionId")
        peer.event("Network.requestWillBeSent", {"requestId": rid, "request": {"url": args[0], "method": args[1],
                                                                                  "headers": args[2]}}, session)
        peer.event("Network.responseReceived", {"requestId": rid, "response": {
            "status": found["status"], "mimeType": "application/json"}}, session)
        peer.event("Network.loadingFinished", {"requestId": rid}, session)
        reply = {"status": found["status"], "size": len(found["body"]), "body": found["body"][:args[4]]}
        peer.reply(msg, {"result": {"type": "object", "value": reply}})

    def on_Accessibility_getFullAXTree(self, peer, msg: dict) -> None:
        peer.reply(msg, {"nodes": self.ax_nodes})


class G13Case(WebCase):
    def run_scenario(self, mock: WebMock, doc: dict, *extra: str):
        path = self.tmp / "scenario.json"
        path.write_text(json.dumps(doc))
        return self.web("scenario", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                        "--allow-origin", ALLOWED, "--scenario", str(path), *extra)

    def result(self, r) -> tuple[dict, dict]:
        report = json.loads(r.stdout)
        record = json.loads((self.c / report["scenario"]).read_text())
        self.assertEqual(self.schema_errors(record, "scenario"), [])
        return record, self.capture_of(report)

    def refused_before_chrome(self, doc: dict, code: str = "scenario_invalid", *extra: str) -> str:
        mock = ApiMock(self)
        r = self.run_scenario(mock, doc, *extra)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(code, r.stderr)
        self.assertNotIn("Traceback", r.stderr)
        self.assertEqual(mock.server.upgrades, 0)
        self.assertFalse((self.c / "runs").exists() and list((self.c / "runs").glob("*/scenario.json")))
        return r.stderr


def navigate() -> dict:
    return {"action": "navigate", "url": ALLOWED + "/"}


class LifecycleTest(G13Case):
    def test_a_scenario_creates_reads_edits_and_deletes_an_object_by_its_assigned_id(self):
        mock = ApiMock(self)
        mock.answer(201, json.dumps({"id": ITEM_ID, "title": "Lamp"}))
        mock.answer(200, json.dumps({"id": ITEM_ID, "title": "Lamp"}))
        mock.answer(200, json.dumps({"id": ITEM_ID, "title": "Desk lamp"}))
        mock.answer(204, "")
        r = self.run_scenario(mock, {"name": "items", "steps": [
            navigate(),
            {"action": "request", "method": "POST", "url": API, "headers": {"Content-Type": "application/json"},
             "body": "{\"title\": \"Lamp\"}", "status": 201},
            {"action": "save", "name": "item_id", "json": "/id"},
            {"action": "request", "url": API + "/{{item_id}}", "status": 200},
            {"action": "request", "method": "PUT", "url": API + "/{{item_id}}",
             "body": "{\"id\": \"{{item_id}}\", \"title\": \"Desk lamp\"}", "status": 200},
            {"action": "request", "method": "DELETE", "url": API + "/{{item_id}}", "status": 204},
            {"action": "a11y"},
        ]})
        self.assertEqual(r.returncode, 0, r.stderr)
        record, capture = self.result(r)
        self.assertEqual(record["status"], "passed")
        self.assertEqual([f[:2] for f in mock.fetches], [
            [API, "POST"], [API + "/" + ITEM_ID, "GET"], [API + "/" + ITEM_ID, "PUT"],
            [API + "/" + ITEM_ID, "DELETE"]])
        self.assertEqual(mock.fetches[2][3], "{\"id\": \"" + ITEM_ID + "\", \"title\": \"Desk lamp\"}")
        self.assertIsNone(mock.fetches[1][3])
        self.assertEqual(record["steps"][3]["inputs"], {"url": API + "/{{item_id}}", "status": 200})
        self.assertEqual(record["steps"][2]["inputs"], {"name": "item_id", "json": "/id"})
        self.assertNotIn(ITEM_ID, (self.c / json.loads(r.stdout)["scenario"]).read_text())
        for index in (1, 3, 4, 5):
            seqs = record["steps"][index]["evidence"]["http"]
            urls = [tx["url"] for tx in capture["http"] if tx["seq"] in seqs]
            self.assertEqual(len(urls), 1, urls)
        self.assertEqual(record["steps"][5]["target"], API + "/{{item_id}}")

    def test_the_a11y_step_records_a_bound_tree_file(self):
        mock = ApiMock(self)
        r = self.run_scenario(mock, {"name": "tree", "steps": [navigate(), {"action": "a11y"}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        record, _ = self.result(r)
        found = record["steps"][1]["evidence"]["a11y"]
        path = self.c / found["path"]
        self.assertEqual(found["path"], f"runs/{record['scenario_id']}/a11y/1.json")
        doc = json.loads(authority.check(self.t, path))
        self.assertEqual(doc["nodes"], [{"id": "1", "parent": None, "role": "RootWebArea", "name": "Shop"},
                                        {"id": "2", "parent": "1", "role": "button", "name": "Save"}])
        self.assertEqual((found["nodes"], found["truncated"], doc["truncated"]), (2, False, False))
        self.assertEqual(doc["url"], ALLOWED + "/home")
        self.assertNotIn("a11y", record["steps"][0]["evidence"])
        tree = mock.commands("Accessibility.getFullAXTree")
        self.assertEqual(tree[0]["params"], {"depth": web_observe.DOM_DEPTH})

    def test_a_saved_value_from_a_page_element_is_used_by_a_later_input(self):
        mock = ApiMock(self)
        mock.texts["#code"] = "  K-77  "
        r = self.run_scenario(mock, {"name": "copy", "steps": [
            navigate(),
            {"action": "save", "name": "code", "selector": "#code"},
            {"action": "input", "selector": "#name", "value": "code {{code}}"},
        ]})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(mock.inputs, [("#name", "code K-77")])

    def test_a_value_in_a_url_is_percent_encoded(self):
        mock = ApiMock(self)
        mock.answer(200, json.dumps({"next": "a/b c?x", "n": 12}))
        r = self.run_scenario(mock, {"name": "enc", "steps": [
            navigate(),
            {"action": "request", "url": API},
            {"action": "save", "name": "next", "json": "/next"},
            {"action": "save", "name": "n", "json": "/n"},
            {"action": "request", "url": API + "/{{next}}?page={{n}}"},
        ]})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(mock.fetches[1][0], API + "/a%2Fb%20c%3Fx?page=12")

    def test_a_literal_brace_pair_that_is_no_name_stays_text(self):
        mock = ApiMock(self)
        r = self.run_scenario(mock, {"name": "brace", "steps": [
            navigate(), {"action": "input", "selector": "#name", "value": "{{ not a name }} and {{"}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(mock.inputs, [("#name", "{{ not a name }} and {{")])

    def test_a_saved_value_can_be_saved_again(self):
        mock = ApiMock(self)
        mock.answer(200, json.dumps({"id": "one"}))
        mock.answer(200, json.dumps({"id": "two"}))
        r = self.run_scenario(mock, {"name": "again", "steps": [
            navigate(), {"action": "request", "url": API}, {"action": "save", "name": "id", "json": "/id"},
            {"action": "request", "url": API + "/{{id}}"}, {"action": "save", "name": "id", "json": "/id"},
            {"action": "request", "url": API + "/{{id}}"}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual([f[0] for f in mock.fetches], [API, API + "/one", API + "/two"])


class RunFailureTest(G13Case):
    def statuses(self, mock: ApiMock, steps: list[dict]) -> tuple[list, dict]:
        r = self.run_scenario(mock, {"name": "fail", "steps": steps})
        self.assertEqual(r.returncode, 1, r.stderr)
        record, _ = self.result(r)
        return [s["status"] for s in record["steps"]], record

    def test_a_status_mismatch_fails_the_request_and_cancels_later_steps(self):
        mock = ApiMock(self)
        mock.answer(500, "{}")
        found, record = self.statuses(mock, [navigate(), {"action": "request", "url": API, "status": 201},
                                             {"action": "save", "name": "id", "json": "/id"}])
        self.assertEqual(found, ["passed", "failed", "cancelled"])
        self.assertEqual(record["steps"][1]["error"]["code"], "status_mismatch")
        self.assertTrue(record["steps"][1]["evidence"]["http"])

    def test_a_request_the_page_cannot_send_fails_with_request_failed(self):
        mock = ApiMock(self)
        mock.fetch_error = True
        found, record = self.statuses(mock, [navigate(), {"action": "request", "url": API}, {"action": "a11y"}])
        self.assertEqual(found, ["passed", "failed", "cancelled"])
        self.assertEqual(record["steps"][1]["error"]["code"], "request_failed")

    def test_each_unusable_saved_value_fails_the_save_and_cancels_later_steps(self):
        cases = {
            "missing key": ("{\"title\": \"x\"}", "/id"),
            "object value": ("{\"id\": {\"a\": 1}}", "/id"),
            "boolean value": ("{\"id\": true}", "/id"),
            "empty value": ("{\"id\": \"\"}", "/id"),
            "long value": (json.dumps({"id": "x" * 2049}), "/id"),
            "damaged body": ("{\"id\": ", "/id"),
            "index past the end": ("{\"a\": [1]}", "/a/3"),
            "body over the limit": (json.dumps({"id": "y", "pad": "z" * web_observe.BODY_LIMIT}), "/id"),
        }
        for label, (body, pointer) in cases.items():
            with self.subTest(label):
                mock = ApiMock(self)
                mock.answer(200, body)
                found, record = self.statuses(mock, [
                    navigate(), {"action": "request", "url": API}, {"action": "save", "name": "id", "json": pointer},
                    {"action": "request", "url": API + "/{{id}}"}])
                self.assertEqual(found, ["passed", "passed", "failed", "cancelled"])
                self.assertEqual(record["steps"][2]["error"]["code"], "save_failed")
                self.assertEqual(len(mock.fetches), 1)

    def test_a_pointer_reads_arrays_and_escaped_keys(self):
        mock = ApiMock(self)
        mock.answer(200, json.dumps({"rows": [{"a/b~c": "deep"}]}))
        r = self.run_scenario(mock, {"name": "ptr", "steps": [
            navigate(), {"action": "request", "url": API}, {"action": "save", "name": "v", "json": "/rows/0/a~1b~0c"},
            {"action": "request", "url": API + "/{{v}}"}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(mock.fetches[1][0], API + "/deep")

    def test_a_value_with_url_syntax_stays_in_the_path_of_its_origin(self):
        mock = ApiMock(self)
        mock.answer(200, json.dumps({"host": "@evil.test/x"}))
        r = self.run_scenario(mock, {"name": "move", "steps": [
            navigate(), {"action": "request", "url": API}, {"action": "save", "name": "host", "json": "/host"},
            {"action": "request", "url": ALLOWED + "/{{host}}"}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(mock.fetches[1][0], ALLOWED + "/%40evil.test%2Fx")

    def test_a_failed_a11y_capture_fails_the_step_and_keeps_later_steps(self):
        mock = ApiMock(self)
        mock.failing = {"Accessibility.getFullAXTree"}
        found, record = self.statuses(mock, [navigate(), {"action": "a11y"}, {"action": "assert",
                                                                              "selector": "#greeting"}])
        self.assertEqual(found, ["passed", "failed", "passed"])
        self.assertEqual(record["steps"][1]["error"]["code"], "a11y_failed")
        self.assertFalse((self.c / "runs" / record["scenario_id"] / "a11y").exists())

    def test_an_a11y_tree_over_the_node_limit_is_cut_and_marked(self):
        mock = ApiMock(self)
        mock.ax_nodes = [{"nodeId": str(i), "ignored": False, "role": {"value": "text"},
                          "name": {"value": "n" * 300}} for i in range(web_observe.DOM_NODES + 1)]
        mock.ax_nodes.append({"nodeId": "bad", "ignored": False, "role": "not an object"})
        r = self.run_scenario(mock, {"name": "big", "steps": [navigate(), {"action": "a11y"}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        record, _ = self.result(r)
        found = record["steps"][1]["evidence"]["a11y"]
        doc = json.loads((self.c / found["path"]).read_text())
        self.assertEqual((found["nodes"], found["truncated"], doc["truncated"]), (web_observe.DOM_NODES, True, True))
        self.assertEqual(len(doc["nodes"][0]["name"]), web_observe.NODE_TEXT)

    def test_a_declared_secret_in_an_a11y_name_is_redacted(self):
        mock = ApiMock(self)
        mock.ax_nodes[1]["name"] = {"value": "key s3cr3t-declared-value"}
        r = self.run_scenario(mock, {"name": "sec", "steps": [navigate(), {"action": "a11y"}]},
                              "--secrets-file", self.secrets_file())
        self.assertEqual(r.returncode, 0, r.stderr)
        record, _ = self.result(r)
        text = (self.c / record["steps"][1]["evidence"]["a11y"]["path"]).read_text()
        self.assertNotIn("s3cr3t", text)

    def test_an_a11y_file_changed_after_its_record_is_refused(self):
        mock = ApiMock(self)
        r = self.run_scenario(mock, {"name": "tamper", "steps": [navigate(), {"action": "a11y"}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        record, _ = self.result(r)
        path = self.c / record["steps"][1]["evidence"]["a11y"]["path"]
        path.write_text(path.read_text().replace("Save", "Send"))
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(self.t, path)
        scenario = self.c / json.loads(r.stdout)["scenario"]
        text = scenario.read_text()
        self.assertIn('"nodes": 2', text)
        scenario.write_text(text.replace('"nodes": 2', '"nodes": 3'))
        with self.assertRaises(authority.AuthorityRefused):
            authority.trusted(self.t, scenario)


class ValidationTest(G13Case):
    def test_every_problem_of_the_file_is_named_before_chrome(self):
        stderr = self.refused_before_chrome({"name": "many", "steps": [
            {"action": "request", "url": API},
            {"action": "save", "name": "id", "json": "/id"},
            {"action": "click", "selector": "#a", "force": True},
            {"action": "navigate", "url": API + "/{{missing}}"},
            {"action": "input", "selector": "#{{later}}", "value": "v"},
            {"action": "save", "name": "later", "selector": "#x"},
            {"action": "save", "name": "x", "json": "/id", "selector": "#a"},
        ]})
        for part in ("steps[0]: a request step needs an earlier navigate step",
                     "steps[2].force", "steps[3].url: {{missing}} is not saved by an earlier save step",
                     "steps[4].selector: {{later}} is not saved by an earlier save step",
                     "steps[6]: a save step needs exactly 1 of json, selector", "5 problem(s)"):
            self.assertIn(part, stderr)
        self.assertNotIn("steps[1]", stderr)

    def test_a_save_from_a_response_needs_an_earlier_request(self):
        stderr = self.refused_before_chrome({"name": "nosrc", "steps": [
            navigate(), {"action": "save", "name": "id", "json": "/id"}]})
        self.assertIn("steps[1]: a save step with json needs an earlier request step", stderr)

    def test_each_field_limit_is_refused(self):
        cases = {
            "bad method": ({"action": "request", "url": API, "method": "TRACE"}, "steps[1].method"),
            "body on GET": ({"action": "request", "url": API, "body": "x"}, "steps[1].body"),
            "body on HEAD": ({"action": "request", "url": API, "method": "HEAD", "body": "x"}, "steps[1].body"),
            "long body": ({"action": "request", "url": API, "method": "POST", "body": "b" * 65537}, "steps[1].body"),
            "many headers": ({"action": "request", "url": API, "headers": {f"X-{i}": "v" for i in range(33)}},
                             "steps[1].headers"),
            "header value type": ({"action": "request", "url": API, "headers": {"X-A": 1}}, "steps[1].headers"),
            "header name": ({"action": "request", "url": API, "headers": {"bad name": "v"}}, "steps[1].headers"),
            "status bound": ({"action": "request", "url": API, "status": 99}, "steps[1].status"),
            "bad save name": ({"action": "save", "name": "1x", "selector": "#a"}, "steps[1].name"),
            "long save name": ({"action": "save", "name": "a" * 65, "selector": "#a"}, "steps[1].name"),
            "bad pointer": ({"action": "save", "name": "a", "json": "id"}, "steps[1].json"),
            "field on a11y": ({"action": "a11y", "selector": "#a"}, "steps[1].selector"),
            "save without name": ({"action": "save", "selector": "#a"}, "steps[1].name"),
            "request without url": ({"action": "request"}, "steps[1].url"),
        }
        for label, (step, message) in cases.items():
            with self.subTest(label):
                self.assertIn(message, self.refused_before_chrome({"name": "lim", "steps": [navigate(), step]}))

    def test_a_reference_in_the_origin_of_a_url_is_refused(self):
        for url in ("{{host}}/api", "http://allowed.test{{port}}/api"):
            with self.subTest(url):
                stderr = self.refused_before_chrome({"name": "origin", "steps": [
                    navigate(), {"action": "save", "name": "host", "selector": "#a"},
                    {"action": "save", "name": "port", "selector": "#a"},
                    {"action": "request", "url": url}]}, "origin_refused")
                self.assertIn("steps[3].url", stderr)

    def test_a_request_outside_the_allowlist_is_refused(self):
        stderr = self.refused_before_chrome({"name": "out", "steps": [
            navigate(), {"action": "request", "url": "http://evil.test/api"}]}, "origin_refused")
        self.assertIn("steps[1].url", stderr)

    def test_a_request_outside_the_task_origins_is_refused(self):
        stderr = self.refused_before_chrome({"name": "task", "steps": [
            navigate(), {"action": "request", "url": "http://other.test/api"}]}, "origin_refused",
            "--allow-origin", "http://other.test")
        self.assertIn("other.test", stderr)

    def test_a_damaged_scenario_file_is_a_caller_mistake(self):
        mock = ApiMock(self)
        path = self.tmp / "scenario.json"
        path.write_text("{\"name\": \"x\", \"steps\": [")
        r = self.web("scenario", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                     "--allow-origin", ALLOWED, "--scenario", str(path))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("scenario_invalid", r.stderr)
        self.assertEqual(mock.server.upgrades, 0)

    def test_the_problem_list_is_cut_and_counted(self):
        steps = [navigate()] + [{"action": "click", "selector": "#a", "x": i} for i in range(40)]
        stderr = self.refused_before_chrome({"name": "cut", "steps": steps})
        self.assertIn("40 problem(s)", stderr)
        self.assertIn("and 20 more", stderr)
        self.assertNotIn("steps[21]", stderr)


class RecordTest(G13Case):
    def step(self, action: str, evidence: dict | None) -> dict:
        return {"index": 0, "action": action, "target": None, "inputs": {}, "status": "passed", "error": None,
                "evidence": evidence}

    def record(self, step: dict) -> dict:
        return {"scenario_id": "w-" + "0" * 16, "task_id": "t", "name": "n",
                "capture": "runs/w-" + "0" * 16 + "/capture.json", "created": "2026-01-01T00:00:00Z",
                "status": "passed", "steps": [step], "teardown": {"disposed": True}, "coverage_unknowns": [],
                "redaction": {"redacted": True, "count": 0, "kinds": {}}}

    def test_a_passed_a11y_step_without_its_tree_is_refused_at_the_write(self):
        data = self.record(self.step("a11y", web_observe._empty_evidence()))
        self.assertEqual(schema.validate(data, load_schema("scenario")), [])
        with self.assertRaises(state.SchemaFailure):
            web_observe.checked_artifact("bad.json", data, "scenario")

    def test_an_old_record_without_the_new_fields_stays_valid(self):
        data = self.record(self.step("click", web_observe._empty_evidence()))
        self.assertEqual(schema.validate(data, load_schema("scenario")), [])
        web_observe.checked_artifact("ok.json", data, "scenario")
