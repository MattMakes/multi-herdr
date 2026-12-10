from __future__ import annotations

import hashlib
import json
import unittest

from test_web_observe import EMOJI, SCRIPT_MARK, SECRET, WebCase, WebMock
from test_cdp_client import ALLOWED
from intakelib.recreate import authority, state

LINE_0 = "var boot = 1; var mark = \"" + SCRIPT_MARK + "\";\n"
LINE_1 = "function onSave(e) { save(); }\n"
LINE_2_HEAD = "function save() { return \"" + EMOJI + "\"; } "
LINE_2 = LINE_2_HEAD + "function tail() {}\n"
APP_TEXT = LINE_0 + LINE_1 + LINE_2 + "//# sourceMappingURL=app.js.map\n"
LINE_2_START = len(LINE_0) + len(LINE_1)
TAIL_COLUMN = len(LINE_2_HEAD.encode("utf-16-le")) // 2
APP_MAP_TEXT = json.dumps({
    "version": 3, "sources": ["src/save.ts", "src/store.ts"], "names": ["onSave"],
    "mappings": ";AACAA;ACCA", "sourcesContent": ["save source", "store source"],
})
APP_SHA = hashlib.sha256(APP_TEXT.encode("utf-8")).hexdigest()
SELECTOR = "#save"


def listener(kind: str, script: str, line: int, column: int) -> dict:
    return {"type": kind, "useCapture": False, "passive": True, "once": False, "scriptId": script,
            "lineNumber": line, "columnNumber": column}


def function(name: str, offset: int, count: int) -> dict:
    return {"functionName": name, "isBlockCoverage": False,
            "ranges": [{"startOffset": offset, "endOffset": offset + 5, "count": count}]}


def coverage(script: str, *functions: dict) -> dict:
    return {"scriptId": script, "url": "", "functions": list(functions)}


AFTER_CLICK = [
    coverage("J1", function("boot", 0, 0), function("onSave", len(LINE_0), 1),
             function("tail", LINE_2_START + TAIL_COLUMN, 2)),
    coverage("J2", function("track", 0, 1)),
]


class ListenerMock(WebMock):
    def __init__(self, test: WebCase):
        super().__init__(test)
        self.script = APP_TEXT
        self.bodies["R3"] = APP_TEXT
        self.bodies["R4"] = APP_MAP_TEXT
        self.elements = {SELECTOR: "O1"}
        self.listeners = [listener("click", "J1", 1, 9), listener("keydown", "J2", 0, 0)]
        self.coverage = [[coverage("J1", function("boot", 0, 1))], AFTER_CLICK]

    def on_Runtime_evaluate(self, peer, msg: dict) -> None:
        params = msg["params"]
        if params.get("returnByValue") is not False:
            super().on_Runtime_evaluate(peer, msg)
            return
        selector = json.loads(params["expression"][len("document.querySelector("):-1])
        found = self.elements.get(selector)
        result = {"type": "object", "objectId": found} if found else {"type": "object", "subtype": "null"}
        peer.reply(msg, {"result": result})

    def on_DOMDebugger_getEventListeners(self, peer, msg: dict) -> None:
        peer.reply(msg, {"listeners": self.listeners})

    def on_Profiler_takePreciseCoverage(self, peer, msg: dict) -> None:
        peer.reply(msg, {"result": self.coverage.pop(0) if self.coverage else [], "timestamp": 1.0})


class ListenersCase(WebCase):
    def listen(self, mock: WebMock, *extra: str):
        return self.run_recreate("web-listeners", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                                 "--allow-origin", ALLOWED, "--url", ALLOWED + "/", "--selector", SELECTOR,
                                 *extra, env=self.env)

    def record_of(self, r) -> dict:
        report = json.loads(r.stdout)
        data = json.loads((self.c / report["record"]).read_text())
        self.assertEqual(self.schema_errors(data, "web-listeners"), [])
        return data

    def passed_record(self, mock: WebMock, *extra: str) -> dict:
        r = self.listen(mock, *extra)
        self.assertEqual(r.returncode, 0, r.stderr)
        return self.record_of(r)

    def failed_record(self, mock: WebMock, *extra: str) -> dict:
        r = self.listen(mock, *extra)
        self.assertEqual(r.returncode, 1, r.stderr)
        data = self.record_of(r)
        self.assertEqual(data["status"], "failed")
        return data

    def refused(self, mock: WebMock, code: int, *extra: str) -> str:
        r = self.listen(mock, *extra)
        self.assertEqual(r.returncode, code, r.stderr)
        self.assertFalse(list(self.c.glob("runs/*/listeners.json")))
        return r.stderr


class ListenerRecordTest(ListenersCase):
    def test_the_listeners_of_the_element_have_their_script_location_and_digest(self):
        data = self.passed_record(ListenerMock(self))
        click, keydown = data["listeners"]
        self.assertEqual((click["type"], click["passive"], click["use_capture"]), ("click", True, False))
        location = click["location"]
        self.assertEqual((location["state"], location["url"], location["line"], location["column"]),
                         ("recorded", ALLOWED + "/static/app.js", 1, 9))
        self.assertEqual((location["sha256"], location["stored"]), (APP_SHA, True))
        self.assertEqual(location["map"], "mapped")
        self.assertEqual(location["original"], {"source": "src/save.ts", "line": 1, "column": 0, "name": "onSave"})
        self.assertEqual(keydown["location"]["state"], "not_admitted")
        self.assertIsNone(keydown["location"]["url"])
        self.assertIsNone(data["action"])
        self.assertEqual(data["element"], "found")

    def test_the_record_has_an_authority_entry_and_names_its_capture(self):
        r = self.listen(ListenerMock(self))
        report = json.loads(r.stdout)
        authority.check(state.load(str(self.c)), self.c / report["record"])
        capture = json.loads((self.c / report["capture"]).read_text())
        self.assertEqual([s["sha256"] for s in capture["scripts"]], [APP_SHA])
        self.assertEqual(report["record"], f"runs/{capture['capture_id']}/listeners.json")

    def test_the_record_holds_no_script_text_and_nothing_leaves_c(self):
        r = self.listen(ListenerMock(self))
        record = (self.c / json.loads(r.stdout)["record"]).read_text()
        for text in (record, r.stdout, r.stderr):
            self.assertNotIn(SCRIPT_MARK, text)
        outside = [p for side in (self.d, self.k) for p in side.rglob("*") if p.is_file()]
        self.assertEqual(outside, [])

    def test_a_declared_secret_in_the_selector_is_redacted(self):
        mock = ListenerMock(self)
        selector = f"[data-key=\"{SECRET}\"]"
        mock.elements[selector] = "O2"
        r = self.listen(mock, "--selector", selector, "--secrets-file", self.secrets_file())
        self.assertEqual(r.returncode, 0, r.stderr)
        record = (self.c / json.loads(r.stdout)["record"]).read_text()
        self.assertNotIn(SECRET, record)


class ActionTest(ListenersCase):
    def test_a_click_lists_each_function_that_ran_with_its_location(self):
        data = self.passed_record(ListenerMock(self), "--click", "--settle-ms", "0")
        action = data["action"]
        self.assertEqual((action["kind"], action["status"], action["error"]), ("click", "passed", None))
        names = [(f["name"], f["calls"]) for f in action["functions"]]
        self.assertEqual(names, [("onSave", 1), ("tail", 2)])
        on_save = action["functions"][0]["location"]
        self.assertEqual((on_save["line"], on_save["column"], on_save["original"]["source"]), (1, 0, "src/save.ts"))
        self.assertEqual(data["omitted"], {"not_admitted": 1})

    def test_a_function_column_counts_utf16_units(self):
        data = self.passed_record(ListenerMock(self), "--click", "--settle-ms", "0")
        tail = data["action"]["functions"][1]["location"]
        self.assertEqual((tail["line"], tail["column"]), (2, TAIL_COLUMN))
        self.assertEqual(tail["original"], {"source": "src/store.ts", "line": 2, "column": 0, "name": None})

    def test_the_baseline_coverage_is_taken_before_the_click(self):
        mock = ListenerMock(self)
        self.passed_record(mock, "--click", "--settle-ms", "0")
        methods = mock.server.methods()
        takes = [i for i, m in enumerate(methods) if m == "Profiler.takePreciseCoverage"]
        clicks = [i for i, c in enumerate(mock.server.commands)
                  if ".click()" in c.get("params", {}).get("expression", "")]
        self.assertEqual(len(takes), 2)
        self.assertLess(takes[0], clicks[0])
        self.assertLess(clicks[0], takes[1])
        self.assertIn("Profiler.stopPreciseCoverage", methods)

    def test_a_failed_profiler_leaves_the_functions_unknown(self):
        mock = ListenerMock(self)
        mock.failing.add("Profiler.takePreciseCoverage")
        data = self.failed_record(mock, "--click", "--settle-ms", "0")
        self.assertIsNone(data["action"]["functions"])
        self.assertEqual(data["action"]["error"]["code"], "protocol")

    def test_a_click_on_a_missing_element_fails_the_action(self):
        mock = ListenerMock(self)
        mock.click_ok[SELECTOR] = False
        data = self.failed_record(mock, "--click", "--settle-ms", "0")
        self.assertEqual((data["action"]["status"], data["action"]["error"]["code"]), ("failed", "element_missing"))


class MissingTest(ListenersCase):
    def test_a_selector_that_matches_nothing_fails_with_element_missing(self):
        mock = ListenerMock(self)
        mock.elements = {}
        data = self.failed_record(mock)
        self.assertEqual((data["element"], data["error"]["code"], data["listeners"]), ("missing", "element_missing", []))

    def test_a_browser_failure_leaves_the_element_unknown(self):
        mock = ListenerMock(self)
        mock.failing.add("DOMDebugger.getEventListeners")
        data = self.failed_record(mock)
        self.assertEqual((data["element"], data["error"]["code"]), ("unknown", "protocol"))


class RefusalTest(ListenersCase):
    def test_a_url_outside_the_allowlist_is_refused_before_chrome(self):
        mock = ListenerMock(self)
        self.refused(mock, 2, "--url", "http://evil.test/")
        self.assertEqual(mock.server.methods(), [])

    def test_a_task_without_an_origin_allowlist_is_refused(self):
        authority.record(self.t, self.c / "task.json", self.manifest)
        self.assertIn("task_refused", self.refused(ListenerMock(self), 1))

    def test_an_empty_selector_is_refused(self):
        self.refused(ListenerMock(self), 2, "--selector", "")

    def test_a_selector_over_the_limit_is_refused(self):
        self.refused(ListenerMock(self), 2, "--selector", "a" * 2049)

    def test_a_settle_time_over_the_limit_is_refused(self):
        self.refused(ListenerMock(self), 2, "--settle-ms", "10001")

    def test_a_task_file_changed_after_its_authority_entry_is_refused(self):
        manifest = self.c / "task.json"
        manifest.write_text(manifest.read_text() + " ")
        self.assertIn("task_refused", self.refused(ListenerMock(self), 1))

    def test_a_record_changed_after_its_authority_entry_is_refused_by_the_check(self):
        r = self.listen(ListenerMock(self))
        path = self.c / json.loads(r.stdout)["record"]
        path.write_text(path.read_text().replace("click", "touch"))
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(state.load(str(self.c)), path)


class LimitTest(ListenersCase):
    def test_listeners_over_the_row_limit_are_counted(self):
        mock = ListenerMock(self)
        mock.listeners = [listener("click", "J1", 1, 9)] * 501
        data = self.passed_record(mock)
        self.assertEqual(len(data["listeners"]), 500)
        self.assertEqual(data["omitted"], {"listener_limit": 1})

    def test_functions_over_the_row_limit_are_counted(self):
        mock = ListenerMock(self)
        mock.coverage = [[], [coverage("J1", *[function("f", len(LINE_0), 1)] * 2001)]]
        data = self.passed_record(mock, "--click", "--settle-ms", "0")
        self.assertEqual(len(data["action"]["functions"]), 2000)
        self.assertEqual(data["omitted"], {"function_limit": 1})

    def test_a_long_function_name_is_cut(self):
        mock = ListenerMock(self)
        mock.coverage = [[], [coverage("J1", function("n" * 300, len(LINE_0), 1))]]
        data = self.passed_record(mock, "--click", "--settle-ms", "0")
        self.assertEqual(len(data["action"]["functions"][0]["name"]), 200)


class DamagedInputTest(ListenersCase):
    def test_a_damaged_listener_row_is_counted_and_skipped(self):
        mock = ListenerMock(self)
        mock.listeners = ["text", {"type": "click", "lineNumber": 1}, listener("click", "J1", 1, 9)]
        data = self.passed_record(mock)
        self.assertEqual(len(data["listeners"]), 1)
        self.assertEqual(data["omitted"], {"listener_invalid": 2})

    def test_a_damaged_source_map_is_an_error_not_a_location(self):
        mock = ListenerMock(self)
        mock.bodies["R4"] = "{not json"
        location = self.passed_record(mock)["listeners"][0]["location"]
        self.assertEqual((location["map"], location["original"]), ("error", None))

    def test_a_map_the_page_did_not_load_is_unavailable(self):
        mock = ListenerMock(self)
        mock.map_request = False
        location = self.failed_or_passed_location(mock)
        self.assertEqual((location["map"], location["original"]), ("unavailable", None))

    def test_an_inline_map_resolves_the_location(self):
        mock = ListenerMock(self)
        mock.map_request = False
        inline = "data:application/json;charset=utf-8," + APP_MAP_TEXT.replace("%", "%25")
        mock.extra = [("Debugger.scriptParsed", {"scriptId": "J4", "url": ALLOWED + "/static/inline.js",
                                                 "sourceMapURL": inline})]
        mock.listeners = [listener("click", "J4", 1, 3)]
        location = self.failed_or_passed_location(mock)
        self.assertEqual((location["map"], location["original"]["source"]), ("mapped", "src/save.ts"))

    def failed_or_passed_location(self, mock: WebMock) -> dict:
        r = self.listen(mock)
        self.assertIn(r.returncode, (0, 1), r.stderr)
        return self.record_of(r)["listeners"][0]["location"]


if __name__ == "__main__":
    unittest.main()
