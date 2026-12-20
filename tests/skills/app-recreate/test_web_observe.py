from __future__ import annotations

import base64
import hashlib
import json
import os
import re
import shutil
import threading
import time
import tracemalloc
import urllib.parse
import zlib
from pathlib import Path
from unittest.mock import patch

from base import RecreateTestCase, write_files
from intakelib import index
from intakelib.recreate import acquire_app, app_scan, authority, cdp, sourcemap, state, web_observe
from intakelib.task import TaskError
from test_cdp_client import ALLOWED, MockCdp, wait_for

EMOJI = "\U0001F600"
NO_HORCH_PATH = "/usr/bin:/bin"
SECRET = "s3cr3t-declared-value"
SCRIPT_MARK = "UNREDACTED_SCRIPT_MARK_sk-live-0123456789abcdefghij"
WALRUS_TEXT = "The checkout page calls walrusStep7 when the basket changes."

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
        self.click_events: dict[str, list] = {}
        self.shot_events: list[tuple[str, dict]] = []
        self.failing: set[str] = set()
        self.document_url: str | None = None
        self.page = PAGE
        self.map_request = True
        self.bodies = {"R1": HOME_HTML, "R3": VENDOR_JS + "//# sourceMappingURL=app.js.map\n", "R4": APP_MAP}
        self.script = VENDOR_JS + "//# sourceMappingURL=app.js.map\n"
        self.events_on: dict[str, list[tuple[str, dict]]] = {}
        self.error_text: dict[str, str] = {}
        self.times: list[tuple[str, float]] = []
        self.local = {"theme": "dark", "auth_token": "tok-value-123456"}
        self.seed: tuple[dict, list] | None = None
        self.popups_blocked = True

    def commands(self, method: str) -> list[dict]:
        return self.server.find(method)

    def handle(self, peer, msg: dict) -> None:
        method = msg["method"]
        self.times.append((method, time.monotonic()))
        for event, params in self.events_on.pop(method, []):
            peer.event(event, params, msg.get("sessionId"))
        handler = getattr(self, "on_" + method.replace(".", "_"), None)
        if method in self.failing and msg.get("params", {}).get("expression") != cdp.POPUP_PROBE:
            text = self.error_text.get(method, f"{method} failed")
            peer.text({"id": msg["id"], "error": {"code": -32000, "message": text}})
        elif handler is None:
            peer.reply(msg, self.target(msg) or {})
        else:
            handler(peer, msg)

    def target(self, msg: dict) -> dict | None:
        params = msg.get("params", {})
        replies = {
            "Target.createBrowserContext": {"browserContextId": "CTX1"},
            "Target.createTarget": {"targetId": "T1"},
            "Target.attachToTarget": {"sessionId": "S1"},
            "DOM.getDocument": {"root": {**self.page, **({"documentURL": self.document_url} if self.document_url else {})}},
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
        expression = msg["params"]["expression"]
        if ".click()" in expression:
            selector = json.loads(expression[expression.rindex(")(") + 2:-1])
            for method, params in self.click_events.get(selector, []):
                peer.event(method, params, msg.get("sessionId"))
        peer.reply(msg, {"result": {"type": "object", "value": self.evaluate(expression)}})

    def on_Page_captureScreenshot(self, peer, msg: dict) -> None:
        for method, params in self.shot_events:
            peer.event(method, params, msg.get("sessionId"))
        self.shot_events = []
        peer.reply(msg, self.target(msg))

    def evaluate(self, expression: str):
        if expression == cdp.POPUP_PROBE:
            return self.popups_blocked
        if expression == "location.href":
            return self.location
        if "Object.entries(localStorage)" in expression:
            return {"local": [list(item) for item in self.local.items()], "session": []}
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

    def on_Page_addScriptToEvaluateOnNewDocument(self, peer, msg: dict) -> None:
        source = msg["params"]["source"]
        self.seed = tuple(json.loads("[" + source[source.rindex("})(") + 3:-1] + "]"))
        peer.reply(msg, {"identifier": "1"})

    def origin(self) -> str:
        parts = urllib.parse.urlsplit(self.location)
        return f"{parts.scheme}://{parts.netloc}"

    def apply_seed(self) -> None:
        if self.seed and self.origin() in self.seed[1]:
            for key, value in self.seed[0].get("local", {}).items():
                self.local.setdefault(key, value)

    def on_Page_navigate(self, peer, msg: dict) -> None:
        self.apply_seed()
        s = msg.get("sessionId")
        for method, params in self.navigation_events(msg["params"]["url"]):
            peer.event(method, params, s)
        peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
        peer.event("Page.loadEventFired", {"timestamp": 1.0}, s)
        peer.event("Page.lifecycleEvent", {"frameId": "F1", "loaderId": "L1", "name": "load"}, s)

    def map_events(self) -> list[tuple[str, dict]]:
        return [
            ("Network.requestWillBeSent", {"requestId": "R4", "request": {"url": ALLOWED + "/static/app.js.map"}}),
            ("Network.responseReceived", {"requestId": "R4", "response": {"status": 200,
                                                                          "mimeType": "application/json"}}),
            ("Network.loadingFinished", {"requestId": "R4"}),
        ]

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
        ] + (self.map_events() if self.map_request else []) + [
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
        self.new_task()
        self.chrome_marker = self.tmp / "chrome-ran"
        fake = self.tmp / "google-chrome"
        fake.write_text(f"#!/bin/sh\ntouch {self.chrome_marker}\n")
        fake.chmod(0o755)
        self.env = {"PATH": NO_HORCH_PATH, "APP_RECREATE_CHROME": str(fake)}

    def new_task(self) -> None:
        self.t = t = state.create(self.state / "app-recreate")
        self.c, self.d, self.k = t.c, t.d, t.k
        manifest = t.c / "task.json"
        self.manifest = json.loads(manifest.read_text())
        authority.record(t, manifest, {**self.manifest, "web": {"origin": ALLOWED, "allowed_origins": [ALLOWED]}})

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
        (root / "dist" / "outside.js").symlink_to(self.tmp / "google-chrome")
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
        reads = self.count_reads()
        with patch.object(web_observe, "MAP_BUDGET", len(APP_MAP) + 1):
            capture = web_observe.import_bundle(self.out(), str(root))
        states = {s["url"]: s["source_map"]["status"] for s in capture["scripts"]}
        self.assertEqual(states, {"a.js": "decoded", "b.js": "unavailable"})
        self.assertEqual(capture["omitted"], {"map_budget": 1})
        self.assertEqual(capture["dropped"], 1)
        self.assertEqual([read for read in reads if read[0].endswith(".map")], [("a.js.map", len(APP_MAP)), ("b.js.map", 2)])

    def count_reads(self) -> list[tuple[str, int]]:
        reads: list[tuple[str, int]] = []
        original = web_observe.Bundle.read

        def read(bundle, rel, limit):
            data = original(bundle, rel, limit)
            reads.append((rel, len(data or b"")))
            return data

        patcher = patch.object(web_observe.Bundle, "read", read)
        patcher.start()
        self.addCleanup(patcher.stop)
        return reads

    def test_the_map_budget_is_checked_before_each_read(self):
        files = {"a.js": "var a;\n"}
        for name in ("m1", "m2", "m3"):
            files[f"{name}.js"] = f"var {name};\n//# sourceMappingURL={name}.js.map\n"
            files[f"{name}.js.map"] = "abcd"
        root = write_files(self.tmp / "tiny-maps", files)
        reads = self.count_reads()
        with patch.object(web_observe, "MAP_BUDGET", 4):
            capture = web_observe.import_bundle(self.out(), str(root))
        map_reads = [(rel, size) for rel, size in reads if rel.endswith(".map")]
        self.assertEqual(map_reads, [("m1.js.map", 4)])
        self.assertEqual(capture["omitted"], {"map_budget": 2})

    def test_the_file_walk_stops_at_the_count_limit(self):
        root = write_files(self.tmp / "many", {f"f{i}.js": "" for i in range(10)})
        checked: list[str] = []
        original = web_observe._regular

        def regular(name, dir_fd):
            checked.append(name)
            return original(name, dir_fd)

        with patch.object(web_observe, "BUNDLE_FILES", 3), patch.object(web_observe, "_regular", regular):
            with self.assertRaises(web_observe.WebError) as caught:
                web_observe.import_bundle(self.out(), str(root))
        self.assertEqual(caught.exception.code, "input_too_large")
        self.assertEqual(len(checked), 4)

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

    def prints(self) -> dict:
        return json.loads(authority.check(self.t, self.c / "fingerprints.json"))

    def test_a_stored_capture_adds_its_scripts_and_map_paths_to_the_fingerprints(self):
        authority.record(self.t, self.c / "fingerprints.json",
                         {"shingle_k": 8, "sample_mod": 4, "identifiers": ["repoOnlyIdentifier"], "shingles": ["s0"]})
        root = write_files(self.tmp / "prints", {"dist/app.js": APP_JS + "var zebraQuokkaHandler = 1;\n",
                                                 "dist/app.js.map": APP_MAP})
        web_observe.import_bundle(self.out(), str(root))
        prints = self.prints()
        self.assertIn("repoOnlyIdentifier", prints["identifiers"])
        self.assertIn("zebraQuokkaHandler", prints["identifiers"])
        self.assertIn("s0", prints["shingles"])
        self.assertGreater(len(prints["shingles"]), 1)
        self.assertEqual(prints["paths"], ["dist/app.js", "src/main.js", "src/util.js"])

    def test_a_task_without_fingerprints_gets_a_recorded_file(self):
        root = write_files(self.tmp / "fresh", {"a.js": "var zebraQuokkaHandler = 1;\n"})
        web_observe.import_bundle(self.out(), str(root))
        self.assertIn("zebraQuokkaHandler", self.prints()["identifiers"])

    def record_prints(self, **coverage) -> None:
        doc = acquire_app.Fingerprints().as_json()
        doc["coverage"].update(coverage)
        authority.record(self.t, self.c / "fingerprints.json", doc)

    def test_parallel_captures_keep_every_fingerprint(self):
        self.record_prints()
        roots = [write_files(self.tmp / f"par{i}", {"a.js": f"var {name} = 1;\n"})
                 for i, name in enumerate(("zebraQuokkaHandler", "walrusPelicanFactory"))]
        barrier = threading.Barrier(2, timeout=1.0)
        original = web_observe._trusted_prints
        errors: list[BaseException] = []

        def slow(t, path):
            doc = original(t, path)
            try:
                barrier.wait()
            except threading.BrokenBarrierError:
                pass
            return doc

        def run(root):
            try:
                web_observe.import_bundle(self.out(), str(root))
            except BaseException as e:
                errors.append(e)

        with patch.object(web_observe, "_trusted_prints", slow):
            threads = [threading.Thread(target=run, args=(root,)) for root in roots]
            for thread in threads:
                thread.start()
            for thread in threads:
                thread.join(10)
        self.assertEqual(errors, [])
        identifiers = self.prints()["identifiers"]
        self.assertIn("zebraQuokkaHandler", identifiers)
        self.assertIn("walrusPelicanFactory", identifiers)

    def test_a_capture_with_a_skipped_script_leaves_the_coverage_incomplete(self):
        self.record_prints()
        root = write_files(self.tmp / "skip", {"a.js": "var a;\n", "b.js": "var bigger = 2;\n"})
        with patch.object(web_observe, "SCRIPT_LIMIT", 8):
            web_observe.import_bundle(self.out(), str(root))
        prints = self.prints()
        self.assertFalse(prints["coverage"]["complete"])
        self.assertEqual(prints["coverage"]["omitted"], [{"path": "b.js", "reason": "script_too_large"}])
        self.assertIsNotNone(app_scan.coverage_problem(prints))

    def test_a_complete_capture_keeps_complete_coverage(self):
        self.record_prints()
        web_observe.import_bundle(self.out(), str(write_files(self.tmp / "ok", {"a.js": "var a;\n"})))
        prints = self.prints()
        self.assertTrue(prints["coverage"]["complete"])
        self.assertIsNone(app_scan.coverage_problem(prints))

    def test_truncated_fingerprints_and_a_broken_map_leave_the_coverage_incomplete(self):
        cases = {"truncated": ({"a.js": "var zebraOne = 1; var zebraTwo = 2;\n"}, "MAX_IDENTIFIERS", 1),
                 "broken map": ({"broken.js": BROKEN_JS}, None, None)}
        for label, (files, limit, value) in cases.items():
            with self.subTest(label):
                self.record_prints()
                root = write_files(self.tmp / label.replace(" ", "-"), files)
                if limit:
                    with patch.object(acquire_app, limit, value):
                        web_observe.import_bundle(self.out(), str(root))
                else:
                    web_observe.import_bundle(self.out(), str(root))
                self.assertFalse(self.prints()["coverage"]["complete"])

    def test_map_source_content_and_bundle_paths_are_fingerprinted(self):
        self.record_prints()
        source_map = json.dumps({"version": 3, "sources": ["src/main.js"], "names": [], "mappings": "AAAA",
                                 "sourcesContent": ["var walrusOnlyInSourceContent = 1;\n"]})
        root = write_files(self.tmp / "content", {"dist/app.js": "var a;\n//# sourceMappingURL=app.js.map\n",
                                                  "dist/app.js.map": source_map})
        web_observe.import_bundle(self.out(), str(root))
        prints = self.prints()
        self.assertIn("walrusOnlyInSourceContent", prints["identifiers"])
        self.assertIn("dist/app.js", prints["paths"])
        self.assertIn("src/main.js", prints["paths"])
        self.assertTrue(prints["coverage"]["complete"])

    def test_a_lone_surrogate_in_map_content_keeps_the_import(self):
        self.record_prints()
        source_map = ('{"version": 3, "sources": ["src/main.js"], "names": [], "mappings": "AAAA", '
                      '"sourcesContent": ["var walrusSurrogateHolder = \\"\\ud800\\";\\n"]}')
        root = write_files(self.tmp / "surrogate", {"dist/app.js": "var a;\n//# sourceMappingURL=app.js.map\n",
                                                    "dist/app.js.map": source_map})
        r = self.web("bundle", "--task", str(self.c), "--bundle", str(root))
        self.assertEqual(r.returncode, 0, r.stderr)
        capture = self.capture_of(json.loads(r.stdout))
        self.assertEqual(capture["scripts"][0]["source_map"]["status"], "decoded")
        self.assertIn("walrusSurrogateHolder", self.prints()["identifiers"])

    def test_a_lone_surrogate_in_the_source_root_keeps_the_import(self):
        self.record_prints()
        source_map = ('{"version": 3, "sourceRoot": "lib\\udc80/", "sources": ["main.js"], "names": [], '
                      '"mappings": "AAAA", "sourcesContent": ["var walrusRootHolder = 1;\\n"]}')
        root = write_files(self.tmp / "surrogate-root", {
            "dist/app.js": "var a;\n//# sourceMappingURL=app.js.map\n", "dist/app.js.map": source_map})
        r = self.web("bundle", "--task", str(self.c), "--bundle", str(root))
        self.assertEqual(r.returncode, 0, r.stderr)
        capture = self.capture_of(json.loads(r.stdout))
        [row] = capture["scripts"][0]["source_map"]["summary"]["sources"]
        name = "lib\udc80/".encode("utf-8", "surrogatepass").decode("utf-8", "replace") + "main.js"
        self.assertEqual(row["name"], name)
        self.assertIn(name, self.prints()["paths"])

    def test_map_originals_are_stored_on_c_so_every_fingerprint_has_a_readable_reference(self):
        self.record_prints()
        original = "".join(f"export function walrusOriginal{i}(alpha, beta) {{ return alpha * {i} + beta; }}\n"
                           for i in range(40))
        source_map = json.dumps({"version": 3, "sources": ["src/main.ts"], "names": [], "mappings": "AAAA",
                                 "sourcesContent": [original]})
        root = write_files(self.tmp / "originals", {"dist/app.js": "var a;\n//# sourceMappingURL=app.js.map\n",
                                                    "dist/app.js.map": source_map})
        capture = web_observe.import_bundle(self.out(), str(root))
        [script] = capture["scripts"]
        [stored] = script["originals"]
        self.assertEqual(stored["name"], "src/main.ts")
        self.assertTrue(stored["path"].startswith(f"runs/{capture['capture_id']}/scripts/"))
        body = (self.c / stored["path"]).read_bytes()
        self.assertEqual((hashlib.sha256(body).hexdigest(), len(body)), (stored["sha256"], stored["bytes"]))
        references = set()
        for path in [script["path"], stored["path"]]:
            references |= index.shingles((self.c / path).read_text(encoding="utf-8"))
        wanted = set(self.prints()["shingles"])
        self.assertGreater(len(wanted), 0)
        self.assertEqual(wanted - references, set())

    def test_a_text_over_the_gate2_read_limit_is_an_omission_and_gate2_reads_every_reference(self):
        from intakelib.recreate import copied_text, gate2

        self.record_prints()
        big = "".join(f"export function walrusLarge{i}(alpha) {{ return alpha + {i}; }}\n" for i in range(40))
        source_map = json.dumps({"version": 3, "sources": ["src/big.ts", "src/small.ts"], "names": [],
                                 "mappings": "AAAA", "sourcesContent": [big, "var otterSmallOriginal = 1;\n"]})
        root = write_files(self.tmp / "reference-limit", {
            "dist/app.js": "var a;\n//# sourceMappingURL=app.js.map\n", "dist/app.js.map": source_map,
            "dist/huge.js": big})
        with patch.object(gate2, "REFERENCE_LIMIT", len(big) - 1):
            capture = web_observe.import_bundle(self.out(), str(root))
            references = gate2.References(self.t, copied_text.Limits())
            references.index()
        scripts = {s["url"]: s for s in capture["scripts"]}
        self.assertEqual(sorted(scripts), ["dist/app.js", "dist/huge.js"])
        self.assertEqual([o["name"] for o in scripts["dist/app.js"]["originals"]], ["src/small.ts"])
        prints = self.prints()
        self.assertFalse(prints["coverage"]["complete"])
        self.assertEqual(prints["coverage"]["omitted"],
                         [{"path": "dist/app.js#src/big.ts", "reason": "over_reference_limit"},
                          {"path": "dist/huge.js", "reason": "over_reference_limit"}])
        self.assertIsNotNone(app_scan.coverage_problem(prints))
        self.assertIn("otterSmallOriginal", prints["identifiers"])
        self.assertNotIn("walrusLarge0", prints["identifiers"])
        self.assertEqual((references.kinds[gate2.GAP], references.unmatched), (1, 0))

    def test_an_invalid_map_url_leaves_the_coverage_incomplete(self):
        self.record_prints()
        root = write_files(self.tmp / "badurl", {"a.js": "var a;\n//# sourceMappingURL=http://[bad/a.js.map\n"})
        capture = web_observe.import_bundle(self.out(), str(root))
        self.assertEqual(capture["scripts"][0]["source_map"]["error"], "url_invalid")
        prints = self.prints()
        self.assertFalse(prints["coverage"]["complete"])
        self.assertIsNotNone(app_scan.coverage_problem(prints))

    def test_a_merged_fingerprint_record_over_the_read_limit_keeps_the_last_trusted_record(self):
        self.record_prints()
        before = self.prints()
        names = "".join(f"var walrusName{i} = {i};\n" for i in range(200))
        root = write_files(self.tmp / "large", {"a.js": names})
        limit = len(json.dumps(before, indent=2)) + 200
        with patch.object(authority, "MAX_BYTES", limit):
            with self.assertRaises(web_observe.WebError) as caught:
                web_observe.import_bundle(self.out(), str(root))
        self.assertEqual(caught.exception.code, "fingerprints_too_large")
        self.assertEqual(self.prints(), before)
        self.assertEqual(list((self.c / "runs").glob("*/capture.json")), [])

    def test_a_refused_fingerprint_record_publishes_no_capture(self):
        authority.record(self.t, self.c / "fingerprints.json", {"identifiers": [], "shingles": []})
        (self.c / "fingerprints.json").write_text('{"identifiers": [], "shingles": [], "x": 1}')
        root = write_files(self.tmp / "order", {"a.js": "var a;\n"})
        with self.assertRaises(web_observe.WebError):
            web_observe.import_bundle(self.out(), str(root))
        self.assertEqual(list((self.c / "runs").glob("*/capture.json")), [])

    def test_a_stored_capture_is_recorded_in_the_authority_root(self):
        capture = web_observe.import_bundle(self.out(), str(write_files(self.tmp / "rec", {"a.js": "var a;\n"})))
        path = self.c / "runs" / capture["capture_id"] / "capture.json"
        self.assertEqual(authority.trusted(self.t, path).doc, capture)
        path.write_text(path.read_text().replace('"bundle"', '"live"'))
        with self.assertRaises(authority.AuthorityRefused):
            authority.trusted(self.t, path)

    def test_a_changed_fingerprint_file_is_refused(self):
        authority.record(self.t, self.c / "fingerprints.json", {"identifiers": [], "shingles": []})
        (self.c / "fingerprints.json").write_text('{"identifiers": [], "shingles": [], "x": 1}')
        root = write_files(self.tmp / "tamper", {"a.js": "var a;\n"})
        with self.assertRaises(web_observe.WebError) as caught:
            web_observe.import_bundle(self.out(), str(root))
        self.assertEqual(caught.exception.code, "fingerprints_refused")

    def interrupt_prints(self, doc: dict, stop: int) -> None:
        real, calls = os.replace, []

        def replace(*args, **kwargs) -> None:
            calls.append(args)
            if len(calls) == stop:
                raise OSError("simulated I/O error")
            real(*args, **kwargs)

        with patch.object(authority.os, "replace", replace):
            with self.assertRaises(OSError):
                authority.record(self.t, self.c / "fingerprints.json", doc)

    def test_a_web_import_after_an_interrupted_fingerprint_record_recovers_it(self):
        for stop, label in ((2, "before the file replacement"), (3, "after the file replacement")):
            with self.subTest(label):
                self.record_prints()
                pending = {**acquire_app.Fingerprints().as_json(), "identifiers": ["pendingOtterName"]}
                self.interrupt_prints(pending, stop)
                with self.assertRaises(authority.AuthorityRefused):
                    authority.check(self.t, self.c / "fingerprints.json")
                root = write_files(self.tmp / f"retry{stop}", {"a.js": f"var retriedHeron{stop} = 1;\n"})
                r = self.web("bundle", "--task", str(self.c), "--bundle", str(root))
                self.assertEqual(r.returncode, 0, r.stderr)
                prints = self.prints()
                self.assertIn(f"retriedHeron{stop}", prints["identifiers"])
                self.assertEqual("pendingOtterName" in prints["identifiers"], stop == 3)
                self.assertTrue(prints["coverage"]["complete"])

    def revision(self, name: str, word: str) -> Path:
        lines = "".join(f"export function {word}Step{i}(alpha, beta) {{ return alpha * {i} - beta; }}\n"
                        for i in range(30))
        return write_files(self.tmp / name, {"app.js": lines})

    def stopped_at(self, stop: int, run) -> int:
        real, calls = os.replace, []

        def replace(*args, **kwargs) -> None:
            calls.append(args)
            if len(calls) == stop:
                raise OSError("simulated I/O error")
            real(*args, **kwargs)

        with patch.object(authority.os, "replace", replace):
            try:
                run()
            except (OSError, TaskError):
                pass
        return len(calls)

    def import_stopped_at(self, stop: int) -> int:
        root = self.revision(f"first{stop}", "walrus")
        return self.stopped_at(stop, lambda: web_observe.import_bundle(self.out(), str(root)))

    def walrus_har(self) -> Path:
        text = (self.revision("har-script", "walrus") / "app.js").read_text()
        entry = {"request": {"method": "GET", "url": ALLOWED + "/static/app.js", "headers": []},
                 "response": {"status": 200, "headers": [], "redirectURL": "",
                              "content": {"mimeType": "application/javascript", "text": text}}}
        path = self.tmp / "walrus.har"
        path.write_text(json.dumps({"log": {"entries": [entry]}}))
        return path

    def files_with(self, word: str) -> list[Path]:
        return [p for p in (self.c / "runs").rglob("*") if p.is_file() and word in p.read_text(errors="replace")]

    def gate2_references(self):
        from intakelib.recreate import copied_text, gate2

        references = gate2.References(self.t, copied_text.Limits())
        references.index()
        return references.unmatched, references.kinds[gate2.GAP]

    def test_a_retry_after_a_stop_at_each_write_of_an_import_leaves_gate2_no_unmatched_fingerprint(self):
        self.record_prints()
        writes = self.import_stopped_at(0)
        self.assertEqual(writes, 7)
        for stop in range(1, writes + 1):
            with self.subTest(stop=stop):
                self.new_task()
                self.record_prints()
                self.import_stopped_at(stop)
                root = self.revision(f"retry{stop}", "heron")
                r = self.web("bundle", "--task", str(self.c), "--bundle", str(root))
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertTrue(self.prints()["coverage"]["complete"])
                self.assertIn("heronStep0", self.prints()["identifiers"])
                self.assertEqual(self.gate2_references(), (0, 0))

    def test_a_capture_with_changed_bytes_keeps_its_record_after_a_later_import(self):
        self.record_prints()
        first = web_observe.import_bundle(self.out(), str(self.revision("changed", "walrus")))
        path = self.c / "runs" / first["capture_id"] / "capture.json"
        path.write_text(path.read_text().replace('"bundle"', '"live"'))
        web_observe.import_bundle(self.out(), str(self.revision("later", "heron")))
        self.assertIn(f"C/runs/{first['capture_id']}/capture.json", authority.recorded(self.t))
        with self.assertRaises(authority.AuthorityRefused):
            authority.trusted(self.t, path)

    def stopped_capture(self, stop: int) -> str:
        self.new_task()
        self.record_prints()
        self.import_stopped_at(stop)
        [folder] = (self.c / "runs").iterdir()
        return folder.name

    def gate1(self, text: str) -> dict:
        try:
            return {f.check: f.detail for f in app_scan.scan_clean_text(text, self.t)}
        except TaskError as e:
            return {"refused": str(e)}

    def retry_heron(self, stop: int) -> None:
        r = self.web("bundle", "--task", str(self.c), "--bundle", str(self.revision(f"retry{stop}", "heron")))
        self.assertEqual(r.returncode, 0, r.stderr)

    def wall_problem(self) -> str:
        return dict(app_scan.load_wall(self.t).problems()).get("fingerprints", "")

    def test_gate1_refuses_a_capture_recorded_before_its_fingerprints(self):
        for stop in (4, 5, 6):
            with self.subTest(stop=stop):
                capture_id = self.stopped_capture(stop)
                found = self.gate1(WALRUS_TEXT)
                blocked = found.keys() & {"identifiers", "refused"} or capture_id in found.get("fingerprints", "")
                self.assertTrue(blocked, found)

    def test_a_retry_merges_the_fingerprints_of_a_capture_recorded_before_them(self):
        for stop in (4, 5, 6):
            with self.subTest(stop=stop):
                self.stopped_capture(stop)
                self.retry_heron(stop)
                self.assertIn("identifiers", self.gate1(WALRUS_TEXT))
                self.assertEqual(self.wall_problem(), "")
                self.assertEqual(self.gate2_references(), (0, 0))

    def test_gate1_names_the_folder_of_no_recorded_capture_until_the_operator_removes_it(self):
        for stop in (1, 2, 3):
            with self.subTest(stop=stop):
                capture_id = self.stopped_capture(stop)
                self.retry_heron(stop)
                self.assertIn(f"C/runs/{capture_id}/ holds files", self.wall_problem())
                shutil.rmtree(self.c / "runs" / capture_id)
                self.assertEqual(self.wall_problem(), "")

    def test_the_recovery_step_after_a_har_capture_stopped_at_its_file_write_leaves_no_capture_text(self):
        self.record_prints()
        har = self.walrus_har()
        self.stopped_at(3, lambda: web_observe.import_har(self.out(), str(har), cdp.Allowlist([ALLOWED]), [ALLOWED]))
        self.retry_heron(3)
        self.assertIn("fingerprints", self.gate1(WALRUS_TEXT))
        for folder in re.findall(r"C/runs/[^ ;,]+/", self.wall_problem()):
            shutil.rmtree(self.c / folder[2:])
        self.assertEqual(self.files_with("walrusStep7"), [])
        self.assertEqual(self.wall_problem(), "")

    def test_a_retry_merges_a_stored_script_whose_row_the_capture_budget_dropped(self):
        for stop in (4, 5, 6):
            with self.subTest(stop=stop):
                self.new_task()
                self.record_prints()
                with patch.object(web_observe, "CAPTURE_BUDGET", 0):
                    self.import_stopped_at(stop)
                self.retry_heron(stop)
                self.assertIn("identifiers", self.gate1(WALRUS_TEXT))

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
        paths = json.loads(authority.check(self.t, self.c / "fingerprints.json"))["paths"]
        self.assertEqual(paths, ["src/main.js", "src/util.js"])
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

    def import_entries(self, entries: list[dict]) -> dict:
        path = self.tmp / "entries.har"
        path.write_text(json.dumps({"log": {"entries": entries}}))
        r = self.web("har", "--task", str(self.c), "--har", str(path), "--allow-origin", ALLOWED)
        self.assertEqual(r.returncode, 0, r.stderr)
        return self.capture_of(json.loads(r.stdout))

    @staticmethod
    def exchange(url: str, method: str = "GET", status: int = 200, redirect: str = "", content: dict | None = None):
        return {"request": {"method": method, "url": url, "headers": []},
                "response": {"status": status, "headers": [], "redirectURL": redirect,
                             "content": content if content is not None else {"mimeType": "text/plain", "text": "ok"}}}

    def test_a_redirect_joins_only_a_request_with_the_method_it_implies(self):
        capture = self.import_entries([
            self.exchange(ALLOWED + "/form", "POST", 303, "/result"),
            self.exchange(ALLOWED + "/result", "DELETE"),
            self.exchange(ALLOWED + "/result", "GET"),
        ])
        rows = {tx["method"]: tx for tx in capture["http"]}
        self.assertEqual(sorted(rows), ["DELETE", "GET"])
        self.assertEqual(rows["DELETE"]["redirects"], [])
        self.assertEqual(rows["GET"]["redirects"], [{"url": ALLOWED + "/form", "status": 303, "method": "POST"}])

    def test_two_requests_a_redirect_could_lead_to_are_kept_apart_and_reported(self):
        capture = self.import_entries([
            self.exchange(ALLOWED + "/form", "POST", 303, "/result"),
            self.exchange(ALLOWED + "/result", "GET"),
            self.exchange(ALLOWED + "/result", "GET"),
        ])
        rows = [(tx["method"], tx["url"], tx["redirects"]) for tx in capture["http"]]
        self.assertEqual(sorted(rows, key=str), sorted([("POST", ALLOWED + "/form", []),
                                                        ("GET", ALLOWED + "/result", []),
                                                        ("GET", ALLOWED + "/result", [])], key=str))
        self.assertIn({"kind": "redirect", "value": ALLOWED + "/result", "reason": web_observe.REDIRECT_REASON},
                      capture["coverage_unknowns"])

    def test_a_script_the_export_left_without_its_body_leaves_the_coverage_incomplete(self):
        authority.record(self.t, self.c / "fingerprints.json", acquire_app.Fingerprints().as_json())
        self.import_entries([
            self.exchange(ALLOWED + "/a.js", content={"mimeType": "application/javascript", "size": 50}),
            self.exchange(ALLOWED + "/b.js", content={"mimeType": "application/javascript", "text": "var b;\n"}),
        ])
        prints = json.loads(authority.check(self.t, self.c / "fingerprints.json"))
        self.assertFalse(prints["coverage"]["complete"])
        self.assertIn({"path": ALLOWED + "/a.js", "reason": "body_missing"}, prints["coverage"]["omitted"])

    def test_discovered_routes_are_charged_at_their_full_written_size(self):
        hrefs = "".join(f'<a href="/{"r" * 300}{i}">x</a>' for i in range(12))
        path = self.tmp / "routes.har"
        path.write_text(json.dumps({"log": {"entries": [
            self.exchange(ALLOWED + "/home", content={"mimeType": "text/html", "text": hrefs})]}}))
        out = web_observe.Output(self.t, [])
        with patch.object(web_observe, "CAPTURE_BUDGET", 9000):
            capture = web_observe.import_har(out, str(path), cdp.Allowlist([ALLOWED]), [ALLOWED])
        routes = [u for u in capture["coverage_unknowns"] if u["kind"] == "route"]
        written = len(json.dumps(capture["http"])) + len(json.dumps(capture["routes"])) + len(json.dumps(routes))
        self.assertLess(written, 9000)
        self.assertGreater(capture["omitted"].get("capture_budget", 0), 0)

    def test_a_redirect_without_a_follower_is_kept_and_reported(self):
        capture = self.import_entries([self.exchange(ALLOWED + "/a", "GET", 302, "/b")])
        [tx] = capture["http"]
        self.assertEqual((tx["url"], tx["status"]), (ALLOWED + "/a", 302))
        self.assertIn({"kind": "redirect", "value": ALLOWED + "/b", "reason": web_observe.REDIRECT_REASON},
                      capture["coverage_unknowns"])

    def test_a_body_the_export_left_out_is_not_an_empty_success(self):
        capture = self.import_entries([
            self.exchange(ALLOWED + "/data", content={"mimeType": "application/json", "size": 50}),
            self.exchange(ALLOWED + "/empty", status=204, content={"mimeType": "", "size": 0}),
            self.exchange(ALLOWED + "/bad", content={"mimeType": "text/plain", "size": 3, "text": "%%%",
                                                     "encoding": "base64"}),
        ])
        rows = {tx["url"]: tx["failure"] for tx in capture["http"]}
        self.assertEqual(rows, {ALLOWED + "/data": {"stage": "body", "code": "body_missing"},
                                ALLOWED + "/empty": None,
                                ALLOWED + "/bad": {"stage": "body", "code": "body_invalid"}})

    def test_malformed_link_redirect_and_map_urls_keep_the_rest_of_the_import(self):
        page = '<a href="http://[bad/x">bad</a><a href="/settings">ok</a>'
        script = "var a;\n//# sourceMappingURL=http://[bad/a.js.map\n"
        capture = self.import_entries([
            self.exchange(ALLOWED + "/home", content={"mimeType": "text/html", "text": page}),
            self.exchange(ALLOWED + "/go", "GET", 302, "http://[bad/next"),
            self.exchange(ALLOWED + "/a.js", content={"mimeType": "application/javascript", "text": script}),
        ])
        self.assertIn(ALLOWED + "/settings", capture["routes"]["discovered"])
        self.assertIn((ALLOWED + "/go", 302), [(tx["url"], tx["status"]) for tx in capture["http"]])
        [record] = capture["scripts"]
        self.assertEqual((record["source_map"]["status"], record["source_map"]["error"]), ("error", "url_invalid"))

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
        coverage = json.loads(authority.check(self.t, self.c / "fingerprints.json"))["coverage"]
        self.assertFalse(coverage["complete"])
        self.assertEqual(sorted((o["path"], o["reason"]) for o in coverage["omitted"]), [
            (ALLOWED + "/static/app.js", "script_too_large"),
            (f"runs/{result.capture['capture_id']}/capture.json", "anonymous_script")])

    def test_a_declared_secret_across_a_text_cut_is_redacted(self):
        mock = WebMock(self)
        mock.extra = [("Runtime.consoleAPICalled", {"type": "log", "args": [
            {"type": "string", "value": "x" * 1995 + SECRET}]})]
        mock.bodies["R1"] = "a" * (64 * 1024 - 10) + SECRET
        capture = self.live_capture(mock)
        text = (self.c / "runs" / capture["capture_id"] / "capture.json").read_text()
        self.assertNotIn(SECRET[:5], text)
        home = next(tx for tx in capture["http"] if tx["url"] == ALLOWED + "/home")
        self.assertEqual((home["response_body"]["bytes"], home["response_body"]["truncated"]),
                         (64 * 1024 - 10 + len(SECRET), True))
        self.assertEqual(capture["redaction"]["kinds"]["secret"], 2)

    def test_the_capture_budget_omits_rows_and_reports_them(self):
        mock = WebMock(self)
        mock.extra = [("Runtime.consoleAPICalled", {"type": "log", "args": [{"type": "string", "value": "y" * 1500}]})
                      for _ in range(40)]
        plan = web_observe.LivePlan(web_observe.Output(self.t, []), mock.server.ws_url, cdp.Allowlist([ALLOWED]),
                                    [ALLOWED], [{"action": "navigate", "url": ALLOWED + "/"}], None, 5.0)
        with patch.object(web_observe, "CAPTURE_BUDGET", 30000):
            capture = web_observe.observe_live(plan).capture
        self.assertGreater(capture["omitted"]["capture_budget"], 0)
        self.assertLess(len(capture["console"]), 40)
        [command] = mock.commands("DOM.getDocument")
        self.assertTrue(0 < command["params"]["depth"] <= 64)

    def test_a_dom_node_with_unread_children_marks_the_snapshot_truncated(self):
        mock = WebMock(self)
        mock.page = {"nodeType": 9, "nodeName": "#document", "children": [
            {**element("div", {"id": "deep"}), "childNodeCount": 3}]}
        capture = self.live_capture(mock)
        self.assertTrue(capture["dom"][0]["truncated"])

    def test_a_failed_dom_snapshot_fails_the_step_and_storage_is_still_recorded(self):
        mock = WebMock(self)
        mock.failing = {"DOM.getDocument"}
        r = self.capture(mock)
        self.assertEqual(r.returncode, 1, r.stderr)
        capture = self.capture_of(json.loads(r.stdout))
        self.assertEqual(capture["dom"], [])
        self.assertEqual(len(capture["storage"]["snapshots"]), 1)

    def test_a_failed_final_screenshot_fails_the_run_and_bodies_are_still_collected(self):
        mock = WebMock(self)
        mock.failing = {"Page.captureScreenshot"}
        r = self.capture(mock)
        self.assertEqual(r.returncode, 1, r.stderr)
        capture = self.capture_of(json.loads(r.stdout))
        self.assertEqual(capture["failures"], [{"what": "final_screenshot", "code": "remote"}])
        home = next(tx for tx in capture["http"] if tx["url"] == ALLOWED + "/home")
        self.assertEqual(home["response_body"]["text"], HOME_HTML)
        self.assertEqual(len(capture["scripts"]), 1)

    def test_events_during_the_final_screenshot_are_collected(self):
        mock = WebMock(self)
        mock.shot_events = [
            ("Network.requestWillBeSent", {"requestId": "R9", "request": {"url": ALLOWED + "/api/late"}}),
            ("Network.responseReceived", {"requestId": "R9", "response": {"status": 200, "mimeType": "text/plain"}}),
            ("Network.loadingFinished", {"requestId": "R9"}),
            ("Debugger.scriptParsed", {"scriptId": "J9", "url": ALLOWED + "/static/late.js"}),
        ]
        mock.bodies["R9"] = "late body"
        capture = self.live_capture(mock)
        late = next(tx for tx in capture["http"] if tx["url"] == ALLOWED + "/api/late")
        self.assertEqual(late["response_body"]["text"], "late body")
        self.assertIn(ALLOWED + "/static/late.js", [s["url"] for s in capture["scripts"]])
        self.assertNotIn("late_event", capture["omitted"])

    def test_a_map_the_page_did_not_request_is_a_coverage_unknown(self):
        mock = WebMock(self)
        mock.map_request = False
        capture = self.live_capture(mock)
        [script] = capture["scripts"]
        self.assertEqual(script["source_map"]["status"], "unavailable")
        self.assertIn({"kind": "source_map", "value": ALLOWED + "/static/app.js.map",
                       "reason": web_observe.MAP_REASON}, capture["coverage_unknowns"])

    def test_same_document_routes_are_reached(self):
        mock = WebMock(self)
        mock.extra = [("Page.navigatedWithinDocument", {"frameId": "F1", "url": ALLOWED + "/settings"}),
                      ("Page.navigatedWithinDocument", {"frameId": "F2", "url": ALLOWED + "/frame-only"})]
        capture = self.live_capture(mock)
        self.assertIn(ALLOWED + "/settings", capture["routes"]["reached"])
        self.assertNotIn(ALLOWED + "/frame-only", capture["routes"]["reached"])
        self.assertEqual([n["kind"] for n in capture["navigations"]].count("same_document"), 1)
        self.assertEqual(capture["coverage_unknowns"], [])

    def test_hash_routes_stay_distinct(self):
        self.assertEqual(web_observe.route(ALLOWED + "/app#/a"), ALLOWED + "/app#/a")
        self.assertNotEqual(web_observe.route(ALLOWED + "/app#/a"), web_observe.route(ALLOWED + "/app#/b"))
        self.assertEqual(web_observe.route(ALLOWED + "/app#top"), ALLOWED + "/app")

    def test_a_url_less_script_is_attributed_to_its_context_origin(self):
        mock = WebMock(self)
        mock.extra = [
            ("Runtime.executionContextCreated", {"context": {"id": 7, "origin": ALLOWED}}),
            ("Runtime.executionContextCreated", {"context": {"id": 8, "origin": "http://evil.test"}}),
            ("Debugger.scriptParsed", {"scriptId": "J7", "url": "", "executionContextId": 7}),
            ("Debugger.scriptParsed", {"scriptId": "J8", "url": "", "executionContextId": 8}),
        ]
        capture = self.live_capture(mock)
        anonymous = [s for s in capture["scripts"] if s["anonymous"]]
        self.assertEqual([s["url"] for s in anonymous], [ALLOWED])
        self.assertEqual(capture["omitted"], {"anonymous_script": 1})
        self.assertEqual(capture["excluded"], 3)

    def test_a_document_change_during_the_snapshot_fails_the_step(self):
        mock = WebMock(self)
        mock.document_url = ALLOWED + "/other"
        r = self.capture(mock)
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertEqual(self.capture_of(json.loads(r.stdout))["dom"], [])

    def test_a_web_task_refuses_origins_outside_its_allowed_origins(self):
        mock = WebMock(self)
        r = self.web("capture", "--task", str(self.c), "--endpoint", mock.server.ws_url, "--allow-origin", ALLOWED,
                     "--allow-origin", "http://other.test", "--url", ALLOWED + "/")
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("origin_refused", r.stderr)
        self.assertEqual(mock.server.upgrades, 0)
        self.assertEqual(self.capture(mock).returncode, 0)

    def test_the_origin_check_fails_closed(self):
        manifest = self.c / "task.json"
        cases = {
            "no record": lambda: authority.record(self.t, manifest, None) or manifest.write_text(json.dumps(self.manifest)),
            "changed file": lambda: manifest.write_text(json.dumps({**self.manifest, "web": {"allowed_origins": [ALLOWED]}})),
            "no web key": lambda: authority.record(self.t, manifest, self.manifest),
        }
        for label, prepare in cases.items():
            with self.subTest(label):
                prepare()
                mock = WebMock(self)
                r = self.capture(mock)
                self.assertEqual(r.returncode, 1, r.stderr)
                self.assertIn("task_refused", r.stderr)
                self.assertIn("task.json", r.stderr)
                self.assertEqual(mock.server.upgrades, 0)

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

    def test_a_tall_or_invalid_png_is_not_stored_and_fails_the_run(self):
        for data, code in ((png(1024, 20000), "screenshot_too_tall"), (b"\xff\xd8\xff\xe0 jpeg", "screenshot_invalid")):
            with self.subTest(code=code):
                mock = WebMock(self)
                mock.shot = data
                r = self.capture(mock)
                self.assertEqual(r.returncode, 1, r.stderr)
                capture = self.capture_of(json.loads(r.stdout))
                [shot] = capture["screenshots"]
                self.assertEqual((shot["path"], shot["error"]), (None, code))
                self.assertEqual(capture["failures"], [{"what": "final_screenshot", "code": code}])
                self.assertEqual(len(capture["scripts"]), 1)
        self.assertEqual([p for p in self.c.rglob("*.png")], [])

    def test_an_exchange_still_open_at_cutoff_is_marked_unfinished(self):
        mock = WebMock(self)
        mock.extra = [
            ("Network.requestWillBeSent", {"requestId": "R10", "request": {"url": ALLOWED + "/api/slow"}}),
            ("Network.responseReceived", {"requestId": "R10", "response": {"status": 200, "mimeType": "text/plain"}}),
            ("Network.requestWillBeSent", {"requestId": "R11", "request": {"url": ALLOWED + "/api/hang"}}),
        ]
        capture = self.live_capture(mock)
        rows = {tx["url"]: tx["failure"] for tx in capture["http"]}
        self.assertEqual(rows[ALLOWED + "/api/slow"], {"stage": "loading", "code": "unfinished"})
        self.assertEqual(rows[ALLOWED + "/api/hang"], {"stage": "loading", "code": "unfinished"})
        self.assertIsNone(rows[ALLOWED + "/home"])

    def test_a_page_load_refused_during_the_final_collection_fails_the_run(self):
        mock = WebMock(self)
        mock.shot_events = [("Fetch.requestPaused", {"requestId": "P2", "request": {"url": "http://evil.test/late"},
                                                     "resourceType": "Document", "frameId": "F1"})]
        r = self.capture(mock)
        self.assertEqual(r.returncode, 1, r.stderr)
        capture = self.capture_of(json.loads(r.stdout))
        self.assertIn({"what": "origin", "code": "origin_refused"}, capture["failures"])
        self.assertTrue(wait_for(lambda: mock.commands("Fetch.failRequest")))
        self.assertEqual([c["params"]["requestId"] for c in mock.commands("Fetch.failRequest")], ["P2"])

    def test_a_reload_of_the_same_url_during_the_snapshot_fails_the_step(self):
        mock = WebMock(self)
        mock.events_on["Network.getCookies"] = [
            ("Page.frameNavigated", {"frame": {"id": "F1", "url": ALLOWED + "/home", "loaderId": "L2"}})]
        r = self.capture(mock)
        self.assertEqual(r.returncode, 1, r.stderr)
        plan = web_observe.LivePlan(web_observe.Output(self.t, []), mock.server.ws_url, cdp.Allowlist([ALLOWED]),
                                    [ALLOWED], [{"action": "navigate", "url": ALLOWED + "/"}], None, 5.0)
        mock.events_on["Network.getCookies"] = [
            ("Page.frameNavigated", {"frame": {"id": "F1", "url": ALLOWED + "/home", "loaderId": "L3"}})]
        [step] = web_observe.observe_live(plan).steps
        self.assertEqual(step["error"]["code"], "evidence_missing")
        self.assertIn({"what": "document", "code": "document_changed"}, step["evidence"]["failures"])

    def test_events_the_client_queue_dropped_fail_the_capture(self):
        mock = WebMock(self)
        with patch.object(cdp, "MAX_EVENTS", 3):
            plan = web_observe.LivePlan(web_observe.Output(self.t, []), mock.server.ws_url,
                                        cdp.Allowlist([ALLOWED]), [ALLOWED],
                                        [{"action": "navigate", "url": ALLOWED + "/"}], None, 5.0)
            result = web_observe.observe_live(plan)
        self.assertGreater(result.capture["lost"], 0)
        self.assertEqual(result.steps[0]["error"]["code"], "events_lost")
        self.assertFalse(web_observe.passed(result.capture, result.steps))
        coverage = json.loads(authority.check(self.t, self.c / "fingerprints.json"))["coverage"]
        self.assertFalse(coverage["complete"])
        self.assertIn("events_lost", [o["reason"] for o in coverage["omitted"]])

    def test_a_malformed_link_in_the_dom_keeps_the_snapshot(self):
        mock = WebMock(self)
        mock.page = {"nodeType": 9, "nodeName": "#document", "children": [
            element("a", {"href": "http://[bad/x"}), element("a", {"href": "/settings"})]}
        capture = self.live_capture(mock)
        self.assertEqual(len(capture["dom"]), 1)
        self.assertIn(ALLOWED + "/settings", capture["routes"]["discovered"])

    def test_response_headers_count_against_the_capture_budget(self):
        mock = WebMock(self)
        for i in range(30):
            rid = f"H{i}"
            mock.extra += [
                ("Network.requestWillBeSent", {"requestId": rid, "request": {"url": ALLOWED + f"/h{i}"}}),
                ("Network.responseReceived", {"requestId": rid, "response": {
                    "status": 200, "mimeType": "text/plain", "headers": {"X-Pad": "p" * 2000}}}),
                ("Network.loadingFinished", {"requestId": rid}),
            ]
        plan = web_observe.LivePlan(web_observe.Output(self.t, []), mock.server.ws_url, cdp.Allowlist([ALLOWED]),
                                    [ALLOWED], [{"action": "navigate", "url": ALLOWED + "/"}], None, 5.0)
        with patch.object(web_observe, "CAPTURE_BUDGET", 30000):
            capture = web_observe.observe_live(plan).capture
        self.assertLess(len(json.dumps(capture["http"])), 30000)
        self.assertGreater(capture["omitted"]["capture_budget"], 0)
        padded = [tx for tx in capture["http"] if tx["url"].startswith(ALLOWED + "/h")]
        self.assertIn({"stage": "body", "code": "capture_budget"}, [tx["failure"] for tx in padded])
        for tx in padded:
            if not tx["response_headers"]:
                self.assertEqual(tx["failure"], {"stage": "body", "code": "capture_budget"})

    def test_a_capture_over_the_artifact_limit_is_not_written(self):
        mock = WebMock(self)
        plan = web_observe.LivePlan(web_observe.Output(self.t, []), mock.server.ws_url, cdp.Allowlist([ALLOWED]),
                                    [ALLOWED], [{"action": "navigate", "url": ALLOWED + "/"}], None, 5.0)
        with patch.object(web_observe, "ARTIFACT_LIMIT", 1000):
            with self.assertRaises(web_observe.WebError) as caught:
                web_observe.observe_live(plan)
        self.assertEqual(caught.exception.code, "capture_too_large")
        self.assertEqual(list((self.c / "runs").glob("*/capture.json")), [])

    def test_a_loading_error_is_redacted_before_it_is_cut(self):
        mock = WebMock(self)
        mock.extra = [
            ("Network.requestWillBeSent", {"requestId": "R12", "request": {"url": ALLOWED + "/api/x"}}),
            ("Network.loadingFailed", {"requestId": "R12", "errorText": "e" * 190 + SECRET}),
        ]
        capture = self.live_capture(mock)
        text = (self.c / "runs" / capture["capture_id"] / "capture.json").read_text()
        self.assertNotIn(SECRET[:5], text)

    def test_the_observed_tab_keeps_no_second_request_history(self):
        mock = WebMock(self)
        tabs = []
        original = web_observe.open_observed

        def opened(*args):
            tab = original(*args)
            tabs.append(tab)
            return tab

        plan = web_observe.LivePlan(web_observe.Output(self.t, []), mock.server.ws_url, cdp.Allowlist([ALLOWED]),
                                    [ALLOWED], [{"action": "navigate", "url": ALLOWED + "/"}], None, 5.0)
        with patch.object(web_observe, "open_observed", opened):
            capture = web_observe.observe_live(plan).capture
        self.assertTrue(capture["http"])
        self.assertEqual(tabs[0]._record.requests, [])

    def test_an_expanded_ipv6_origin_seeds_the_page(self):
        origin = "http://[::1]:8080"
        authority.record(self.t, self.c / "task.json", {**self.manifest, "web": {"origin": origin,
                                                                                 "allowed_origins": [origin]}})
        mock = WebMock(self)
        mock.location = origin + "/home"
        seed = self.tmp / "seed6.json"
        seed.write_text(json.dumps({"local": {"lang": "fr"}}))
        expanded = "http://[0:0:0:0:0:0:0:1]:8080"
        r = self.web("capture", "--task", str(self.c), "--endpoint", mock.server.ws_url, "--allow-origin", expanded,
                     "--url", expanded + "/", "--storage-seed", str(seed))
        self.assertEqual(r.returncode, 0, r.stderr)
        snapshot = self.capture_of(json.loads(r.stdout))["storage"]["snapshots"][0]
        self.assertIn({"name": "lang", "value": "fr"}, snapshot["local"])
        self.assertEqual(web_observe.origin_of(expanded), origin)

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
        r = self.run_scenario(mock, {"name": "ok", "storage_seed": {"local": {"lang": "fr"}, "session": {"k": "v"}},
                                     "steps": [
            {"action": "navigate", "url": ALLOWED + "/"},
            {"action": "wait", "selector": "#greeting", "timeout_ms": 1000},
            {"action": "wait", "ms": 1},
            {"action": "assert", "request": "/static/app.js", "status": 200},
        ]})
        self.assertEqual(r.returncode, 0, r.stderr)
        record, capture = self.result(r)
        self.assertEqual(record["status"], "passed")
        self.assertEqual(capture["storage"]["seeded"]["session"], [{"name": "k", "value": "v"}])
        self.assertIn({"name": "lang", "value": "fr"}, capture["storage"]["snapshots"][0]["local"])

    def test_an_invalid_step_screenshot_fails_the_step_and_keeps_the_other_evidence(self):
        mock = WebMock(self)
        mock.shot = b"not a png"
        r = self.run_scenario(mock, {"name": "shot", "steps": [
            {"action": "navigate", "url": ALLOWED + "/", "screenshot": True},
            {"action": "click", "selector": "#ok"},
        ]})
        self.assertEqual(r.returncode, 1, r.stderr)
        record, capture = self.result(r)
        step = record["steps"][0]
        self.assertEqual((step["status"], step["error"]["code"]), ("failed", "evidence_missing"))
        self.assertEqual(step["evidence"]["failures"], [{"what": "screenshot", "code": "screenshot_invalid"}])
        self.assertIsNotNone(step["evidence"]["dom"])
        self.assertIsNotNone(step["evidence"]["storage"])
        shot = next(s for s in capture["screenshots"] if s["seq"] == step["evidence"]["screenshot"])
        self.assertEqual(shot["error"], "screenshot_invalid")
        self.assertEqual(record["steps"][1]["status"], "passed")

    def test_a_page_load_refused_during_the_last_step_evidence_fails_the_scenario(self):
        mock = WebMock(self)
        mock.events_on["Network.getCookies"] = [("Fetch.requestPaused", {
            "requestId": "P3", "request": {"url": "http://evil.test/late"}, "resourceType": "Document",
            "frameId": "F1"})]
        r = self.run_scenario(mock, {"name": "late", "steps": [{"action": "navigate", "url": ALLOWED + "/"}]})
        self.assertEqual(r.returncode, 1, r.stderr)
        record, capture = self.result(r)
        self.assertEqual(record["status"], "failed")
        self.assertEqual(record["steps"][0]["error"]["code"], "origin_refused")
        self.assertNotIn({"what": "origin", "code": "origin_refused"}, capture["failures"])

    def test_a_page_load_refused_during_step_evidence_stops_the_next_action(self):
        mock = WebMock(self)
        mock.events_on["Network.getCookies"] = [("Fetch.requestPaused", {
            "requestId": "P4", "request": {"url": "http://evil.test/early"}, "resourceType": "Document",
            "frameId": "F1"})]
        r = self.run_scenario(mock, {"name": "early", "steps": [
            {"action": "navigate", "url": ALLOWED + "/"},
            {"action": "click", "selector": "#ok"},
        ]})
        self.assertEqual(r.returncode, 1, r.stderr)
        record, _ = self.result(r)
        self.assertEqual([s["status"] for s in record["steps"]], ["failed", "cancelled"])
        self.assertEqual(record["steps"][0]["error"]["code"], "origin_refused")
        clicks = [c for c in mock.commands("Runtime.evaluate") if ".click()" in c["params"]["expression"]]
        self.assertEqual(clicks, [])

    def test_a_refusal_is_counted_when_the_event_queue_drops_its_event(self):
        mock = WebMock(self)
        mock.events_on["Network.getCookies"] = [("Fetch.requestPaused", {
            "requestId": "P5", "request": {"url": "http://evil.test/dropped"}, "resourceType": "Document",
            "frameId": "F1"})]
        plan = web_observe.LivePlan(web_observe.Output(self.t, []), mock.server.ws_url, cdp.Allowlist([ALLOWED]),
                                    [ALLOWED], [{"action": "navigate", "url": ALLOWED + "/"},
                                                {"action": "click", "selector": "#ok"}], None, 5.0)
        with patch.object(cdp, "MAX_EVENTS", 0):
            result = web_observe.observe_live(plan)
        self.assertEqual([s["status"] for s in result.steps], ["failed", "cancelled"])
        self.assertEqual(result.steps[0]["error"]["code"], "origin_refused")
        clicks = [c for c in mock.commands("Runtime.evaluate") if ".click()" in c["params"]["expression"]]
        self.assertEqual(clicks, [])

    def test_a_chrome_that_lets_a_page_open_a_popup_is_refused_before_navigation(self):
        mock = WebMock(self)
        mock.popups_blocked = False
        r = self.run_scenario(mock, {"name": "popup", "steps": [{"action": "navigate", "url": ALLOWED + "/"}]})
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("chrome_refused", r.stderr)
        self.assertEqual(mock.commands("Page.navigate"), [])
        self.assertEqual(list((self.c / "runs").glob("*/capture.json")), [])

    def test_a_scenario_is_recorded_in_the_authority_root(self):
        mock = WebMock(self)
        r = self.run_scenario(mock, {"name": "recorded", "steps": [{"action": "navigate", "url": ALLOWED + "/"}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        path = self.c / json.loads(r.stdout)["scenario"]
        self.assertEqual(authority.trusted(self.t, path).doc["name"], "recorded")
        path.write_text(path.read_text().replace('"passed"', '"failed"'))
        with self.assertRaises(authority.AuthorityRefused):
            authority.trusted(self.t, path)

    def test_a_name_with_a_final_newline_is_refused_before_chrome(self):
        mock = WebMock(self)
        r = self.run_scenario(mock, {"name": "ok\n", "steps": [{"action": "navigate", "url": ALLOWED + "/"}]})
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("scenario_invalid", r.stderr)
        self.assertEqual(mock.server.upgrades, 0)
        self.assertEqual(list((self.c / "runs").glob("*/capture.json")), [])

    def test_a_browser_error_text_is_not_kept_in_the_step_message(self):
        mock = WebMock(self)
        mock.failing = {"Runtime.evaluate"}
        mock.error_text = {"Runtime.evaluate": "z" * 180 + SECRET}
        path = self.tmp / "scenario.json"
        path.write_text(json.dumps({"name": "err", "steps": [{"action": "navigate", "url": ALLOWED + "/"}]}))
        r = self.web("scenario", "--task", str(self.c), "--endpoint", mock.server.ws_url, "--allow-origin", ALLOWED,
                     "--scenario", str(path), "--secrets-file", self.secrets_file())
        self.assertEqual(r.returncode, 1, r.stderr)
        record, _ = self.result(r)
        self.assertEqual(record["steps"][0]["error"]["code"], "remote")
        self.assertNotIn(SECRET[:5], (self.c / json.loads(r.stdout)["scenario"]).read_text())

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

    def test_a_page_load_outside_the_allowlist_is_blocked_before_it_is_sent(self):
        mock = WebMock(self)
        mock.click_ok["#out"] = True
        mock.click_events["#out"] = [("Fetch.requestPaused", {
            "requestId": "P1", "request": {"url": "http://evil.test/landing"}, "resourceType": "Document",
            "frameId": "F1"})]
        mock.extra = [("Fetch.requestPaused", {"requestId": "P0", "request": {"url": ALLOWED + "/"},
                                               "resourceType": "Document", "frameId": "T1"})]
        r = self.run_scenario(mock, {"name": "leave", "steps": [
            {"action": "navigate", "url": ALLOWED + "/"},
            {"action": "click", "selector": "#out"},
            {"action": "assert", "selector": "#greeting"},
        ]})
        self.assertEqual(r.returncode, 1, r.stderr)
        record, _ = self.result(r)
        self.assertEqual([s["status"] for s in record["steps"]], ["passed", "failed", "cancelled"])
        self.assertEqual(record["steps"][1]["error"]["code"], "origin_refused")
        self.assertIsNone(record["steps"][1]["evidence"]["dom"])
        methods = mock.server.methods()
        [enable] = mock.commands("Fetch.enable")
        self.assertEqual(enable["params"]["patterns"][0]["resourceType"], "Document")
        self.assertLess(methods.index("Fetch.enable"), methods.index("Page.navigate"))
        self.assertTrue(wait_for(lambda: mock.commands("Fetch.failRequest")))
        self.assertEqual([(c["params"]["requestId"], c["params"]["errorReason"])
                          for c in mock.commands("Fetch.failRequest")], [("P1", "BlockedByClient")])
        self.assertEqual([c["params"]["requestId"] for c in mock.commands("Fetch.continueRequest")], ["P0"])
        self.assertEqual(len(mock.commands("DOM.getDocument")), 1)
        self.assertEqual(mock.commands("Page.captureScreenshot"), [])

    def test_lost_step_evidence_fails_the_step_without_cancelling_later_steps(self):
        mock = WebMock(self)
        mock.failing = {"Network.getCookies"}
        r = self.run_scenario(mock, {"name": "lost", "steps": [
            {"action": "navigate", "url": ALLOWED + "/"},
            {"action": "click", "selector": "#ok"},
        ]})
        self.assertEqual(r.returncode, 1, r.stderr)
        record, _ = self.result(r)
        self.assertEqual([s["status"] for s in record["steps"]], ["failed", "failed"])
        step = record["steps"][0]
        self.assertEqual(step["error"]["code"], "evidence_missing")
        self.assertEqual(step["evidence"]["failures"], [{"what": "storage", "code": "remote"}])
        self.assertIsNotNone(step["evidence"]["dom"])

    def test_each_step_keeps_its_inputs_and_conditions_for_replay(self):
        mock = WebMock(self)
        r = self.run_scenario(mock, {"name": "keep", "steps": [
            {"action": "navigate", "url": "http://user:pw@allowed.test/"},
            {"action": "input", "selector": "#name", "value": "Ada"},
            {"action": "assert", "storage": {"area": "local", "key": "theme", "equals": "dark"}},
            {"action": "assert", "selector": "#greeting", "text": "Hello"},
            {"action": "click", "selector": "#missing"},
            {"action": "assert", "request": "/api", "status": 201},
        ]})
        record, _ = self.result(r)
        self.assertEqual([s["inputs"] for s in record["steps"]], [
            {"url": ALLOWED + "/"},
            {"selector": "#name", "value": "Ada"},
            {"storage": {"area": "local", "key": "theme", "equals": "dark"}},
            {"selector": "#greeting", "text": "Hello"},
            {"selector": "#missing"},
            {"request": "/api", "status": 201},
        ])
        self.assertEqual(record["steps"][5]["status"], "cancelled")

    def test_a_fixed_wait_takes_its_time(self):
        mock = WebMock(self)
        r = self.run_scenario(mock, {"name": "pause", "steps": [{"action": "wait", "ms": 400}]})
        self.assertEqual(r.returncode, 0, r.stderr)
        methods = [method for method, _ in mock.times]
        after = methods.index("Runtime.evaluate", methods.index("Debugger.enable"))
        self.assertEqual(methods[after - 1], "Debugger.enable")
        self.assertGreaterEqual(mock.times[after][1] - mock.times[after - 1][1], 0.4)

    def test_contradictory_records_are_refused_at_the_write(self):
        step = {"index": 0, "action": "click", "target": "#a", "status": "passed",
                "error": {"code": "x", "message": "y"}, "evidence": None}
        record = {"scenario_id": "w-" + "0" * 16, "task_id": "t", "name": "n",
                  "capture": "runs/w-" + "0" * 16 + "/capture.json", "created": "2026-01-01T00:00:00Z",
                  "status": "passed", "steps": [step], "teardown": {"disposed": True}, "coverage_unknowns": [],
                  "redaction": {"redacted": True, "count": 0, "kinds": {}}}
        with self.assertRaises(state.SchemaFailure):
            web_observe.checked_artifact("bad.json", record, "scenario")
        for status, evidence in (("cancelled", web_observe._empty_evidence()), ("failed", None)):
            with self.subTest(status=status):
                bad = {**record, "steps": [{**step, "status": status, "error": None, "evidence": evidence}]}
                self.assertEqual(self.schema_errors(bad, "scenario"), [])
                with self.assertRaises(state.SchemaFailure):
                    web_observe.checked_artifact("bad.json", bad, "scenario")
        shot = {"seq": 1, "step": None, "path": None, "sha256": None, "width": None, "height": None, "error": None}
        with self.assertRaises(state.SchemaFailure):
            web_observe.checked_artifact("bad.json", {**self.minimal_capture(), "screenshots": [shot]}, "web-capture")
        self.assertFalse((self.c / "bad.json").exists())

    def minimal_capture(self) -> dict:
        return {"capture_id": "w-" + "0" * 16, "task_id": "t", "created": "2026-01-01T00:00:00Z", "source": "live",
                "origins": [], "redaction": {"redacted": True, "count": 0, "kinds": {}}, "navigations": [],
                "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []}, "http": [],
                "websocket": [], "screenshots": [], "scripts": [], "routes": {"discovered": [], "reached": []},
                "coverage_unknowns": [], "excluded": 0, "dropped": 0}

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
