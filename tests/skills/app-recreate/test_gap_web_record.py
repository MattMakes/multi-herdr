from __future__ import annotations

import hashlib
import json
import time
import unittest

from base import load_schema
from intakelib.recreate import authority, cmd_web_record, web_observe
from test_cdp_client import ALLOWED
from test_web_observe import SECRET, WebCase, WebMock

OUTSIDE = "http://elsewhere.test"
HEADED = "Chrome/131.0.0.0"
SIGN_IN = ALLOWED + "/session"
LOCATION_CHECKS_OF_THE_LOAD_PHASE = 3


def sign_in_events() -> list[tuple[str, dict]]:
    return [
        ("Network.requestWillBeSent", {"requestId": "R9", "request": {
            "url": SIGN_IN, "method": "POST", "headers": {"Content-Type": "application/json"},
            "postData": json.dumps({"user": "fixture", "password": SECRET})}}),
        ("Network.responseReceived", {"requestId": "R9", "response": {"status": 200, "mimeType": "application/json"}}),
        ("Network.loadingFinished", {"requestId": "R9"}),
    ]


def outside_page_load() -> list[tuple[str, dict]]:
    return [("Fetch.requestPaused", {"requestId": "P1", "frameId": "T1", "resourceType": "Document",
                                     "request": {"url": OUTSIDE + "/login"}})]


class RecordMock(WebMock):
    def __init__(self, test: WebCase, product: str = HEADED):
        super().__init__(test)
        self.product = product
        self.window_events: list[tuple[str, dict]] = []
        self.location_checks = 0

    def on_Browser_getVersion(self, peer, msg: dict) -> None:
        peer.reply(msg, {"product": self.product} if self.product else {})

    def on_Runtime_evaluate(self, peer, msg: dict) -> None:
        if self.is_first_command_of_the_window_phase(msg):
            for method, params in self.window_events:
                peer.event(method, params, msg.get("sessionId"))
        super().on_Runtime_evaluate(peer, msg)

    def is_first_command_of_the_window_phase(self, msg: dict) -> bool:
        if msg["params"]["expression"] != web_observe.LOCATION_JS:
            return False
        self.location_checks += 1
        return self.location_checks == LOCATION_CHECKS_OF_THE_LOAD_PHASE + 1


class WebRecordCase(WebCase):
    def record(self, mock: RecordMock, *extra: str, seconds: str = "1", url: str = ALLOWED + "/"):
        return self.run_recreate("web-record", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                                 "--allow-origin", ALLOWED, "--url", url, "--seconds", seconds,
                                 "--secrets-file", self.secrets_file(), *extra, env=self.env)

    def written(self, stdout: str) -> tuple[dict, dict]:
        report = json.loads(stdout)
        record = json.loads((self.c / report["record"]).read_text())
        capture = json.loads((self.c / record["capture"]).read_text())
        self.assertEqual(self.schema_errors(record, "web-record"), [])
        self.assertEqual(self.schema_errors(capture, "web-capture"), [])
        return record, capture

    def assert_refused_before_chrome(self, mock: RecordMock, r, code: int, text: str) -> None:
        self.assertEqual(r.returncode, code, r.stderr)
        self.assertIn(text, r.stderr)
        self.assertEqual(mock.commands("Target.createBrowserContext"), [])
        self.assertEqual(list((self.c / "runs").glob("*")) if (self.c / "runs").exists() else [], [])


class NormalRecordTest(WebRecordCase):
    def test_the_window_records_what_the_operator_does_and_writes_both_records(self):
        mock = RecordMock(self)
        mock.window_events = sign_in_events()
        started = time.monotonic()
        r = self.record(mock)
        self.assertGreaterEqual(time.monotonic() - started, 1.0)
        self.assertEqual(r.returncode, 0, r.stderr)
        record, capture = self.written(r.stdout)
        self.assertEqual(record["status"], "passed")
        self.assertEqual(record["seconds"], 1)
        self.assertEqual([p["status"] for p in record["phases"].values()], ["passed", "passed"])
        self.assertEqual(capture["source"], "live")
        self.assertIn(SIGN_IN, [tx["url"] for tx in capture["http"]])
        self.assertNotIn(SECRET, json.dumps(capture))
        self.assertTrue(record["teardown"]["disposed"])

    def test_both_records_have_authority_entries_that_match_their_bytes(self):
        r = self.record(RecordMock(self))
        record, _ = self.written(r.stdout)
        rel = json.loads(r.stdout)["record"]
        self.assertEqual(json.loads(authority.check(self.t, self.c / rel)), record)
        capture_bytes = authority.check(self.t, self.c / record["capture"])
        self.assertEqual(hashlib.sha256(capture_bytes).hexdigest(), record["capture_sha256"])

    def test_the_record_names_the_operator_input_as_unknown(self):
        record, _ = self.written(self.record(RecordMock(self)).stdout)
        self.assertEqual([u["what"] for u in record["unknowns"]], ["operator_input"])

    def test_nothing_is_written_outside_c(self):
        self.record(RecordMock(self))
        self.assertEqual([p for side in (self.d, self.k) for p in side.rglob("*") if p.is_file()], [])


class RefusalTest(WebRecordCase):
    def test_a_url_outside_the_allowed_origins_is_a_caller_mistake(self):
        mock = RecordMock(self)
        r = self.record(mock, url=OUTSIDE + "/")
        self.assert_refused_before_chrome(mock, r, 2, "origin_refused")

    def test_an_allowed_origin_outside_the_task_list_is_a_caller_mistake(self):
        mock = RecordMock(self)
        r = self.record(mock, "--allow-origin", OUTSIDE)
        self.assert_refused_before_chrome(mock, r, 2, "origin_refused")

    def test_a_task_without_a_web_origin_list_is_refused(self):
        mock = RecordMock(self)
        authority.record(self.t, self.c / "task.json", self.manifest)
        r = self.record(mock)
        self.assert_refused_before_chrome(mock, r, 1, "task_refused")

    def test_a_headless_chrome_is_refused_before_a_tab_opens(self):
        mock = RecordMock(self, product="HeadlessChrome/131.0.0.0")
        r = self.record(mock)
        self.assert_refused_before_chrome(mock, r, 1, "chrome_headless")

    def test_a_chrome_that_names_no_product_is_refused(self):
        mock = RecordMock(self, product="")
        r = self.record(mock)
        self.assert_refused_before_chrome(mock, r, 1, "chrome_headless")

    def test_a_missing_secrets_file_argument_is_a_caller_mistake(self):
        mock = RecordMock(self)
        r = self.run_recreate("web-record", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                              "--allow-origin", ALLOWED, "--url", ALLOWED + "/", "--seconds", "1", env=self.env)
        self.assert_refused_before_chrome(mock, r, 2, "--secrets-file")

    def test_a_page_load_outside_the_allowlist_during_the_window_fails_the_window(self):
        mock = RecordMock(self)
        mock.window_events = outside_page_load()
        r = self.record(mock)
        self.assertEqual(r.returncode, 1, r.stderr)
        record, _ = self.written(r.stdout)
        self.assertEqual(record["status"], "failed")
        self.assertEqual(record["phases"]["window"]["error"]["code"], "origin_refused")


class LimitTest(WebRecordCase):
    def test_each_window_outside_the_bounds_is_a_caller_mistake(self):
        for seconds in ("0", "-1", str(cmd_web_record.MAX_SECONDS + 1), "1.5", "abc"):
            with self.subTest(seconds=seconds):
                mock = RecordMock(self)
                r = self.record(mock, seconds=seconds)
                self.assert_refused_before_chrome(mock, r, 2, "--seconds")

    def test_the_window_bounds_themselves_are_accepted(self):
        self.assertEqual(cmd_web_record.window_seconds("1"), 1)
        self.assertEqual(cmd_web_record.window_seconds(str(cmd_web_record.MAX_SECONDS)), cmd_web_record.MAX_SECONDS)

    def test_the_schema_refuses_a_window_over_the_bound(self):
        schema = load_schema("web-record")
        self.assertEqual(schema["properties"]["seconds"]["maximum"], cmd_web_record.MAX_SECONDS)


class DamagedInputTest(WebRecordCase):
    def test_a_secrets_file_that_is_not_text_is_a_caller_mistake(self):
        mock = RecordMock(self)
        damaged = self.tmp / "damaged-secrets"
        damaged.write_bytes(b"\xff\xfe\x00\x81")
        r = self.run_recreate("web-record", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                              "--allow-origin", ALLOWED, "--url", ALLOWED + "/", "--seconds", "1",
                              "--secrets-file", str(damaged), env=self.env)
        self.assert_refused_before_chrome(mock, r, 2, "secrets file")


class ChangedRecordTest(WebRecordCase):
    def test_a_task_record_changed_after_its_authority_entry_is_refused(self):
        mock = RecordMock(self)
        manifest = self.c / "task.json"
        manifest.write_text(manifest.read_text().replace(ALLOWED, ALLOWED + ":81"))
        r = self.record(mock)
        self.assert_refused_before_chrome(mock, r, 1, "task_refused")

    def test_a_web_record_changed_after_its_authority_entry_is_refused_by_each_reader(self):
        r = self.record(RecordMock(self))
        path = self.c / json.loads(r.stdout)["record"]
        path.write_text(path.read_text().replace('"passed"', '"failed"'))
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(self.t, path)


if __name__ == "__main__":
    unittest.main()
