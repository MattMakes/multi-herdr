from __future__ import annotations

import base64
import hashlib
import json
import os
import tracemalloc
import zlib
from pathlib import Path
from unittest.mock import patch

from base import RecreateTestCase, write_files
from intakelib.recreate import cdp, sourcemap, state, web_observe
from test_cdp_client import ALLOWED, MockCdp

EMOJI = "\U0001F600"
NO_HORCH_PATH = "/usr/bin:/bin"
SECRET = "s3cr3t-declared-value"
SCRIPT_MARK = "UNREDACTED_SCRIPT_MARK_sk-live-0123456789abcdefghij"

APP_JS = (
    "(function (modules) { return modules; })({\n"
    "\"./src/main.js\": function (module, exports, require) { var u = require(\"./src/util.js\"); u.go(); },\n"
    "\"./src/util.js\": function (module, exports) { exports.go = function () {}; }\n"
    "});\n"
    "//# sourceMappingURL=app.js.map\n"
)
APP_MAP = json.dumps({
    "version": 3, "file": "app.js", "sourceRoot": "",
    "sources": ["webpack:///./src/main.js", "webpack:///./src/util.js"], "names": [],
    "mappings": ";AAAA;ACAA", "sourcesContent": ["main source", None],
})
VENDOR_JS = "var vendor = 1; var key = \"" + SCRIPT_MARK + "\";\n"
OVERFLOW_MAP = base64.b64encode(json.dumps(
    {"version": 3, "sources": ["a.js"], "names": [], "mappings": "gggggggB"}).encode()).decode()
BROKEN_JS = "var broken = 2;\n//# sourceMappingURL=data:application/json;base64," + OVERFLOW_MAP + "\n"


def png(width: int, height: int) -> bytes:
    ihdr = b"IHDR" + width.to_bytes(4, "big") + height.to_bytes(4, "big") + bytes([8, 6, 0, 0, 0])
    chunk = (13).to_bytes(4, "big") + ihdr + zlib.crc32(ihdr).to_bytes(4, "big")
    end = (0).to_bytes(4, "big") + b"IEND" + zlib.crc32(b"IEND").to_bytes(4, "big")
    return b"\x89PNG\r\n\x1a\n" + chunk + end


def element(name: str, attrs: dict, children: list | None = None) -> dict:
    flat = [part for pair in attrs.items() for part in pair]
    return {"nodeType": 1, "nodeName": name.upper(), "localName": name, "attributes": flat,
            "children": children or []}


def text_node(value: str) -> dict:
    return {"nodeType": 3, "nodeName": "#text", "nodeValue": value}


PAGE = {"nodeType": 9, "nodeName": "#document", "children": [element("html", {}, [element("body", {}, [
    element("a", {"href": "/settings"}, [text_node("Settings")]),
    element("a", {"href": "/home"}, [text_node("Home")]),
    element("a", {"href": "https://evil.test/out"}, [text_node("Out")]),
    element("input", {"name": "password", "type": "password"}),
    element("p", {"id": "greeting"}, [text_node("Hello")]),
])])]}
HOME_HTML = '<html><a href="/settings">S</a><a href="/home">H</a><a href="https://evil.test/x">X</a></html>'


class WebMock:
    def __init__(self, test: "WebCase"):
        self.server = MockCdp(self.handle)
        test.addCleanup(self.server.close)
        self.location = ALLOWED + "/home"
        self.shot = png(1024, 768)
        self.viewport_height = 30000
        self.click_ok = {"#save": True, "#ok": True}
        self.texts = {"#greeting": "Hello", "#name": ""}
        self.storage_items = {"theme": "dark"}
        self.inputs: list[tuple] = []
        self.extra: list[tuple[str, dict]] = []
        self.body_errors: set[str] = set()
        self.bodies = {"R1": HOME_HTML, "R3": VENDOR_JS + "//# sourceMappingURL=app.js.map\n", "R4": APP_MAP}
        self.script = VENDOR_JS + "//# sourceMappingURL=app.js.map\n"

    def commands(self, method: str) -> list[dict]:
        return self.server.find(method)

    def handle(self, peer, msg: dict) -> None:
        method = msg["method"]
        handler = getattr(self, "on_" + method.replace(".", "_"), None)
        if handler is None:
            peer.reply(msg, self.target(msg) or {})
        else:
            handler(peer, msg)

    def target(self, msg: dict) -> dict | None:
        params = msg.get("params", {})
        replies = {
            "Target.createBrowserContext": {"browserContextId": "CTX1"},
            "Target.createTarget": {"targetId": "T1"},
            "Target.attachToTarget": {"sessionId": "S1"},
            "DOM.getDocument": {"root": PAGE},
            "Network.getCookies": {"cookies": [{"name": "sid", "value": "cookie-value-123456"}]},
            "Page.getLayoutMetrics": {"cssLayoutViewport": {"clientWidth": 1024,
                                                            "clientHeight": self.viewport_height}},
            "Page.captureScreenshot": {"data": base64.b64encode(self.shot).decode()},
            "Debugger.getScriptSource": {"scriptSource": self.script},
        }
        if msg["method"] == "Network.getResponseBody":
            return {"body": self.bodies.get(params.get("requestId"), ""), "base64Encoded": False}
        return replies.get(msg["method"])

    def on_Network_getResponseBody(self, peer, msg: dict) -> None:
        rid = msg["params"]["requestId"]
        if rid in self.body_errors:
            peer.text({"id": msg["id"], "error": {"code": -32000, "message": "No resource with given identifier"}})
        else:
            peer.reply(msg, self.target(msg))

    def body_requests(self) -> list[str]:
        return [c["params"]["requestId"] for c in self.commands("Network.getResponseBody")]

    def on_Runtime_evaluate(self, peer, msg: dict) -> None:
        peer.reply(msg, {"result": {"type": "object", "value": self.evaluate(msg["params"]["expression"])}})

    def evaluate(self, expression: str):
        if expression == "location.href":
            return self.location
        if "Object.entries(localStorage)" in expression:
            return {"local": [["theme", "dark"], ["auth_token", "tok-value-123456"]], "session": []}
        if expression.endswith("!==null"):
            return json.loads(expression[len("document.querySelector("):-len(")!==null")]) in self.texts
        args = json.loads("[" + expression[expression.rindex(")(") + 2:-1] + "]") if ")(" in expression else [None]
        if "getItem" in expression:
            return self.storage_items.get(args[1])
        selector = args[0]
        if ".click()" in expression:
            return self.click_ok.get(selector, False)
        if "dispatchEvent" in expression:
            if selector not in self.texts:
                return False
            self.inputs.append((selector, args[1]))
            return True
        if "textContent" in expression:
            return self.texts.get(selector)
        return None

    def on_Page_navigate(self, peer, msg: dict) -> None:
        s = msg.get("sessionId")
        for method, params in self.navigation_events(msg["params"]["url"]):
            peer.event(method, params, s)
        peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
        peer.event("Page.loadEventFired", {"timestamp": 1.0}, s)

    def navigation_events(self, url: str) -> list[tuple[str, dict]]:
        home = ALLOWED + "/home"
        return [
            ("Network.requestWillBeSent", {"requestId": "R1", "request": {
                "url": "http://user:pw-secret@allowed.test/", "method": "GET",
                "headers": {"Cookie": "sid=cookie-value-123456", "Accept": "text/html"}}}),
            ("Network.requestWillBeSent", {"requestId": "R1", "request": {"url": home, "method": "GET", "headers": {}},
                                           "redirectResponse": {"status": 301}}),
            ("Network.responseReceived", {"requestId": "R1", "response": {
                "status": 200, "mimeType": "text/html", "headers": {"Set-Cookie": "sid=new-cookie-98765"}}}),
            ("Network.loadingFinished", {"requestId": "R1"}),
            ("Network.requestWillBeSent", {"requestId": "R2", "request": {"url": "http://evil.test/pixel"}}),
            ("Network.requestWillBeSent", {"requestId": "R3", "request": {"url": ALLOWED + "/static/app.js"}}),
            ("Network.responseReceived", {"requestId": "R3", "response": {"status": 200,
                                                                          "mimeType": "application/javascript"}}),
            ("Network.loadingFinished", {"requestId": "R3"}),
            ("Network.requestWillBeSent", {"requestId": "R4", "request": {"url": ALLOWED + "/static/app.js.map"}}),
            ("Network.responseReceived", {"requestId": "R4", "response": {"status": 200,
                                                                          "mimeType": "application/json"}}),
            ("Network.loadingFinished", {"requestId": "R4"}),
            ("Network.webSocketCreated", {"requestId": "W1", "url": "ws://allowed.test/live"}),
            ("Network.webSocketFrameSent", {"requestId": "W1", "response": {
                "opcode": 1, "payloadData": "hello token=frame-token-123456"}}),
            ("Network.webSocketFrameReceived", {"requestId": "W1", "response": {"opcode": 1, "payloadData": "pong"}}),
            ("Runtime.consoleAPICalled", {"type": "log", "args": [
                {"type": "string", "value": "ready Bearer console-bearer-123456"}]}),
            ("Runtime.exceptionThrown", {"exceptionDetails": {
                "text": "Uncaught", "exception": {"description": "TypeError: x is undefined"}}}),
            ("Page.frameNavigated", {"frame": {"id": "F1", "url": home}}),
            ("Page.frameNavigated", {"frame": {"id": "F2", "parentId": "F1", "url": "http://evil.test/ad"}}),
            ("Debugger.scriptParsed", {"scriptId": "J1", "url": ALLOWED + "/static/app.js", "hash": "chrome-hash",
                                       "sourceMapURL": "app.js.map"}),
            ("Debugger.scriptParsed", {"scriptId": "J2", "url": "http://evil.test/x.js"}),
            ("Debugger.scriptParsed", {"scriptId": "J3", "url": ""}),
        ] + self.extra


class WebCase(RecreateTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.t = t = state.create(self.state / "app-recreate")
        self.c, self.d, self.k = t.c, t.d, t.k
        self.chrome_marker = self.tmp / "chrome-ran"
        fake = self.tmp / "fake-chrome"
        fake.write_text(f"#!/bin/sh\ntouch {self.chrome_marker}\n")
        fake.chmod(0o755)
        self.env = {"PATH": NO_HORCH_PATH, "APP_RECREATE_CHROME": str(fake)}

    def web(self, *args: str):
        return self.run_recreate("web", *args, env=self.env)

    def ok_web(self, *args: str) -> dict:
        r = self.web(*args)
        self.assertEqual(r.returncode, 0, r.stderr)
        return json.loads(r.stdout)

    def capture_of(self, report: dict) -> dict:
        data = json.loads((self.c / report["capture"]).read_text())
        self.assertEqual(self.schema_errors(data, "web-capture"), [])
        self.assertTrue(data["redaction"]["redacted"])
        return data

    def secrets_file(self) -> str:
        path = self.tmp / "secrets.json"
        path.write_text(json.dumps([SECRET]))
        return str(path)

    def assert_no_chrome(self) -> None:
        self.assertFalse(self.chrome_marker.exists())

    def assert_scripts_stay_in_c(self, capture: dict, *outputs: str) -> None:
        for script in capture["scripts"]:
            self.assertFalse(script["body_redacted"])
            stored = (self.c / script["path"]).read_bytes()
            self.assertEqual(hashlib.sha256(stored).hexdigest(), script["sha256"])
            self.assertTrue(script["verified"])
        outside = [p for side in (self.d, self.k) for p in side.rglob("*") if p.is_file()]
        self.assertEqual(outside, [])
        for text in outputs:
            self.assertNotIn(SCRIPT_MARK, text)


class SourceMapTest(WebCase):
    def decode(self, doc: dict, generated: str | None = None):
        path = self.tmp / "m.map"
        path.write_text(json.dumps(doc))
        args = ["sourcemap", "--map", str(path)]
        if generated is not None:
            gen = self.tmp / "gen.js"
            gen.write_text(generated, encoding="utf-8")
            args += ["--generated", str(gen)]
        return self.web(*args)

    def test_columns_count_utf16_units(self):
        doc = {"version": 3, "sources": ["a.js", "b.js"], "names": [], "mappings": "AAAA,OCAA"}
        r = self.decode(doc, 's="' + EMOJI + '";t()')
        self.assertEqual(r.returncode, 0, r.stderr)
        out = json.loads(r.stdout)
        chars = {s["name"]: s["generated_chars"] for s in out["sources"]}
        self.assertEqual(chars, {"a.js": 6, "b.js": 3})
        self.assertEqual((out["segments"], out["lines"]), (2, 1))

    def test_source_root_resolves_without_traversal(self):
        doc = {"version": 3, "sourceRoot": "src/", "names": ["x"], "mappings": "AAAAA,CCAAA,CCAAA",
               "sources": ["../../etc/passwd", "webpack:///./lib/c.js", "d.js"]}
        r = self.decode(doc)
        self.assertEqual(r.returncode, 0, r.stderr)
        rows = [(s["name"], s["clamped"], s["segments"]) for s in json.loads(r.stdout)["sources"]]
        self.assertEqual(rows, [("etc/passwd", True, 1), ("lib/c.js", False, 1), ("src/d.js", False, 1)])

    def test_each_malformed_mapping_fails_with_its_code(self):
        cases = {
            "AA!A": "vlq_invalid",
            "AAAg": "vlq_truncated",
            "gggggggB": "vlq_overflow",
            "ggggggE": "vlq_overflow",
            "D": "negative_index",
            "ADAA": "negative_index",
            "AEAA": "index_out_of_range",
            "AA": "segment_fields",
            "AAAA,,AAAA": "segment_fields",
            "AAAAC": "index_out_of_range",
        }
        for mappings, code in cases.items():
            with self.subTest(mappings=mappings):
                r = self.decode({"version": 3, "sources": ["a.js", "b.js"], "names": [], "mappings": mappings})
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn(f"{code}:", r.stderr)
                self.assertEqual(r.stdout, "")

    def test_a_valid_map_at_the_bounds_decodes(self):
        doc = {"version": 3, "sources": ["a.js"], "names": [], "mappings": "+/////D;AAAA,ggggggD"}
        r = self.decode(doc)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["segments"], 3)

    def test_wrong_version_and_oversize_maps_are_refused(self):
        r = self.decode({"version": 2, "sources": [], "names": [], "mappings": ""})
        self.assertEqual(r.returncode, 2)
        self.assertIn("map_invalid:", r.stderr)
        big = self.tmp / "big.map"
        big.write_bytes(b" " * (16 * 1024 * 1024 + 1))
        r = self.web("sourcemap", "--map", str(big))
        self.assertEqual(r.returncode, 2)
        self.assertIn("oversize:", r.stderr)

    def test_an_index_map_and_a_deep_document_are_refused_as_invalid(self):
        r = self.decode({"version": 3, "sections": []})
        self.assertEqual(r.returncode, 2)
        self.assertIn("map_invalid:", r.stderr)
        path = self.tmp / "deep.map"
        path.write_text("[" * 200000 + "]" * 200000)
        r = self.web("sourcemap", "--map", str(path))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("map_invalid:", r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def test_root_relative_and_protocol_relative_sources_resolve_by_url(self):
        doc = {"version": 3, "sourceRoot": "https://example.test/assets/", "names": [], "mappings": "",
               "sources": ["/lib/item.ts", "//cdn.test/vendor/x.js", "rel/y.ts"]}
        r = self.decode(doc)
        self.assertEqual(r.returncode, 0, r.stderr)
        names = [s["name"] for s in json.loads(r.stdout)["sources"]]
        self.assertEqual(names, ["lib/item.ts", "vendor/x.js", "assets/rel/y.ts"])

    def test_decoder_limits_apply_before_large_allocations(self):
        empty_lines = ";" * 2_000_000
        tracemalloc.start()
        try:
            self.assertEqual(sourcemap.decode_mappings(empty_lines, 1, 0), [])
            _, peak = tracemalloc.get_traced_memory()
        finally:
            tracemalloc.stop()
        self.assertLess(peak, 4 << 20)
        tracemalloc.start()
        try:
            with self.assertRaises(sourcemap.SourceMapError) as caught:
                sourcemap.decode_mappings("A" * 1_000_000, 1, 0)
            _, peak = tracemalloc.get_traced_memory()
        finally:
            tracemalloc.stop()
        self.assertEqual(caught.exception.code, "segment_fields")
        self.assertLess(peak, 1 << 20)

    def test_source_names_are_bounded_in_aggregate(self):
        doc = {"version": 3, "sourceRoot": "r" * 100_000, "names": [], "mappings": "", "sources": ["x"] * 1000}
        with self.assertRaises(sourcemap.SourceMapError) as caught:
            sourcemap.parse(json.dumps(doc).encode())
        self.assertEqual(caught.exception.code, "oversize")


class BundleImportTest(WebCase):
    def bundle(self) -> Path:
        root = write_files(self.tmp / "bundle", {
            "dist/app.js": APP_JS, "dist/app.js.map": APP_MAP, "dist/vendor.js": VENDOR_JS,
            "dist/broken.js": BROKEN_JS, "README.txt": "not a script",
        })
        (root / "dist" / "outside.js").symlink_to(self.tmp / "fake-chrome")
        return root

    def test_bundle_import_recovers_modules_and_maps_without_chrome(self):
        r = self.web("bundle", "--task", str(self.c), "--bundle", str(self.bundle()))
        self.assertEqual(r.returncode, 0, r.stderr)
        report = json.loads(r.stdout)
        capture = self.capture_of(report)
        self.assertEqual(capture["source"], "bundle")
        scripts = {s["url"]: s for s in capture["scripts"]}
        self.assertEqual(sorted(scripts), ["dist/app.js", "dist/broken.js", "dist/vendor.js"])
        app = scripts["dist/app.js"]
        self.assertEqual(app["sha256"], hashlib.sha256(APP_JS.encode()).hexdigest())
        self.assertEqual(app["modules"]["modules"], [{"id": "./src/main.js", "imports": ["./src/util.js"]},
                                                     {"id": "./src/util.js", "imports": []}])
        self.assertEqual(app["source_map"]["status"], "decoded")
        rows = app["source_map"]["summary"]["sources"]
        lines = APP_JS.split("\n")
        self.assertEqual([(s["name"], s["generated_chars"], s["has_content"]) for s in rows],
                         [("src/main.js", len(lines[1]), True), ("src/util.js", len(lines[2]), False)])
        self.assertEqual(scripts["dist/vendor.js"]["source_map"]["status"], "none")
        self.assertEqual(scripts["dist/broken.js"]["source_map"]["error"], "vlq_overflow")
        unknowns = [(u["kind"], u["value"]) for u in capture["coverage_unknowns"]]
        self.assertEqual(unknowns, [("entry", "dist/app.js#./src/main.js"), ("entry", "dist/broken.js"),
                                    ("entry", "dist/vendor.js")])
        self.assertEqual(report["coverage_unknowns"], 3)
        self.assert_no_chrome()
        self.assert_scripts_stay_in_c(capture, r.stdout, r.stderr)

    def out(self) -> web_observe.Output:
        return web_observe.Output(self.t, [])

    def test_unreferenced_maps_are_not_read(self):
        files = {f"maps/m{i}.map": " " * (1 << 20) for i in range(20)}
        root = write_files(self.tmp / "maps-bundle", {**files, "a.js": "var a = 1;\n"})
        tracemalloc.start()
        try:
            capture = web_observe.import_bundle(self.out(), str(root))
            _, peak = tracemalloc.get_traced_memory()
        finally:
            tracemalloc.stop()
        self.assertEqual([s["url"] for s in capture["scripts"]], ["a.js"])
        self.assertLess(peak, 8 << 20)

    def test_map_reads_stop_at_the_aggregate_budget_and_report_it(self):
        root = write_files(self.tmp / "budget-bundle", {
            "a.js": "var a;\n//# sourceMappingURL=a.js.map\n", "a.js.map": APP_MAP,
            "b.js": "var b;\n//# sourceMappingURL=b.js.map\n", "b.js.map": APP_MAP,
        })
        with patch.object(web_observe, "MAP_BUDGET", len(APP_MAP) + 1):
            capture = web_observe.import_bundle(self.out(), str(root))
        states = {s["url"]: s["source_map"]["status"] for s in capture["scripts"]}
        self.assertEqual(states, {"a.js": "decoded", "b.js": "unavailable"})
        self.assertEqual(capture["omitted"], {"map_budget": 1})
        self.assertEqual(capture["dropped"], 1)

    def test_the_file_walk_stops_at_the_count_limit(self):
        root = write_files(self.tmp / "many", {f"f{i}.js": "" for i in range(10)})
        with patch.object(web_observe, "BUNDLE_FILES", 3):
            with self.assertRaises(web_observe.WebError) as caught:
                web_observe.import_bundle(self.out(), str(root))
        self.assertEqual(caught.exception.code, "input_too_large")

    def test_a_path_replaced_after_the_walk_is_not_followed(self):
        outside = write_files(self.tmp / "outside", {"x.js": "var leaked = 1;\n", "d/y.js": "var leaked2;\n"})
        root = write_files(self.tmp / "swap", {"x.js": "var x;\n", "d/y.js": "var y;\n"})
        bundle = web_observe.Bundle(root)
        try:
            self.assertEqual(bundle.files, ["d/y.js", "x.js"])
            (root / "x.js").unlink()
            (root / "x.js").symlink_to(outside / "x.js")
            (root / "d" / "y.js").unlink()
            (root / "d").rmdir()
            (root / "d").symlink_to(outside / "d")
            self.assertIsNone(bundle.read("x.js", 100))
            self.assertIsNone(bundle.read("d/y.js", 100))
        finally:
            bundle.close()

    def test_an_oversized_script_is_omitted_and_the_rest_import(self):
        root = write_files(self.tmp / "big-bundle", {"a.js": "var a;\n", "b.js": "var b = 2;\n"})
        with patch.object(web_observe, "SCRIPT_LIMIT", 8):
            capture = web_observe.import_bundle(self.out(), str(root))
        self.assertEqual([s["url"] for s in capture["scripts"]], ["a.js"])
        self.assertEqual(capture["omitted"], {"script_too_large": 1})

    def test_a_missing_bundle_folder_is_a_caller_mistake(self):
        r = self.web("bundle", "--task", str(self.c), "--bundle", str(self.tmp / "nope"))
        self.assertEqual(r.returncode, 2)
        self.assertIn("input_invalid", r.stderr)


class HarImportTest(WebCase):
    def har(self) -> Path:
        def entry(url, status=200, mime="text/html", text="", method="GET", headers=None, **extra):
            response = {"status": status, "headers": extra.pop("response_headers", []),
                        "content": {"mimeType": mime, "text": text}, "redirectURL": extra.pop("redirect", "")}
            request = {"method": method, "url": url, "headers": headers or []}
            if "post" in extra:
                request["postData"] = {"mimeType": "application/json", "text": extra.pop("post")}
            return {"request": request, "response": response, **extra}

        entries = [
            entry("http://user:pw-secret@allowed.test/", 302, redirect="/home",
                  response_headers=[{"name": "Set-Cookie", "value": "sid=har-cookie-123456"}]),
            entry(ALLOWED + "/home", text=HOME_HTML,
                  headers=[{"name": "Authorization", "value": "Bearer har-bearer-123456789"}]),
            entry(ALLOWED + "/static/app.js", mime="application/javascript",
                  text=VENDOR_JS + "//# sourceMappingURL=app.js.map\n"),
            entry(ALLOWED + "/static/app.js.map", mime="application/json", text=APP_MAP),
            entry(ALLOWED + "/api/login", mime="application/json", method="POST",
                  post='{"user":"a","password":"hunter2-password"}', text='{"note":"' + SECRET + '"}'),
            entry("http://evil.test/track", mime="image/gif"),
            entry("ws://allowed.test/socket", 101, mime="", _webSocketMessages=[
                {"type": "send", "opcode": 1, "data": "hi"}, {"type": "receive", "opcode": 1, "data": "pong"}]),
        ]
        path = self.tmp / "site.har"
        path.write_text(json.dumps({"log": {"version": "1.2", "entries": entries}}))
        return path

    def test_har_import_redacts_and_reports_unreached_routes_without_chrome(self):
        r = self.web("har", "--task", str(self.c), "--har", str(self.har()), "--allow-origin", ALLOWED,
                     "--secrets-file", self.secrets_file())
        self.assertEqual(r.returncode, 0, r.stderr)
        capture = self.capture_of(json.loads(r.stdout))
        text = (self.c / json.loads(r.stdout)["capture"]).read_text()
        for leaked in ("pw-secret", "har-cookie-123456", "har-bearer-123456789", "hunter2-password", SECRET):
            self.assertNotIn(leaked, text)
        http = {tx["url"]: tx for tx in capture["http"]}
        self.assertNotIn("http://evil.test/track", http)
        home = http[ALLOWED + "/home"]
        self.assertEqual(home["redirects"], [{"url": ALLOWED + "/", "status": 302, "method": "GET"}])
        self.assertEqual(home["request_headers"], [{"name": "Authorization", "value": "[REDACTED:header]"}])
        self.assertEqual(capture["excluded"], 1)
        self.assertEqual([f["direction"] for f in capture["websocket"]], ["sent", "received"])
        self.assertEqual(capture["routes"]["reached"], [ALLOWED + "/home"])
        self.assertEqual(capture["coverage_unknowns"],
                         [{"kind": "route", "value": ALLOWED + "/settings",
                           "reason": "discovered in the observed pages; no navigation reached it"}])
        self.assertEqual(capture["scripts"][0]["source_map"]["status"], "decoded")
        self.assertEqual(capture["redaction"]["kinds"], {"header": 1, "secret": 1, "token": 1})
        self.assert_no_chrome()
        self.assert_scripts_stay_in_c(capture, r.stdout, r.stderr)

    def test_concurrent_redirects_to_one_target_keep_every_transaction(self):
        def hop(url, method="GET"):
            return {"request": {"method": method, "url": url, "headers": []},
                    "response": {"status": 302, "headers": [], "content": {"mimeType": "", "text": ""},
                                 "redirectURL": "/target"}}

        def final():
            return {"request": {"method": "GET", "url": ALLOWED + "/target", "headers": []},
                    "response": {"status": 200, "headers": [], "content": {"mimeType": "text/plain", "text": "ok"}}}

        path = self.tmp / "race.har"
        path.write_text(json.dumps({"log": {"entries": [hop(ALLOWED + "/a"), hop(ALLOWED + "/b"), final(), final()]}}))
        r = self.web("har", "--task", str(self.c), "--har", str(path), "--allow-origin", ALLOWED)
        self.assertEqual(r.returncode, 0, r.stderr)
        rows = [(tx["url"], tx["status"], len(tx["redirects"])) for tx in self.capture_of(json.loads(r.stdout))["http"]]
        self.assertEqual(sorted(rows), [(ALLOWED + "/a", 302, 0), (ALLOWED + "/b", 302, 0),
                                        (ALLOWED + "/target", 200, 0), (ALLOWED + "/target", 200, 0)])

    def test_malformed_entry_fields_do_not_escape_typed_errors(self):
        entries = [{"request": {"method": "GET", "url": ALLOWED + "/a", "headers": []},
                    "response": {"status": 302, "headers": [], "content": {"mimeType": "text/plain", "text": ""},
                                 "redirectURL": 5}}]
        path = self.tmp / "odd.har"
        path.write_text(json.dumps({"log": {"entries": entries}}))
        r = self.web("har", "--task", str(self.c), "--har", str(path), "--allow-origin", ALLOWED)
        self.assertEqual(r.returncode, 0, r.stderr)
        [tx] = self.capture_of(json.loads(r.stdout))["http"]
        self.assertEqual((tx["url"], tx["status"]), (ALLOWED + "/a", 302))
        deep = self.tmp / "deep.har"
        deep.write_text('{"log": ' + "[" * 200000 + "]" * 200000 + "}")
        r = self.web("har", "--task", str(self.c), "--har", str(deep), "--allow-origin", ALLOWED)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("input_invalid", r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def test_a_file_without_entries_is_refused(self):
        bad = self.tmp / "bad.har"
        bad.write_text('{"log": {}}')
        r = self.web("har", "--task", str(self.c), "--har", str(bad), "--allow-origin", ALLOWED)
        self.assertEqual(r.returncode, 2)
        self.assertIn("input_invalid", r.stderr)


class LiveCaptureTest(WebCase):
    def capture(self, mock: WebMock, *extra: str):
        return self.web("capture", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                        "--allow-origin", ALLOWED, "--url", ALLOWED + "/", *extra)

    def test_live_capture_records_a_redacted_isolated_session(self):
        mock = WebMock(self)
        seed = self.tmp / "seed.json"
        seed.write_text(json.dumps({"local": {"theme": "dark"}}))
        r = self.capture(mock, "--storage-seed", str(seed), "--secrets-file", self.secrets_file())
        self.assertEqual(r.returncode, 0, r.stderr)
        capture = self.capture_of(json.loads(r.stdout))
        text = json.dumps(capture)
        for leaked in ("pw-secret", "cookie-value-123456", "new-cookie-98765", "tok-value-123456",
                       "frame-token-123456", "console-bearer-123456"):
            self.assertNotIn(leaked, text)
        recorded = [r["url"] for key in ("http", "navigations", "scripts", "websocket") for r in capture[key]]
        self.assertFalse([url for url in recorded if url and "evil.test" in url])
        methods = mock.server.methods()
        self.assertLess(methods.index("Page.addScriptToEvaluateOnNewDocument"), methods.index("Page.navigate"))
        self.assertEqual(mock.commands("Target.createBrowserContext")[0]["params"], {"disposeOnDetach": True})
        self.assertEqual(len(mock.commands("Target.disposeBrowserContext")), 1)
        self.assertNotIn("Browser.close", methods)
        home = capture["http"][0]
        self.assertEqual((home["url"], home["status"]), (ALLOWED + "/home", 200))
        self.assertEqual(home["redirects"], [{"url": ALLOWED + "/", "status": 301, "method": "GET"}])
        self.assertEqual(home["response_body"]["text"], HOME_HTML)
        self.assertEqual([c["source"] for c in capture["console"]], ["console", "exception"])
        self.assertEqual(len(capture["websocket"]), 2)
        self.assertEqual(capture["storage"]["seeded"]["local"], [{"name": "theme", "value": "dark"}])
        self.assertEqual(capture["storage"]["snapshots"][0]["cookie_names"], ["sid"])
        self.assertEqual([n["kind"] for n in capture["navigations"]], ["navigated", "load"])
        self.assertEqual(capture["excluded"], 2)
        [script] = capture["scripts"]
        self.assertEqual(script["url"], ALLOWED + "/static/app.js")
        self.assertEqual(script["cdp_hash"], "chrome-hash")
        self.assertEqual(script["source_map"]["status"], "decoded")
        self.assertEqual([(u["kind"], u["value"]) for u in capture["coverage_unknowns"]],
                         [("route", ALLOWED + "/settings")])
        self.assert_scripts_stay_in_c(capture, r.stdout, r.stderr)

    def live_capture(self, mock: WebMock) -> dict:
        r = self.capture(mock, "--secrets-file", self.secrets_file())
        self.assertEqual(r.returncode, 0, r.stderr)
        return self.capture_of(json.loads(r.stdout))

    def test_a_redirect_out_of_the_allowlist_ends_the_admitted_transaction(self):
        mock = WebMock(self)
        mock.extra = [
            ("Network.requestWillBeSent", {"requestId": "R5", "request": {"url": ALLOWED + "/api/go", "method": "GET"}}),
            ("Network.requestWillBeSent", {"requestId": "R5", "request": {"url": "http://evil.test/land"},
                                           "redirectResponse": {"status": 302, "headers": {"Location": "x"}}}),
            ("Network.responseReceived", {"requestId": "R5", "response": {
                "url": "http://evil.test/land", "status": 200, "mimeType": "text/plain"}}),
            ("Network.loadingFinished", {"requestId": "R5"}),
        ]
        mock.bodies["R5"] = "EVIL-BODY-CONTENT"
        capture = self.live_capture(mock)
        go = next(tx for tx in capture["http"] if tx["url"] == ALLOWED + "/api/go")
        self.assertEqual((go["status"], go["response_body"], go["mime"]), (302, None, None))
        self.assertNotIn("EVIL-BODY-CONTENT", json.dumps(capture))
        self.assertNotIn("R5", mock.body_requests())
        self.assertEqual(capture["excluded"], 3)

    def test_a_post_redirected_to_a_get_keeps_no_post_body(self):
        mock = WebMock(self)
        mock.extra = [
            ("Network.requestWillBeSent", {"requestId": "R6", "request": {
                "url": ALLOWED + "/form", "method": "POST", "postData": "name=ada"}}),
            ("Network.requestWillBeSent", {"requestId": "R6", "request": {"url": ALLOWED + "/done", "method": "GET"},
                                           "redirectResponse": {"status": 303}}),
            ("Network.responseReceived", {"requestId": "R6", "response": {"status": 200, "mimeType": "text/html"}}),
        ]
        capture = self.live_capture(mock)
        done = next(tx for tx in capture["http"] if tx["url"] == ALLOWED + "/done")
        self.assertEqual((done["method"], done["request_body"]), ("GET", None))
        self.assertEqual(done["redirects"], [{"url": ALLOWED + "/form", "status": 303, "method": "POST"}])

    def test_loading_and_body_failures_are_recorded_apart_from_success(self):
        mock = WebMock(self)
        mock.extra = [
            ("Network.requestWillBeSent", {"requestId": "R7", "request": {"url": ALLOWED + "/api/reset"}}),
            ("Network.responseReceived", {"requestId": "R7", "response": {"status": 200, "mimeType": "text/plain"}}),
            ("Network.loadingFailed", {"requestId": "R7", "errorText": "net::ERR_CONNECTION_RESET"}),
            ("Network.requestWillBeSent", {"requestId": "R8", "request": {"url": ALLOWED + "/api/gone"}}),
            ("Network.responseReceived", {"requestId": "R8", "response": {"status": 200, "mimeType": "text/plain"}}),
            ("Network.loadingFinished", {"requestId": "R8"}),
        ]
        mock.body_errors = {"R8"}
        capture = self.live_capture(mock)
        rows = {tx["url"]: tx for tx in capture["http"]}
        self.assertEqual(rows[ALLOWED + "/api/reset"]["failure"],
                         {"stage": "loading", "code": "net::ERR_CONNECTION_RESET"})
        self.assertEqual(rows[ALLOWED + "/api/gone"]["failure"]["stage"], "body")
        self.assertIsNone(rows[ALLOWED + "/home"]["failure"])
        self.assertNotIn("R7", mock.body_requests())

    def test_recorder_omissions_survive_the_transport_counter(self):
        mock = WebMock(self)
        out = web_observe.Output(self.t, [])
        allow = cdp.Allowlist([ALLOWED])
        plan = web_observe.LivePlan(out, mock.server.ws_url, allow, [ALLOWED],
                                    [{"action": "navigate", "url": ALLOWED + "/"}], None, 5.0)
        with patch.object(web_observe, "SCRIPT_LIMIT", 8):
            result = web_observe.observe_live(plan)
        self.assertEqual(result.capture["omitted"], {"anonymous_script": 1, "script_too_large": 1})
        self.assertEqual((result.capture["dropped"], result.capture["lost"]), (2, 0))

    def test_an_ipv6_origin_keeps_its_brackets(self):
        self.assertEqual(web_observe.origin_of("http://[::1]:8080"), "http://[::1]:8080")
        self.assertEqual(web_observe.origin_of("https://[2001:db8::1]"), "https://[2001:db8::1]")
        self.assertEqual(web_observe.origin_of("http://Allowed.test:80"), "http://allowed.test")

    def test_screenshot_height_is_capped_and_the_png_is_checked(self):
        mock = WebMock(self)
        r = self.capture(mock)
        self.assertEqual(r.returncode, 0, r.stderr)
        capture = self.capture_of(json.loads(r.stdout))
        clip = mock.commands("Page.captureScreenshot")[0]["params"]["clip"]
        self.assertEqual((clip["width"], clip["height"]), (1024, 16384))
        [shot] = capture["screenshots"]
        self.assertEqual((shot["width"], shot["height"], shot["error"]), (1024, 768, None))
        stored = (self.c / shot["path"]).read_bytes()
        self.assertEqual(stored, mock.shot)
        self.assertEqual(hashlib.sha256(stored).hexdigest(), shot["sha256"])

    def test_a_tall_or_invalid_png_is_not_stored(self):
        for data, code in ((png(1024, 20000), "screenshot_too_tall"), (b"\xff\xd8\xff\xe0 jpeg", "screenshot_invalid")):
            with self.subTest(code=code):
                mock = WebMock(self)
                mock.shot = data
                r = self.capture(mock)
                self.assertEqual(r.returncode, 0, r.stderr)
                [shot] = self.capture_of(json.loads(r.stdout))["screenshots"]
                self.assertEqual((shot["path"], shot["error"]), (None, code))
        self.assertEqual([p for p in self.c.rglob("*.png")], [])

    def test_a_url_outside_the_allowlist_is_refused_before_chrome(self):
        mock = WebMock(self)
        r = self.web("capture", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                     "--allow-origin", ALLOWED, "--url", "http://evil.test/")
        self.assertEqual(r.returncode, 2)
        self.assertIn("origin_refused", r.stderr)
        self.assertEqual(mock.server.upgrades, 0)


class ScenarioTest(WebCase):
    def run_scenario(self, mock: WebMock, doc: dict):
        path = self.tmp / "scenario.json"
        path.write_text(json.dumps(doc))
        return self.web("scenario", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                        "--allow-origin", ALLOWED, "--scenario", str(path))

    def result(self, r) -> tuple[dict, dict]:
        report = json.loads(r.stdout)
        record = json.loads((self.c / report["scenario"]).read_text())
        self.assertEqual(self.schema_errors(record, "scenario"), [])
        return record, self.capture_of(report)

    def test_a_failed_action_cancels_later_steps_and_keeps_earlier_evidence(self):
        mock = WebMock(self)
        r = self.run_scenario(mock, {"name": "save-profile", "steps": [
            {"action": "navigate", "url": ALLOWED + "/"},
            {"action": "input", "selector": "#name", "value": "Ada"},
            {"action": "click", "selector": "#missing", "screenshot": True},
            {"action": "click", "selector": "#save"},
            {"action": "assert", "selector": "#greeting", "text": "Hello"},
        ]})
        self.assertEqual(r.returncode, 1, r.stderr)
        record, capture = self.result(r)
        self.assertEqual([s["status"] for s in record["steps"]], ["passed", "passed", "failed", "cancelled", "cancelled"])
        self.assertEqual(record["steps"][2]["error"]["code"], "element_missing")
        for step in record["steps"][:2]:
            self.assertEqual(step["evidence"]["url"], ALLOWED + "/home")
            self.assertIsNotNone(step["evidence"]["dom"])
            self.assertIsNotNone(step["evidence"]["storage"])
        self.assertTrue(record["steps"][0]["evidence"]["http"])
        self.assertIsNotNone(record["steps"][2]["evidence"]["screenshot"])
        self.assertIsNone(record["steps"][3]["evidence"])
        expressions = [c["params"]["expression"] for c in mock.commands("Runtime.evaluate")]
        self.assertFalse(any("#save" in e or "#greeting" in e for e in expressions))
        self.assertEqual(record["teardown"], {"disposed": True})
        self.assertEqual(len(mock.commands("Target.disposeBrowserContext")), 1)
        self.assertEqual(record["status"], "failed")
        self.assertTrue(capture["navigations"])
        self.assertEqual([(u["kind"], u["value"]) for u in record["coverage_unknowns"]],
                         [("route", ALLOWED + "/settings")])

    def test_a_failed_assert_does_not_cancel_later_steps(self):
        mock = WebMock(self)
        r = self.run_scenario(mock, {"name": "check", "steps": [
            {"action": "navigate", "url": ALLOWED + "/"},
            {"action": "assert", "selector": "#absent"},
            {"action": "click", "selector": "#ok"},
            {"action": "assert", "storage": {"area": "local", "key": "theme", "equals": "light"}},
        ]})
        self.assertEqual(r.returncode, 1, r.stderr)
        record, _ = self.result(r)
        self.assertEqual([s["status"] for s in record["steps"]], ["passed", "failed", "passed", "failed"])
        self.assertEqual(record["steps"][1]["error"]["code"], "assert_failed")

    def test_a_scenario_that_passes_exits_0(self):
        mock = WebMock(self)
        r = self.run_scenario(mock, {"name": "ok", "storage_seed": {"session": {"k": "v"}}, "steps": [
            {"action": "navigate", "url": ALLOWED + "/"},
            {"action": "wait", "selector": "#greeting", "timeout_ms": 1000},
            {"action": "wait", "ms": 1},
            {"action": "assert", "request": "/static/app.js", "status": 200},
        ]})
        self.assertEqual(r.returncode, 0, r.stderr)
        record, capture = self.result(r)
        self.assertEqual(record["status"], "passed")
        self.assertEqual(capture["storage"]["seeded"]["session"], [{"name": "k", "value": "v"}])

    def test_invalid_scenarios_are_refused_before_chrome(self):
        cases = {
            "unknown field": ({"action": "click", "selector": "#a", "force": True}, "steps[0].force"),
            "missing field": ({"action": "input", "selector": "#a"}, "steps[0].value"),
            "two waits": ({"action": "wait", "selector": "#a", "ms": 5}, "exactly 1 of"),
            "bad bound": ({"action": "wait", "ms": 99999}, "steps[0].ms"),
            "bad action": ({"action": "hover"}, "steps[0].action"),
            "bool as int": ({"action": "wait", "ms": True}, "steps[0].ms"),
            "list as action": ({"action": ["click"], "selector": "#a"}, "steps[0].action"),
            "status on storage": ({"action": "assert", "storage": {"area": "local", "key": "k"}, "status": 200},
                                  "steps[0].status"),
            "status on selector": ({"action": "assert", "selector": "#a", "status": 200}, "steps[0].status"),
            "text on request": ({"action": "assert", "request": "/api", "text": "x"}, "steps[0].text"),
            "timeout on fixed wait": ({"action": "wait", "ms": 5, "timeout_ms": 100}, "steps[0].timeout_ms"),
            "empty selector": ({"action": "click", "selector": ""}, "steps[0].selector"),
        }
        for label, (step, message) in cases.items():
            with self.subTest(label):
                mock = WebMock(self)
                r = self.run_scenario(mock, {"name": "bad", "steps": [step]})
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("scenario_invalid", r.stderr)
                self.assertIn(message, r.stderr)
                self.assertEqual(mock.server.upgrades, 0)
        mock = WebMock(self)
        r = self.run_scenario(mock, {"name": "evil", "steps": [{"action": "navigate", "url": "http://evil.test/"}]})
        self.assertEqual(r.returncode, 2)
        self.assertIn("origin_refused", r.stderr)
        self.assertEqual(mock.server.upgrades, 0)

    def test_a_deeply_nested_scenario_is_a_caller_mistake(self):
        mock = WebMock(self)
        path = self.tmp / "scenario.json"
        path.write_text("[" * 200000 + "]" * 200000)
        r = self.web("scenario", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                     "--allow-origin", ALLOWED, "--scenario", str(path))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("scenario_invalid", r.stderr)
        self.assertNotIn("Traceback", r.stderr)

    def test_an_empty_input_value_and_an_empty_storage_value_are_valid(self):
        mock = WebMock(self)
        mock.storage_items = {"draft": ""}
        r = self.run_scenario(mock, {"name": "clear", "steps": [
            {"action": "navigate", "url": ALLOWED + "/"},
            {"action": "input", "selector": "#greeting", "value": ""},
            {"action": "assert", "storage": {"area": "local", "key": "draft", "equals": ""}},
        ]})
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(mock.inputs, [("#greeting", "")])

    def test_a_bad_timeout_is_a_caller_mistake_before_chrome(self):
        for value in ("-1", "0", "nan", "inf", "1e9"):
            with self.subTest(value=value):
                mock = WebMock(self)
                r = self.web("capture", "--task", str(self.c), "--endpoint", mock.server.ws_url,
                             "--allow-origin", ALLOWED, "--url", ALLOWED + "/", "--timeout", value)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("--timeout", r.stderr)
                self.assertNotIn("Traceback", r.stderr)
                self.assertEqual(mock.server.upgrades, 0)
