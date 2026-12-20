from __future__ import annotations

import base64
import hashlib
import http.server
import json
import os
import random
import select
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest import mock

from base import INTAKE_SCRIPTS, RecreateTestCase
from intakelib.recreate import cdp

GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
ALLOWED = "http://allowed.test"
NO_HORCH_PATH = "/usr/bin:/bin"
HANG_LIMIT = 120.0
UPGRADE = "Upgrade: websocket\r\nConnection: Upgrade\r\n"
DOCUMENT_PATTERN = {"urlPattern": "*", "requestStage": "Request", "resourceType": "Document"}
FAKE_CHROME = """#!{python}
import os, sys, time
from pathlib import Path
log = Path(os.environ["FAKE_CHROME_LOG"])
with log.open("a") as out:
    out.write(str(os.getpid()) + "\\n")
print("fake chrome starts", flush=True)
if len(log.read_text().split()) <= int(os.environ.get("FAKE_CHROME_FAILS", "0")):
    sys.exit(3)
time.sleep(float(os.environ.get("FAKE_CHROME_DELAY", "0")))
profile = next(a.split("=", 1)[1] for a in sys.argv if a.startswith("--user-data-dir="))
Path(profile, "DevToolsActivePort").write_text(os.environ["FAKE_CHROME_PORT"] + "\\n/devtools/browser/mock\\n")
time.sleep(600)
"""
LAUNCH = (
    "import sys; from pathlib import Path; sys.path.insert(0, sys.argv[3]); from intakelib.recreate import cdp; "
    "print(cdp.launch_standalone(Path(sys.argv[1]), sys.argv[2], 10.0))"
)


def running(pid: int) -> bool:
    done = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True)
    state = done.stdout.strip()
    return bool(state) and not state.startswith("Z")


def kill_fake(pid: int) -> None:
    done = subprocess.run(["ps", "-ww", "-o", "command=", "-p", str(pid)], capture_output=True, text=True)
    if "fake-chrome" in done.stdout:
        try:
            os.killpg(pid, signal.SIGKILL)
        except OSError:
            pass


def gone_pid() -> int:
    proc = subprocess.Popen(["/usr/bin/true"])
    proc.wait()
    return proc.pid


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


def escaped(tab) -> bool:
    try:
        tab.evaluate("1")
    except cdp.CdpError as e:
        return e.code == "page_escaped"
    return False


def wait_for(cond, timeout: float = 5.0) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if cond():
            return True
        time.sleep(0.01)
    return cond()


def log_tail(path: Path) -> str:
    return path.read_text(errors="replace")[-4000:] if path.is_file() else ""


class ContendedLock:
    def __init__(self):
        self.lock = threading.Lock()
        self.contended = threading.Event()

    def acquire(self, timeout: float = -1) -> bool:
        if self.lock.locked():
            self.contended.set()
        return self.lock.acquire(timeout=timeout)

    def release(self) -> None:
        self.lock.release()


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

    def send(self, data: bytes) -> bool:
        with self.lock:
            try:
                self.sock.sendall(data)
            except OSError:
                return False
        return True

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
        loaded(peer, msg, "L1")
    elif method == "Runtime.evaluate":
        value = server.popups_blocked if msg["params"]["expression"] == cdp.POPUP_PROBE else server.location
        peer.reply(msg, {"result": {"value": value}})
    else:
        peer.reply(msg, {})


def loaded(peer: Peer, msg: dict, loader: str, frame_id: str = "F1") -> None:
    peer.event("Page.loadEventFired", {"timestamp": 1.0}, msg.get("sessionId"))
    peer.event("Page.lifecycleEvent", {"frameId": frame_id, "loaderId": loader, "name": "load"}, msg.get("sessionId"))


def net_event(url: str, method: str = "GET", session: str | None = None) -> tuple:
    return (session, {"requestId": url, "request": {"url": url, "method": method, "headers": {}}})


class MockCdp:
    def __init__(self, handler=None, *, version_ws: str | None = None, bad_accept: bool = False,
                 upgrade: str = UPGRADE, split_upgrade: bool = False, stall: bool = False):
        self.handler = handler or target_handler
        self.version_ws = version_ws
        self.bad_accept = bad_accept
        self.upgrade = upgrade
        self.split_upgrade = split_upgrade
        self.stall = stall
        self.stopped = threading.Event()
        self.commands: list[dict] = []
        self.client_frames: list[tuple] = []
        self.closes: list[bytes] = []
        self.pongs: list[bytes] = []
        self.requests: list[str] = []
        self.upgrades = 0
        self.contexts = 0
        self.nav_events: list[tuple] = []
        self.location = ALLOWED + "/"
        self.popups_blocked: object = True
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
        self.stopped.set()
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
        reply = f"HTTP/1.1 101 Switching Protocols\r\n{self.upgrade}Sec-WebSocket-Accept: {accept}\r\n\r\n".encode()
        if self.split_upgrade:
            sock.sendall(reply[:30])
            time.sleep(0.1)
            reply = reply[30:]
        sock.sendall(reply)
        peer = Peer(self, sock, rest)
        with self.lock:
            self.upgrades += 1
            self.peers.append(peer)
        if self.stall:
            self.stopped.wait()
            return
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
                with self.lock:
                    self.closes.append(data)
                peer.send(frame(0x8, data[:2]))
                return
            elif opcode == 0x1:
                msg = json.loads(data.decode())
                with self.lock:
                    self.commands.append(msg)
                self.handler(peer, msg)


class CdpTestCase(RecreateTestCase):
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

    def raw_server(self, data: bytes, gap: float = 0.0) -> int:
        listener = socket.create_server(("127.0.0.1", 0))
        self.addCleanup(listener.close)

        def serve():
            try:
                sock, _ = listener.accept()
            except OSError:
                return
            with sock:
                sock.recv(65536)
                chunks = [data[i:i + 1] for i in range(len(data))] if gap else [data]
                for chunk in chunks:
                    if not self._push(sock, chunk):
                        return
                    time.sleep(gap)

        threading.Thread(target=serve, daemon=True).start()
        return listener.getsockname()[1]

    @staticmethod
    def _push(sock: socket.socket, chunk: bytes) -> bool:
        try:
            sock.sendall(chunk)
        except OSError:
            return False
        return True

    def in_thread(self, fn, limit: float = 10.0) -> dict:
        outcome: dict = {}

        def call():
            start = time.monotonic()
            try:
                outcome["value"] = fn()
            except cdp.CdpError as e:
                outcome["code"] = e.code
            outcome["seconds"] = time.monotonic() - start

        worker = threading.Thread(target=call, daemon=True)
        worker.start()
        worker.join(limit)
        self.assertFalse(worker.is_alive(), f"the call did not return in {limit} s")
        return outcome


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
        pads = []

        def handler(peer, msg):
            size = msg["params"]["size"]
            base = len(json.dumps({"id": msg["id"], "result": {"size": size, "pad": ""}}))
            body = json.dumps({"id": msg["id"], "result": {"size": size, "pad": "x" * (size - base)}})
            pads.append(size - base)
            peer.text(body)

        conn = self.connect(self.mock(handler))
        sizes = [125, 126, 65535, 65536, 70000]
        got = []
        for size in sizes:
            with self.subTest(size=size):
                reply = conn.send("Pad", {"size": size})
                self.assertEqual(reply["size"], size)
                self.assertTrue(set(reply["pad"]) == {"x"})
                got.append(len(reply["pad"]))
        self.assertEqual(got, pads)

    def test_the_message_cap_stays_at_most_64_mib(self):
        self.assertLessEqual(cdp.MAX_MESSAGE, 64 * 1024 * 1024)

    def test_client_frames_are_masked_in_each_length_form(self):
        server = self.mock()
        conn = self.connect(server)
        for size in (10, 200, 70000):
            conn.send("Echo", {"pad": "y" * size})
        texts = [f for f in server.client_frames if f[0] == 0x1]
        self.assertEqual(len(texts), 3)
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
        server = self.mock(lambda peer, msg: peer.send(frame(0x8, (1001).to_bytes(2, "big") + b"bye")))
        conn = self.connect(server)
        self.assertCode("closed", conn.send, "Bye")
        self.assertTrue(wait_for(lambda: server.closes))
        self.assertEqual(server.closes[0], (1001).to_bytes(2, "big"))

    def test_the_handshake_accepts_a_split_reply_and_refuses_bad_upgrades(self):
        conn = self.connect(self.mock(split_upgrade=True))
        self.assertEqual(conn.send("Echo"), {})
        bad = {
            "wrong upgrade token": "Upgrade: h2c\r\nConnection: Upgrade\r\n",
            "no connection token": "Upgrade: websocket\r\nConnection: keep-alive\r\n",
            "unasked extension": UPGRADE + "Sec-WebSocket-Extensions: permessage-deflate\r\n",
            "unasked subprotocol": UPGRADE + "Sec-WebSocket-Protocol: chat\r\n",
        }
        for name, upgrade in bad.items():
            with self.subTest(name):
                self.assertCode("protocol", cdp.connect, self.mock(upgrade=upgrade).ws_url, 5.0)

    def test_nonminimal_lengths_and_bad_close_frames_are_protocol_errors(self):
        cases = {
            "16-bit form for 5 bytes": bytes([0x81, 126]) + (5).to_bytes(2, "big") + b"{}   ",
            "64-bit form for 200 bytes": bytes([0x81, 127]) + (200).to_bytes(8, "big") + b"{}" + b" " * 198,
            "close with 1 byte": frame(0x8, b"\x03"),
            "close code 1005": frame(0x8, (1005).to_bytes(2, "big")),
            "close code 999": frame(0x8, (999).to_bytes(2, "big")),
            "close reason not utf-8": frame(0x8, (1000).to_bytes(2, "big") + b"\xff"),
        }
        for name, raw in cases.items():
            with self.subTest(name):
                server = self.mock(lambda peer, msg, raw=raw: peer.send(raw))
                conn = self.connect(server)
                self.assertCode("protocol", conn.send, "Bad", timeout=5.0)
                if raw[0] == 0x88:
                    self.assertTrue(wait_for(lambda: server.closes))
                    self.assertEqual(server.closes[0], (1002).to_bytes(2, "big"))

    def test_the_close_reply_waits_for_a_write_that_holds_the_socket(self):
        real = cdp._send_all
        spy = ContendedLock()

        def hold_after_text(sock, data, deadline):
            real(sock, data, deadline)
            if data[0] == 0x81:
                self.assertTrue(spy.contended.wait(5.0))
                time.sleep(0.2)

        cases = [(1001, "closed", 1001), (1005, "protocol", 1002)]
        for sent, code, reply in cases:
            with self.subTest(sent=sent), mock.patch.object(cdp, "_send_all", hold_after_text):
                spy.contended.clear()
                server = self.mock(lambda peer, msg, sent=sent: peer.send(frame(0x8, sent.to_bytes(2, "big"))))
                conn = self.connect(server)
                conn._ws._write = spy
                self.assertCode(code, conn.send, "Bye", timeout=5.0)
                self.assertTrue(wait_for(lambda: server.closes))
                self.assertEqual(server.closes[0], reply.to_bytes(2, "big"))

    def test_empty_continuation_frames_cannot_grow_a_message_without_bound(self):
        raw = frame(0x1, b"{", fin=False) + frame(0x0, b"", fin=False) * 100_000
        conn = self.connect(self.mock(lambda peer, msg: peer.send(raw)))
        self.assertCode("protocol", conn.send, "Bad", timeout=10.0)

    def test_an_unfinished_message_has_a_time_limit(self):
        conn = self.connect(self.mock(lambda peer, msg: peer.send(frame(0x1, b"{", fin=False))))
        with mock.patch.object(cdp, "MESSAGE_TIME", 0.3, create=True):
            outcome = self.in_thread(lambda: conn.send("Slow", timeout=8.0))
        self.assertEqual(outcome.get("code"), "timeout")
        self.assertLess(outcome["seconds"], 3.0)
        self.assertCode("closed", conn.send, "After")

    def test_a_partial_first_header_has_a_time_limit(self):
        conn = self.connect(self.mock(lambda peer, msg: peer.send(b"\x81")))
        with mock.patch.object(cdp, "MESSAGE_TIME", 0.3, create=True):
            outcome = self.in_thread(lambda: conn.send("Slow", timeout=8.0))
        self.assertEqual(outcome.get("code"), "timeout")
        self.assertLess(outcome["seconds"], 3.0)
        self.assertCode("closed", conn.send, "After")

    def test_a_blocked_write_stops_at_the_command_deadline(self):
        conn = self.connect(self.mock(stall=True))
        outcome = self.in_thread(lambda: conn.send("Big", {"pad": "x" * (32 * 1024 * 1024)}, timeout=0.5))
        self.assertEqual(outcome.get("code"), "timeout")
        self.assertLess(outcome["seconds"], 3.0)

    def test_a_socket_wait_ends_when_another_thread_closes_the_socket(self):
        for flag, deadline in ((select.POLLIN, None), (select.POLLOUT, time.monotonic() + 30.0)):
            with self.subTest(flag=flag):
                ours, peer = socket.socketpair()
                self.addCleanup(peer.close)
                self.addCleanup(ours.close)
                ours.setblocking(False)
                while flag == select.POLLOUT and select.select([], [ours], [], 0)[1]:
                    ours.send(b"x" * 65536)
                threading.Timer(0.2, ours.close).start()
                outcome = self.in_thread(lambda: cdp._await_io(ours, flag, deadline), 5.0)
                self.assertEqual(outcome.get("code"), "closed")
                self.assertLess(outcome["seconds"], 2.0)

    def test_a_socket_wait_on_a_descriptor_closed_under_the_socket_is_closed(self):
        for flag in (select.POLLIN, select.POLLOUT):
            with self.subTest(flag=flag):
                ours, peer = socket.socketpair()
                self.addCleanup(peer.close)
                os.close(ours.fileno())
                self.addCleanup(ours.detach)
                outcome = self.in_thread(lambda: cdp._await_io(ours, flag, None), 5.0)
                self.assertEqual(outcome.get("code"), "closed")
                self.assertLess(outcome["seconds"], 1.0)

    def test_close_does_not_wait_for_a_blocked_writer(self):
        conn = self.connect(self.mock(stall=True), timeout=30.0)
        codes = []

        def write():
            try:
                conn.send("Big", {"pad": "x" * (32 * 1024 * 1024)})
            except cdp.CdpError as e:
                codes.append(e.code)

        writer = threading.Thread(target=write, daemon=True)
        writer.start()
        time.sleep(0.5)
        outcome = self.in_thread(conn.close, 5.0)
        self.assertLess(outcome["seconds"], 3.0)
        writer.join(10)
        self.assertFalse(writer.is_alive())
        self.assertEqual(codes, ["closed"])

    def test_a_trickling_endpoint_cannot_stretch_the_step_deadline(self):
        head = b"HTTP/1.1 200 OK\r\n" + b"X-Pad: y\r\n" * 10
        for name, call in {
            "discovery": lambda port: cdp.http_get_json(f"http://127.0.0.1:{port}/json/version", 0.5),
            "upgrade": lambda port: cdp.connect(f"ws://127.0.0.1:{port}/devtools/browser/x", 0.5),
        }.items():
            with self.subTest(name):
                port = self.raw_server(head, gap=0.05)
                outcome = self.in_thread(lambda: call(port))
                self.assertEqual(outcome.get("code"), "timeout")
                self.assertLess(outcome["seconds"], 2.0)

    def test_http_lengths_and_header_sizes_fail_as_cdp_errors(self):
        long_head = b"HTTP/1.1 200 OK\r\nX-Pad: " + b"a" * (17 * 1024) + b"\r\nContent-Length: 2\r\n\r\n{}"
        cases = {
            "latin-1 digit length": (b"HTTP/1.1 200 OK\r\nContent-Length: \xb2\r\n\r\n{}", "http"),
            "length with 13 digits": (b"HTTP/1.1 200 OK\r\nContent-Length: 0000000000002\r\n\r\n{}", "http"),
            "header over 16 KiB in 1 read": (long_head, "protocol"),
            "2 lengths": (b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nContent-Length: 2\r\n\r\n{}{\"a\":1}", "protocol"),
            "2 equal lengths": (b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\ncontent-length: 2\r\n\r\n{}", "protocol"),
        }
        for name, (data, code) in cases.items():
            with self.subTest(name):
                port = self.raw_server(data)
                self.assertCode(code, cdp.http_get_json, f"http://127.0.0.1:{port}/json/version", 5.0)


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
        self.assertEqual(err.message, "Fail: no (-32000)")
        self.assertCode("remote", conn.send, "Fail")

    def test_a_reply_needs_exactly_one_valid_result_or_error(self):
        cases = {
            "neither": {},
            "both": {"result": {}, "error": {"code": -1, "message": "x"}},
            "error is a string": {"error": "x"},
            "error without a code": {"error": {"message": "x"}},
            "result is a list": {"result": []},
        }
        for name, extra in cases.items():
            with self.subTest(name):
                conn = self.connect(self.mock(lambda peer, msg, extra=extra: peer.text({"id": msg["id"], **extra})))
                self.assertCode("protocol", conn.send, "Odd")

    def test_strict_json_refuses_constants_and_duplicate_keys(self):
        cases = {
            "NaN": '{"id": %d, "result": {"a": NaN}}',
            "Infinity": '{"id": %d, "result": {"a": -Infinity}}',
            "duplicate key": '{"id": %d, "result": {}, "result": {"b": 1}}',
        }
        for name, text in cases.items():
            with self.subTest(name):
                conn = self.connect(self.mock(lambda peer, msg, text=text: peer.text(text % msg["id"])))
                self.assertCode("protocol", conn.send, "Odd")

    def test_the_event_queue_has_a_byte_budget(self):
        def handler(peer, msg):
            for _ in range(3):
                peer.event("Big", {"pad": "x" * 1_200_000})
            peer.reply(msg, {})

        conn = self.connect(self.mock(handler))
        sub = conn.subscribe(None)
        with mock.patch.object(cdp, "MAX_QUEUED_BYTES", 3_000_000, create=True):
            conn.send("Go")
        self.assertEqual(len(sub.drain()), 2)
        self.assertEqual(sub.dropped, 1)

    def test_the_event_queue_counts_wire_bytes_not_characters(self):
        big = '{"method": "Big", "params": {"pad": "' + chr(0xE9) * 600_000 + '"}}'

        def handler(peer, msg):
            for _ in range(3):
                peer.text(big)
            peer.reply(msg, {})

        conn = self.connect(self.mock(handler))
        sub = conn.subscribe(None)
        with mock.patch.object(cdp, "MAX_QUEUED_BYTES", 2_000_000, create=True):
            conn.send("Go")
        self.assertEqual(len(sub.drain()), 1)
        self.assertEqual(sub.dropped, 2)

    def test_an_event_wait_accepts_a_timeout_above_the_thread_limit(self):
        waiting = threading.Event()

        def handler(peer, msg):
            peer.reply(msg, {})
            if waiting.wait(5.0):
                peer.event("Late", {})

        conn = self.connect(self.mock(handler))
        sub = conn.subscribe(None)
        real_wait = sub._cond.wait

        def wait(timeout=None):
            waiting.set()
            return real_wait(timeout)

        sub._cond.wait = wait
        conn.send("Go")
        outcome = self.in_thread(lambda: sub.get(1e10))
        self.assertEqual(outcome.get("value", {}).get("method"), "Late", outcome)

    def test_remote_diagnostics_reach_the_caller_uncut(self):
        secret = "s3cr3t-" + "k" * 40
        text = "x" * 180 + secret + "y" * 300

        def handler(peer, msg):
            if msg["method"] == "Fail":
                peer.text({"id": msg["id"], "error": {"code": -32000, "message": text}})
            elif msg["method"] == "Runtime.evaluate":
                peer.reply(msg, {"exceptionDetails": {"text": text}})
            elif msg["method"] == "Page.navigate":
                peer.reply(msg, {"frameId": "F1", "loaderId": "L1", "errorText": text})
            else:
                target_handler(peer, msg)

        server = self.mock(handler)
        self.assertIn(secret, self.assertCode("remote", self.connect(server).send, "Fail").message)
        with cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), 5.0) as tab:
            self.assertIn(secret, self.assertCode("script", tab.evaluate, "1").message)
            self.assertIn(secret, self.assertCode("navigation", tab.navigate, ALLOWED + "/").message)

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

    def test_the_recording_keeps_at_most_max_requests(self):
        server = self.mock()
        server.nav_events = [net_event(f"{ALLOWED}/r{i}") for i in range(5)]
        with mock.patch.object(cdp, "MAX_REQUESTS", 3, create=True):
            with cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), 5.0) as tab:
                tab.navigate(ALLOWED + "/")
                record = tab.recording()
        self.assertEqual([r["url"] for r in record["requests"]], [f"{ALLOWED}/r{i}" for i in range(3)])
        self.assertEqual(record["dropped"], 2)

    def test_the_recording_keeps_a_url_byte_budget_across_drains(self):
        server = self.mock()
        server.nav_events = [net_event(f"{ALLOWED}/{i}" + "a" * 1000) for i in range(2)]
        with mock.patch.object(cdp, "MAX_REQUEST_BYTES", 2500, create=True):
            with cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), 5.0) as tab:
                tab.navigate(ALLOWED + "/")
                first = tab.recording()
                tab.navigate(ALLOWED + "/")
                record = tab.recording()
        self.assertEqual(len(first["requests"]), 2)
        self.assertEqual(len(record["requests"]), 2)
        self.assertLessEqual(sum(len(r["url"].encode()) for r in record["requests"]), 2500)
        self.assertEqual(record["dropped"], 2)

    def test_a_dispose_reply_without_a_result_is_not_an_acknowledgement(self):
        def handler(peer, msg):
            if msg["method"] == "Target.disposeBrowserContext":
                peer.text({"id": msg["id"]})
            else:
                target_handler(peer, msg)

        with cdp.open_tab(self.mock(handler).ws_url, cdp.Allowlist([ALLOWED]), 5.0) as tab:
            pass
        self.assertFalse(tab.disposed)

    def test_equivalent_ipv6_spellings_are_one_origin(self):
        allow = cdp.Allowlist(["http://[0:0:0:0:0:0:0:1]:9"])
        self.assertTrue(allow.allows("http://[::1]:9/x"))
        self.assertTrue(cdp.Allowlist(["http://[::1]:9"]).allows("http://[0::0:1]:9/"))
        self.assertFalse(allow.allows("http://[::2]:9/"))

    def test_the_canonical_origin_has_the_browser_form(self):
        cases = {
            "http://[0:0:0:0:0:0:0:1]:8080/x": "http://[::1]:8080",
            "HTTP://Allowed.Test:80/a?b": "http://allowed.test",
            "https://h.test:443": "https://h.test",
            "http://h.test:8080/": "http://h.test:8080",
            "http://u:p@[0::0:1]/": "http://[::1]",
        }
        for given, want in cases.items():
            with self.subTest(given=given):
                self.assertEqual(cdp.canonical_origin(given), want)
        for bad in ("ftp://h.test/", "http://[bad/", "not a url"):
            with self.subTest(bad=bad):
                self.assertIsNone(cdp.canonical_origin(bad))
        err = self.assertCode("origin_refused", cdp.Allowlist([ALLOWED]).check, "http://[0:0:0:0:0:0:0:2]:80/x")
        self.assertIn("http://[::2] is not", err.message)

    def test_diagnostics_never_echo_url_credentials(self):
        for entry in ("http://user:hunter2@allowed.test", "http://user:hunter2", "http://user:hunter2@allowed.test/p"):
            with self.subTest(entry=entry):
                err = self.assertCode("usage", cdp.Allowlist, [entry])
                self.assertNotIn("hunter2", str(err))
                self.assertNotIn("user", str(err))
        allow = cdp.Allowlist([ALLOWED])
        for url in ("http://u:hunter2@evil.test/", "http://u:hunter2@[bad/", "http://u:hunter2@evil.test:99999/",
                    "http://u:hunter2@evil.test\\x"):
            with self.subTest(url=url):
                err = self.assertCode("origin_refused", allow.check, url)
                self.assertNotIn("hunter2", str(err))


class SeenTab(cdp.Tab):
    def __init__(self, *args):
        super().__init__(*args)
        self.paused: list[str] = []

    def _observe(self, event: dict) -> None:
        super()._observe(event)
        if event.get("method") == "Fetch.requestPaused":
            self.paused.append(event["params"]["requestId"])


def fetch_handler(peer: Peer, msg: dict) -> None:
    server = peer.server
    method = msg["method"]
    if method == "Page.navigate":
        server.held.append((peer, msg))
        paused = {"requestId": "I1", "request": {"url": server.paused_url, "method": "GET"}, "resourceType": "Document"}
        peer.event("Fetch.requestPaused", paused, msg.get("sessionId"))
    elif method in ("Fetch.failRequest", "Fetch.continueRequest"):
        peer.reply(msg, {})
        held, nav = server.held.pop()
        blocked = {"errorText": "net::ERR_BLOCKED_BY_CLIENT"} if method == "Fetch.failRequest" else {}
        held.reply(nav, {"frameId": "F1", "loaderId": "L1", **blocked})
        if not blocked:
            loaded(held, nav, "L1")
    else:
        target_handler(peer, msg)


class NavigationTest(CdpTestCase):
    def tab(self, server: MockCdp, timeout: float = 5.0) -> cdp.Tab:
        tab = cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), timeout)
        self.addCleanup(tab.close)
        return tab

    def test_document_requests_are_held_until_the_client_allows_them(self):
        server = self.mock(fetch_handler)
        server.paused_url = "http://evil.test/landed"
        tab = self.tab(server)
        self.assertCode("origin_refused", tab.navigate, ALLOWED + "/redirect")
        failed = server.find("Fetch.failRequest")
        self.assertEqual([c["params"] for c in failed], [{"requestId": "I1", "errorReason": "BlockedByClient"}])
        self.assertEqual(server.find("Fetch.continueRequest"), [])
        enable = server.find("Fetch.enable")
        self.assertEqual([c["params"] for c in enable], [{"patterns": [DOCUMENT_PATTERN]}])
        self.assertEqual(enable[0]["sessionId"], tab.session_id)
        self.assertLess(server.methods().index("Fetch.enable"), server.methods().index("Page.navigate"))

    def test_a_refusal_is_counted_when_the_event_queue_drops_its_event(self):
        server = self.mock(fetch_handler)
        server.paused_url = "http://evil.test/landed"
        with mock.patch.object(cdp, "MAX_EVENTS", 0):
            tab = self.tab(server)
            self.assertCode("origin_refused", tab.navigate, ALLOWED + "/redirect")
            record = tab.recording()
        self.assertEqual(record["blocked"], 1)
        self.assertGreaterEqual(record["dropped"], 1)
        self.assertEqual(len(server.find("Fetch.failRequest")), 1)

    def test_an_allowed_document_request_continues(self):
        server = self.mock(fetch_handler)
        server.paused_url = ALLOWED + "/next"
        tab = self.tab(server)
        tab.navigate(ALLOWED + "/start")
        self.assertEqual([c["params"] for c in server.find("Fetch.continueRequest")], [{"requestId": "I1"}])
        self.assertEqual(server.find("Fetch.failRequest"), [])

    def test_the_tab_accepts_its_own_interception_pattern_without_a_second_command(self):
        server = self.mock()
        tab = self.tab(server)
        before = len(server.commands)
        self.assertEqual(tab.send("Fetch.enable", {"patterns": [dict(reversed(DOCUMENT_PATTERN.items()))]}), {})
        tab.evaluate("1")
        self.assertEqual(server.methods()[before:], ["Runtime.evaluate"])

    def test_a_held_request_also_reaches_the_tab_events(self):
        server = self.mock(fetch_handler)
        server.paused_url = ALLOWED + "/next"
        tab = SeenTab(cdp.connect(server.ws_url, 5.0), cdp.Allowlist([ALLOWED]), 5.0)
        self.addCleanup(tab.close)
        tab._open()
        tab.navigate(ALLOWED + "/start")
        self.assertEqual([c["params"] for c in server.find("Fetch.continueRequest")], [{"requestId": "I1"}])
        self.assertEqual(tab.paused, ["I1"])

    def test_the_tab_refuses_methods_that_give_a_user_gesture_or_change_interception(self):
        server = self.mock()
        tab = self.tab(server)
        before = len(server.commands)
        for method, params in (
            ("Input.dispatchMouseEvent", {"type": "mousePressed", "x": 1, "y": 1}),
            ("Input.insertText", {"text": "x"}),
            ("Fetch.disable", {}),
            ("Fetch.enable", {"patterns": []}),
            ("Fetch.enable", {"patterns": [{**DOCUMENT_PATTERN, "urlPattern": "http://allowed.test/*"}]}),
            ("Fetch.enable", {"patterns": [DOCUMENT_PATTERN], "handleAuthRequests": True}),
            ("Runtime.evaluate", {"expression": "1", "userGesture": True}),
            ("Runtime.callFunctionOn", {"functionDeclaration": "()=>1", "userGesture": True}),
        ):
            with self.subTest(method=method):
                self.assertCode("refused", tab.send, method, params)
        self.assertEqual(len(server.commands), before)

    def popup_server(self, close) -> MockCdp:
        def handler(peer, msg):
            if msg["method"] == "Target.closeTarget":
                close(peer, msg)
                return
            if msg["method"] == "Page.navigate":
                for target, context in (("POP", "CTX1"), ("OTHER", "CTX9"), ("T-CTX1", "CTX1"), ("POP", "CTX1")):
                    info = {"targetId": target, "type": "page", "browserContextId": context, "url": "http://evil.test/"}
                    peer.event("Target.targetCreated", {"targetInfo": info})
            target_handler(peer, msg)

        return self.mock(handler)

    @staticmethod
    def close_and_destroy(peer, msg):
        peer.event("Target.targetDestroyed", {"targetId": msg["params"]["targetId"]})
        peer.reply(msg, {"success": True})

    def test_an_extra_page_fails_the_tab_after_a_confirmed_close(self):
        server = self.popup_server(self.close_and_destroy)
        tab = self.tab(server)
        self.assertEqual([c["params"] for c in server.find("Target.setDiscoverTargets")], [{"discover": True}])
        error = self.assertCode("page_escaped", tab.navigate, ALLOWED + "/")
        self.assertIn("1 closed, 0 not closed", error.message)
        self.assertEqual([c["params"] for c in server.find("Target.closeTarget")], [{"targetId": "POP"}])
        before = len(server.commands)
        self.assertCode("page_escaped", tab.evaluate, "1")
        self.assertCode("page_escaped", tab.send, "DOM.getDocument")
        self.assertCode("page_escaped", tab.recording)
        self.assertEqual(len(server.commands), before)

    def test_a_close_without_confirmation_is_not_counted_as_closed(self):
        closes = {
            "error": lambda peer, msg: peer.text({"id": msg["id"], "error": {"code": -32000, "message": "No target"}}),
            "false": lambda peer, msg: peer.reply(msg, {"success": False}),
            "silent": lambda peer, msg: None,
            "empty": lambda peer, msg: peer.reply(msg, {}),
            "acknowledged": lambda peer, msg: peer.reply(msg, {"success": True}),
            "other target": lambda peer, msg: (peer.event("Target.targetDestroyed", {"targetId": "OTHER"}),
                                               peer.reply(msg, {"success": True})),
        }
        for name, close in closes.items():
            with self.subTest(name):
                tab = self.tab(self.popup_server(close), timeout=1.0)
                error = self.assertCode("page_escaped", tab.navigate, ALLOWED + "/")
                self.assertIn("0 closed, 1 not closed", error.message)

    def test_a_navigation_reply_needs_a_frame_and_a_text_loader(self):
        for reply in ({}, {"loaderId": "L1"}, {"frameId": "", "loaderId": "L1"}, {"frameId": "F1", "loaderId": 7},
                      {"frameId": "F1", "loaderId": ""}, {"frameId": 3}):
            def handler(peer, msg, reply=reply):
                if msg["method"] == "Page.navigate":
                    peer.reply(msg, reply)
                else:
                    target_handler(peer, msg)

            with self.subTest(reply=reply):
                tab = self.tab(self.mock(handler), timeout=1.0)
                self.assertCode("protocol", tab.navigate, ALLOWED + "/")

    def test_a_full_event_queue_does_not_lose_the_load_signal(self):
        def handler(peer, msg):
            if msg["method"] == "Page.navigate":
                peer.event("Noise", {}, msg["sessionId"])
                loaded(peer, msg, "L1")
                peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
            else:
                target_handler(peer, msg)

        with mock.patch.object(cdp, "MAX_EVENTS", 1):
            tab = self.tab(self.mock(handler), timeout=2.0)
            outcome = self.in_thread(lambda: tab.navigate(ALLOWED + "/"))
            self.assertNotIn("code", outcome)
            self.assertLess(outcome["seconds"], 1.5)
            self.assertEqual(tab.recording()["dropped"], 2)

    def test_a_lost_signal_fails_the_navigation_even_after_a_matching_load(self):
        def handler(peer, msg):
            if msg["method"] == "Page.navigate":
                loaded(peer, msg, "L1")
                peer.event("Page.frameNavigated", {"frame": {"id": "F1", "loaderId": "L2"}}, msg["sessionId"])
                peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
            else:
                target_handler(peer, msg)

        with mock.patch.object(cdp, "MAX_SIGNALS", 1):
            tab = self.tab(self.mock(handler), timeout=2.0)
            error = self.assertCode("navigation", tab.navigate, ALLOWED + "/")
        self.assertIn("lost", error.message)

    def test_a_signal_keeps_only_its_frame_and_loader(self):
        signals = cdp._Signals()
        big = {"id": "F1", "loaderId": "L2", "url": ALLOWED + "/" + "u" * 1_000_000}
        signals.push({"method": "Page.frameNavigated", "params": {"frame": big}})
        signals.push({"method": "Page.lifecycleEvent", "params": {"frameId": "F" * 300, "loaderId": "L2", "name": "load"}})
        signals.push({"method": "Page.lifecycleEvent", "params": {"frameId": "F1", "loaderId": "L2", "name": "init"}})
        until = time.monotonic() + 1.0
        self.assertEqual([signals.next(until), signals.next(until)], [("commit", "F1", "L2"), ("load", None, "L2")])
        self.assertIsNone(signals.next(time.monotonic() + 0.05))

    def test_a_request_method_that_is_not_an_http_token_is_a_protocol_error(self):
        for method in ("\ud800", "GE T", "", "G" + chr(0xE9) + "T"):
            with self.subTest(method=repr(method)):
                server = self.mock()
                server.nav_events = [net_event(ALLOWED + "/api", method=method)]
                tab = self.tab(server, timeout=2.0)
                self.assertCode("protocol", tab.navigate, ALLOWED + "/")

    def test_a_lost_navigation_signal_is_a_navigation_error(self):
        def handler(peer, msg):
            if msg["method"] == "Page.navigate":
                for n in range(3):
                    peer.event("Page.frameNavigated", {"frame": {"id": f"SUB{n}", "loaderId": "LX"}}, msg["sessionId"])
                peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
                loaded(peer, msg, "L1")
            else:
                target_handler(peer, msg)

        with mock.patch.object(cdp, "MAX_SIGNALS", 2, create=True):
            tab = self.tab(self.mock(handler), timeout=2.0)
            error = self.assertCode("navigation", tab.navigate, ALLOWED + "/")
        self.assertIn("lost", error.message)

    def test_a_same_document_navigation_needs_no_load_event(self):
        def handler(peer, msg):
            if msg["method"] == "Page.navigate":
                peer.reply(msg, {"frameId": "F1"})
            else:
                target_handler(peer, msg)

        tab = self.tab(self.mock(handler), timeout=1.0)
        outcome = self.in_thread(lambda: tab.navigate(ALLOWED + "/#part"))
        self.assertNotIn("code", outcome)
        self.assertLess(outcome["seconds"], 0.9)

    def test_a_stale_load_does_not_finish_a_new_navigation(self):
        def handler(peer, msg):
            if msg["method"] == "Page.navigate":
                loaded(peer, msg, "L0")
                peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
                peer.event("Page.lifecycleEvent", {"frameId": "F2", "loaderId": "L1", "name": "load"}, msg["sessionId"])
            else:
                target_handler(peer, msg)

        tab = self.tab(self.mock(handler), timeout=0.5)
        self.assertCode("timeout", tab.navigate, ALLOWED + "/")

    def test_a_script_redirect_finishes_on_the_load_of_the_new_loader(self):
        def handler(peer, msg):
            if msg["method"] != "Page.navigate":
                target_handler(peer, msg)
                return
            session = msg["sessionId"]
            peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
            peer.event("Page.frameNavigated", {"frame": {"id": "F0", "loaderId": "L7", "url": ALLOWED}}, session)
            peer.event("Page.frameNavigated", {"frame": {"id": "F1", "loaderId": "L1", "url": ALLOWED}}, session)
            peer.event("Page.frameNavigated", {"frame": {"id": "F1", "loaderId": "L2", "url": ALLOWED + "/b"}}, session)
            peer.server.held.append((peer, msg))

        server = self.mock(handler)
        tab = self.tab(server, timeout=5.0)
        outcome: dict = {}

        def navigate():
            try:
                outcome["value"] = tab.navigate(ALLOWED + "/")
            except BaseException as e:
                outcome["error"] = e

        worker = threading.Thread(target=navigate, daemon=True)
        worker.start()
        self.assertTrue(wait_for(lambda: server.held))
        peer, msg = server.held[0]
        peer.event("Page.lifecycleEvent", {"frameId": "F1", "loaderId": "L7", "name": "load"}, msg["sessionId"])
        time.sleep(0.2)
        self.assertTrue(worker.is_alive())
        loaded(peer, msg, "L2")
        worker.join(5)
        self.assertFalse(worker.is_alive())
        self.assertEqual(outcome, {"value": None})

    def test_an_event_backlog_does_not_extend_the_navigation_deadline(self):
        noise = frame(0x1, json.dumps({"method": "Noise", "params": {}, "sessionId": "S-T-CTX1"}).encode()) * 2000

        def flood(peer):
            while not peer.server.stopped.is_set() and peer.send(noise):
                pass

        def handler(peer, msg):
            if msg["method"] == "Page.navigate":
                peer.reply(msg, {"frameId": "F1", "loaderId": "L1"})
                threading.Thread(target=flood, args=(peer,), daemon=True).start()
            else:
                target_handler(peer, msg)

        server = self.mock(handler)
        tab = cdp.open_tab(server.ws_url, cdp.Allowlist([ALLOWED]), 0.5)
        outcome = self.in_thread(lambda: tab.navigate(ALLOWED + "/"))
        server.close()
        tab.close()
        self.assertEqual(outcome.get("code"), "timeout")
        self.assertLess(outcome["seconds"], 3.0)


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

    def installed_chrome(self) -> dict:
        path = self.tmp / "installed" / "google-chrome"
        path.parent.mkdir(exist_ok=True)
        path.write_text("#!/bin/sh\nexit 0\n")
        path.chmod(0o700)
        self.enterContext(mock.patch.object(cdp, "TRUSTED_CHROMES", (os.path.realpath(path),)))
        return {cdp.CHROME_ENV: str(path), "PATH": NO_HORCH_PATH}

    def horch_chrome(self, server: MockCdp, argv0: str, *flags: str, name: str = "profile") -> tuple[dict, subprocess.Popen]:
        profile = self.tmp / name
        profile.mkdir()
        (profile / "DevToolsActivePort").write_text(f"{server.port}\n/devtools/browser/mock\n")
        proc = subprocess.Popen([argv0, "-c", "sleep 60; exit 0", "--headless", f"--user-data-dir={profile}", *flags],
                                executable="/bin/sh", start_new_session=True)
        self.addCleanup(proc.wait, 30)
        self.addCleanup(os.killpg, proc.pid, signal.SIGKILL)
        return {"ws_url": server.ws_url, "port": server.port, "pid": proc.pid, "profile": str(profile)}, proc

    def horch_printing(self, found: dict) -> tuple[str, Path]:
        args = self.tmp / "args"
        return self.fake_horch(f"echo \"$@\" > '{args}'\nprintf '%s' '{json.dumps(found)}'"), args

    def test_horch_reuses_only_the_installed_chrome(self):
        server = self.mock()
        env = self.installed_chrome()
        chrome = os.path.realpath(env[cdp.CHROME_ENV])
        found, _ = self.horch_chrome(server, chrome)
        horch, args = self.horch_printing(found)
        got = cdp.resolve_endpoint(None, env=env, horch=horch, standalone=self.never)
        self.assertEqual((got.ws_url, got.source), (server.ws_url, "horch"))
        self.assertEqual(args.read_text().strip(), f"browser endpoint --json --chrome {chrome}")

    def test_horch_reuse_of_another_browser_is_refused_and_leaves_it_running(self):
        server = self.mock()
        env = self.installed_chrome()
        chrome = os.path.realpath(env[cdp.CHROME_ENV])
        testing = str(self.tmp / "puppeteer" / "chrome" / "Google Chrome for Testing")
        cases = {
            "puppeteer chrome": lambda: self.horch_chrome(server, testing, name="p1"),
            "popup blocking off": lambda: self.horch_chrome(server, chrome, "--disable-popup-blocking", name="p2"),
            "popup blocking off, 1 dash": lambda: self.horch_chrome(server, chrome, "-disable-popup-blocking=1", name="p3"),
            "2 profiles": lambda: self.horch_chrome(server, chrome, f"--user-data-dir={self.tmp}/p4", name="p4"),
        }
        for name, start in cases.items():
            with self.subTest(name):
                found, proc = start()
                self.assertCode("chrome_refused", cdp.resolve_endpoint, None, env=env, horch=self.horch_printing(found)[0],
                                standalone=self.never)
                self.assertIsNone(proc.poll())
        found, proc = self.horch_chrome(server, chrome, name="p5")
        other = self.tmp / "p6"
        other.mkdir()
        (other / "DevToolsActivePort").write_text(f"{server.port}\n/devtools/browser/mock\n")
        lies = {
            "no pid": {**found, "pid": None},
            "a dead pid": {**found, "pid": gone_pid()},
            "another profile": {**found, "profile": str(other)},
            "no profile": {k: v for k, v in found.items() if k != "profile"},
        }
        (self.tmp / "p7").mkdir()
        (self.tmp / "p7" / "DevToolsActivePort").write_text("9\n/devtools/browser/mock\n")
        lies["another port"] = {**found, "profile": str(self.tmp / "p7")}
        for name, lie in lies.items():
            with self.subTest(name):
                self.assertCode("chrome_refused", cdp.resolve_endpoint, None, env=env, horch=self.horch_printing(lie)[0],
                                standalone=self.never)
        self.assertIsNone(proc.poll())

    def test_without_an_installed_chrome_horch_never_runs(self):
        args = self.tmp / "args"
        horch = self.fake_horch(f"echo \"$@\" > '{args}'\nprintf '%s' '{{\"ws_url\": \"ws://127.0.0.1:9/x\"}}'")
        with mock.patch.object(cdp, "TRUSTED_CHROMES", (str(self.tmp / "no-chrome"),)):
            self.assertCode("chrome_missing", cdp.resolve_endpoint, None, env={"PATH": str(self.tmp)}, horch=horch,
                            standalone=self.never)
        self.assertFalse(args.exists())

    def test_a_failing_or_lying_horch_does_not_start_a_second_chrome(self):
        for body in ("echo boom >&2; exit 3", "printf 'not json'", "printf '{\"ws_url\": \"ws://10.0.0.1:1/x\"}'"):
            with self.subTest(body=body):
                with self.assertRaises(cdp.CdpError) as caught:
                    cdp.resolve_endpoint(None, env=self.installed_chrome(), horch=self.fake_horch(body), standalone=self.never)
                self.assertIn(caught.exception.code, ("endpoint", "endpoint_refused"))

    def test_a_timeout_must_be_finite_and_above_zero(self):
        server = self.mock()
        for timeout in (-1.0, 0.0, float("nan"), float("inf"), True, 1e10, cdp.MAX_TIMEOUT + 1):
            with self.subTest(timeout=timeout):
                self.assertCode("usage", cdp.connect, server.ws_url, timeout)
                self.assertCode("usage", cdp.http_get_json, server.http_url + "/json/version", timeout)
                self.assertCode("usage", cdp.resolve_endpoint, server.ws_url, env={}, horch=None, standalone=self.never,
                                timeout=timeout)


class ChromeNameTest(CdpTestCase):
    def program(self, name: str, folder: str = "bin") -> Path:
        path = self.tmp / folder / name
        path.parent.mkdir(exist_ok=True)
        path.write_text("#!/bin/sh\nexit 0\n")
        path.chmod(0o700)
        return path

    def refused(self, path: Path) -> str:
        with self.assertRaises(cdp.CdpError) as caught:
            cdp.find_chrome({cdp.CHROME_ENV: str(path), "PATH": NO_HORCH_PATH})
        self.assertEqual(caught.exception.code, "usage")
        return str(caught.exception)

    def test_the_trusted_installs_are_the_google_chrome_install_paths(self):
        self.assertEqual(cdp.TRUSTED_CHROMES, (
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/opt/google/chrome/google-chrome",
            "/opt/google/chrome/chrome",
        ))

    def test_a_chrome_name_outside_the_trusted_installs_is_refused(self):
        for name in ("helper", "google-chrome", "Google Chrome", "google-chrome-stable"):
            with self.subTest(name=name):
                message = self.refused(self.program(name))
                self.assertIn("is not an installed Google Chrome", message)
                for path in cdp.TRUSTED_CHROMES:
                    self.assertIn(path, message)

    def test_a_trusted_path_that_links_to_another_program_is_refused(self):
        link = self.tmp / "link" / "google-chrome"
        link.parent.mkdir()
        link.symlink_to(self.program("helper"))
        with mock.patch.object(cdp, "TRUSTED_CHROMES", (str(link),)):
            self.refused(link)
            self.assertIsNone(cdp.find_chrome({"PATH": NO_HORCH_PATH}))

    def test_a_trusted_install_is_found_and_accepted_through_a_link(self):
        real = os.path.realpath(self.program("Google Chrome", "app"))
        link = self.tmp / "link" / "google-chrome"
        link.parent.mkdir()
        link.symlink_to(real)
        with mock.patch.object(cdp, "TRUSTED_CHROMES", (str(self.tmp / "none" / "chrome"), real)):
            self.assertEqual(cdp.find_chrome({"PATH": NO_HORCH_PATH}), real)
            self.assertEqual(cdp.find_chrome({cdp.CHROME_ENV: str(link)}), real)

    def test_a_trusted_install_that_cannot_run_is_skipped(self):
        path = self.program("Google Chrome", "app")
        path.chmod(0o600)
        with mock.patch.object(cdp, "TRUSTED_CHROMES", (os.path.realpath(path),)):
            self.assertIsNone(cdp.find_chrome({"PATH": NO_HORCH_PATH}))


class CliTest(CdpTestCase):
    def run_browser(self, *args: str, env: dict | None = None) -> subprocess.CompletedProcess:
        return self.run_recreate("browser", *args, env={"PATH": NO_HORCH_PATH, **(env or {})})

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

    def test_a_bad_timeout_is_a_usage_error_for_each_action(self):
        server = self.mock()
        for action in (["probe"], ["session-check", "--allow-origin", ALLOWED, "--url", ALLOWED + "/"]):
            for value in ("-1", "0", "nan", "inf", "x", "1e10"):
                with self.subTest(action=action[0], value=value):
                    done = self.run_browser(*action, "--endpoint", server.ws_url, f"--timeout={value}")
                    self.assertEqual(done.returncode, 2, done.stderr)
                    self.assertNotIn("Traceback", done.stderr)
                    self.assertIn("--timeout", done.stderr)
        self.assertEqual(server.methods(), [])

    def test_a_credential_in_an_allowed_origin_is_not_printed(self):
        server = self.mock()
        done = self.run_browser(
            "session-check", "--endpoint", server.ws_url, "--allow-origin", "http://u:hunter2@allowed.test", "--url", ALLOWED
        )
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertNotIn("hunter2", done.stdout + done.stderr)

    def test_session_check_refuses_a_redirect_out_of_the_allowlist(self):
        server = self.mock(fetch_handler)
        server.paused_url = "http://evil.test/landed"
        done = self.run_browser(
            "session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", ALLOWED + "/redirect"
        )
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertIn("origin_refused", done.stderr)
        self.assertEqual(len(server.find("Fetch.failRequest")), 1)
        self.assertEqual(len(server.find("Target.disposeBrowserContext")), 1)

    def test_session_check_fails_on_a_refusal_after_the_load(self):
        def handler(peer, msg):
            if msg["method"] == "Runtime.evaluate" and msg["params"]["expression"] == "location.href":
                paused = {"requestId": "I9", "request": {"url": "http://evil.test/late", "method": "GET"},
                          "resourceType": "Document"}
                peer.event("Fetch.requestPaused", paused, msg.get("sessionId"))
            target_handler(peer, msg)

        server = self.mock(handler)
        done = self.run_browser("session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", ALLOWED + "/")
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertIn("origin_refused", done.stderr)
        self.assertEqual(done.stdout, "")
        self.assertEqual([c["params"]["requestId"] for c in server.find("Fetch.failRequest")], ["I9"])

    def test_session_check_refuses_a_chrome_without_popup_blocking_before_it_navigates(self):
        for answer in (False, None, "true"):
            with self.subTest(answer=answer):
                server = self.mock()
                server.popups_blocked = answer
                done = self.run_browser(
                    "session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", ALLOWED + "/"
                )
                self.assertEqual(done.returncode, 1, done.stderr)
                self.assertIn("chrome_refused", done.stderr)
                self.assertIn("popup blocking", done.stderr)
                self.assertEqual(done.stdout, "")
                self.assertEqual(server.find("Page.navigate"), [])
                self.assertEqual(len(server.find("Target.disposeBrowserContext")), 1)

    def test_session_check_fails_on_a_refusal_during_teardown(self):
        def handler(peer, msg):
            if msg["method"] == "Target.disposeBrowserContext":
                paused = {"requestId": "I8", "request": {"url": "http://evil.test/teardown", "method": "GET"},
                          "resourceType": "Document"}
                peer.event("Fetch.requestPaused", paused, "S-T-CTX1")
            target_handler(peer, msg)

        server = self.mock(handler)
        done = self.run_browser("session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", ALLOWED + "/")
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertIn("origin_refused", done.stderr)
        self.assertEqual(done.stdout, "")
        self.assertTrue(wait_for(lambda: [c["params"]["requestId"] for c in server.find("Fetch.failRequest")] == ["I8"]))

    def test_session_check_fails_when_the_context_is_not_disposed(self):
        def handler(peer, msg):
            if msg["method"] == "Target.disposeBrowserContext":
                peer.text({"id": msg["id"], "error": {"code": -32000, "message": "busy"}})
            else:
                target_handler(peer, msg)

        server = self.mock(handler)
        done = self.run_browser("session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", ALLOWED + "/")
        self.assertEqual(done.returncode, 1, done.stderr)
        self.assertIn("teardown", done.stderr)
        self.assertEqual(done.stdout, "")

    def test_browser_text_in_an_error_is_redacted_bounded_and_printable(self):
        token = "ghp_" + "A1b2" * 9
        text = "x" * 230 + " " + token + " \x1b]0;title\x07 end " + "z" * 5000

        def handler(peer, msg):
            if msg["method"] == "Page.navigate":
                peer.reply(msg, {"frameId": "F1", "loaderId": "L1", "errorText": text})
            else:
                target_handler(peer, msg)

        server = self.mock(handler)
        done = self.run_browser("session-check", "--endpoint", server.ws_url, "--allow-origin", ALLOWED, "--url", ALLOWED + "/")
        self.assertEqual(done.returncode, 1, done.stderr)
        self.assertIn("navigation", done.stderr)
        self.assertNotIn("A1b2A1b2", done.stderr)
        self.assertNotIn("\x1b", done.stderr)
        self.assertNotIn("\x07", done.stderr)
        self.assertLess(len(done.stderr), 1000)


class LifecycleTest(CdpTestCase):
    def setUp(self) -> None:
        super().setUp()
        self.server = self.mock()
        self.chrome_dir = self.tmp / "chrome"
        self.log = self.tmp / "starts.log"
        self.chrome = self.tmp / "fake-chrome" / "google-chrome"
        self.chrome.parent.mkdir()
        self.chrome.write_text(FAKE_CHROME.format(python=sys.executable))
        self.chrome.chmod(0o700)
        os.environ.update(FAKE_CHROME_LOG=str(self.log), FAKE_CHROME_PORT=str(self.server.port))
        self.addCleanup(self.kill_started)
        self.addCleanup(self.stop)

    def stop(self) -> None:
        try:
            cdp.stop_standalone(self.chrome_dir)
        except cdp.CdpError:
            pass

    def started(self) -> list[int]:
        return [int(pid) for pid in self.log.read_text().split()] if self.log.exists() else []

    def kill_started(self) -> None:
        for pid in self.started():
            kill_fake(pid)

    def child(self, env: dict | None = None) -> subprocess.Popen:
        proc = subprocess.Popen(
            [sys.executable, "-B", "-c", LAUNCH, str(self.chrome_dir), str(self.chrome), str(INTAKE_SCRIPTS)],
            env={**os.environ, **(env or {})}, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        self.addCleanup(proc.communicate, timeout=30)
        self.addCleanup(proc.kill)
        return proc

    def first_start(self, launcher: subprocess.Popen) -> None:
        wait_for(lambda: bool(self.started()) or launcher.poll() is not None, cdp.START_TIMEOUT)
        self.assertEqual(len(self.started()), 1, f"launcher exit code {launcher.poll()}")

    def unrelated(self) -> subprocess.Popen:
        proc = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"], start_new_session=True)
        self.addCleanup(proc.wait, 30)
        self.addCleanup(proc.kill)
        return proc

    def state_folder(self) -> Path:
        self.chrome_dir.mkdir(mode=0o700)
        (self.chrome_dir / "profile").mkdir(mode=0o700)
        return self.chrome_dir

    def fake_ps(self, body: str) -> str:
        folder = self.tmp / f"ps-{len(body)}"
        folder.mkdir()
        (folder / "ps").write_text("#!/bin/sh\n" + body + "\n")
        (folder / "ps").chmod(0o700)
        return str(folder)

    def record(self) -> dict:
        return json.loads((self.chrome_dir / "chrome.json").read_text())

    def test_launch_records_the_chrome_and_stop_ends_it(self):
        ws_url = cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0)
        self.assertEqual(ws_url, self.server.ws_url)
        self.assertEqual(cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0), ws_url)
        [pid] = self.started()
        self.assertTrue(cdp.stop_standalone(self.chrome_dir))
        self.assertTrue(wait_for(lambda: not running(pid)))
        self.assertFalse(cdp.stop_standalone(self.chrome_dir))

    def test_stop_never_signals_a_process_that_is_not_the_recorded_chrome(self):
        other = self.unrelated()
        self.state_folder()
        (self.chrome_dir / "chrome.pid").write_text(f"{other.pid}\n")
        (self.chrome_dir / "profile" / "DevToolsActivePort").write_text(f"{self.server.port}\n/devtools/browser/mock\n")
        record = {"pid": other.pid, "ws_url": self.server.ws_url, "started": "Thu Jan  1 00:00:00 1970",
                  "profile": str(self.chrome_dir / "profile")}
        (self.chrome_dir / "chrome.json").write_text(json.dumps(record))
        self.assertFalse(cdp.stop_standalone(self.chrome_dir))
        time.sleep(0.3)
        self.assertIsNone(other.poll())
        self.assertFalse((self.chrome_dir / "chrome.json").exists())

    def test_launch_does_not_reuse_an_endpoint_whose_process_is_not_the_recorded_chrome(self):
        other = self.unrelated()
        self.state_folder()
        record = {"pid": other.pid, "ws_url": self.server.ws_url, "started": "x", "profile": str(self.chrome_dir / "profile")}
        (self.chrome_dir / "chrome.json").write_text(json.dumps(record))
        self.assertTrue(cdp.browser_version(self.server.ws_url, 2.0))
        self.assertEqual(cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0), self.server.ws_url)
        self.assertEqual([self.record()["pid"]], self.started())
        self.assertIsNone(other.poll())

    def test_stop_ends_a_recorded_chrome_whose_debugger_does_not_answer(self):
        cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0)
        [pid] = self.started()
        self.server.close()
        self.assertTrue(cdp.stop_standalone(self.chrome_dir))
        self.assertTrue(wait_for(lambda: not running(pid)))
        self.assertFalse((self.chrome_dir / "chrome.json").exists())

    def test_startup_retries_a_chrome_that_exits_at_once(self):
        os.environ["FAKE_CHROME_FAILS"] = "2"
        self.assertEqual(cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0), self.server.ws_url)
        self.assertEqual(len(self.started()), 3)
        self.assertTrue(cdp.stop_standalone(self.chrome_dir))

    def test_a_failed_record_write_ends_the_new_chrome(self):
        self.state_folder()
        (self.chrome_dir / "chrome.json").mkdir()
        error = self.assertCode("chrome_start", cdp.launch_standalone, self.chrome_dir, str(self.chrome), 5.0)
        self.assertIn("the Chrome record cannot be written", error.message)
        self.assertEqual(len(self.started()), cdp.START_ATTEMPTS)
        for pid in self.started():
            self.assertTrue(wait_for(lambda pid=pid: not running(pid)), pid)

    def test_an_uninspectable_chrome_keeps_its_record_and_runs_on(self):
        cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0)
        [pid] = self.started()
        record = self.record()
        for name, body in (("denied", "echo 'ps: Operation not permitted' >&2; exit 1"), ("slow", "exec /bin/sleep 5"),
                           ("empty", "exit 0")):
            with self.subTest(name), mock.patch.object(cdp, "SYSTEM_PATH", self.fake_ps(body)), \
                    mock.patch.object(cdp, "PS_TIMEOUT", 0.5):
                self.assertCode("chrome_identity", cdp.stop_standalone, self.chrome_dir)
                self.assertCode("chrome_identity", cdp.launch_standalone, self.chrome_dir, str(self.chrome), 5.0)
                self.assertEqual(self.record(), record)
                self.assertTrue(running(pid))
        self.assertEqual(len(self.started()), 1)
        self.assertTrue(cdp.stop_standalone(self.chrome_dir))
        self.assertTrue(wait_for(lambda: not running(pid)))

    def test_a_slow_chrome_is_ended_at_the_start_deadline_and_never_restarted(self):
        spawned: list[subprocess.Popen] = []

        def spawn(*args):
            spawned.append(real(*args))
            return spawned[-1]

        real = cdp._spawn_chrome
        os.environ["FAKE_CHROME_DELAY"] = "60"
        with mock.patch.object(cdp, "START_TIMEOUT", 1.0), mock.patch.object(cdp, "_spawn_chrome", spawn):
            error = self.assertCode("chrome_start", cdp.launch_standalone, self.chrome_dir, str(self.chrome), 5.0)
        self.assertIn("did not open its debugger", error.message)
        self.assertEqual(len(spawned), 1)
        self.assertIsNotNone(spawned[0].poll())

    def test_a_ps_slower_than_the_stop_grace_still_identifies_the_chrome(self):
        cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0)
        [pid] = self.started()
        slow = self.fake_ps('/bin/sleep 1; exec /bin/ps "$@"')
        with mock.patch.object(cdp, "SYSTEM_PATH", slow), mock.patch.object(cdp, "STOP_GRACE", 0.5):
            self.assertTrue(cdp.stop_standalone(self.chrome_dir))
        self.assertTrue(wait_for(lambda: not running(pid)))

    def test_a_chrome_that_cannot_be_spawned_is_a_start_error(self):
        with mock.patch.object(cdp, "_popen_logged", wraps=cdp._popen_logged) as popen:
            error = self.assertCode("chrome_start", cdp.launch_standalone, self.chrome_dir,
                                    str(self.tmp / "removed" / "google-chrome"), 5.0)
        self.assertIn("No such file", error.message)
        self.assertEqual(popen.call_count, cdp.START_ATTEMPTS)
        self.assertFalse((self.chrome_dir / "chrome.json").exists())

    def test_stop_ends_a_chrome_whose_launcher_died_before_the_record(self):
        launcher = self.child({"FAKE_CHROME_DELAY": "60"})
        self.first_start(launcher)
        launcher.kill()
        launcher.wait(10)
        [orphan] = self.started()
        self.assertTrue(running(orphan))
        self.assertFalse((self.chrome_dir / "chrome.json").exists())
        self.assertTrue(cdp.stop_standalone(self.chrome_dir, str(self.chrome)))
        self.assertTrue(wait_for(lambda: not running(orphan)))
        self.assertFalse(cdp.stop_standalone(self.chrome_dir, str(self.chrome)))

    def test_orphan_recovery_never_signals_a_process_that_only_names_the_profile(self):
        other = self.unrelated()
        profile = self.state_folder() / "profile"
        command = f"/bin/sh -c x --user-data-dir={profile} {self.chrome} --headless"

        def ps(args):
            listing = f"{other.pid} {other.pid} {command}\n" if "-A" in args else "Thu Jan  1 00:00:00 1970 " + command
            return subprocess.CompletedProcess(args, 0, listing, "")

        signals: list[int] = []
        with mock.patch.object(cdp, "_ps", ps), mock.patch.object(cdp, "_signal_group", lambda pid, sig: signals.append(pid)):
            self.assertEqual(cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0), self.server.ws_url)
            self.assertEqual(signals, [])
            (self.chrome_dir / "chrome.json").unlink()
            self.assertFalse(cdp.stop_standalone(self.chrome_dir, str(self.chrome)))
        self.assertEqual(signals, [])
        self.assertIsNone(other.poll())

    def test_a_special_file_in_the_state_folder_is_refused_at_once(self):
        for name in ("chrome.log", "start.lock"):
            with self.subTest(name):
                shutil.rmtree(self.chrome_dir, ignore_errors=True)
                self.state_folder()
                os.mkfifo(self.chrome_dir / name)
                outcome = self.in_thread(lambda: cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0))
                self.assertIn(outcome.get("code"), ("chrome_start", "chrome_state"), outcome)
        self.assertEqual(self.started(), [])

    def test_a_state_folder_inside_a_folder_that_others_can_change_is_refused(self):
        shared = self.tmp / "shared"
        shared.mkdir()
        shared.chmod(0o777)
        state = shared / "chrome"
        state.mkdir(mode=0o700)
        self.assertCode("chrome_state", cdp.launch_standalone, state, str(self.chrome), 5.0)
        self.assertCode("chrome_state", cdp.stop_standalone, state)
        self.assertEqual(self.started(), [])

    def test_an_interrupted_start_leaves_no_orphan_chrome(self):
        launcher = self.child({"FAKE_CHROME_DELAY": "60"})
        self.first_start(launcher)
        launcher.kill()
        launcher.wait(10)
        [orphan] = self.started()
        self.assertTrue(running(orphan))
        self.assertEqual(cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0), self.server.ws_url)
        self.assertTrue(wait_for(lambda: not running(orphan)))
        self.assertEqual(len(self.started()), 2)
        self.assertEqual(self.record()["pid"], self.started()[1])

    def test_a_shared_or_linked_state_folder_is_refused(self):
        outside = self.tmp / "outside"
        outside.mkdir(mode=0o700)
        self.chrome_dir.symlink_to(outside)
        self.assertCode("chrome_state", cdp.launch_standalone, self.chrome_dir, str(self.chrome), 5.0)
        self.assertCode("chrome_state", cdp.stop_standalone, self.chrome_dir)
        self.chrome_dir.unlink()
        self.state_folder().chmod(0o755)
        self.assertCode("chrome_state", cdp.launch_standalone, self.chrome_dir, str(self.chrome), 5.0)
        self.assertCode("chrome_state", cdp.stop_standalone, self.chrome_dir)
        self.chrome_dir.chmod(0o700)
        (self.chrome_dir / "profile").rmdir()
        (self.chrome_dir / "profile").symlink_to(outside)
        self.assertCode("chrome_state", cdp.launch_standalone, self.chrome_dir, str(self.chrome), 5.0)
        self.assertEqual(self.started(), [])
        self.assertEqual(list(outside.iterdir()), [])

    def test_a_link_in_the_state_folder_is_never_followed(self):
        names = ("chrome.log", "start.lock", "chrome.json", f"chrome.json.{os.getpid()}.tmp", "profile/DevToolsActivePort")
        for n, name in enumerate(names):
            with self.subTest(name):
                victim = self.tmp / f"victim-{n}"
                shutil.rmtree(self.chrome_dir, ignore_errors=True)
                self.state_folder()
                (self.chrome_dir / name).symlink_to(victim)
                for action in (lambda: cdp.launch_standalone(self.chrome_dir, str(self.chrome), 5.0),
                               lambda: cdp.stop_standalone(self.chrome_dir)):
                    try:
                        action()
                    except cdp.CdpError as e:
                        self.assertIn(e.code, ("chrome_start", "chrome_state"), str(e))
                self.assertFalse(victim.exists())
        self.kill_started()

    def test_two_processes_starting_at_once_share_one_chrome(self):
        procs = [self.child({"FAKE_CHROME_DELAY": "0.5"}) for _ in range(2)]
        outs = [proc.communicate(timeout=60) for proc in procs]
        self.assertEqual([out.strip() for out, _ in outs], [self.server.ws_url] * 2, outs)
        self.assertEqual(len(self.started()), 1)
        self.assertTrue(cdp.stop_standalone(self.chrome_dir))
        self.assertTrue(wait_for(lambda: not running(self.started()[0])))

    def test_a_live_lock_holder_is_never_expired(self):
        holder = self.child({"FAKE_CHROME_DELAY": "60"})
        self.first_start(holder)
        real = time.time
        with mock.patch.object(cdp, "LOCK_WAIT", 1.0, create=True), mock.patch("time.time", lambda: real() + 10_000):
            self.assertCode("lock", cdp.launch_standalone, self.chrome_dir, str(self.chrome), 5.0)
        self.assertEqual(len(self.started()), 1)
        self.assertIsNone(holder.poll())


PAGE = """<!doctype html><title>{name}</title><script>
document.cookie = "worker={name}; path=/";
document.cookie = "seen_{name}=1; path=/";
localStorage.setItem("worker", "{name}");
localStorage.setItem("seen_{name}", "1");
window.done = fetch("/api/{name}").then(r => r.text());
</script>"""


POPUP = """<!doctype html><a id="l" href="{to}" target="_blank">x</a>
<script>window.open("{to}");</script>"""
CHROME_INPUTS = (cdp.CHROME_ENV, "APP_RECREATE_REQUIRE_CHROME")


class FixtureHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.hits.append(self.path)
        name = self.path.rsplit("/", 1)[-1]
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", self.server.elsewhere)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if self.path in ("/a", "/b"):
            body, kind = PAGE.format(name=name).encode(), "text/html"
        elif self.path in ("/api/a", "/api/b"):
            body, kind = json.dumps({"worker": name}).encode(), "application/json"
        elif self.path == "/popup":
            body, kind = POPUP.format(to=self.server.elsewhere).encode(), "text/html"
        else:
            body, kind = b"<p>elsewhere</p>", "text/html"
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


class RealChromeTest(CdpTestCase):
    def setUp(self) -> None:
        inputs = {key: os.environ[key] for key in CHROME_INPUTS if key in os.environ}
        super().setUp()
        env = {**inputs, "PATH": os.environ.get("PATH", NO_HORCH_PATH)}
        self.chrome = cdp.find_chrome(env)
        if self.chrome is None:
            if inputs.get("APP_RECREATE_REQUIRE_CHROME") == "1":
                self.fail("APP_RECREATE_REQUIRE_CHROME=1 is set and no Google Chrome binary exists")
            self.skipTest("no Google Chrome binary on this host")
        self.site = self.fixture_site()
        self.other = self.fixture_site()
        self.origin = f"http://127.0.0.1:{self.site.server_address[1]}"
        self.other_origin = f"http://127.0.0.1:{self.other.server_address[1]}"
        self.site.elsewhere = f"{self.other_origin}/elsewhere"

    def fixture_site(self) -> http.server.ThreadingHTTPServer:
        site = http.server.ThreadingHTTPServer(("127.0.0.1", 0), FixtureHandler)
        site.hits = []
        site.elsewhere = ""
        threading.Thread(target=site.serve_forever, daemon=True).start()
        self.addCleanup(site.server_close)
        self.addCleanup(site.shutdown)
        return site

    def launch_real(self, state: Path) -> str:
        answers = cdp._answers
        with mock.patch.object(cdp, "START_TIMEOUT", HANG_LIMIT), \
                mock.patch.object(cdp, "_answers", lambda ws, _: answers(ws, HANG_LIMIT)):
            try:
                return cdp.launch_standalone(state, self.chrome, HANG_LIMIT)
            except cdp.CdpError as e:
                self.fail(f"{e}\n{log_tail(state / 'chrome.log')}")

    def shared_chrome(self) -> str:
        state = self.tmp / "chrome"
        self.addCleanup(cdp.stop_standalone, state)
        return self.launch_real(state)

    def pages_of(self, ws_url: str, context: str) -> list[str]:
        with cdp.connect(ws_url, HANG_LIMIT) as conn:
            infos = conn.send("Target.getTargets")["targetInfos"]
        return [t["targetId"] for t in infos if t.get("browserContextId") == context and t.get("type") == "page"]

    def test_a_redirect_to_another_origin_is_stopped_before_chrome_sends_it(self):
        ws_url = self.shared_chrome()
        with cdp.open_tab(ws_url, cdp.Allowlist([self.origin]), HANG_LIMIT) as tab:
            self.assertCode("origin_refused", tab.navigate, f"{self.origin}/redirect")
            tab.navigate(f"{self.origin}/a")
            self.assertEqual(tab.evaluate("location.href"), f"{self.origin}/a")
        self.assertEqual(self.site.hits[0], "/redirect")
        self.assertEqual(self.other.hits, [])

    def popup_chrome(self) -> str:
        profile = self.tmp / "popups"
        profile.mkdir()
        log = self.tmp / "popups.log"
        with log.open("wb") as err:
            proc = subprocess.Popen([self.chrome, "--headless", "--remote-debugging-port=0",
                                     f"--user-data-dir={profile}", "--disable-popup-blocking", "--no-first-run",
                                     "about:blank"], stdout=subprocess.DEVNULL, stderr=err, start_new_session=True)
        self.addCleanup(proc.wait, HANG_LIMIT)
        self.addCleanup(cdp._signal_group, proc.pid, signal.SIGKILL)
        wait_for(lambda: cdp._port_file_url(profile) or proc.poll() is not None, HANG_LIMIT)
        ws_url = cdp._port_file_url(profile)
        self.assertTrue(ws_url, f"Chrome wrote no port file, exit code {proc.poll()}\n{log_tail(log)}")
        return ws_url

    def test_a_chrome_that_lets_a_page_open_a_page_is_refused_before_any_request(self):
        ws_url = self.popup_chrome()
        with cdp.open_tab(ws_url, cdp.Allowlist([self.origin]), HANG_LIMIT) as tab:
            error = self.assertCode("chrome_refused", tab.refuse_open_popups)
        self.assertIn("popup blocking", error.message)
        self.assertEqual(self.site.hits + self.other.hits, [])

    def test_a_page_cannot_open_a_second_page(self):
        ws_url = self.shared_chrome()
        with cdp.open_tab(ws_url, cdp.Allowlist([self.origin]), HANG_LIMIT) as tab:
            tab.refuse_open_popups()
            tab.navigate(f"{self.origin}/popup")
            tab.evaluate("document.getElementById('l').click()")
            tab.evaluate("new Promise(done => setTimeout(done, 500))")
            self.assertCode("refused", tab.send, "Input.dispatchMouseEvent", {"type": "mousePressed", "x": 5, "y": 5})
            self.assertEqual(self.pages_of(ws_url, tab.context_id), [tab.target_id])
            self.assertEqual(tab.recording()["blocked"], 0)
        self.assertEqual(self.other.hits, [])

    def test_an_extra_page_in_the_context_fails_the_tab_and_is_closed(self):
        ws_url = self.shared_chrome()
        with cdp.open_tab(ws_url, cdp.Allowlist([self.origin]), HANG_LIMIT) as tab:
            tab.navigate(f"{self.origin}/a")
            with cdp.connect(ws_url, HANG_LIMIT) as other:
                other.send("Target.createTarget", {"url": f"{self.other_origin}/x", "browserContextId": tab.context_id})
            self.assertTrue(wait_for(lambda: escaped(tab), HANG_LIMIT))
            error = self.assertCode("page_escaped", tab.evaluate, "1")
            self.assertIn("1 closed, 0 not closed", error.message)
            self.assertTrue(wait_for(lambda: self.pages_of(ws_url, tab.context_id) == [tab.target_id], HANG_LIMIT),
                            self.pages_of(ws_url, tab.context_id))

    def test_two_workers_share_one_chrome_without_leaks(self):
        state = self.tmp / "chrome"
        self.addCleanup(cdp.stop_standalone, state)
        ws_url = self.launch_real(state)
        self.assertEqual(self.launch_real(state), ws_url)
        allow = cdp.Allowlist([self.origin])
        barrier = threading.Barrier(2, timeout=HANG_LIMIT)
        results: dict[str, dict] = {}
        errors: list[BaseException] = []

        def worker(name: str) -> None:
            try:
                with cdp.open_tab(ws_url, allow, HANG_LIMIT) as tab:
                    tab.navigate(f"{self.origin}/{name}")
                    tab.evaluate("window.done")
                    barrier.wait()
                    results[name] = {
                        "cookie": tab.evaluate("document.cookie"),
                        "storage": tab.evaluate("JSON.stringify(Object.assign({}, localStorage))"),
                        "recording": tab.recording(),
                        "context": tab.context_id,
                        "live": self.contexts(ws_url),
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
            t.join(2 * HANG_LIMIT)
        self.assertEqual(errors, [])
        for name in ("a", "b"):
            got = results[name]
            self.assertEqual(sorted(got["cookie"].split("; ")), sorted([f"worker={name}", f"seen_{name}=1"]))
            self.assertEqual(json.loads(got["storage"]), {"worker": name, f"seen_{name}": "1"})
            paths = {r["url"][len(self.origin):] for r in got["recording"]["requests"]}
            self.assertTrue({f"/{name}", f"/api/{name}"} <= paths, paths)
            self.assertTrue(paths <= {f"/{name}", f"/api/{name}", "/favicon.ico"}, paths)
            self.assertTrue(got["disposed"])
            self.assertTrue({results["a"]["context"], results["b"]["context"]} <= set(got["live"]), got["live"])
        self.assertNotEqual(results["a"]["context"], results["b"]["context"])
        self.assertEqual(cdp.browser_version(ws_url, HANG_LIMIT).get("webSocketDebuggerUrl"), ws_url)
        contexts = self.contexts(ws_url)
        self.assertNotIn(results["a"]["context"], contexts)
        self.assertNotIn(results["b"]["context"], contexts)
        self.assertTrue(cdp.stop_standalone(state))
        self.assertCode("unreachable", cdp.browser_version, ws_url, 2.0)

    def test_a_killed_worker_loses_its_context_and_the_other_worker_goes_on(self):
        ws_url = self.shared_chrome()
        script = (
            "import sys, time; sys.path.insert(0, sys.argv[3]); from intakelib.recreate import cdp; "
            "tab = cdp.open_tab(sys.argv[1], cdp.Allowlist([sys.argv[2]]), float(sys.argv[4])); "
            "print(tab.context_id, flush=True); time.sleep(5 * float(sys.argv[4]))"
        )
        child = subprocess.Popen(
            [sys.executable, "-B", "-c", script, ws_url, self.origin, str(INTAKE_SCRIPTS), str(HANG_LIMIT)],
            stdout=subprocess.PIPE, text=True,
        )
        self.addCleanup(child.communicate, timeout=HANG_LIMIT)
        self.addCleanup(child.kill)
        context = child.stdout.readline().strip()
        with cdp.open_tab(ws_url, cdp.Allowlist([self.origin]), HANG_LIMIT) as tab:
            self.assertIn(context, self.contexts(ws_url))
            child.kill()
            self.assertTrue(wait_for(lambda: context not in self.contexts(ws_url), HANG_LIMIT))
            tab.navigate(f"{self.origin}/a")
            self.assertIn(tab.context_id, self.contexts(ws_url))

    def contexts(self, ws_url: str) -> list[str]:
        with cdp.connect(ws_url, HANG_LIMIT) as conn:
            reply = conn.send("Target.getBrowserContexts")
        self.assertIn("browserContextIds", reply)
        return reply["browserContextIds"]


class ChromeInputsTest(unittest.TestCase):
    def set_up(self, env: dict, trusted: tuple[str, ...] = ("/nonexistent/chrome",)) -> RealChromeTest:
        self.enterContext(mock.patch.dict(os.environ, env))
        for key in CHROME_INPUTS:
            if key not in env:
                os.environ.pop(key, None)
        self.enterContext(mock.patch.object(cdp, "TRUSTED_CHROMES", trusted))
        case = RealChromeTest("test_two_workers_share_one_chrome_without_leaks")
        self.addCleanup(case.doCleanups)
        case.setUp()
        return case

    def test_the_require_flag_survives_the_environment_isolation(self):
        try:
            self.set_up({"APP_RECREATE_REQUIRE_CHROME": "1", "PATH": "/nonexistent"})
        except unittest.SkipTest:
            self.fail("the test skipped although APP_RECREATE_REQUIRE_CHROME=1 is set")
        except AssertionError as e:
            self.assertIn("APP_RECREATE_REQUIRE_CHROME=1", str(e))
        else:
            self.fail("the test ran although no Chrome exists")

    def test_without_the_require_flag_a_missing_chrome_skips(self):
        with self.assertRaises(unittest.SkipTest):
            self.set_up({"PATH": "/nonexistent"})

    def test_an_outer_require_flag_does_not_reach_the_optional_case(self):
        self.enterContext(mock.patch.dict(os.environ, {"APP_RECREATE_REQUIRE_CHROME": "1"}))
        with self.assertRaises(unittest.SkipTest):
            self.set_up({"PATH": "/nonexistent"})

    def test_an_operator_chrome_survives_the_environment_isolation(self):
        with tempfile.TemporaryDirectory() as folder:
            chrome = Path(folder) / "Google Chrome"
            chrome.write_text("#!/bin/sh\nexit 0\n")
            chrome.chmod(0o700)
            real = os.path.realpath(chrome)
            case = self.set_up({cdp.CHROME_ENV: str(chrome), "PATH": "/nonexistent"}, ("/nonexistent/chrome", real))
            self.assertEqual(case.chrome, real)


if __name__ == "__main__":
    unittest.main()
