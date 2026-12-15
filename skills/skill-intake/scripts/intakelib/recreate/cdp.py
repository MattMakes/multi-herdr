from __future__ import annotations

import base64
import functools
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
import stat
import subprocess
import threading
import time
from collections import deque
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import urlsplit

from . import app_scan

GUID ="258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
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
MAX_SIGNALS = 4096
MAX_REQUESTS = 10_000
MAX_REQUEST_BYTES = 8 * 1024 * 1024
DEFAULT_TIMEOUT = 30.0
MAX_TIMEOUT = 3600.0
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
MAX_ID = 256
POPUP_PROBE = "window.open('about:blank') === null"
TOKEN_CHARS = frozenset("!#$%&'*+-.^_`|~0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ")
CALLER_CODES = frozenset({"endpoint_refused", "origin_refused", "refused", "usage"})
HOST_CHARS = frozenset("abcdefghijklmnopqrstuvwxyz0123456789.-")
SCHEME_CHARS = frozenset("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+-.")
DEFAULT_PORTS = {"http": 80, "https": 443}
TRUSTED_CHROMES = (
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/opt/google/chrome/google-chrome",
    "/opt/google/chrome/chrome",
)
SHARED_HINT = "stop it with 'horch browser stop' when no worker uses it, or give --endpoint"
SYSTEM_PATH = "/bin:/usr/bin"
PS_FIELDS = ("-ww", "-o", "lstart=", "-o", "command=", "-p")
PS_ALL = ("-ww", "-A", "-o", "pid=", "-o", "pgid=", "-o", "command=")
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
START_TIMEOUT = 45.0
PS_TIMEOUT = 15.0
STOP_GRACE = 5.0
LOCK_WAIT = START_TIMEOUT + 30.0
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
    valid = type(timeout) in (int, float) and math.isfinite(timeout) and 0 < timeout <= MAX_TIMEOUT
    _refuse(not valid, "usage", f"the timeout must be a number of seconds above 0 and at most {MAX_TIMEOUT:g}")
    return float(timeout)


def _text(value: object) -> bool:
    return isinstance(value, str) and value != ""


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


def canonical_origin(url: object) -> str | None:
    try:
        parts, port = _split(url, "origin_refused")
        scheme, host, port = _origin_key(parts, port, "origin_refused")
    except CdpError:
        return None
    shown = f"[{host}]" if ":" in host else host
    return f"{scheme}://{shown}" + ("" if port == DEFAULT_PORTS[scheme] else f":{port}")


def _shown(url: object) -> str:
    return canonical_origin(url) or "the URL"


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


def _ready(fd: int, flag: int, wait: float) -> bool:
    poller = select.poll()
    poller.register(fd, flag)
    events = poller.poll(math.ceil(wait * 1000))
    _refuse(any(mask & select.POLLNVAL for _, mask in events), "closed", "the connection is closed")
    return bool(events)


def _await_io(sock: socket.socket, flag: int, deadline: float | None) -> None:
    while True:
        fd = sock.fileno()
        _refuse(fd < 0, "closed", "the connection is closed")
        if _ready(fd, flag, POLL_SLICE if deadline is None else min(POLL_SLICE, _left(deadline))):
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
        key = name.strip().lower()
        _refuse(not sep, "protocol", "a reply header line has no colon")
        _refuse(key in headers, "protocol", f"the reply repeats the header {key!r}")
        headers[key] = value.strip()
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
        app_scan.require_shallow(value)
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

    def recv(self) -> tuple[str, int]:
        message = _Message()
        while True:
            fin, opcode, payload = self._frame(message)
            if opcode & 0x8:
                self._control(opcode, payload)
                continue
            message.add(opcode, payload, self._stream.deadline)
            if fin:
                data = b"".join(message.parts)
                return _utf8(data), len(data)

    def _frame(self, message: _Message) -> tuple[bool, int, bytes]:
        self._stream.deadline = message.deadline
        b0 = self._stream.read_exact(1)[0]
        self._stream.deadline = message.deadline or time.monotonic() + MESSAGE_TIME
        b1 = self._stream.read_exact(1)[0]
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
        self._close_frame(payload[:2] if valid else PROTOCOL_CLOSE, CLOSE_GRACE)
        _refuse(not valid, "protocol", "the endpoint sent an invalid close frame")
        raise CdpError("closed", "the endpoint closed the WebSocket")

    def _close_frame(self, payload: bytes, wait: float = 0.0) -> None:
        if not self._write.acquire(timeout=wait):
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
    def __init__(self, method: str, wait: float, done=None):
        self.method = method
        self.wait = wait
        self.deadline = time.monotonic() + wait
        self.event = threading.Event()
        self.result: dict | None = None
        self.error: CdpError | None = None
        self.done = done

    def settle(self, result: dict | None = None, error: CdpError | None = None) -> None:
        self.result, self.error = result, error
        self.event.set()
        if self.done is not None:
            self.done(result, error)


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
            self._cond.wait(min(left, MAX_TIMEOUT))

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

    def post(self, method: str, params: dict, session_id: str | None = None, done=None) -> None:
        cid = self._register(None if done is None else _Waiter(method, self._timeout, done))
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
                text, size = self._ws.recv()
                self._dispatch(_json_object(text, "protocol"), size)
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
    return CdpError("remote", f"{method}: {text} ({code})")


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

    def done(self, signal: tuple) -> bool:
        kind, frame, loader = signal
        if kind == "commit":
            self._commit(frame, loader)
            return False
        return loader is not None and (frame, loader) == (self.frame, self.loader)

    def _commit(self, frame: str | None, loader: str | None) -> None:
        if frame != self.frame or loader is None:
            return
        if loader == self.loader:
            self.committed = True
        elif self.committed:
            self.loader = loader


def _navigation_loader(reply: dict) -> str | None:
    loader = reply.get("loaderId")
    _refuse(not _text(reply.get("frameId")), "protocol", "the navigation reply has no frameId")
    _refuse("loaderId" in reply and not _text(loader), "protocol", "the navigation reply has a bad loaderId")
    return loader


def _sent_request(event: dict) -> dict | None:
    if event.get("method") != "Network.requestWillBeSent":
        return None
    return _dict(_dict(event.get("params")).get("request"))


def _request_row(request: dict, url: str) -> dict:
    method = request.get("method")
    _refuse(not _text(method) or not set(method) <= TOKEN_CHARS, "protocol", "a request event has a method that is not an HTTP token")
    return {"method": method[:16], "url": strip_userinfo(url)}


class _Recording:
    def __init__(self):
        self.requests: list[dict] = []
        self.size = 0
        self.excluded = 0
        self.overflow = 0
        self.blocked = 0

    def add(self, allowlist: Allowlist, request: dict) -> None:
        url = request.get("url")
        if not allowlist.allows(url):
            self.excluded += 1
        elif not self._keep(_request_row(request, url)):
            self.overflow += 1

    def _keep(self, row: dict) -> bool:
        size = len(row["method"].encode()) + len(row["url"].encode())
        if len(self.requests) >= MAX_REQUESTS or self.size + size > MAX_REQUEST_BYTES:
            return False
        self.requests.append(row)
        self.size += size
        return True

    def report(self, queue_dropped: int) -> dict:
        return {"requests": list(self.requests), "excluded": self.excluded, "dropped": queue_dropped + self.overflow,
                "blocked": self.blocked}


class _Pages:
    def __init__(self):
        self._cond = threading.Condition()
        self.seen: set[str] = set()
        self.closed: set[str] = set()
        self.failed: set[str] = set()

    def opened(self, target: str) -> bool:
        with self._cond:
            new = target not in self.seen
            self.seen.add(target)
            return new

    def destroyed(self, target: object) -> None:
        with self._cond:
            if isinstance(target, str) and target in self.seen:
                self.closed.add(target)
                self._cond.notify_all()

    def settle(self, target: str, result: dict | None, error: CdpError | None) -> None:
        if error is None and _dict(result).get("success", True) is True:
            return
        with self._cond:
            self.failed.add(target)
            self._cond.notify_all()

    def refuse_extra(self, deadline: float) -> None:
        with self._cond:
            if not self.seen:
                return
            while not self.seen <= self.closed | self.failed and (left := deadline - time.monotonic()) > 0:
                self._cond.wait(left)
            closed, opened = len(self.closed), len(self.seen)
        raise CdpError("page_escaped", f"the browser context of the tab got {opened} extra pages; "
                                       f"{closed} closed, {opened - closed} not closed")


def _short_id(value: object) -> str | None:
    return value if _text(value) and len(value) <= MAX_ID else None


def _signal(event: dict) -> tuple[str, str | None, str | None] | None:
    params = _dict(event.get("params"))
    method = event.get("method")
    if method == "Page.frameNavigated":
        frame = _dict(params.get("frame"))
        return "commit", _short_id(frame.get("id")), _short_id(frame.get("loaderId"))
    if method == "Page.lifecycleEvent" and params.get("name") == "load":
        return "load", _short_id(params.get("frameId")), _short_id(params.get("loaderId"))
    return None


class _Signals:
    def __init__(self):
        self._cond = threading.Condition()
        self._items: deque[tuple] = deque()
        self._lost = False
        self._error: CdpError | None = None

    def push(self, event: dict) -> None:
        signal = _signal(event)
        if signal is None:
            return
        with self._cond:
            if len(self._items) >= MAX_SIGNALS:
                self._lost = True
            else:
                self._items.append(signal)
            self._cond.notify_all()

    def fail(self, error: CdpError) -> None:
        with self._cond:
            self._error = error
            self._cond.notify_all()

    def reset(self) -> None:
        with self._cond:
            self._items.clear()
            self._lost = False

    def next(self, until: float) -> tuple | None:
        with self._cond:
            _refuse(self._lost, "navigation", f"navigation events were lost: the page sent more than {MAX_SIGNALS}")
            while not self._items:
                if not self._wait(until):
                    return None
            return self._items.popleft()

    def _wait(self, until: float) -> bool:
        if self._error is not None:
            raise self._error.copy()
        left = until - time.monotonic()
        if left > 0:
            self._cond.wait(left)
        return left > 0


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
        self._record, self._pages, self._signals = _Recording(), _Pages(), _Signals()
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
        self._events = self._conn.subscribe(self.session_id, on_failure=self._signals.fail, handler=self._hold)

    def _watch_pages(self, event: dict) -> bool:
        params = _dict(event.get("params"))
        if event.get("method") == "Target.targetDestroyed":
            self._pages.destroyed(params.get("targetId"))
        else:
            self._close_extra(_dict(params.get("targetInfo")))
        return True

    def _close_extra(self, info: dict) -> None:
        target = info.get("targetId")
        mine = info.get("browserContextId") == self.context_id and info.get("type") == "page"
        if mine and isinstance(target, str) and target != self.target_id and self._pages.opened(target):
            self._conn.post("Target.closeTarget", {"targetId": target}, done=functools.partial(self._pages.settle, target))

    def _hold(self, event: dict) -> bool:
        self._signals.push(event)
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
        self._pages.refuse_extra(time.monotonic() + self._timeout)
        return self._session(method, params, timeout)

    def _session(self, method: str, params: dict | None = None, timeout: float | None = None) -> dict:
        return self._conn.send(method, params, self.session_id, self._timeout if timeout is None else timeout)

    def navigate(self, url: str) -> None:
        deadline = time.monotonic() + self._timeout
        reply = self._request_navigation(url, deadline)
        loader = _navigation_loader(reply)
        if loader is not None:
            self._await_load(_LoadChain(reply["frameId"], loader), deadline)
        self._pages.refuse_extra(deadline)

    def _request_navigation(self, url: str, deadline: float) -> dict:
        self.allowlist.check(url)
        self._pages.refuse_extra(deadline)
        self._signals.reset()
        blocked = self._record.blocked
        reply = self._session("Page.navigate", {"url": url})
        if reply.get("errorText"):
            _refuse(self._record.blocked > blocked, "origin_refused", f"the navigation to {_shown(url)} left the origin allowlist")
            raise CdpError("navigation", f"{strip_userinfo(url)!r} failed: {reply['errorText']}")
        return reply

    def _await_load(self, chain: _LoadChain, deadline: float) -> None:
        while True:
            _refuse(time.monotonic() >= deadline, "timeout", f"the page did not load in {self._timeout:g} s")
            event = self._signals.next(min(deadline, time.monotonic() + POLL_SLICE))
            self._pump()
            if event is not None and chain.done(event):
                return

    def _pump(self) -> None:
        for event in self._events.drain() if self._events else []:
            self._observe(event)

    def _observe(self, event: dict) -> None:
        request = _sent_request(event)
        if request is not None:
            self._record.add(self.allowlist, request)

    def refuse_open_popups(self) -> None:
        reply = self._session("Runtime.evaluate", {"expression": POPUP_PROBE, "returnByValue": True})
        _refuse(_dict(reply.get("result")).get("value") is not True, "chrome_refused",
                "this Chrome has popup blocking off: a page can open a second page that sends a request outside "
                "the origin allowlist before the client closes it; use a Chrome with popup blocking on")

    def evaluate(self, expression: str):
        self._pages.refuse_extra(time.monotonic() + self._timeout)
        reply = self._session("Runtime.evaluate", {"expression": expression, "returnByValue": True, "awaitPromise": True})
        if "exceptionDetails" in reply:
            detail = reply["exceptionDetails"]
            text = detail.get("text", "") if isinstance(detail, dict) else ""
            raise CdpError("script", f"the page script threw: {text}")
        result = reply.get("result")
        return result.get("value") if isinstance(result, dict) else None

    def recording(self) -> dict:
        self._pages.refuse_extra(time.monotonic() + self._timeout)
        self._pump()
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
    found = _json_object(done.stdout, "endpoint")
    ws = found.get("ws_url")
    _refuse(not isinstance(ws, str), "endpoint", "horch browser endpoint printed no ws_url")
    loopback_address(ws, ("ws",))
    _check_shared_chrome(found, ws)
    return ws


def _check_shared_chrome(found: dict, ws: str) -> None:
    pid, profile = found.get("pid"), found.get("profile")
    _refuse(not _valid_pid(pid) or not _text(profile), "chrome_refused",
            f"horch browser endpoint names no Chrome process and profile; {SHARED_HINT}")
    _refuse(_port_file_url(Path(profile)) != ws, "chrome_refused",
            f"the debugger {ws} is not the one that the profile {profile} names; {SHARED_HINT}")
    running = _identity(pid)
    _refuse(running is None or not _installed_command(running[1], profile), "chrome_refused",
            f"the shared Chrome (pid {pid}) is not an installed Google Chrome with popup blocking on; {SHARED_HINT}")


def _from_install(command: str) -> bool:
    return any(command == path or command.startswith(path + " ") for path in TRUSTED_CHROMES)


def _switches(command: str) -> set[str]:
    return {word.lstrip("-").split("=", 1)[0] for word in command.split(" ") if word.startswith("-")}


def _installed_command(command: str, profile: str) -> bool:
    one_profile = command.count("-user-data-dir=") == 1 and f"-user-data-dir={profile} " in command + " "
    return _from_install(command) and one_profile and "disable-popup-blocking" not in _switches(command)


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


def _trusted_file(path: str) -> str | None:
    real = os.path.realpath(path)
    return real if real in TRUSTED_CHROMES and _executable(real) else None


def _given_chrome(given: str) -> str:
    real = _trusted_file(given)
    installs = ", ".join(repr(path) for path in TRUSTED_CHROMES)
    _refuse(real is None, "usage", f"{CHROME_ENV} names {os.path.realpath(given)!r}, which is not an installed "
                                   f"Google Chrome program; the installed programs are: {installs}")
    return real


def find_chrome(env) -> str | None:
    given = env.get(CHROME_ENV)
    if given:
        return _given_chrome(given)
    return next(filter(None, map(_trusted_file, TRUSTED_CHROMES)), None)


def _valid_pid(pid: object) -> bool:
    return type(pid) is int and 1 < pid <= PID_MAX


def _try_lock(fd: int) -> bool:
    import fcntl

    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return False
    return True


def _lstat(path: Path) -> os.stat_result:
    try:
        return os.lstat(path)
    except OSError as e:
        raise CdpError("chrome_state", f"{path} cannot be read: {e.strerror or e}") from None


def _fixed_ancestors(path: Path) -> None:
    real = Path(os.path.realpath(path.parent))
    for folder in {path.parent, *path.parent.parents, real, *real.parents}:
        info = _lstat(folder)
        open_to_others = info.st_mode & 0o002 and not info.st_mode & stat.S_ISVTX
        _refuse(info.st_uid not in (0, os.getuid()) or bool(open_to_others), "chrome_state",
                f"{folder} lets another user replace {path}; keep the Chrome state in a folder of this user or root")


def _private_dir(path: Path) -> None:
    _fixed_ancestors(path)
    info = _lstat(path)
    private = stat.S_ISDIR(info.st_mode) and info.st_uid == os.getuid() and not info.st_mode & 0o077
    _refuse(not private, "chrome_state", f"{path} must be a folder of this user with mode 700, not a link")


def _make_private(path: Path, parents: bool = False) -> None:
    try:
        path.mkdir(mode=0o700, parents=parents, exist_ok=True)
    except OSError as e:
        raise CdpError("chrome_state", f"{path} cannot be made: {e.strerror or e}") from None
    _private_dir(path)


def _open_regular(path: Path, flags: int) -> int:
    fd = os.open(path, flags | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    if stat.S_ISREG(os.fstat(fd).st_mode):
        os.set_blocking(fd, True)
        return fd
    os.close(fd)
    raise OSError(0, f"{path.name} is not a regular file")


def _read_small(path: Path) -> str | None:
    try:
        with os.fdopen(_open_regular(path, os.O_RDONLY), "rb") as f:
            return f.read(MAX_HTTP_BODY).decode()
    except (OSError, UnicodeDecodeError):
        return None


def _open_lock(path: Path) -> int:
    try:
        return _open_regular(path, os.O_RDWR | os.O_CREAT)
    except OSError as e:
        raise CdpError("chrome_state", f"{path} cannot be opened: {e.strerror or e}") from None


@contextmanager
def _state_lock(state_dir: Path):
    path = state_dir / LOCK_FILE
    fd = _open_lock(path)
    try:
        deadline = time.monotonic() + LOCK_WAIT
        while not _try_lock(fd):
            _refuse(time.monotonic() > deadline, "lock", f"{path} is held by another process")
            time.sleep(0.05)
        yield
    finally:
        os.close(fd)


def _ps(args: list[str]) -> subprocess.CompletedProcess | None:
    ps = shutil.which("ps", path=SYSTEM_PATH)
    try:
        return subprocess.run([ps, *args], stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace",
                              env={"LC_ALL": "C", "PATH": SYSTEM_PATH}, timeout=PS_TIMEOUT) if ps else None
    except (OSError, subprocess.TimeoutExpired):
        return None


def _exists(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def _identity(pid: object) -> tuple[str, str] | None:
    if not _valid_pid(pid) or not _exists(pid):
        return None
    done = _ps([*PS_FIELDS, str(pid)])
    line = done.stdout.strip() if done is not None and done.returncode == 0 else ""
    if len(line) > 24:
        return line[:24], line[24:].strip()
    _refuse(_exists(pid), "chrome_identity", f"process {pid} runs, but ps cannot show its start time and command")
    return None


def _reap(pid: int) -> None:
    child = CHILDREN.get(pid)
    if child is not None and child.poll() is not None:
        CHILDREN.pop(pid, None)


def _ours(record: dict) -> bool:
    _reap(record["pid"])
    found = _identity(record["pid"])
    flag = f" --user-data-dir={record['profile']} "
    return found is not None and found[0] == record["started"] and flag in f" {found[1]} "


def _read_record(state_dir: Path) -> dict | None:
    try:
        record = _json_object(_read_small(state_dir / RECORD) or "", "record")
    except CdpError:
        return None
    texts = all(isinstance(record.get(key), str) for key in ("ws_url", "started", "profile"))
    return record if texts and _valid_pid(record.get("pid")) else None


def _write_record(state_dir: Path, record: dict) -> None:
    temp = state_dir / f"{RECORD}.{os.getpid()}.tmp"
    try:
        temp.unlink(missing_ok=True)
        with os.fdopen(os.open(temp, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600), "w") as out:
            out.write(json.dumps(record))
        os.replace(temp, state_dir / RECORD)
    except OSError as e:
        temp.unlink(missing_ok=True)
        raise CdpError("chrome_start", f"the Chrome record cannot be written: {e.strerror or e}") from None


def _port_file_url(profile: Path) -> str | None:
    lines = (_read_small(profile / "DevToolsActivePort") or "").split("\n")
    port, path = (lines + [""])[:2]
    usable = port.isascii() and port.isdigit() and len(port) <= 5 and path.startswith("/devtools/browser/")
    return f"ws://127.0.0.1:{int(port)}{path}" if usable else None


def _answers(ws: str, timeout: float) -> bool:
    try:
        return browser_version(ws, timeout).get("webSocketDebuggerUrl") == ws
    except CdpError:
        return False


def _await_start(proc: subprocess.Popen, state_dir: Path, deadline: float) -> str:
    while time.monotonic() < deadline:
        code = proc.poll()
        _refuse(code is not None, "chrome_start", f"Chrome exited with code {code}")
        ws = _port_file_url(state_dir / "profile")
        if ws and _answers(ws, 1.0):
            return ws
        time.sleep(0.1)
    raise CdpError("chrome_start", f"Chrome did not open its debugger in {START_TIMEOUT:g} s")


def _popen_logged(args: list[str], log_path: Path) -> subprocess.Popen:
    log = _open_regular(log_path, os.O_WRONLY | os.O_APPEND | os.O_CREAT)
    try:
        return subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
    finally:
        os.close(log)


def _chrome_args(chrome: str, profile: Path) -> list[str]:
    return [chrome, "--headless", "--remote-debugging-port=0", f"--user-data-dir={profile}", *CHROME_FLAGS]


def _launched_here(command: str, chrome: str, profile: Path) -> bool:
    return f" {command}".endswith(" " + " ".join(_chrome_args(chrome, profile)))


def _spawn_chrome(chrome: str, state_dir: Path) -> subprocess.Popen:
    profile = state_dir / "profile"
    try:
        (profile / "DevToolsActivePort").unlink(missing_ok=True)
        proc = _popen_logged(_chrome_args(chrome, profile), state_dir / "chrome.log")
    except OSError as e:
        raise CdpError("chrome_start", f"Chrome cannot start: {e.strerror or e}") from None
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


def _adopt(proc: subprocess.Popen, state_dir: Path, deadline: float) -> str:
    started = _identity(proc.pid)
    ws = _await_start(proc, state_dir, deadline)
    _refuse(started is None, "chrome_start", "Chrome exited before ps read its start time")
    _write_record(state_dir, {"pid": proc.pid, "ws_url": ws, "started": started[0], "profile": str(state_dir / "profile")})
    return ws


def _attempt(chrome: str, state_dir: Path, deadline: float) -> str:
    proc = _spawn_chrome(chrome, state_dir)
    ws = None
    try:
        ws = _adopt(proc, state_dir, deadline)
    finally:
        if ws is None:
            _end_child(proc)
    return ws


def _profile_leaders(chrome: str, profile: Path) -> list[int]:
    done = _ps(list(PS_ALL))
    _refuse(done is None or done.returncode != 0, "chrome_identity", "ps cannot list the processes of this user")
    rows = [line.split(None, 2) for line in done.stdout.splitlines()]
    return [int(row[0]) for row in rows
            if len(row) == 3 and row[0] == row[1] and row[0].isdigit() and _launched_here(row[2].rstrip(), chrome, profile)]


def _end_orphans(chrome: str, profile: Path) -> bool:
    ended = False
    for pid in _profile_leaders(chrome, profile):
        found = _identity(pid)
        if found is not None and _launched_here(found[1], chrome, profile):
            _end_recorded({"pid": pid, "started": found[0], "profile": str(profile)})
            ended = True
    return ended


def _start_chrome(state_dir: Path, chrome: str) -> str:
    _make_private(state_dir / "profile")
    _end_orphans(chrome, state_dir / "profile")
    return _start_by(chrome, state_dir, time.monotonic() + START_TIMEOUT)


def _start_by(chrome: str, state_dir: Path, deadline: float) -> str:
    starts, last = 0, None
    while starts < START_ATTEMPTS and time.monotonic() < deadline:
        starts += 1
        try:
            return _attempt(chrome, state_dir, deadline)
        except CdpError as e:
            last = e
    raise CdpError("chrome_start", f"Chrome did not become ready after {starts} of {START_ATTEMPTS} starts: "
                                   f"{last.message}; see {state_dir / 'chrome.log'}")


def _end_recorded(record: dict) -> None:
    _end_group(record["pid"], lambda: _ours(record))
    _refuse(_ours(record), "chrome_stop", f"Chrome {record['pid']} did not exit")


def _retire(state_dir: Path, record: dict) -> None:
    _end_recorded(record)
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
    _make_private(state_dir, parents=True)
    with _state_lock(state_dir):
        return _reuse(state_dir, min(timeout, 2.0)) or _start_chrome(state_dir, chrome)


def stop_standalone(state_dir: Path, chrome: str | None = None) -> bool:
    if not os.path.lexists(state_dir):
        return False
    _private_dir(state_dir)
    with _state_lock(state_dir):
        record = _read_record(state_dir)
        if record is None:
            return chrome is not None and _end_orphans(chrome, state_dir / "profile")
        live = _ours(record)
        _retire(state_dir, record)
        return live
