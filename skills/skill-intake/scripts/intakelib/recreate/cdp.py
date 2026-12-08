from __future__ import annotations

import base64
import hashlib
import ipaddress
import itertools
import json
import math
import os
import select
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
MAX_QUEUED_BYTES = MAX_MESSAGE
MAX_FRAGMENTS = 1024
MESSAGE_TIME = 30.0
CLOSE_GRACE = 1.0
MAX_HEADER = 16 * 1024
MAX_HTTP_BODY = 1024 * 1024
MAX_LENGTH_DIGITS = 8
MAX_RECV = 1024 * 1024
POLL_SLICE = 0.2
MAX_EVENTS = 100_000
MAX_REQUESTS = 10_000
DEFAULT_TIMEOUT = 30.0
ENDPOINT_ENV = "APP_RECREATE_CDP_ENDPOINT"
CHROME_ENV = "APP_RECREATE_CHROME"
REFUSED_METHODS = frozenset({"Browser.close", "Browser.crash", "Browser.crashGpuProcess"})
TAB_REFUSED_PREFIXES = ("Target.", "Browser.", "Fetch.", "Input.")
DOCUMENT_REQUESTS = {"urlPattern": "*", "requestStage": "Request", "resourceType": "Document"}
TAB_DOMAINS = (
    ("Fetch.enable", {"patterns": [DOCUMENT_REQUESTS]}),
    ("Page.enable", None),
    ("Page.setLifecycleEventsEnabled", {"enabled": True}),
    ("Network.enable", None),
)
CALLER_CODES = frozenset({"endpoint_refused", "origin_refused", "refused", "usage"})
HOST_CHARS = frozenset("abcdefghijklmnopqrstuvwxyz0123456789.-")
SCHEME_CHARS = frozenset("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+-.")
DEFAULT_PORTS = {"http": 80, "https": 443}
MAC_CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
LINUX_CHROMES = ("google-chrome", "google-chrome-stable")
CHROME_NAMES = (Path(MAC_CHROME).name, *LINUX_CHROMES)
SYSTEM_PATH = "/bin:/usr/bin"
PS_FIELDS = ("-ww", "-o", "lstart=", "-o", "command=", "-p")
PS_ENV = {"LC_ALL": "C", "PATH": SYSTEM_PATH}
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
LOCK_WAIT = START_ATTEMPTS * START_TIMEOUT + 30.0
PID_MAX = 2**31 - 1
RECORD = "chrome.json"
LOCK_FILE = "start.lock"
EXTENDED_LENGTH = {126: (2, 126), 127: (8, 65536)}
CLOSE_CODES = frozenset((*range(1000, 1004), *range(1007, 1015)))
NORMAL_CLOSE = (1000).to_bytes(2, "big")
PROTOCOL_CLOSE = (1002).to_bytes(2, "big")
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


def _dict(value: object) -> dict:
    return value if isinstance(value, dict) else {}


def check_timeout(timeout: object) -> float:
    valid = type(timeout) in (int, float) and math.isfinite(timeout) and timeout > 0
    _refuse(not valid, "usage", "the timeout must be a finite number of seconds above 0")
    return float(timeout)


def _left(deadline: float) -> float:
    left = deadline - time.monotonic()
    _refuse(left <= 0, "timeout", "the endpoint did not answer in time")
    return left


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
    except ValueError:
        raise CdpError(code, "the URL does not parse") from None
    return parts, port


def _ipv6(host: str) -> str | None:
    try:
        ip = ipaddress.ip_address(host)
    except ValueError:
        return None
    return ip.compressed if ip.version == 6 else None


def _origin_key(parts, port: int | None, code: str) -> tuple[str, str, int]:
    scheme = parts.scheme.lower()
    if scheme not in DEFAULT_PORTS:
        raise CdpError(code, "only http and https origins are allowed")
    host = parts.hostname or ""
    canonical = _ipv6(host)
    if not host or not (set(host) <= HOST_CHARS or canonical):
        raise CdpError(code, "the URL has no plain host name")
    return scheme, canonical or host, DEFAULT_PORTS[scheme] if port is None else port


def _entry_key(origin: object, index: int) -> tuple[str, str, int]:
    parts, port = _split(origin, "usage")
    extra = parts.username is not None or parts.path not in ("", "/") or parts.query or parts.fragment or "?" in origin
    _refuse(bool(extra), "usage", f"allowed origin {index} must be scheme://host[:port] only")
    return _origin_key(parts, port, "usage")


def _shown(url: object) -> str:
    try:
        parts, port = _split(url, "origin_refused")
        scheme, host, port = _origin_key(parts, port, "origin_refused")
    except CdpError:
        return "the URL"
    return f"{scheme}://{Address(scheme, host, port, '/').authority}"


class Allowlist:
    def __init__(self, origins):
        keys = frozenset(_entry_key(origin, index) for index, origin in enumerate(origins, 1))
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
            raise CdpError("origin_refused", f"{_shown(url)} is not in the origin allowlist")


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


def _await_io(sock: socket.socket, flag: int, deadline: float | None) -> None:
    while True:
        fd = sock.fileno()
        _refuse(fd < 0, "closed", "the connection is closed")
        wait = POLL_SLICE if deadline is None else min(POLL_SLICE, _left(deadline))
        poller = select.poll()
        poller.register(fd, flag)
        if poller.poll(math.ceil(wait * 1000)):
            return


def _send_all(sock: socket.socket, data: bytes, deadline: float) -> None:
    view = memoryview(data)
    while view:
        _await_io(sock, select.POLLOUT, deadline)
        try:
            view = view[sock.send(view) :]
        except BlockingIOError:
            continue


def _dial(addr: Address, deadline: float) -> socket.socket:
    with _wire():
        sock = socket.create_connection((addr.host, addr.port), timeout=_left(deadline))
    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    sock.setblocking(False)
    return sock


class _Stream:
    def __init__(self, sock: socket.socket, deadline: float | None):
        self.sock = sock
        self.buf = bytearray()
        self.deadline = deadline

    def _fill(self, want: int) -> None:
        _await_io(self.sock, select.POLLIN, self.deadline)
        try:
            chunk = self.sock.recv(min(max(65536, want), MAX_RECV))
        except BlockingIOError:
            return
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
        while (end := self.buf.find(b"\r\n\r\n")) == -1:
            _refuse(len(self.buf) >= MAX_HEADER, "protocol", "the reply header is larger than 16 KiB")
            self._fill(4096)
        _refuse(end + 4 > MAX_HEADER, "protocol", "the reply header is larger than 16 KiB")
        head = bytes(self.buf[: end + 4])
        del self.buf[: end + 4]
        return head

    def read_rest(self, limit: int) -> bytes:
        while True:
            _refuse(len(self.buf) > limit, "http", f"the reply body is larger than {limit} bytes")
            try:
                self._fill(65536)
            except CdpError as e:
                if e.code != "closed":
                    raise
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


def _unique(pairs: list) -> dict:
    found = dict(pairs)
    if len(found) != len(pairs):
        raise ValueError("a JSON object repeats a key")
    return found


def _no_constant(name: str):
    raise ValueError(f"{name} is not JSON")


def _json_object(data: str | bytes, code: str) -> dict:
    try:
        value = json.loads(data, object_pairs_hook=_unique, parse_constant=_no_constant)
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
    decimal = length.isascii() and length.isdigit() and len(length) <= MAX_LENGTH_DIGITS
    _refuse(not decimal or int(length) > MAX_HTTP_BODY, "http", "the reply has a bad or oversized Content-Length")
    return stream.read_exact(int(length))


def _get(sock: socket.socket, addr: Address, deadline: float) -> bytes:
    request = f"GET {addr.target} HTTP/1.1\r\nHost: {addr.authority}\r\nConnection: close\r\n\r\n"
    _send_all(sock, request.encode(), deadline)
    stream = _Stream(sock, deadline)
    status, headers = _parse_head(stream.read_head())
    _refuse(_status(status) != "200", "http", f"GET {addr.target} answered {status[:80]!r}")
    return _read_body(stream, headers)


def http_get_json(url: str, timeout: float = DEFAULT_TIMEOUT) -> dict:
    deadline = time.monotonic() + check_timeout(timeout)
    addr = loopback_address(url, ("http",))
    sock = _dial(addr, deadline)
    with sock, _wire():
        body = _get(sock, addr, deadline)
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


def _is_utf8(data: bytes) -> bool:
    try:
        data.decode("utf-8")
    except UnicodeDecodeError:
        return False
    return True


def _valid_close(payload: bytes) -> bool:
    if not payload:
        return True
    code = int.from_bytes(payload[:2], "big")
    known = len(payload) >= 2 and (code in CLOSE_CODES or 3000 <= code <= 4999)
    return known and _is_utf8(payload[2:])


class _Message:
    def __init__(self):
        self.parts: list[bytes] | None = None
        self.size = 0
        self.deadline: float | None = None

    def add(self, opcode: int, payload: bytes, deadline: float | None) -> None:
        self.parts = _join(self.parts, opcode, payload)
        _refuse(len(self.parts) > MAX_FRAGMENTS, "protocol", f"a message has more than {MAX_FRAGMENTS} fragments")
        self.size += len(payload)
        self.deadline = self.deadline or deadline


class WebSocket:
    def __init__(self, sock: socket.socket, stream: _Stream, timeout: float):
        self._sock = sock
        self._stream = stream
        self._timeout = timeout
        self._write = threading.Lock()

    @classmethod
    def connect(cls, url: str, timeout: float) -> "WebSocket":
        deadline = time.monotonic() + check_timeout(timeout)
        addr = loopback_address(url, ("ws",))
        sock = _dial(addr, deadline)
        try:
            stream = _handshake(sock, addr, deadline)
        except BaseException:
            sock.close()
            raise
        stream.deadline = None
        return cls(sock, stream, timeout)

    def send_text(self, text: str, deadline: float) -> None:
        self._send(0x1, text.encode(), deadline)

    def _send(self, opcode: int, payload: bytes, deadline: float) -> None:
        data = _client_frame(opcode, payload)
        _refuse(not self._write.acquire(timeout=_left(deadline)), "timeout", "another write held the WebSocket too long")
        try:
            _send_all(self._sock, data, deadline)
        finally:
            self._write.release()

    def recv(self) -> str:
        message = _Message()
        while True:
            fin, opcode, payload = self._frame(message)
            if opcode & 0x8:
                self._control(opcode, payload)
                continue
            message.add(opcode, payload, self._stream.deadline)
            if fin:
                return _utf8(b"".join(message.parts))

    def _frame(self, message: _Message) -> tuple[bool, int, bytes]:
        self._stream.deadline = message.deadline
        b0, b1 = self._stream.read_exact(2)
        self._stream.deadline = message.deadline or time.monotonic() + MESSAGE_TIME
        _check_header(b0, b1)
        n = self._length(b1 & 0x7F)
        _refuse(message.size + n > MAX_MESSAGE, "protocol", f"a message is larger than {MAX_MESSAGE} bytes")
        return bool(b0 & 0x80), b0 & 0x0F, self._stream.read_exact(n)

    def _length(self, short: int) -> int:
        form = EXTENDED_LENGTH.get(short)
        if form is None:
            return short
        size, least = form
        n = int.from_bytes(self._stream.read_exact(size), "big")
        _refuse(n < least, "protocol", "a frame length is not in its shortest form")
        return n

    def _control(self, opcode: int, payload: bytes) -> None:
        if opcode == 0x9:
            self._send(0xA, payload, time.monotonic() + self._timeout)
        elif opcode == 0x8:
            self._peer_closed(payload)
        elif opcode != 0xA:
            raise CdpError("protocol", f"opcode {opcode} is not supported")

    def _peer_closed(self, payload: bytes) -> None:
        valid = _valid_close(payload)
        self._close_frame(payload[:2] if valid else PROTOCOL_CLOSE)
        _refuse(not valid, "protocol", "the endpoint sent an invalid close frame")
        raise CdpError("closed", "the endpoint closed the WebSocket")

    def _close_frame(self, payload: bytes) -> None:
        if not self._write.acquire(blocking=False):
            return
        try:
            _send_all(self._sock, _client_frame(0x8, payload), time.monotonic() + CLOSE_GRACE)
        except (OSError, CdpError):
            pass
        finally:
            self._write.release()

    def close(self) -> None:
        self._close_frame(NORMAL_CLOSE)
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


def _handshake(sock: socket.socket, addr: Address, deadline: float) -> _Stream:
    key = base64.b64encode(os.urandom(16)).decode()
    with _wire():
        _send_all(sock, _upgrade_request(addr, key), deadline)
        stream = _Stream(sock, deadline)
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
    def __init__(self, method: str, wait: float):
        self.method = method
        self.wait = wait
        self.deadline = time.monotonic() + wait
        self.event = threading.Event()
        self.result: dict | None = None
        self.error: CdpError | None = None

    def settle(self, result: dict | None = None, error: CdpError | None = None) -> None:
        self.result, self.error = result, error
        self.event.set()


class Subscription:
    def __init__(self, session_id: str | None, on_failure=None, handler=None):
        self.session_id = session_id
        self.dropped = 0
        self.size = 0
        self._on_failure = on_failure
        self._handler = handler
        self._events: deque[tuple[dict, int]] = deque()
        self._cond = threading.Condition()
        self._error: CdpError | None = None

    def push(self, event: dict, size: int) -> None:
        if self._handler is not None and self._handler(event):
            return
        with self._cond:
            if len(self._events) >= MAX_EVENTS or self.size + size > MAX_QUEUED_BYTES:
                self.dropped += 1
                return
            self._events.append((event, size))
            self.size += size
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
            self._wait_for_event(deadline)
            event, size = self._events.popleft()
            self.size -= size
            return event

    def _wait_for_event(self, deadline: float) -> None:
        while not self._events:
            if self._error is not None:
                raise self._error.copy()
            left = deadline - time.monotonic()
            _refuse(left <= 0, "timeout", "no event arrived in time")
            self._cond.wait(left)

    def drain(self) -> list[dict]:
        with self._cond:
            out = [event for event, _ in self._events]
            self._events.clear()
            self.size = 0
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
        waiter = _Waiter(method, self._timeout if timeout is None else check_timeout(timeout))
        cid = self._register(waiter)
        self._write(_command(cid, method, params, session_id), waiter.deadline)
        return self._await(cid, waiter)

    def post(self, method: str, params: dict, session_id: str | None = None) -> None:
        cid = self._register(None)
        self._write(_command(cid, method, params, session_id), time.monotonic() + self._timeout)

    def _register(self, waiter: _Waiter | None) -> int:
        with self._lock:
            _refuse(self._error is not None, "closed", "the connection is closed")
            cid = next(self._ids)
            if waiter is not None:
                self._pending[cid] = waiter
        return cid

    def _write(self, text: str, deadline: float) -> None:
        try:
            self._ws.send_text(text, deadline)
        except CdpError as e:
            self._fail(e)
        except OSError as e:
            self._fail(CdpError("closed", f"the WebSocket write failed: {e}"))

    def _await(self, cid: int, waiter: _Waiter) -> dict:
        if not waiter.event.wait(max(0.0, waiter.deadline - time.monotonic())):
            with self._lock:
                mine = self._pending.pop(cid, None) is waiter
            if mine:
                raise CdpError("timeout", f"{waiter.method} got no reply in {waiter.wait:g} s")
            waiter.event.wait()
        if waiter.error is not None:
            raise waiter.error.copy()
        return waiter.result

    def subscribe(self, session_id: str | None = None, on_failure=None, handler=None) -> Subscription:
        sub = Subscription(session_id, on_failure, handler)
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
                text = self._ws.recv()
                self._dispatch(_json_object(text, "protocol"), len(text))
        except CdpError as e:
            self._fail(e)
        except OSError as e:
            self._fail(CdpError("closed", f"the WebSocket read failed: {e}"))

    def _dispatch(self, message: dict, size: int) -> None:
        if "id" in message:
            if type(message["id"]) is int:
                self._settle(message["id"], message)
            return
        if isinstance(message.get("method"), str):
            with self._lock:
                subs = [s for s in self._subs if s.session_id == message.get("sessionId")]
            for sub in subs:
                sub.push(message, size)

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


def _command(cid: int, method: str, params: dict | None, session_id: str | None) -> str:
    message = {"id": cid, "method": method, "params": params or {}}
    if session_id is not None:
        message["sessionId"] = session_id
    return json.dumps(message, separators=(",", ":"))


def _remote_error(method: str, error: object) -> CdpError:
    detail = _dict(error)
    text, code = detail.get("message"), detail.get("code")
    if not isinstance(text, str) or type(code) is not int:
        return CdpError("protocol", f"{method}: the error reply has no integer code and text message")
    return CdpError("remote", f"{method}: {text[:200]} ({code})")


def _reply(method: str, message: dict) -> tuple[dict | None, CdpError | None]:
    if ("result" in message) == ("error" in message):
        return None, CdpError("protocol", f"{method}: the reply needs exactly 1 result or error")
    if "error" in message:
        return None, _remote_error(method, message["error"])
    return _result(method, message["result"])


def _result(method: str, result: object) -> tuple[dict | None, CdpError | None]:
    if isinstance(result, dict):
        return result, None
    return None, CdpError("protocol", f"{method}: the result is not an object")


def connect(ws_url: str, timeout: float = DEFAULT_TIMEOUT) -> Connection:
    return Connection(WebSocket.connect(ws_url, timeout), check_timeout(timeout))


def _field(reply: dict, key: str) -> str:
    value = reply.get(key)
    if not isinstance(value, str) or not value:
        raise CdpError("protocol", f"the reply has no {key}")
    return value


class _LoadChain:
    def __init__(self, frame: object, loader: object):
        self.frame = frame
        self.loader = loader
        self.committed = False

    def done(self, event: dict) -> bool:
        params = _dict(event.get("params"))
        method = event.get("method")
        if method == "Page.frameNavigated":
            self._commit(_dict(params.get("frame")))
            return False
        is_load = method == "Page.lifecycleEvent" and params.get("name") == "load"
        return is_load and (params.get("frameId"), params.get("loaderId")) == (self.frame, self.loader)

    def _commit(self, frame: dict) -> None:
        if frame.get("id") != self.frame:
            return
        if frame.get("loaderId") == self.loader:
            self.committed = True
        elif self.committed:
            self.loader = frame.get("loaderId")


def _sent_request(event: dict) -> dict | None:
    if event.get("method") != "Network.requestWillBeSent":
        return None
    return _dict(_dict(event.get("params")).get("request"))


def _request_row(request: dict, url: str) -> dict:
    return {"method": str(request.get("method", ""))[:16], "url": strip_userinfo(url)}


class _Recording:
    def __init__(self):
        self.requests: list[dict] = []
        self.excluded = 0
        self.overflow = 0
        self.blocked = 0
        self.closed_pages: set[str] = set()

    def add(self, allowlist: Allowlist, request: dict) -> None:
        url = request.get("url")
        if not allowlist.allows(url):
            self.excluded += 1
        elif len(self.requests) >= MAX_REQUESTS:
            self.overflow += 1
        else:
            self.requests.append(_request_row(request, url))

    def report(self, queue_dropped: int) -> dict:
        return {"requests": list(self.requests), "excluded": self.excluded, "dropped": queue_dropped + self.overflow,
                "closed_pages": len(self.closed_pages)}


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
        self._record = _Recording()
        self._closed = False

    def __enter__(self) -> "Tab":
        return self

    def __exit__(self, *exc) -> None:
        self.close()

    def _open(self) -> None:
        self._create_target()
        self._conn.subscribe(None, handler=self._watch_pages)
        self._conn.send("Target.setDiscoverTargets", {"discover": True})
        self._attach()
        for method, params in TAB_DOMAINS:
            self._session(method, params)

    def _create_target(self) -> None:
        reply = self._conn.send("Target.createBrowserContext", {"disposeOnDetach": True})
        self.context_id = _field(reply, "browserContextId")
        reply = self._conn.send("Target.createTarget", {"url": "about:blank", "browserContextId": self.context_id})
        self.target_id = _field(reply, "targetId")

    def _attach(self) -> None:
        reply = self._conn.send("Target.attachToTarget", {"targetId": self.target_id, "flatten": True})
        self.session_id = _field(reply, "sessionId")
        self._events = self._conn.subscribe(self.session_id, handler=self._hold)

    def _watch_pages(self, event: dict) -> bool:
        info = _dict(_dict(event.get("params")).get("targetInfo"))
        target = info.get("targetId")
        mine = info.get("browserContextId") == self.context_id and info.get("type") == "page"
        if mine and isinstance(target, str) and target != self.target_id and target not in self._record.closed_pages:
            self._record.closed_pages.add(target)
            self._conn.post("Target.closeTarget", {"targetId": target})
        return True

    def _hold(self, event: dict) -> bool:
        if event.get("method") != "Fetch.requestPaused":
            return False
        params = _dict(event.get("params"))
        self._answer(params.get("requestId"), self.allowlist.allows(_dict(params.get("request")).get("url")))
        return False

    def _answer(self, request_id: object, allowed: bool) -> None:
        if allowed:
            self._conn.post("Fetch.continueRequest", {"requestId": request_id}, self.session_id)
            return
        self._record.blocked += 1
        self._conn.post("Fetch.failRequest", {"requestId": request_id, "errorReason": "BlockedByClient"}, self.session_id)

    def send(self, method: str, params: dict | None = None, timeout: float | None = None) -> dict:
        gesture = bool(_dict(params).get("userGesture"))
        if (method, params) == TAB_DOMAINS[0]:
            return {}
        if method == "Page.navigate" or method.startswith(TAB_REFUSED_PREFIXES) or gesture:
            raise CdpError("refused", f"{method} is not allowed on a worker tab; use navigate() and no user gesture")
        return self._session(method, params, timeout)

    def _session(self, method: str, params: dict | None = None, timeout: float | None = None) -> dict:
        return self._conn.send(method, params, self.session_id, self._timeout if timeout is None else timeout)

    def navigate(self, url: str) -> None:
        self.allowlist.check(url)
        deadline = time.monotonic() + self._timeout
        blocked = self._record.blocked
        reply = self._session("Page.navigate", {"url": url})
        if reply.get("errorText"):
            _refuse(self._record.blocked > blocked, "origin_refused", f"the navigation to {_shown(url)} left the origin allowlist")
            raise CdpError("navigation", f"{strip_userinfo(url)!r} failed: {str(reply['errorText'])[:200]}")
        if "loaderId" in reply:
            self._await_load(_LoadChain(reply.get("frameId"), reply["loaderId"]), deadline)

    def _await_load(self, chain: _LoadChain, deadline: float) -> None:
        while True:
            _refuse(time.monotonic() >= deadline, "timeout", f"the page did not load in {self._timeout:g} s")
            event = self._events.get(deadline - time.monotonic())
            self._observe(event)
            if chain.done(event):
                return

    def _observe(self, event: dict) -> None:
        request = _sent_request(event)
        if request is not None:
            self._record.add(self.allowlist, request)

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
        return self._record.report(self._events.dropped if self._events else 0)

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


def _run_horch(horch: str, chrome: str, timeout: float) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(
            [horch, "browser", "endpoint", "--json", "--chrome", chrome],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=LOCK_WAIT + timeout,
        )
    except (OSError, subprocess.TimeoutExpired) as e:
        raise CdpError("endpoint", f"horch browser endpoint did not run: {e}") from None


def _horch_endpoint(horch: str, chrome: str, timeout: float) -> str:
    done = _run_horch(horch, chrome, timeout)
    _refuse(done.returncode != 0, "endpoint", f"horch browser endpoint exited {done.returncode}: {done.stderr.strip()[-300:]}")
    ws = _json_object(done.stdout, "endpoint").get("ws_url")
    _refuse(not isinstance(ws, str), "endpoint", "horch browser endpoint printed no ws_url")
    loopback_address(ws, ("ws",))
    return ws


def installed_chrome(env) -> str:
    chrome = find_chrome(env)
    _refuse(chrome is None, "chrome_missing", f"no Google Chrome found; set {CHROME_ENV}")
    return chrome


def resolve_endpoint(explicit: str | None, *, env, horch: str | None, standalone, timeout: float = DEFAULT_TIMEOUT) -> Endpoint:
    check_timeout(timeout)
    given = explicit or env.get(ENDPOINT_ENV)
    if given:
        return Endpoint(_debugger_url(given, timeout), "explicit")
    if horch:
        return Endpoint(_horch_endpoint(horch, installed_chrome(env), timeout), "horch")
    return Endpoint(standalone(), "standalone")


def default_chrome_dir(env) -> Path:
    base = env.get("XDG_STATE_HOME") or str(Path(env.get("HOME") or Path.home()) / ".local" / "state")
    return Path(base) / "app-recreate" / "chrome"


def _executable(path: str) -> bool:
    return os.path.isfile(path) and os.access(path, os.X_OK)


def _chrome_file(path: str) -> str | None:
    real = os.path.realpath(path)
    return real if _executable(real) and Path(real).name in CHROME_NAMES else None


def _given_chrome(given: str) -> str:
    real = os.path.realpath(given)
    _refuse(not _executable(real), "usage", f"{CHROME_ENV} does not name an executable file")
    name = Path(real).name
    permitted = ", ".join(repr(n) for n in CHROME_NAMES)
    _refuse(name not in CHROME_NAMES, "usage",
            f"{CHROME_ENV} names the file {name!r}, which is not a Google Chrome program; permitted names: {permitted}")
    return real


def find_chrome(env) -> str | None:
    given = env.get(CHROME_ENV)
    if given:
        return _given_chrome(given)
    found = [shutil.which(name, path=env.get("PATH")) for name in LINUX_CHROMES]
    return next((real for real in map(_chrome_file, [MAC_CHROME, *filter(None, found)]) if real), None)


def _valid_pid(pid: object) -> bool:
    return type(pid) is int and 1 < pid <= PID_MAX


def _try_lock(fd: int) -> bool:
    import fcntl

    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return False
    return True


@contextmanager
def _state_lock(state_dir: Path):
    path = state_dir / LOCK_FILE
    fd = os.open(path, os.O_RDWR | os.O_CREAT, 0o600)
    try:
        deadline = time.monotonic() + LOCK_WAIT
        while not _try_lock(fd):
            _refuse(time.monotonic() > deadline, "lock", f"{path} is held by another process")
            time.sleep(0.05)
        yield
    finally:
        os.close(fd)


def _ps_line(ps: str, pid: int) -> str:
    try:
        done = subprocess.run([ps, *PS_FIELDS, str(pid)], stdin=subprocess.DEVNULL, capture_output=True, text=True,
                              errors="replace", env=PS_ENV, timeout=STOP_GRACE)
    except (OSError, subprocess.TimeoutExpired):
        return ""
    return done.stdout.strip() if done.returncode == 0 else ""


def _identity(pid: object) -> tuple[str, str] | None:
    ps = shutil.which("ps", path=SYSTEM_PATH)
    line = _ps_line(ps, pid) if _valid_pid(pid) and ps else ""
    return (line[:24], line[24:].strip()) if len(line) > 24 else None


def _reap(pid: int) -> None:
    child = CHILDREN.get(pid)
    if child is not None and child.poll() is not None:
        CHILDREN.pop(pid, None)


def _ours(record: dict) -> bool:
    _reap(record["pid"])
    found = _identity(record["pid"])
    flag = f"--user-data-dir={record['profile']} "
    return found is not None and found[0] == record["started"] and flag in found[1] + " "


def _read_record(state_dir: Path) -> dict | None:
    try:
        record = _json_object((state_dir / RECORD).read_text(), "record")
    except (OSError, CdpError, UnicodeDecodeError):
        return None
    texts = all(isinstance(record.get(key), str) for key in ("ws_url", "started", "profile"))
    return record if texts and _valid_pid(record.get("pid")) else None


def _write_record(state_dir: Path, record: dict) -> None:
    temp = state_dir / f"{RECORD}.{os.getpid()}.tmp"
    try:
        with os.fdopen(os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600), "w") as out:
            out.write(json.dumps(record))
        os.replace(temp, state_dir / RECORD)
    except OSError as e:
        temp.unlink(missing_ok=True)
        raise CdpError("chrome_start", f"the Chrome record cannot be written: {e.strerror or e}") from None


def _port_file_url(state_dir: Path) -> str | None:
    try:
        port, path = (state_dir / "profile" / "DevToolsActivePort").read_text().split("\n")[:2]
    except (OSError, ValueError):
        return None
    usable = port.isascii() and port.isdigit() and len(port) <= 5 and path.startswith("/devtools/browser/")
    return f"ws://127.0.0.1:{int(port)}{path}" if usable else None


def _answers(ws: str, timeout: float) -> bool:
    try:
        return browser_version(ws, timeout).get("webSocketDebuggerUrl") == ws
    except CdpError:
        return False


def _await_start(proc: subprocess.Popen, state_dir: Path) -> str | None:
    deadline = time.monotonic() + START_TIMEOUT
    while time.monotonic() < deadline:
        code = proc.poll()
        if code is not None:
            raise CdpError("chrome_start", f"Chrome exited with code {code}; see {state_dir / 'chrome.log'}")
        ws = _port_file_url(state_dir)
        if ws and _answers(ws, 1.0):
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


def _signal_group(pid: int, sig: int) -> None:
    try:
        os.killpg(pid, sig)
    except (ProcessLookupError, PermissionError):
        pass


def _end_group(pid: int, alive) -> None:
    for sig in (signal.SIGTERM, signal.SIGKILL):
        if not alive():
            return
        _signal_group(pid, sig)
        deadline = time.monotonic() + STOP_GRACE
        while alive() and time.monotonic() < deadline:
            time.sleep(0.1)


def _end_child(proc: subprocess.Popen) -> None:
    _end_group(proc.pid, lambda: proc.poll() is None)
    CHILDREN.pop(proc.pid, None)


def _adopt(proc: subprocess.Popen, state_dir: Path) -> str | None:
    started = _identity(proc.pid)
    ws = _await_start(proc, state_dir)
    if ws is None or started is None:
        return None
    _write_record(state_dir, {"pid": proc.pid, "ws_url": ws, "started": started[0], "profile": str(state_dir / "profile")})
    return ws


def _attempt(proc: subprocess.Popen, state_dir: Path) -> str | None:
    ws = None
    try:
        ws = _adopt(proc, state_dir)
    except CdpError:
        pass
    finally:
        if ws is None:
            _end_child(proc)
    return ws


def _start_chrome(state_dir: Path, chrome: str) -> str:
    (state_dir / "profile").mkdir(mode=0o700, exist_ok=True)
    for _ in range(START_ATTEMPTS):
        ws = _attempt(_spawn_chrome(chrome, state_dir), state_dir)
        if ws:
            return ws
    raise CdpError("chrome_start", f"Chrome did not become ready in {START_ATTEMPTS} starts; see {state_dir / 'chrome.log'}")


def _retire(state_dir: Path, record: dict) -> None:
    _end_group(record["pid"], lambda: _ours(record))
    _refuse(_ours(record), "chrome_stop", f"Chrome {record['pid']} did not exit; {state_dir / RECORD} stays")
    (state_dir / RECORD).unlink(missing_ok=True)


def _reuse(state_dir: Path, timeout: float) -> str | None:
    record = _read_record(state_dir)
    if record is None:
        return None
    if _ours(record) and _answers(record["ws_url"], timeout):
        return record["ws_url"]
    _retire(state_dir, record)
    return None


def launch_standalone(state_dir: Path, chrome: str, timeout: float = DEFAULT_TIMEOUT) -> str:
    check_timeout(timeout)
    state_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    with _state_lock(state_dir):
        return _reuse(state_dir, min(timeout, 2.0)) or _start_chrome(state_dir, chrome)


def stop_standalone(state_dir: Path) -> bool:
    if not state_dir.is_dir():
        return False
    with _state_lock(state_dir):
        record = _read_record(state_dir)
        if record is None:
            return False
        live = _ours(record)
        _retire(state_dir, record)
        return live
