from __future__ import annotations

import base64
import hashlib
import http.server
import importlib
import json
import os
import random
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

REPO = Path(__file__).resolve().parents[3]
SCRIPTS = REPO / "skills" / "skill-intake" / "scripts"
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

cdp = importlib.import_module("intakelib.recreate.cdp")

GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
ALLOWED = "http://allowed.test"
FLEET_ENV = ("HORCH_ROLE", "HORCH_RECORD_ID", "HERDR_PANE_ID", "HC_TERMINAL_ID", "HORCH_RUN_ID")
CLI_SHIM = (
    "import argparse, sys; sys.path.insert(0, sys.argv[1]); "
    "from intakelib.recreate import cmd_browser as m; "
    "p = argparse.ArgumentParser(prog='recreate browser'); m.add_arguments(p); "
    "sys.exit(m.run(p.parse_args(sys.argv[2:])))"
)


def accept_key(key: str) -> str:
    return base64.b64encode(hashlib.sha1((key + GUID).encode()).digest()).decode()


def frame(opcode: int, payload: bytes, fin: bool = True, mask: bytes | None = None) -> bytes:
    first = bytes([(0x80 if fin else 0) | opcode])
    n = len(payload)
    bit = 0x80 if mask else 0
    if n < 126:
        head = first + bytes([bit | n])
    elif n < 65536:
        head = first + bytes([bit | 126]) + n.to_bytes(2, "big")
    else:
        head = first + bytes([bit | 127]) + n.to_bytes(8, "big")
    if mask:
        return head + mask + bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    return head + payload


def wait_for(cond, timeout: float = 5.0) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if cond():
            return True
        time.sleep(0.01)
    return cond()


class Peer:
    def __init__(self, server: "MockCdp", sock: socket.socket, rest: bytes):
        self.server = server
        self.sock = sock
        self.buf = bytearray(rest)
        self.lock = threading.Lock()

    def recv_exact(self, n: int) -> bytes | None:
        while len(self.buf) < n:
            try:
                chunk = self.sock.recv(65536)
            except OSError:
                return None
            if not chunk:
                return None
            self.buf += chunk
        out = bytes(self.buf[:n])
        del self.buf[:n]
        return out

    def read_frame(self):
        head = self.recv_exact(2)
        if head is None:
            return None
        n = head[1] & 0x7F
        if n == 126:
            n = int.from_bytes(self.recv_exact(2), "big")
        elif n == 127:
            n = int.from_bytes(self.recv_exact(8), "big")
        masked = bool(head[1] & 0x80)
        key = self.recv_exact(4) if masked else b"\0\0\0\0"
        payload = self.recv_exact(n) if n else b""
        if key is None or payload is None:
            return None
        data = bytes(b ^ key[i % 4] for i, b in enumerate(payload))
        return head[0] & 0x0F, masked, n, data

    def send(self, data: bytes) -> None:
        with self.lock:
            try:
                self.sock.sendall(data)
            except OSError:
                pass

    def text(self, value) -> None:
        body = value if isinstance(value, str) else json.dumps(value)
        self.send(frame(0x1, body.encode()))

    def reply(self, msg: dict, result: dict) -> None:
        self.text({"id": msg["id"], "result": result})

    def event(self, method: str, params: dict, session: str | None = None) -> None:
        body = {"method": method, "params": params}
        if session is not None:
            body["sessionId"] = session
        self.text(body)


def target_handler(peer: Peer, msg: dict) -> None:
    server = peer.server
    method = msg["method"]
    if method == "Target.createBrowserContext":
        server.contexts += 1
        peer.reply(msg, {"browserContextId": f"CTX{server.contexts}"})
    elif method == "Target.createTarget":
        peer.reply(msg, {"targetId": "T-" + msg["params"].get("browserContextId", "default")})
    elif method == "Target.attachToTarget":
        peer.reply(msg, {"sessionId": "S-" + msg["params"]["targetId"]})
    elif method == "Page.navigate":
        for event in server.nav_events:
            peer.event("Network.requestWillBeSent", event[1], event[0] or msg.get("sessionId"))
        peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
        peer.event("Page.loadEventFired", {"timestamp": 1.0}, msg.get("sessionId"))
    elif method == "Runtime.evaluate":
        peer.reply(msg, {"result": {"type": "string", "value": server.location}})
    else:
        peer.reply(msg, {})


def net_event(url: str, method: str = "GET", session: str | None = None) -> tuple:
    return (session, {"requestId": url, "request": {"url": url, "method": method, "headers": {}}})


class MockCdp:
    def __init__(self, handler=None, *, version_ws: str | None = None, bad_accept: bool = False):
        self.handler = handler or target_handler
        self.version_ws = version_ws
        self.bad_accept = bad_accept
        self.commands: list[dict] = []
        self.client_frames: list[tuple] = []
        self.pongs: list[bytes] = []
        self.requests: list[str] = []
        self.upgrades = 0
        self.contexts = 0
        self.nav_events: list[tuple] = []
        self.location = ALLOWED + "/"
        self.held: list[tuple] = []
        self.peers: list[Peer] = []
        self.lock = threading.Lock()
        self.listener = socket.create_server(("127.0.0.1", 0))
        self.port = self.listener.getsockname()[1]
        threading.Thread(target=self._serve, daemon=True).start()

    @property
    def ws_url(self) -> str:
        return f"ws://127.0.0.1:{self.port}/devtools/browser/mock"

    @property
    def http_url(self) -> str:
        return f"http://127.0.0.1:{self.port}"

    def methods(self) -> list[str]:
        with self.lock:
            return [c["method"] for c in self.commands]

    def find(self, method: str) -> list[dict]:
        with self.lock:
            return [c for c in self.commands if c["method"] == method]

    def close(self) -> None:
        self.listener.close()
        for peer in list(self.peers):
            try:
                peer.sock.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass
            peer.sock.close()

    def _serve(self) -> None:
        while True:
            try:
                sock, _ = self.listener.accept()
            except OSError:
                return
            threading.Thread(target=self._client, args=(sock,), daemon=True).start()

    def _client(self, sock: socket.socket) -> None:
        data = b""
        while b"\r\n\r\n" not in data:
            chunk = sock.recv(4096)
            if not chunk:
                sock.close()
                return
            data += chunk
        head, _, rest = data.partition(b"\r\n\r\n")
        lines = head.decode("latin-1").split("\r\n")
        with self.lock:
            self.requests.append(head.decode("latin-1"))
        headers = {k.strip().lower(): v.strip() for k, _, v in (line.partition(":") for line in lines[1:])}
        if lines[0].startswith("GET /json/version"):
            body = json.dumps(
                {"Browser": "Mock/1", "Protocol-Version": "1.3", "webSocketDebuggerUrl": self.version_ws or self.ws_url}
            ).encode()
            sock.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: %d\r\n\r\n" % len(body) + body)
            sock.close()
            return
        key = headers.get("sec-websocket-key", "")
        accept = "bm90IHRoZSByaWdodCBrZXk=" if self.bad_accept else accept_key(key)
        sock.sendall(
            (
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
                f"Sec-WebSocket-Accept: {accept}\r\n\r\n"
            ).encode()
        )
        peer = Peer(self, sock, rest)
        with self.lock:
            self.upgrades += 1
            self.peers.append(peer)
        self._frames(peer)

    def _frames(self, peer: Peer) -> None:
        while True:
            got = peer.read_frame()
            if got is None:
                return
            opcode, masked, n, data = got
            with self.lock:
                self.client_frames.append((opcode, masked, n))
            if opcode == 0xA:
                with self.lock:
                    self.pongs.append(data)
            elif opcode == 0x8:
                peer.send(frame(0x8, data[:2]))
                return
            elif opcode == 0x1:
                msg = json.loads(data.decode())
                with self.lock:
                    self.commands.append(msg)
                self.handler(peer, msg)


class CdpTestCase(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory(prefix="cdp-test-")
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()
        saved = dict(os.environ)
        self.addCleanup(lambda: (os.environ.clear(), os.environ.update(saved)))
        for key in list(os.environ):
            if key.endswith("_API_KEY") or key in FLEET_ENV or key.startswith("APP_RECREATE_"):
                del os.environ[key]
        os.environ["HOME"] = str(self.tmp / "home")
        os.environ["XDG_STATE_HOME"] = str(self.tmp / "state")

    def mock(self, handler=None, **kw) -> MockCdp:
        server = MockCdp(handler, **kw)
        self.addCleanup(server.close)
        return server

    def connect(self, server: MockCdp, timeout: float = 5.0):
        conn = cdp.connect(server.ws_url, timeout)
        self.addCleanup(conn.close)
        return conn

    def assertCode(self, code: str, fn, *args, **kw):
        with self.assertRaises(cdp.CdpError) as caught:
            fn(*args, **kw)
        self.assertEqual(caught.exception.code, code, str(caught.exception))
        return caught.exception


class WebSocketTest(CdpTestCase):
    def test_handshake_sends_an_rfc6455_upgrade(self):
        server = self.mock()
        conn = self.connect(server)
        self.assertEqual(conn.send("Browser.getVersion"), {})
        head = server.requests[0]
        self.assertTrue(head.startswith("GET /devtools/browser/mock HTTP/1.1\r\n"), head)
        fields = {k.strip().lower(): v.strip() for k, _, v in (line.partition(":") for line in head.split("\r\n")[1:])}
        self.assertEqual(fields["upgrade"].lower(), "websocket")
        self.assertEqual(fields["sec-websocket-version"], "13")
        self.assertEqual(fields["host"], f"127.0.0.1:{server.port}")
        self.assertEqual(len(base64.b64decode(fields["sec-websocket-key"])), 16)

    def test_a_wrong_accept_key_is_a_protocol_error(self):
        server = self.mock(bad_accept=True)
        self.assertCode("protocol", cdp.connect, server.ws_url, 5.0)

    def test_reply_frames_use_each_length_form(self):
        sent = []

        def handler(peer, msg):
            size = msg["params"]["size"]
            base = len(json.dumps({"id": msg["id"], "result": {"size": size, "pad": ""}}))
            body = json.dumps({"id": msg["id"], "result": {"size": size, "pad": "x" * (size - base)}})
            sent.append(len(body))
            peer.text(body)

        conn = self.connect(self.mock(handler))
        sizes = [125, 126, 65535, 65536, 70000]
        for size in sizes:
            with self.subTest(size=size):
                reply = conn.send("Pad", {"size": size})
                self.assertEqual(reply["size"], size)
                self.assertTrue(set(reply["pad"]) == {"x"})
        self.assertEqual(sent, sizes)

    def test_client_frames_are_masked_in_each_length_form(self):
        server = self.mock()
        conn = self.connect(server)
        for size in (10, 200, 70000):
            conn.send("Echo", {"pad": "y" * size})
        texts = [f for f in server.client_frames if f[0] == 0x1]
        self.assertTrue(all(masked for _, masked, _ in texts))
        lengths = [n for _, _, n in texts]
        self.assertTrue(any(n < 126 for n in lengths), lengths)
        self.assertTrue(any(126 <= n < 65536 for n in lengths), lengths)
        self.assertTrue(any(n >= 65536 for n in lengths), lengths)
        self.assertEqual([len(c["params"]["pad"]) for c in server.find("Echo")], [10, 200, 70000])

    def test_a_fragmented_reply_with_a_ping_between_fragments(self):
        def handler(peer, msg):
            body = json.dumps({"id": msg["id"], "result": {"joined": "abc" * 50}}).encode()
            peer.send(frame(0x1, body[:20], fin=False))
            peer.send(frame(0x9, b"hb"))
            peer.send(frame(0x0, body[20:60], fin=False))
            peer.send(frame(0x0, body[60:], fin=True))

        server = self.mock(handler)
        conn = self.connect(server)
        self.assertEqual(conn.send("Frag"), {"joined": "abc" * 50})
        self.assertTrue(wait_for(lambda: server.pongs == [b"hb"]), server.pongs)

    def test_each_bad_frame_fails_the_pending_command(self):
        cases = {
            "masked by server": frame(0x1, b"{}", mask=b"abcd"),
            "reserved bit": bytes([0x80 | 0x40 | 0x1, 2]) + b"{}",
            "unknown opcode": frame(0x3, b"{}"),
            "binary opcode": frame(0x2, b"{}"),
            "continuation first": frame(0x0, b"{}"),
            "fragmented ping": frame(0x9, b"x", fin=False),
            "long control frame": frame(0x9, b"x" * 126),
            "new text inside fragments": frame(0x1, b"{", fin=False) + frame(0x1, b"}"),
            "invalid utf-8": frame(0x1, b'{"a": "\xff"}'),
            "64-bit length high bit": bytes([0x81, 127]) + (1 << 63).to_bytes(8, "big"),
            "message over the cap": bytes([0x81, 127]) + (cdp.MAX_MESSAGE + 1).to_bytes(8, "big"),
        }
        for name, raw in cases.items():
            with self.subTest(name):
                conn = self.connect(self.mock(lambda peer, msg, raw=raw: peer.send(raw)))
                self.assertCode("protocol", conn.send, "Bad", timeout=5.0)
                self.assertCode("closed", conn.send, "After")

    def test_a_close_frame_from_the_peer_ends_the_connection(self):
        server = self.mock(lambda peer, msg: peer.send(frame(0x8, (1000).to_bytes(2, "big"))))
        conn = self.connect(server)
        self.assertCode("closed", conn.send, "Bye")
        self.assertTrue(wait_for(lambda: any(f[0] == 0x8 for f in server.client_frames)))


class CorrelationTest(CdpTestCase):
    def test_out_of_order_replies_reach_their_own_callers(self):
        held = []
        lock = threading.Lock()

        def handler(peer, msg):
            with lock:
                held.append(msg)
                if len(held) == 3:
                    for m in reversed(held):
                        peer.reply(m, {"echo": m["params"]["n"]})

        server = self.mock(handler)
        conn = self.connect(server)
        results = {}

        def call(n):
            results[n] = conn.send("Echo", {"n": n})

        threads = [threading.Thread(target=call, args=(n,)) for n in range(3)]
        for t in threads:
            t.start()
        for t in threads:
            t.join(10)
        self.assertEqual(results, {n: {"echo": n} for n in range(3)})
        ids = [c["id"] for c in server.commands]
        self.assertEqual(len(set(ids)), 3)
        self.assertTrue(all(type(i) is int for i in ids))

    def test_unknown_and_non_integer_ids_are_ignored(self):
        def handler(peer, msg):
            peer.text({"id": 999999, "result": {"wrong": 1}})
            peer.text({"id": str(msg["id"]), "result": {"wrong": 2}})
            peer.text({"id": True, "result": {"wrong": 3}})
            peer.text({"id": None, "result": {"wrong": 4}})
            peer.text({"id": float(msg["id"]), "result": {"wrong": 5}})
            peer.reply(msg, {"right": msg["params"]["n"]})

        conn = self.connect(self.mock(handler))
        self.assertEqual(conn.send("Echo", {"n": 1}), {"right": 1})
        self.assertEqual(conn.send("Echo", {"n": 2}), {"right": 2})

    def test_an_error_reply_raises_a_remote_error(self):
        conn = self.connect(self.mock(lambda peer, msg: peer.text({"id": msg["id"], "error": {"code": -32000, "message": "no"}})))
        err = self.assertCode("remote", conn.send, "Fail")
        self.assertIn("no", str(err))
        self.assertCode("remote", conn.send, "Fail")

    def test_malformed_json_fails_each_caller_and_subscriber_once(self):
        for name, bad in {"truncated": "{not json", "array": "[1, 2]", "string": '"s"', "deep": "[" * 100000}.items():
            with self.subTest(name):
                self._malformed(bad)

    def _malformed(self, bad: str) -> None:
        def handler(peer, msg):
            if msg["method"] == "Break":
                peer.text(bad)

        server = self.mock(handler)
        conn = self.connect(server)
        failures = []
        sub = conn.subscribe(None, on_failure=failures.append)
        codes = []

        def hold():
            try:
                conn.send("Hold", timeout=10)
            except cdp.CdpError as e:
                codes.append(e.code)

        threads = [threading.Thread(target=hold) for _ in range(2)]
        for t in threads:
            t.start()
        self.assertTrue(wait_for(lambda: len(server.find("Hold")) == 2))
        self.assertCode("protocol", conn.send, "Break")
        for t in threads:
            t.join(10)
        self.assertEqual(codes, ["protocol", "protocol"])
        conn.close()
        self.assertEqual(len(failures), 1)
        self.assertEqual(failures[0].code, "protocol")
        self.assertCode("protocol", sub.get, 1.0)
        self.assertCode("closed", conn.send, "After")

    def test_a_stalled_command_times_out_and_its_late_reply_is_ignored(self):
        stalled = []

        def handler(peer, msg):
            if msg["method"] == "Stall":
                stalled.append((peer, msg))
            else:
                peer.reply(msg, {"n": msg["params"]["n"]})

        conn = self.connect(self.mock(handler))
        start = time.monotonic()
        self.assertCode("timeout", conn.send, "Stall", timeout=0.3)
        self.assertLess(time.monotonic() - start, 3.0)
        peer, msg = stalled[0]
        peer.reply(msg, {"late": True})
        self.assertEqual(conn.send("Echo", {"n": 7}), {"n": 7})

    def test_send_after_close_is_refused_and_writes_nothing(self):
        server = self.mock()
        conn = self.connect(server)
        conn.send("Echo")
        conn.close()
        self.assertCode("closed", conn.send, "Echo")
        time.sleep(0.1)
        self.assertEqual(server.methods(), ["Echo"])

    def test_browser_close_is_refused_before_the_wire(self):
        server = self.mock()
        conn = self.connect(server)
        for method in ("Browser.close", "Browser.crash", "Browser.crashGpuProcess"):
            self.assertCode("refused", conn.send, method)
        self.assertEqual(server.methods(), [])

    def test_events_reach_only_the_subscription_of_their_session(self):
        def handler(peer, msg):
            peer.event("Ev", {"to": "a"}, "A")
            peer.event("Ev", {"to": "b"}, "B")
            peer.event("Ev", {"to": "browser"})
            peer.reply(msg, {})

        conn = self.connect(self.mock(handler))
        a = conn.subscribe("A")
        root = conn.subscribe(None)
        conn.send("Go")
        self.assertEqual(a.get(2.0)["params"], {"to": "a"})
        self.assertEqual(root.get(2.0)["params"], {"to": "browser"})
        self.assertEqual(a.drain(), [])
        self.assertEqual(root.drain(), [])


class IsolationTest(CdpTestCase):
    def test_a_tab_lives_in_its_own_disposable_context(self):
        server = self.mock()
        with cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), 5.0) as tab:
            tab.navigate(ALLOWED + "/start")
        create = server.find("Target.createBrowserContext")
        self.assertEqual([c["params"] for c in create], [{"disposeOnDetach": True}])
        target = server.find("Target.createTarget")
        self.assertEqual(target[0]["params"], {"url": "about:blank", "browserContextId": "CTX1"})
        attach = server.find("Target.attachToTarget")
        self.assertEqual(attach[0]["params"], {"targetId": "T-CTX1", "flatten": True})
        nav = server.find("Page.navigate")
        self.assertEqual(nav[0]["sessionId"], "S-T-CTX1")
        self.assertEqual(nav[0]["params"], {"url": ALLOWED + "/start"})
        dispose = server.find("Target.disposeBrowserContext")
        self.assertEqual([c["params"] for c in dispose], [{"browserContextId": "CTX1"}])
        self.assertTrue(tab.disposed)
        self.assertNotIn("Browser.close", server.methods())
        for c in server.commands:
            self.assertEqual("sessionId" in c, not c["method"].startswith("Target."), c)

    def test_a_failed_attach_still_disposes_the_context(self):
        def handler(peer, msg):
            if msg["method"] == "Target.attachToTarget":
                peer.text({"id": msg["id"], "error": {"code": -32000, "message": "attach failed"}})
            else:
                target_handler(peer, msg)

        server = self.mock(handler)
        self.assertCode("remote", cdp.open_tab, server.ws_url, cdp.Allowlist([ALLOWED]), 5.0)
        self.assertEqual([c["params"] for c in server.find("Target.disposeBrowserContext")], [{"browserContextId": "CTX1"}])
        self.assertNotIn("Browser.close", server.methods())

    def test_each_tab_has_its_own_connection_and_context(self):
        server = self.mock()
        allow = cdp.Allowlist([ALLOWED])
        with cdp.open_tab(server.ws_url, allow, 5.0) as a, cdp.open_tab(server.ws_url, allow, 5.0) as b:
            self.assertNotEqual(a.context_id, b.context_id)
            self.assertNotEqual(a.session_id, b.session_id)
        self.assertEqual(server.upgrades, 2)
        self.assertEqual(len(server.find("Target.disposeBrowserContext")), 2)

    def test_the_tab_refuses_raw_navigation_and_target_methods(self):
        server = self.mock()
        with cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), 5.0) as tab:
            for method in ("Page.navigate", "Target.createTarget", "Target.closeTarget", "Browser.close"):
                self.assertCode("refused", tab.send, method, {"url": "http://evil.test/"})
            self.assertEqual(tab.send("DOM.getDocument"), {})
        self.assertEqual(server.find("Page.navigate"), [])

    def test_navigation_outside_the_allowlist_is_refused_before_the_wire(self):
        refused = [
            "http://evil.test/",
            "https://allowed.test/",
            "http://allowed.test:81/",
            "http://evil.test\\@allowed.test/",
            "http://allowed.test\\@evil.test/",
            "http://allowed.test.evil.test/",
            "http://allowed.test./",
            "http://allowed.test%2eevil.test/",
            "http://user@evil.test/",
            "http://allowed.test@evil.test/",
            " http://allowed.test/",
            "http://allowed.test/\nx",
            "http://allowed.test/\tx",
            "http://all" + chr(0xF6) + "wed.test/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "data:text/html,x",
            "about:blank",
            "http:allowed.test/",
            "http://allowed.test:99999/",
            "",
        ]
        server = self.mock()
        with cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), 5.0) as tab:
            for url in refused:
                with self.subTest(url=url):
                    self.assertCode("origin_refused", tab.navigate, url)
            self.assertEqual(server.find("Page.navigate"), [])
            for url in ("http://allowed.test/", "HTTP://ALLOWED.TEST/x", "http://allowed.test:80/a?b#c", "http://u:p@allowed.test/"):
                with self.subTest(url=url):
                    tab.navigate(url)
        self.assertEqual(len(server.find("Page.navigate")), 4)

    def test_allowlist_entries_must_be_bare_origins(self):
        for entries in ([], ["*"], ["allowed.test"], ["http://allowed.test/path"], ["http://u@allowed.test"],
                        ["http://allowed.test?q"], ["ftp://allowed.test"], ["http://allowed.test\\"]):
            with self.subTest(entries=entries):
                self.assertCode("usage", cdp.Allowlist, entries)
        allow = cdp.Allowlist(["https://Allowed.Test:443/", "http://127.0.0.1:8080", "http://[::1]:9"])
        self.assertTrue(allow.allows("https://allowed.test/x"))
        self.assertTrue(allow.allows("http://127.0.0.1:8080/"))
        self.assertTrue(allow.allows("http://[::1]:9/"))
        self.assertFalse(allow.allows("http://127.0.0.1:8081/"))
        self.assertFalse(allow.allows("http://[::1]:10/"))

    def test_the_recording_strips_credentials_and_drops_other_origins(self):
        server = self.mock()
        server.nav_events = [
            net_event("http://user:p%40ss@allowed.test:80/a?x=1#y"),
            net_event("HTTP://Allowed.TEST/B%2Fc?Q=%41@z", "POST"),
            net_event("http://evil.test/leak?c=secret-cookie"),
            net_event("http://allowed.test/other-session", session="S-OTHER"),
            net_event("data:text/plain,inline"),
        ]
        with cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), 5.0) as tab:
            tab.navigate(ALLOWED + "/")
            record = tab.recording()
        self.assertEqual(
            record["requests"],
            [
                {"method": "GET", "url": "http://allowed.test:80/a?x=1#y"},
                {"method": "POST", "url": "HTTP://Allowed.TEST/B%2Fc?Q=%41@z"},
            ],
        )
        self.assertEqual(record["excluded"], 2)
        text = json.dumps(record)
        for leak in ("evil", "secret", "user", "p%40ss", "other-session", "inline"):
            self.assertNotIn(leak, text)


class StripUserinfoTest(unittest.TestCase):
    def test_examples(self):
        cases = [
            ("http://u:p@h/x", "http://h/x"),
            ("http://u@h:8/x?y@z", "http://h:8/x?y@z"),
            ("http://h/p@q", "http://h/p@q"),
            ("https://a:b@c@h/", "https://h/"),
            ("http://h/", "http://h/"),
            ("data:text/plain,a@b", "data:text/plain,a@b"),
            ("HTTP://U:P@Host.Test/A%2F", "HTTP://Host.Test/A%2F"),
            ("ws://u:p@h/", "ws://h/"),
            ("http://u:p@h#frag@x", "http://h#frag@x"),
            ("http://u:p@h?q@r", "http://h?q@r"),
            ("http://u:p@h\\x@y", "http://h\\x@y"),
            ("//u:p@h/x", "//h/x"),
            ("mailto:u@h", "mailto:u@h"),
            ("x://u@h@a", "x://a"),
            ("not a url @ all", "not a url @ all"),
        ]
        for given, want in cases:
            with self.subTest(given=given):
                self.assertEqual(cdp.strip_userinfo(given), want)

    def test_property_only_the_userinfo_changes(self):
        seed = int(os.environ.get("CDP_PROPERTY_SEED", "0")) or random.SystemRandom().randrange(1, 2**32)
        rng = random.Random(seed)
        printable = [chr(c) for c in range(0x21, 0x7F)]
        user_chars = [c for c in printable if c not in "/?#\\"]
        host_chars = list("abcdefghijklmnopqrstuvwxyz0123456789.-:[]")
        for _ in range(2000):
            scheme = rng.choice(["http", "https", "ws", "HTTP", "x-y+z.1"])
            user = "".join(rng.choice(user_chars) for _ in range(rng.randrange(0, 12)))
            host = "".join(rng.choice(host_chars) for _ in range(rng.randrange(1, 12)))
            delimiter = rng.choice(["", "/", "?", "#", "\\"])
            tail = "".join(rng.choice(printable) for _ in range(rng.randrange(0, 30)))
            rest = delimiter + tail if delimiter else ""
            given = f"{scheme}://{user}@{host}{rest}"
            self.assertEqual(cdp.strip_userinfo(given), f"{scheme}://{host}{rest}", f"seed={seed} url={given!r}")
            plain = f"{scheme}://{host}{rest}"
            self.assertEqual(cdp.strip_userinfo(plain), plain, f"seed={seed} url={plain!r}")


class EndpointTest(CdpTestCase):
    def never(self):
        self.fail("the standalone Chrome must not start")

    def test_a_non_loopback_endpoint_is_refused(self):
        for url in (
            "ws://10.0.0.1:9222/devtools/browser/x",
            "ws://evil.test:9222/devtools/browser/x",
            "ws://127.0.0.1.evil.test:9222/x",
            "ws://user@127.0.0.1:9222/x",
            "wss://127.0.0.1:9222/x",
            "ftp://127.0.0.1:9222/",
            "ws://127.0.0.1/x",
            "ws://127.0.0.1:0/x",
            "ws://[::ffff:10.0.0.1]:9222/x",
            "ws://0.0.0.0:9222/x",
            "ws://127.0.0.1:9222\\@evil.test/x",
            "ws://127.1:9222/x",
            "ws://127.0.0.1:9222/x\r\nHost: evil.test",
        ):
            with self.subTest(url=url):
                self.assertCode(
                    "endpoint_refused", cdp.resolve_endpoint, url, env={}, horch="/nonexistent/horch", standalone=self.never
                )

    def test_resolution_order(self):
        server = self.mock()
        found = cdp.resolve_endpoint(server.ws_url, env={cdp.ENDPOINT_ENV: "ws://10.0.0.1:1/x"}, horch=None, standalone=self.never)
        self.assertEqual((found.ws_url, found.source), (server.ws_url, "explicit"))
        found = cdp.resolve_endpoint(None, env={cdp.ENDPOINT_ENV: server.ws_url}, horch="/nonexistent/horch", standalone=self.never)
        self.assertEqual((found.ws_url, found.source), (server.ws_url, "explicit"))
        found = cdp.resolve_endpoint(None, env={}, horch=None, standalone=lambda: server.ws_url)
        self.assertEqual((found.ws_url, found.source), (server.ws_url, "standalone"))

    def test_an_http_endpoint_resolves_through_json_version(self):
        server = self.mock()
        found = cdp.resolve_endpoint(server.http_url, env={}, horch=None, standalone=self.never)
        self.assertEqual(found.ws_url, server.ws_url)
        found = cdp.resolve_endpoint(f"http://localhost:{server.port}/", env={}, horch=None, standalone=self.never)
        self.assertEqual(found.ws_url, server.ws_url)

    def test_json_version_cannot_point_somewhere_else(self):
        for ws in ("ws://10.0.0.1:9222/devtools/browser/x", "ws://127.0.0.1:1/devtools/browser/x", "http://127.0.0.1:1/"):
            with self.subTest(ws=ws):
                server = self.mock(version_ws=ws)
                self.assertCode("endpoint_refused", cdp.resolve_endpoint, server.http_url, env={}, horch=None, standalone=self.never)

    def fake_horch(self, body: str) -> str:
        path = self.tmp / "horch"
        path.write_text("#!/bin/sh\n" + body + "\n")
        path.chmod(0o700)
        return str(path)

    def test_horch_browser_endpoint_is_used_when_horch_exists(self):
        server = self.mock()
        args = self.tmp / "args"
        horch = self.fake_horch(f"echo \"$@\" > '{args}'\nprintf '%s' '{json.dumps({'ws_url': server.ws_url, 'port': server.port})}'")
        found = cdp.resolve_endpoint(None, env={}, horch=horch, standalone=self.never)
        self.assertEqual((found.ws_url, found.source), (server.ws_url, "horch"))
        self.assertEqual(args.read_text().strip(), "browser endpoint --json")

    def test_a_failing_or_lying_horch_does_not_start_a_second_chrome(self):
        for body in ("echo boom >&2; exit 3", "printf 'not json'", "printf '{\"ws_url\": \"ws://10.0.0.1:1/x\"}'"):
            with self.subTest(body=body):
                with self.assertRaises(cdp.CdpError) as caught:
                    cdp.resolve_endpoint(None, env={}, horch=self.fake_horch(body), standalone=self.never)
                self.assertIn(caught.exception.code, ("endpoint", "endpoint_refused"))


class CliTest(CdpTestCase):
    def run_browser(self, *args: str, env: dict | None = None) -> subprocess.CompletedProcess:
        full = dict(os.environ)
        full["PATH"] = "/usr/bin:/bin"
        full.update(env or {})
        return subprocess.run(
            [sys.executable, "-I", "-B", "-c", CLI_SHIM, str(SCRIPTS), *args],
            capture_output=True,
            text=True,
            env=full,
            timeout=60,
        )

    def test_probe_prints_the_endpoint_and_the_browser(self):
        server = self.mock()
        done = self.run_browser("probe", "--endpoint", server.ws_url)
        self.assertEqual(done.returncode, 0, done.stderr)
        out = json.loads(done.stdout)
        self.assertEqual(out["source"], "explicit")
        self.assertEqual(out["ws_url"], server.ws_url)
        self.assertEqual(out["browser"], "Mock/1")

    def test_probe_reads_the_endpoint_variable(self):
        server = self.mock()
        done = self.run_browser("probe", env={cdp.ENDPOINT_ENV: server.http_url})
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(json.loads(done.stdout)["ws_url"], server.ws_url)

    def test_session_check_records_one_isolated_tab(self):
        server = self.mock()
        server.nav_events = [net_event("http://u:pw@allowed.test/api"), net_event("http://evil.test/x")]
        server.location = "http://u:pw@allowed.test/home"
        done = self.run_browser(
            "session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", ALLOWED + "/home"
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        out = json.loads(done.stdout)
        self.assertEqual(out["url"], "http://allowed.test/home")
        self.assertEqual(out["requests"], [{"method": "GET", "url": "http://allowed.test/api"}])
        self.assertEqual(out["excluded"], 1)
        self.assertTrue(out["disposed"])
        self.assertEqual(out["context_id"], "CTX1")
        self.assertNotIn("pw", done.stdout + done.stderr)
        self.assertEqual(len(server.find("Target.disposeBrowserContext")), 1)
        self.assertNotIn("Browser.close", server.methods())

    def test_session_check_refuses_an_origin_before_chrome(self):
        server = self.mock()
        done = self.run_browser(
            "session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", "http://evil.test/"
        )
        self.assertEqual(done.returncode, 2)
        self.assertIn("origin_refused", done.stderr)
        self.assertEqual(done.stdout, "")
        self.assertEqual(server.methods(), [])

    def test_session_check_fails_when_the_page_lands_outside_the_allowlist(self):
        server = self.mock()
        server.location = "http://evil.test/landed"
        done = self.run_browser(
            "session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", ALLOWED + "/"
        )
        self.assertEqual(done.returncode, 2)
        self.assertIn("origin_refused", done.stderr)
        self.assertEqual(len(server.find("Target.disposeBrowserContext")), 1)

    def test_a_non_loopback_endpoint_exits_2(self):
        done = self.run_browser("probe", "--endpoint", "ws://10.0.0.1:9222/devtools/browser/x")
        self.assertEqual(done.returncode, 2)
        self.assertIn("endpoint_refused", done.stderr)

    def test_an_unreachable_endpoint_exits_1(self):
        sock = socket.create_server(("127.0.0.1", 0))
        port = sock.getsockname()[1]
        sock.close()
        done = self.run_browser("probe", "--endpoint", f"ws://127.0.0.1:{port}/devtools/browser/x")
        self.assertEqual(done.returncode, 1, done.stderr)
        self.assertIn("unreachable", done.stderr)

    def test_stop_without_a_standalone_chrome_reports_false(self):
        done = self.run_browser("stop")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(json.loads(done.stdout), {"stopped": False})


PAGE = """<!doctype html><title>{name}</title><script>
document.cookie = "worker={name}; path=/";
document.cookie = "seen_{name}=1; path=/";
localStorage.setItem("worker", "{name}");
localStorage.setItem("seen_{name}", "1");
window.done = fetch("/api/{name}").then(r => r.text());
</script>"""


class FixtureHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        name = self.path.rsplit("/", 1)[-1]
        if self.path in ("/a", "/b"):
            body, kind = PAGE.format(name=name).encode(), "text/html"
        elif self.path in ("/api/a", "/api/b"):
            body, kind = json.dumps({"worker": name}).encode(), "application/json"
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class RealChromeTest(CdpTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.chrome = cdp.find_chrome(dict(os.environ, PATH=os.environ.get("PATH", "/usr/bin:/bin")))
        if self.chrome is None:
            if os.environ.get("APP_RECREATE_REQUIRE_CHROME") == "1":
                self.fail("APP_RECREATE_REQUIRE_CHROME=1 is set and no Google Chrome binary exists")
            self.skipTest("no Google Chrome binary on this host")
        site = http.server.ThreadingHTTPServer(("127.0.0.1", 0), FixtureHandler)
        threading.Thread(target=site.serve_forever, daemon=True).start()
        self.addCleanup(site.server_close)
        self.addCleanup(site.shutdown)
        self.origin = f"http://127.0.0.1:{site.server_address[1]}"

    def test_two_workers_share_one_chrome_without_leaks(self):
        state = self.tmp / "chrome"
        self.addCleanup(cdp.stop_standalone, state)
        ws_url = cdp.launch_standalone(state, self.chrome, 30.0)
        self.assertEqual(cdp.launch_standalone(state, self.chrome, 30.0), ws_url)
        allow = cdp.Allowlist([self.origin])
        barrier = threading.Barrier(2, timeout=60)
        results: dict[str, dict] = {}
        errors: list[BaseException] = []

        def worker(name: str) -> None:
            try:
                with cdp.open_tab(ws_url, allow, 30.0) as tab:
                    tab.navigate(f"{self.origin}/{name}")
                    tab.evaluate("window.done")
                    barrier.wait()
                    results[name] = {
                        "cookie": tab.evaluate("document.cookie"),
                        "storage": tab.evaluate("JSON.stringify(Object.assign({}, localStorage))"),
                        "recording": tab.recording(),
                        "context": tab.context_id,
                    }
                    barrier.wait()
                results[name]["disposed"] = tab.disposed
            except BaseException as e:
                errors.append(e)
                barrier.abort()

        threads = [threading.Thread(target=worker, args=(n,)) for n in ("a", "b")]
        for t in threads:
            t.start()
        for t in threads:
            t.join(120)
        self.assertEqual(errors, [])
        for name in ("a", "b"):
            got = results[name]
            self.assertEqual(sorted(got["cookie"].split("; ")), sorted([f"worker={name}", f"seen_{name}=1"]))
            self.assertEqual(json.loads(got["storage"]), {"worker": name, f"seen_{name}": "1"})
            paths = {r["url"][len(self.origin):] for r in got["recording"]["requests"]}
            self.assertTrue({f"/{name}", f"/api/{name}"} <= paths, paths)
            self.assertTrue(paths <= {f"/{name}", f"/api/{name}", "/favicon.ico"}, paths)
            self.assertTrue(got["disposed"])
        self.assertNotEqual(results["a"]["context"], results["b"]["context"])
        self.assertEqual(cdp.browser_version(ws_url, 5.0).get("webSocketDebuggerUrl"), ws_url)
        with cdp.connect(ws_url, 10.0) as conn:
            contexts = conn.send("Target.getBrowserContexts").get("browserContextIds", [])
        self.assertNotIn(results["a"]["context"], contexts)
        self.assertNotIn(results["b"]["context"], contexts)
        self.assertTrue(cdp.stop_standalone(state))
        self.assertCode("unreachable", cdp.browser_version, ws_url, 2.0)


if __name__ == "__main__":
    unittest.main()
