from __future__ import annotations

import base64
import hashlib
import ipaddress
import itertools
import json
import os
import shutil
import signal
import socket
import subprocess
import threading
import time
from collections import deque
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import urlsplit

GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
MAX_MESSAGE = 64 * 1024 * 1024
MAX_HEADER = 16 * 1024
MAX_HTTP_BODY = 1024 * 1024
MAX_EVENTS = 100_000
DEFAULT_TIMEOUT = 30.0
ENDPOINT_ENV = "APP_RECREATE_CDP_ENDPOINT"
CHROME_ENV = "APP_RECREATE_CHROME"
REFUSED_METHODS = frozenset({"Browser.close", "Browser.crash", "Browser.crashGpuProcess"})
TAB_REFUSED_PREFIXES = ("Target.", "Browser.")
CALLER_CODES = frozenset({"endpoint_refused", "origin_refused", "refused", "usage"})
HOST_CHARS = frozenset("abcdefghijklmnopqrstuvwxyz0123456789.-")
SCHEME_CHARS = frozenset("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+-.")
DEFAULT_PORTS = {"http": 80, "https": 443}
MAC_CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
LINUX_CHROMES = ("google-chrome", "google-chrome-stable")
CHROME_FLAGS = (
    "--window-size=1024,768",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-background-networking",
    "--disable-background-timer-throttling",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    "--disable-component-update",
    "--disable-default-apps",
    "--disable-sync",
    "--disable-extensions",
    "--force-color-profile=srgb",
    "--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication,"
    "DialMediaRouteProvider,MacAppCodeSignClone",
    "--metrics-recording-only",
    "--password-store=basic",
    "--use-mock-keychain",
    "--mute-audio",
    "about:blank",
)
START_ATTEMPTS = 3
START_TIMEOUT = 15.0
STOP_GRACE = 5.0
LOCK_STALE_AFTER = 120.0
LOCK_WAIT = START_ATTEMPTS * START_TIMEOUT + 30.0
PID_MAX = 2**31 - 1
EXTENDED_LENGTH = {126: 2, 127: 8}
FRAGMENT_ERRORS = {
    0x0: "a continuation frame has no first frame",
    0x1: "a new message started inside a fragmented message",
}
CHILDREN: dict[int, subprocess.Popen] = {}


class CdpError(Exception):
    def __init__(self, code: str, message: str):
        super().__init__(f"{code}: {message}")
        self.code = code
        self.message = message

    @property
    def caller_mistake(self) -> bool:
        return self.code in CALLER_CODES

    def copy(self) -> "CdpError":
        return CdpError(self.code, self.message)


@dataclass(frozen=True)
class Address:
    scheme: str
    host: str
    port: int
    target: str

    @property
    def authority(self) -> str:
        host = f"[{self.host}]" if ":" in self.host else self.host
        return f"{host}:{self.port}"


@dataclass(frozen=True)
class Endpoint:
    ws_url: str
    source: str


def _refuse(failed: bool, code: str, message: str) -> None:
    if failed:
        raise CdpError(code, message)


def _authority_start(url: str) -> int:
    mark = url.find("://")
    if mark > 0 and url[0].isalpha() and set(url[:mark]) <= SCHEME_CHARS:
        return mark + 3
    return 2 if url.startswith("//") else -1


def _authority_end(url: str, start: int) -> int:
    ends = [found for found in (url.find(delimiter, start) for delimiter in "/?#\\") if found != -1]
    return min(ends, default=len(url))


def strip_userinfo(url: str) -> str:
    start = _authority_start(url)
    at = url.rfind("@", start, _authority_end(url, start)) if start != -1 else -1
    return url if at == -1 else url[:start] + url[at + 1 :]


def _split(url: object, code: str):
    if not isinstance(url, str) or not url.isascii() or not url.isprintable() or " " in url or "\\" in url:
        raise CdpError(code, "the URL holds a space, a backslash, a control character or a non-ASCII character")
    try:
        parts = urlsplit(url)
        port = parts.port
    except ValueError as e:
        raise CdpError(code, f"the URL does not parse: {e}") from None
    return parts, port


def _origin_key(parts, port: int | None, code: str) -> tuple[str, str, int]:
    scheme = parts.scheme.lower()
    if scheme not in DEFAULT_PORTS:
        raise CdpError(code, "only http and https origins are allowed")
    host = parts.hostname or ""
    if not host or not (set(host) <= HOST_CHARS or _ipv6(host)):
        raise CdpError(code, "the URL has no plain host name")
    return scheme, host, DEFAULT_PORTS[scheme] if port is None else port


def _ipv6(host: str) -> bool:
    try:
        return ipaddress.ip_address(host).version == 6
    except ValueError:
        return False


def _entry_key(origin: object) -> tuple[str, str, int]:
    parts, port = _split(origin, "usage")
    if parts.username is not None or parts.path not in ("", "/") or parts.query or parts.fragment or "?" in origin:
        raise CdpError("usage", f"an allowed origin is scheme://host[:port] only, not {origin!r}")
    return _origin_key(parts, port, "usage")


class Allowlist:
    def __init__(self, origins):
        keys = frozenset(_entry_key(origin) for origin in origins)
        if not keys:
            raise CdpError("usage", "give at least 1 allowed origin")
        self._keys = keys

    def allows(self, url: object) -> bool:
        try:
            parts, port = _split(url, "origin_refused")
            return _origin_key(parts, port, "origin_refused") in self._keys
        except CdpError:
            return False

    def check(self, url: object) -> None:
        if not self.allows(url):
            shown = strip_userinfo(url) if isinstance(url, str) else type(url).__name__
            raise CdpError("origin_refused", f"{shown!r} is not in the origin allowlist")


def _loopback_host(host: str | None) -> str | None:
    if host == "localhost":
        return "127.0.0.1"
    try:
        ip = ipaddress.ip_address(host or "")
    except ValueError:
        return None
    return str(ip) if ip.is_loopback else None


def _target(parts) -> str:
    return (parts.path or "/") + (f"?{parts.query}" if parts.query else "")


def loopback_address(url: object, schemes: tuple[str, ...]) -> Address:
    parts, port = _split(url, "endpoint_refused")
    host = _loopback_host(parts.hostname)
    _refuse(parts.scheme not in schemes, "endpoint_refused", f"the endpoint scheme must be {' or '.join(schemes)}")
    _refuse(parts.username is not None, "endpoint_refused", "the endpoint URL holds credentials")
    _refuse(host is None, "endpoint_refused", "the endpoint host must be a loopback address")
    _refuse(not port, "endpoint_refused", "the endpoint needs an explicit port")
    return Address(parts.scheme, host, port, _target(parts))


@contextmanager
def _wire():
    try:
        yield
    except TimeoutError:
        raise CdpError("timeout", "the endpoint did not answer in time") from None
    except OSError as e:
        raise CdpError("unreachable", f"the endpoint is not reachable: {e.strerror or e}") from None


def _dial(addr: Address, timeout: float) -> socket.socket:
    with _wire():
        sock = socket.create_connection((addr.host, addr.port), timeout=timeout)
    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    return sock


class _Stream:
    def __init__(self, sock: socket.socket):
        self.sock = sock
        self.buf = bytearray()

    def _fill(self, want: int) -> None:
        chunk = self.sock.recv(max(65536, want))
        if not chunk:
            raise CdpError("closed", "the endpoint closed the connection")
        self.buf += chunk

    def read_exact(self, n: int) -> bytes:
        while len(self.buf) < n:
            self._fill(n - len(self.buf))
        out = bytes(self.buf[:n])
        del self.buf[:n]
        return out

    def read_head(self) -> bytes:
        while b"\r\n\r\n" not in self.buf:
            if len(self.buf) > MAX_HEADER:
                raise CdpError("protocol", "the reply header is larger than 16 KiB")
            self._fill(4096)
        end = self.buf.index(b"\r\n\r\n") + 4
        head = bytes(self.buf[:end])
        del self.buf[:end]
        return head

    def read_rest(self, limit: int) -> bytes:
        while True:
            if len(self.buf) > limit:
                raise CdpError("http", f"the reply body is larger than {limit} bytes")
            try:
                self._fill(65536)
            except CdpError:
                return bytes(self.buf)


def _parse_head(head: bytes) -> tuple[str, dict[str, str]]:
    lines = head.decode("latin-1").split("\r\n")
    headers = {}
    for line in filter(None, lines[1:]):
        name, sep, value = line.partition(":")
        if not sep:
            raise CdpError("protocol", "a reply header line has no colon")
        headers[name.strip().lower()] = value.strip()
    return lines[0], headers


def _status(line: str) -> str:
    fields = line.split(" ")
    return fields[1] if len(fields) > 1 and fields[0].startswith("HTTP/1.") else ""


def _json_object(data: str | bytes, code: str) -> dict:
    try:
        value = json.loads(data)
    except (ValueError, RecursionError):
        raise CdpError(code, "the endpoint sent malformed JSON") from None
    if not isinstance(value, dict):
        raise CdpError(code, "the endpoint sent JSON that is not an object")
    return value


def _read_body(stream: _Stream, headers: dict[str, str]) -> bytes:
    _refuse("chunked" in headers.get("transfer-encoding", "").lower(), "http", "a chunked reply is not supported")
    length = headers.get("content-length")
    if length is None:
        return stream.read_rest(MAX_HTTP_BODY)
    _refuse(not length.isdigit() or int(length) > MAX_HTTP_BODY, "http", "the reply has a bad or oversized Content-Length")
    return stream.read_exact(int(length))


def _get(sock: socket.socket, addr: Address) -> bytes:
    sock.sendall(f"GET {addr.target} HTTP/1.1\r\nHost: {addr.authority}\r\nConnection: close\r\n\r\n".encode())
    stream = _Stream(sock)
    status, headers = _parse_head(stream.read_head())
    _refuse(_status(status) != "200", "http", f"GET {addr.target} answered {status[:80]!r}")
    return _read_body(stream, headers)


def http_get_json(url: str, timeout: float = DEFAULT_TIMEOUT) -> dict:
    addr = loopback_address(url, ("http",))
    sock = _dial(addr, timeout)
    with sock, _wire():
        body = _get(sock, addr)
    return _json_object(body, "http")


def browser_version(ws_url: str, timeout: float = DEFAULT_TIMEOUT) -> dict:
    addr = loopback_address(ws_url, ("ws",))
    return http_get_json(f"http://{addr.authority}/json/version", timeout)


def accept_key(key: str) -> str:
    return base64.b64encode(hashlib.sha1((key + GUID).encode()).digest()).decode()


def _check_upgrade(status: str, headers: dict[str, str], key: str) -> None:
    tokens = {t.strip().lower() for t in headers.get("connection", "").split(",")}
    upgraded = headers.get("upgrade", "").lower() == "websocket" and "upgrade" in tokens
    extra = headers.get("sec-websocket-extensions") or headers.get("sec-websocket-protocol")
    _refuse(_status(status) != "101", "protocol", f"the endpoint refused the WebSocket upgrade: {status[:80]!r}")
    _refuse(not upgraded, "protocol", "the upgrade reply lacks Upgrade: websocket or Connection: Upgrade")
    _refuse(headers.get("sec-websocket-accept") != accept_key(key), "protocol", "the upgrade reply has a wrong accept key")
    _refuse(bool(extra), "protocol", "the endpoint chose an extension or subprotocol that the client did not ask for")


def _mask(data: bytes, key: bytes) -> bytes:
    n = len(data)
    if not n:
        return b""
    pad = (key * (n // 4 + 1))[:n]
    return (int.from_bytes(data, "big") ^ int.from_bytes(pad, "big")).to_bytes(n, "big")


def _client_frame(opcode: int, payload: bytes) -> bytes:
    n = len(payload)
    if n < 126:
        head = bytes([0x80 | opcode, 0x80 | n])
    elif n < 65536:
        head = bytes([0x80 | opcode, 0x80 | 126]) + n.to_bytes(2, "big")
    else:
        head = bytes([0x80 | opcode, 0x80 | 127]) + n.to_bytes(8, "big")
    key = os.urandom(4)
    return head + key + _mask(payload, key)


class WebSocket:
    def __init__(self, sock: socket.socket, stream: _Stream):
        self._sock = sock
        self._stream = stream
        self._write = threading.Lock()

    @classmethod
    def connect(cls, url: str, timeout: float) -> "WebSocket":
        addr = loopback_address(url, ("ws",))
        sock = _dial(addr, timeout)
        try:
            stream = _handshake(sock, addr)
        except BaseException:
            sock.close()
            raise
        sock.settimeout(None)
        return cls(sock, stream)

    def send_text(self, text: str) -> None:
        self._send(0x1, text.encode())

    def _send(self, opcode: int, payload: bytes) -> None:
        data = _client_frame(opcode, payload)
        with self._write:
            self._sock.sendall(data)

    def recv(self) -> str:
        parts: list[bytes] | None = None
        size = 0
        while True:
            fin, opcode, payload = self._frame(size)
            if opcode & 0x8:
                self._control(opcode, payload)
                continue
            parts = _join(parts, opcode, payload)
            size += len(payload)
            if fin:
                return _utf8(b"".join(parts))

    def _frame(self, have: int) -> tuple[bool, int, bytes]:
        b0, b1 = self._stream.read_exact(2)
        _check_header(b0, b1)
        n = self._length(b1 & 0x7F)
        _refuse(have + n > MAX_MESSAGE, "protocol", f"a message is larger than {MAX_MESSAGE} bytes")
        return bool(b0 & 0x80), b0 & 0x0F, self._stream.read_exact(n)

    def _length(self, short: int) -> int:
        size = EXTENDED_LENGTH.get(short)
        return short if size is None else int.from_bytes(self._stream.read_exact(size), "big")

    def _control(self, opcode: int, payload: bytes) -> None:
        if opcode == 0x9:
            self._send(0xA, payload)
        elif opcode == 0x8:
            self._close_frame(payload[:2])
            raise CdpError("closed", "the endpoint closed the WebSocket")
        elif opcode != 0xA:
            raise CdpError("protocol", f"opcode {opcode} is not supported")

    def _close_frame(self, payload: bytes) -> None:
        try:
            self._send(0x8, payload)
        except OSError:
            pass

    def close(self) -> None:
        self._close_frame((1000).to_bytes(2, "big"))
        try:
            self._sock.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass
        self._sock.close()


def _upgrade_request(addr: Address, key: str) -> bytes:
    return (
        f"GET {addr.target} HTTP/1.1\r\nHost: {addr.authority}\r\nUpgrade: websocket\r\n"
        f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    ).encode()


def _handshake(sock: socket.socket, addr: Address) -> _Stream:
    key = base64.b64encode(os.urandom(16)).decode()
    with _wire():
        sock.sendall(_upgrade_request(addr, key))
        stream = _Stream(sock)
        _check_upgrade(*_parse_head(stream.read_head()), key)
    return stream


def _check_header(b0: int, b1: int) -> None:
    control = bool(b0 & 0x08)
    oversized = not (b0 & 0x80) or (b1 & 0x7F) > 125
    _refuse(bool(b0 & 0x70), "protocol", "a frame has a reserved bit set")
    _refuse(bool(b1 & 0x80), "protocol", "the endpoint sent a masked frame")
    _refuse(control and oversized, "protocol", "a control frame is fragmented or longer than 125 bytes")


def _join(parts: list[bytes] | None, opcode: int, payload: bytes) -> list[bytes]:
    _refuse(opcode not in FRAGMENT_ERRORS, "protocol", f"opcode {opcode} is not supported")
    _refuse((opcode == 0x0) == (parts is None), "protocol", FRAGMENT_ERRORS.get(opcode, ""))
    if parts is None:
        return [payload]
    parts.append(payload)
    return parts


def _utf8(data: bytes) -> str:
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError:
        raise CdpError("protocol", "a text message is not valid UTF-8") from None


class _Waiter:
    def __init__(self, method: str):
        self.method = method
        self.event = threading.Event()
        self.result: dict | None = None
        self.error: CdpError | None = None

    def settle(self, result: dict | None = None, error: CdpError | None = None) -> None:
        self.result, self.error = result, error
        self.event.set()


class Subscription:
    def __init__(self, session_id: str | None, on_failure=None):
        self.session_id = session_id
        self.dropped = 0
        self._on_failure = on_failure
        self._events: deque[dict] = deque()
        self._cond = threading.Condition()
        self._error: CdpError | None = None

    def push(self, event: dict) -> None:
        with self._cond:
            if len(self._events) >= MAX_EVENTS:
                self.dropped += 1
                return
            self._events.append(event)
            self._cond.notify_all()

    def fail(self, error: CdpError) -> None:
        with self._cond:
            if self._error is not None:
                return
            self._error = error
            self._cond.notify_all()
        if self._on_failure is not None:
            self._on_failure(error)

    def get(self, timeout: float) -> dict:
        deadline = time.monotonic() + timeout
        with self._cond:
            while not self._events:
                if self._error is not None:
                    raise self._error.copy()
                left = deadline - time.monotonic()
                if left <= 0:
                    raise CdpError("timeout", "no event arrived in time")
                self._cond.wait(left)
            return self._events.popleft()

    def drain(self) -> list[dict]:
        with self._cond:
            out = list(self._events)
            self._events.clear()
            return out


class Connection:
    def __init__(self, ws: WebSocket, timeout: float):
        self._ws = ws
        self._timeout = timeout
        self._lock = threading.Lock()
        self._ids = itertools.count(1)
        self._pending: dict[int, _Waiter] = {}
        self._subs: list[Subscription] = []
        self._error: CdpError | None = None
        self._reader = threading.Thread(target=self._read_loop, name="cdp-reader", daemon=True)
        self._reader.start()

    def __enter__(self) -> "Connection":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def send(self, method: str, params: dict | None = None, session_id: str | None = None, timeout: float | None = None) -> dict:
        _refuse(method in REFUSED_METHODS, "refused", f"{method} would end the shared Chrome for every worker")
        body = _command(method, params, session_id)
        waiter = _Waiter(method)
        cid = self._register(waiter)
        self._write(f'{{"id":{cid},{body[1:]}')
        return self._await(cid, waiter, self._timeout if timeout is None else timeout)

    def _register(self, waiter: _Waiter) -> int:
        with self._lock:
            _refuse(self._error is not None, "closed", "the connection is closed")
            cid = next(self._ids)
            self._pending[cid] = waiter
        return cid

    def _write(self, text: str) -> None:
        try:
            self._ws.send_text(text)
        except OSError as e:
            self._fail(CdpError("closed", f"the WebSocket write failed: {e}"))

    def _await(self, cid: int, waiter: _Waiter, timeout: float) -> dict:
        if not waiter.event.wait(timeout):
            with self._lock:
                mine = self._pending.pop(cid, None) is waiter
            if mine:
                raise CdpError("timeout", f"{waiter.method} got no reply in {timeout:g} s")
            waiter.event.wait()
        if waiter.error is not None:
            raise waiter.error.copy()
        return waiter.result or {}

    def subscribe(self, session_id: str | None = None, on_failure=None) -> Subscription:
        sub = Subscription(session_id, on_failure)
        with self._lock:
            error = self._error
            if error is None:
                self._subs.append(sub)
        if error is not None:
            sub.fail(error)
        return sub

    def close(self) -> None:
        self._fail(CdpError("closed", "the client closed the connection"))
        if threading.current_thread() is not self._reader:
            self._reader.join(STOP_GRACE)

    def _read_loop(self) -> None:
        try:
            while True:
                self._dispatch(_json_object(self._ws.recv(), "protocol"))
        except CdpError as e:
            self._fail(e)
        except OSError as e:
            self._fail(CdpError("closed", f"the WebSocket read failed: {e}"))

    def _dispatch(self, message: dict) -> None:
        if "id" in message:
            if type(message["id"]) is int:
                self._settle(message["id"], message)
            return
        if isinstance(message.get("method"), str):
            with self._lock:
                subs = [s for s in self._subs if s.session_id == message.get("sessionId")]
            for sub in subs:
                sub.push(message)

    def _settle(self, cid: int, message: dict) -> None:
        with self._lock:
            waiter = self._pending.pop(cid, None)
            if waiter is None:
                return
            waiter.settle(*_reply(waiter.method, message))

    def _fail(self, error: CdpError) -> None:
        detached = self._detach(error)
        if detached is None:
            return
        pending, subs = detached
        for waiter in pending.values():
            waiter.settle(error=error)
        for sub in subs:
            sub.fail(error)
        self._ws.close()

    def _detach(self, error: CdpError) -> tuple[dict[int, _Waiter], list[Subscription]] | None:
        with self._lock:
            if self._error is not None:
                return None
            self._error = error
            pending, self._pending = self._pending, {}
            subs, self._subs = self._subs, []
        return pending, subs


def _command(method: str, params: dict | None, session_id: str | None) -> str:
    message = {"method": method, "params": params or {}}
    if session_id is not None:
        message["sessionId"] = session_id
    return json.dumps(message, separators=(",", ":"))


def _reply(method: str, message: dict) -> tuple[dict | None, CdpError | None]:
    error = message.get("error")
    if error is not None:
        detail = error if isinstance(error, dict) else {}
        return None, CdpError("remote", f"{method}: {str(detail.get('message', error))[:200]} ({detail.get('code')})")
    result = message.get("result", {})
    if not isinstance(result, dict):
        return None, CdpError("protocol", f"{method}: the result is not an object")
    return result, None


def connect(ws_url: str, timeout: float = DEFAULT_TIMEOUT) -> Connection:
    return Connection(WebSocket.connect(ws_url, timeout), timeout)


def _field(reply: dict, key: str) -> str:
    value = reply.get(key)
    if not isinstance(value, str) or not value:
        raise CdpError("protocol", f"the reply has no {key}")
    return value


class Tab:
    def __init__(self, conn: Connection, allowlist: Allowlist, timeout: float):
        self._conn = conn
        self.allowlist = allowlist
        self._timeout = timeout
        self.context_id: str | None = None
        self.target_id: str | None = None
        self.session_id: str | None = None
        self.disposed = False
        self._events: Subscription | None = None
        self._requests: list[dict] = []
        self._excluded = 0
        self._closed = False

    def __enter__(self) -> "Tab":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def _open(self) -> None:
        reply = self._conn.send("Target.createBrowserContext", {"disposeOnDetach": True})
        self.context_id = _field(reply, "browserContextId")
        reply = self._conn.send("Target.createTarget", {"url": "about:blank", "browserContextId": self.context_id})
        self.target_id = _field(reply, "targetId")
        reply = self._conn.send("Target.attachToTarget", {"targetId": self.target_id, "flatten": True})
        self.session_id = _field(reply, "sessionId")
        self._events = self._conn.subscribe(self.session_id)
        self.send("Page.enable")
        self.send("Network.enable")

    def send(self, method: str, params: dict | None = None, timeout: float | None = None) -> dict:
        if method == "Page.navigate" or method.startswith(TAB_REFUSED_PREFIXES):
            raise CdpError("refused", f"{method} is not allowed on a worker tab; use navigate()")
        return self._session(method, params, timeout)

    def _session(self, method: str, params: dict | None = None, timeout: float | None = None) -> dict:
        return self._conn.send(method, params, self.session_id, self._timeout if timeout is None else timeout)

    def navigate(self, url: str) -> None:
        self.allowlist.check(url)
        reply = self._session("Page.navigate", {"url": url})
        if reply.get("errorText"):
            raise CdpError("navigation", f"{strip_userinfo(url)!r} failed: {str(reply['errorText'])[:200]}")
        self._await_event("Page.loadEventFired")

    def _await_event(self, method: str) -> None:
        deadline = time.monotonic() + self._timeout
        while True:
            event = self._events.get(max(0.0, deadline - time.monotonic()))
            self._observe(event)
            if event.get("method") == method:
                return

    def _observe(self, event: dict) -> None:
        if event.get("method") != "Network.requestWillBeSent":
            return
        params = event.get("params")
        request = params.get("request") if isinstance(params, dict) else None
        url = request.get("url") if isinstance(request, dict) else None
        if not self.allowlist.allows(url):
            self._excluded += 1
            return
        self._requests.append({"method": str(request.get("method", ""))[:16], "url": strip_userinfo(url)})

    def evaluate(self, expression: str):
        reply = self._session("Runtime.evaluate", {"expression": expression, "returnByValue": True, "awaitPromise": True})
        if "exceptionDetails" in reply:
            detail = reply["exceptionDetails"]
            text = detail.get("text", "") if isinstance(detail, dict) else ""
            raise CdpError("script", f"the page script threw: {str(text)[:200]}")
        result = reply.get("result")
        return result.get("value") if isinstance(result, dict) else None

    def recording(self) -> dict:
        for event in self._events.drain() if self._events else []:
            self._observe(event)
        dropped = self._events.dropped if self._events else 0
        return {"requests": list(self._requests), "excluded": self._excluded, "dropped": dropped}

    def close(self) -> None:
        if self._closed:
            return
        self._closed = True
        try:
            if self.context_id is not None:
                self._conn.send("Target.disposeBrowserContext", {"browserContextId": self.context_id})
                self.disposed = True
        except CdpError:
            self.disposed = False
        finally:
            self._conn.close()


def open_tab(ws_url: str, allowlist: Allowlist, timeout: float = DEFAULT_TIMEOUT) -> Tab:
    tab = Tab(connect(ws_url, timeout), allowlist, timeout)
    try:
        tab._open()
    except BaseException:
        tab.close()
        raise
    return tab


def _debugger_url(url: str, timeout: float) -> str:
    addr = loopback_address(url, ("ws", "http"))
    if addr.scheme == "ws":
        return url
    ws = http_get_json(f"http://{addr.authority}/json/version", timeout).get("webSocketDebuggerUrl")
    _refuse(not isinstance(ws, str), "protocol", "/json/version has no webSocketDebuggerUrl")
    found = loopback_address(ws, ("ws",))
    _refuse((found.host, found.port) != (addr.host, addr.port), "endpoint_refused", "/json/version names another host or port")
    return ws


def _run_horch(horch: str, timeout: float) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(
            [horch, "browser", "endpoint", "--json"],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=LOCK_WAIT + timeout,
        )
    except (OSError, subprocess.TimeoutExpired) as e:
        raise CdpError("endpoint", f"horch browser endpoint did not run: {e}") from None


def _horch_endpoint(horch: str, timeout: float) -> str:
    done = _run_horch(horch, timeout)
    _refuse(done.returncode != 0, "endpoint", f"horch browser endpoint exited {done.returncode}: {done.stderr.strip()[-300:]}")
    ws = _json_object(done.stdout, "endpoint").get("ws_url")
    _refuse(not isinstance(ws, str), "endpoint", "horch browser endpoint printed no ws_url")
    loopback_address(ws, ("ws",))
    return ws


def resolve_endpoint(explicit: str | None, *, env, horch: str | None, standalone, timeout: float = DEFAULT_TIMEOUT) -> Endpoint:
    given = explicit or env.get(ENDPOINT_ENV)
    if given:
        return Endpoint(_debugger_url(given, timeout), "explicit")
    if horch:
        return Endpoint(_horch_endpoint(horch, timeout), "horch")
    return Endpoint(standalone(), "standalone")


def default_chrome_dir(env) -> Path:
    base = env.get("XDG_STATE_HOME") or str(Path(env.get("HOME") or Path.home()) / ".local" / "state")
    return Path(base) / "app-recreate" / "chrome"


def find_chrome(env) -> str | None:
    given = env.get(CHROME_ENV)
    _refuse(bool(given) and not os.access(given, os.X_OK), "usage", f"{CHROME_ENV} does not name an executable file")
    found = [shutil.which(name, path=env.get("PATH")) for name in LINUX_CHROMES]
    candidates = [given] if given else [MAC_CHROME, *found]
    return next((c for c in candidates if c and os.access(c, os.X_OK)), None)


def _valid_pid(pid: object) -> bool:
    return type(pid) is int and 1 < pid <= PID_MAX


def _pid_alive(pid: object) -> bool:
    if not _valid_pid(pid):
        return False
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        pass
    return True


class DirLock:
    def __init__(self, path: Path, wait: float = LOCK_WAIT, stale_after: float = LOCK_STALE_AFTER):
        self.path = path
        self.wait = wait
        self.stale_after = stale_after
        self.nonce = os.urandom(8).hex()

    def __enter__(self) -> "DirLock":
        deadline = time.monotonic() + self.wait
        while not self._publish():
            self._break_if_stale()
            if time.monotonic() > deadline:
                raise CdpError("lock", f"{self.path} is held by another process")
            time.sleep(0.05)
        return self

    def __exit__(self, *exc) -> None:
        owner = self._owner()
        if owner is not None and owner.get("nonce") == self.nonce:
            self._remove()

    def _publish(self) -> bool:
        stage = self.path.with_name(f"{self.path.name}.stage.{self.nonce}")
        stage.mkdir(mode=0o700)
        (stage / "owner").write_text(json.dumps(_owner_record(self.nonce)))
        try:
            os.rename(stage, self.path)
            return True
        except OSError:
            shutil.rmtree(stage, ignore_errors=True)
            return False

    def _owner(self) -> dict | None:
        try:
            return _json_object((self.path / "owner").read_text(), "lock")
        except (OSError, CdpError):
            return None

    def _stale(self) -> bool:
        owner = self._owner()
        if owner is None:
            return self._old(self._mtime())
        return self._old(owner.get("created")) or _owner_dead(owner)

    def _old(self, created: object) -> bool:
        return not isinstance(created, (int, float)) or time.time() - created > self.stale_after

    def _mtime(self) -> float:
        try:
            return self.path.stat().st_mtime
        except OSError:
            return time.time()

    def _break_if_stale(self) -> None:
        import fcntl

        with open(self.path.with_name(f"{self.path.name}.break"), "a") as guard:
            fcntl.flock(guard, fcntl.LOCK_EX)
            try:
                if self.path.exists() and self._stale():
                    self._remove()
            finally:
                fcntl.flock(guard, fcntl.LOCK_UN)

    def _remove(self) -> None:
        gone = self.path.with_name(f"{self.path.name}.gone.{os.urandom(8).hex()}")
        try:
            os.rename(self.path, gone)
        except OSError:
            return
        shutil.rmtree(gone, ignore_errors=True)


def _owner_record(nonce: str) -> dict:
    return {"pid": os.getpid(), "host": socket.gethostname(), "nonce": nonce, "created": time.time()}


def _owner_dead(owner: dict) -> bool:
    return owner.get("host") == socket.gethostname() and not _pid_alive(owner.get("pid"))


def _port_file_url(state_dir: Path) -> str | None:
    try:
        port, path = (state_dir / "profile" / "DevToolsActivePort").read_text().split("\n")[:2]
    except (OSError, ValueError):
        return None
    usable = port.isdigit() and path.startswith("/devtools/browser/")
    return f"ws://127.0.0.1:{int(port)}{path}" if usable else None


def _answers(ws: str, timeout: float) -> bool:
    try:
        return browser_version(ws, timeout).get("webSocketDebuggerUrl") == ws
    except CdpError:
        return False


def _live_standalone(state_dir: Path, timeout: float) -> str | None:
    ws = _port_file_url(state_dir)
    return ws if ws and _answers(ws, timeout) else None


def _await_start(proc: subprocess.Popen, state_dir: Path) -> str | None:
    deadline = time.monotonic() + START_TIMEOUT
    while time.monotonic() < deadline:
        code = proc.poll()
        if code is not None:
            raise CdpError("chrome_start", f"Chrome exited with code {code}; see {state_dir / 'chrome.log'}")
        ws = _live_standalone(state_dir, 1.0)
        if ws:
            return ws
        time.sleep(0.1)
    return None


def _spawn_chrome(chrome: str, state_dir: Path) -> subprocess.Popen:
    profile = state_dir / "profile"
    (profile / "DevToolsActivePort").unlink(missing_ok=True)
    args = [chrome, "--headless", "--remote-debugging-port=0", f"--user-data-dir={profile}", *CHROME_FLAGS]
    with open(state_dir / "chrome.log", "ab") as log:
        proc = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
    CHILDREN[proc.pid] = proc
    return proc


def _start_chrome(state_dir: Path, chrome: str) -> str:
    (state_dir / "profile").mkdir(mode=0o700, exist_ok=True)
    for _ in range(START_ATTEMPTS):
        proc = _spawn_chrome(chrome, state_dir)
        ws = _await_start(proc, state_dir)
        if ws:
            (state_dir / "chrome.pid").write_text(f"{proc.pid}\n")
            return ws
        _end_group(proc.pid)
    raise CdpError("chrome_start", f"Chrome did not become ready in {START_ATTEMPTS} starts; see {state_dir / 'chrome.log'}")


def launch_standalone(state_dir: Path, chrome: str, timeout: float = DEFAULT_TIMEOUT) -> str:
    state_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    with DirLock(state_dir / "chrome.lock"):
        return _live_standalone(state_dir, min(timeout, 2.0)) or _start_chrome(state_dir, chrome)


def _child_exited(child: subprocess.Popen, timeout: float) -> bool:
    try:
        child.wait(timeout)
    except subprocess.TimeoutExpired:
        return False
    CHILDREN.pop(child.pid, None)
    return True


def _foreign_exited(pid: int, timeout: float) -> bool:
    deadline = time.monotonic() + timeout
    while _pid_alive(pid) and time.monotonic() < deadline:
        time.sleep(0.05)
    return not _pid_alive(pid)


def _exited(pid: int, timeout: float) -> bool:
    child = CHILDREN.get(pid)
    return _foreign_exited(pid, timeout) if child is None else _child_exited(child, timeout)


def _signal_group(pid: int, sig: int) -> None:
    try:
        os.killpg(pid, sig)
    except (ProcessLookupError, PermissionError):
        pass


def _end_group(pid: int) -> None:
    if not _valid_pid(pid):
        return
    _signal_group(pid, signal.SIGTERM)
    if not _exited(pid, STOP_GRACE):
        _signal_group(pid, signal.SIGKILL)
        _exited(pid, STOP_GRACE)
    time.sleep(0.2)
    _signal_group(pid, signal.SIGKILL)


def _read_pid(path: Path) -> int | None:
    try:
        text = path.read_text().strip()
    except OSError:
        return None
    pid = int(text) if text.isdigit() else None
    return pid if _valid_pid(pid) else None


def stop_standalone(state_dir: Path) -> bool:
    if not state_dir.is_dir():
        return False
    with DirLock(state_dir / "chrome.lock"):
        pid = _read_pid(state_dir / "chrome.pid")
        live = pid is not None and _live_standalone(state_dir, 2.0) is not None
        if live:
            _end_group(pid)
        (state_dir / "chrome.pid").unlink(missing_ok=True)
        return live
