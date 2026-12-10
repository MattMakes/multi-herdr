from __future__ import annotations

import base64
import hashlib
import io
import json
import re
import zipfile
import zlib
from collections import Counter
from dataclasses import dataclass, field

from .. import task
from . import app_scan, authority, cdp, protobuf_wire, redact, state, web_observe
from .web_observe import HarEntry, WebError

FORMATS = ("mitmproxy", "saz", "qlog")
INPUT_LIMIT = web_observe.INPUT_LIMIT
MAX_EXCHANGES = web_observe.ROW_LIMIT
MAX_MEMBERS = 40000
MEMBER_LIMIT = 64 << 20
SAZ_TOTAL = 256 << 20
EXPANDED_LIMIT = 64 << 20
MAX_DECODED = 4000
RECORD = "web-import.json"
SAZ_NAME = re.compile(r"^raw/([0-9]{1,9})_([cs])\.txt$")
TNET_INT = re.compile(rb"^-?[0-9]{1,30}$")
DEFAULT_PORTS = {"http": 80, "https": 443}
QLOG_PREFIXES = ("h3", "http3", "http")
QLOG_KINDS = {"frame_created": 0, "frame_parsed": 1}
VANTAGE = {"client": ("request", "response"), "server": ("response", "request")}
PSEUDO = (":method", ":scheme", ":authority", ":path")
CODINGS = {"gzip": (31,), "x-gzip": (31,), "deflate": (15, -15)}

Row = tuple[HarEntry | None, str | None]


@dataclass(frozen=True)
class Request:
    fmt: str
    path: str
    allow: cdp.Allowlist
    origins: list[str]
    schema: protobuf_wire.Schema | None


def _invalid(what: str) -> WebError:
    return WebError("input_invalid", what)


def _text(value) -> str:
    if isinstance(value, bytes):
        return value.decode("utf-8", "replace")
    if isinstance(value, str):
        return value
    raise TypeError("not text")


def _header(rows: list[dict], name: str) -> str:
    return next((row["value"] for row in rows if row["name"].lower() == name), "")


def _pairs(items) -> list[dict]:
    return web_observe.pairs([{"name": _text(k), "value": _text(v)} for k, v in items])


def _location(status: int | None, headers: list[dict]) -> str | None:
    found = _header(headers, "location")
    return found if found and status and 300 <= status < 400 else None


def _check_depth(depth: int) -> None:
    if depth > app_scan.MAX_DEPTH:
        raise _invalid(f"the flow file nests deeper than {app_scan.MAX_DEPTH} levels")


class _Tnet:
    def __init__(self, data: bytes):
        self.data = data

    def span(self, pos: int) -> tuple[int, int]:
        colon = self.data.find(b":", pos, pos + 13)
        digits = self.data[pos:colon] if colon >= 0 else b""
        end = colon + 1 + int(digits) if digits.isdigit() else len(self.data)
        if end >= len(self.data):
            raise _invalid(f"the flow file is damaged or truncated at byte {pos}")
        return colon + 1, end

    def value(self, pos: int, depth: int) -> tuple[object, int]:
        _check_depth(depth)
        start, end = self.span(pos)
        return self.typed(self.data[end:end + 1], start, end, depth), end + 1

    def typed(self, kind: bytes, start: int, end: int, depth: int) -> object:
        payload = self.data[start:end]
        if kind in (b"]", b"}"):
            items = self.items(start, end, depth)
            return items if kind == b"]" else self.mapping(items)
        return _scalar(kind, payload)

    def items(self, pos: int, end: int, depth: int) -> list:
        found = []
        while pos < end:
            item, pos = self.value(pos, depth + 1)
            found.append(item)
        if pos != end:
            raise _invalid("a flow list overruns its length")
        return found

    @staticmethod
    def mapping(items: list) -> dict:
        if len(items) % 2:
            raise _invalid("a flow dictionary has a key with no value")
        try:
            return {_text(k): v for k, v in zip(items[::2], items[1::2])}
        except TypeError:
            raise _invalid("a flow dictionary has a key that is not text") from None


def _scalar(kind: bytes, payload: bytes) -> object:
    try:
        return TNET_SCALARS[kind](payload)
    except (KeyError, ValueError, UnicodeDecodeError):
        raise _invalid(f"the flow file holds a bad value of type {kind!r}") from None


def _boolean(payload: bytes) -> bool:
    if payload not in (b"true", b"false"):
        raise ValueError(payload)
    return payload == b"true"


def _null(payload: bytes) -> None:
    if payload:
        raise ValueError(payload)


def _integer(payload: bytes) -> int:
    if not TNET_INT.match(payload):
        raise ValueError(payload)
    return int(payload)


TNET_SCALARS = {b",": bytes, b";": lambda p: p.decode("utf-8"), b"#": _integer, b"^": float, b"!": _boolean,
                b"~": _null}


def _tnet_all(data: bytes) -> list:
    reader, found, pos = _Tnet(data), [], 0
    while pos < len(data):
        if len(found) >= MAX_EXCHANGES:
            raise WebError("input_too_large", f"the flow file holds more than {MAX_EXCHANGES} flows")
        item, pos = reader.value(pos, 1)
        found.append(item)
    return found


def _content(value) -> bytes | None:
    if value is None or isinstance(value, bytes):
        return value
    return _text(value).encode("utf-8")


def _netloc(host: str, port: int, scheme: str) -> str:
    shown = f"[{host}]" if ":" in host else host
    return shown if port == DEFAULT_PORTS[scheme] else f"{shown}:{port}"


def _mitm_request(r: dict) -> dict:
    scheme, port = _text(r["scheme"]).lower(), r["port"]
    if scheme not in DEFAULT_PORTS or not isinstance(port, int) or isinstance(port, bool):
        raise ValueError("bad scheme or port")
    url = f"{scheme}://{_netloc(_text(r['host']), port, scheme)}{_text(r['path'])}"
    return {"url": url, "method": _text(r["method"])[:16], "request_headers": _pairs(r["headers"]),
            "request_body": _content(r.get("content"))}


def _mitm_response(r: dict) -> dict:
    status = r["status_code"]
    if not isinstance(status, int) or isinstance(status, bool):
        raise ValueError("bad status")
    headers = _pairs(r["headers"])
    data = _content(r.get("content"))
    return {"status": status if status > 0 else None, "mime": _header(headers, "content-type"),
            "response_headers": headers, "response_body": data, "redirect": _location(status, headers),
            "body_failure": None if data is not None else "body_missing"}


def _ws_frame(message) -> dict | None:
    if not isinstance(message, list) or len(message) < 3 or not isinstance(message[1], bytes):
        return None
    opcode, content, from_client = message[0], message[1], message[2]
    data = content.decode("utf-8", "replace") if opcode == 1 else base64.b64encode(content).decode("ascii")
    return {"type": "send" if from_client is True else "receive", "opcode": opcode, "data": data}


def _ws_frames(websocket) -> list[dict]:
    messages = websocket.get("messages") if isinstance(websocket, dict) else None
    frames = (_ws_frame(m) for m in messages) if isinstance(messages, list) else ()
    return [f for f in frames if f is not None]


def _flow_skip(flow) -> str | None:
    if not isinstance(flow, dict):
        return "flow_invalid"
    return None if flow.get("type") in ("http", b"http") else "flow_type"


def _flow_entry(flow: dict) -> Row:
    if flow.get("response") is None:
        return None, "no_response"
    request, response = _mitm_request(flow["request"]), _mitm_response(flow["response"])
    return HarEntry(**request, **response, frames=_ws_frames(flow.get("websocket"))), None


def _http_flow(flow: dict) -> Row:
    try:
        return _flow_entry(flow)
    except (KeyError, TypeError, ValueError, AttributeError):
        return None, "flow_invalid"


def _mitm_row(flow) -> Row:
    skip = _flow_skip(flow)
    return (None, skip) if skip else _http_flow(flow)


def parse_mitmproxy(data: bytes) -> list[Row]:
    return [_mitm_row(flow) for flow in _tnet_all(data)]


def _zip(data: bytes) -> zipfile.ZipFile:
    try:
        return zipfile.ZipFile(io.BytesIO(data))
    except (zipfile.BadZipFile, ValueError, OSError, EOFError):
        raise _invalid("the SAZ archive is not a readable zip file") from None


def _member(archive: zipfile.ZipFile, info: zipfile.ZipInfo, limit: int) -> bytes:
    if info.flag_bits & 0x1:
        raise _invalid(f"the SAZ member {info.filename} is encrypted; the import reads no password")
    try:
        with archive.open(info) as f:
            raw = f.read(limit + 1)
    except (zipfile.BadZipFile, zlib.error, OSError, EOFError, RuntimeError, NotImplementedError) as e:
        raise _invalid(f"the SAZ member {info.filename} is damaged ({e})") from None
    if len(raw) > limit:
        raise WebError("input_too_large", f"the SAZ member {info.filename} expands past {limit} bytes")
    return raw


def _saz_infos(archive: zipfile.ZipFile) -> list[tuple[zipfile.ZipInfo, int, str]]:
    infos = archive.infolist()
    if len(infos) > MAX_MEMBERS:
        raise WebError("input_too_large", f"the SAZ archive holds more than {MAX_MEMBERS} members")
    matches = ((info, SAZ_NAME.match(info.filename)) for info in infos)
    return [(info, int(m.group(1)), m.group(2)) for info, m in matches if m]


class _Members:
    def __init__(self, archive: zipfile.ZipFile):
        self.archive = archive
        self.left = SAZ_TOTAL
        self.found: dict[int, dict[str, bytes]] = {}

    def read(self, info: zipfile.ZipInfo, number: int, side: str) -> None:
        raw = _member(self.archive, info, min(MEMBER_LIMIT, self.left))
        self.left -= len(raw)
        self.found.setdefault(number, {})[side] = raw


def _saz_members(archive: zipfile.ZipFile) -> dict[int, dict[str, bytes]]:
    members = _Members(archive)
    for info, number, side in _saz_infos(archive):
        members.read(info, number, side)
    return members.found


def _message(raw: bytes) -> tuple[str, list[dict], bytes] | None:
    head, sep, body = raw.partition(b"\r\n\r\n")
    if not sep:
        return None
    start, *lines = head.decode("latin-1").split("\r\n")
    rows = [line.partition(":") for line in lines]
    if any(not colon for _, colon, _ in rows):
        return None
    return start, _pairs((k.strip(), v.strip()) for k, _, v in rows), body


def _chunk_size(data: bytes, pos: int) -> tuple[int, int]:
    end = data.find(b"\r\n", pos)
    size = int(data[pos:end].split(b";")[0], 16) if end >= 0 else -1
    if size < 0:
        raise ValueError("bad chunk size")
    return size, end + 2


def _chunk(data: bytes, pos: int) -> tuple[bytes, int]:
    size, start = _chunk_size(data, pos)
    if size and data[start + size:start + size + 2] != b"\r\n":
        raise ValueError("bad chunk end")
    return data[start:start + size], start + size + 2


def _dechunk(data: bytes) -> bytes:
    parts = []
    chunk, pos = _chunk(data, 0)
    while chunk:
        parts.append(chunk)
        chunk, pos = _chunk(data, pos)
    return b"".join(parts)


def _inflate(data: bytes, coding: str) -> bytes:
    error: Exception = ValueError(coding)
    for wbits in CODINGS[coding]:
        try:
            return protobuf_wire.expand(data, wbits, EXPANDED_LIMIT)
        except zlib.error as e:
            error = e
    raise error


def _codings(headers: list[dict]) -> list[str]:
    found = [c.strip().lower() for c in _header(headers, "content-encoding").split(",")]
    return [c for c in reversed(found) if c and c != "identity"]


def _unwrap(transfer: str, body: bytes, codings: list[str]) -> bytes:
    body = _dechunk(body) if "chunked" in transfer.lower() else body
    for coding in codings:
        body = _inflate(body, coding)
    return body


def _unwrapped(transfer: str, body: bytes, codings: list[str]) -> tuple[bytes | None, str | None]:
    try:
        return _unwrap(transfer, body, codings), None
    except protobuf_wire.TooLarge:
        return None, "body_too_large"
    except (ValueError, zlib.error):
        return None, "body_invalid"


def _decoded_body(headers: list[dict], body: bytes) -> tuple[bytes | None, str | None]:
    codings = _codings(headers)
    if any(c not in CODINGS for c in codings):
        return None, "encoding_unsupported"
    return _unwrapped(_header(headers, "transfer-encoding"), body, codings)


def _request_line(start: str) -> tuple[str, str] | None:
    parts = start.split(" ")
    if len(parts) != 3 or not parts[2].startswith("HTTP/"):
        return None
    return parts[0], parts[1]


def _status_line(start: str) -> int | None:
    parts = start.split(" ", 2)
    ok = len(parts) >= 2 and parts[0].startswith("HTTP/") and parts[1].isdigit() and len(parts[1]) == 3
    return int(parts[1]) if ok else None


def _target_skip(line: tuple[str, str] | None) -> str | None:
    if line is None:
        return "message_invalid"
    if line[0].upper() == "CONNECT":
        return "tunnel"
    return None if line[1].lower().startswith(("http://", "https://")) else "url_relative"


def _request_fields(line: tuple[str, str], headers: list[dict], raw_body: bytes) -> dict:
    body, _ = _decoded_body(headers, raw_body)
    return {"url": line[1], "method": line[0][:16], "request_headers": headers, "request_body": body or None}


def _saz_request(raw: bytes | None) -> tuple[dict | None, str | None]:
    message = _message(raw) if raw is not None else None
    line = _request_line(message[0]) if message else None
    skip = _target_skip(line)
    return (None, skip) if skip else (_request_fields(line, message[1], message[2]), None)


def _saz_response(raw: bytes | None) -> tuple[dict | None, str | None]:
    if raw is None:
        return None, "no_response"
    message = _message(raw)
    status = _status_line(message[0]) if message else None
    if status is None:
        return None, "message_invalid"
    body, failure = _decoded_body(message[1], message[2])
    return {"status": status, "mime": _header(message[1], "content-type"), "response_headers": message[1],
            "response_body": body, "redirect": _location(status, message[1]), "body_failure": failure}, None


def _saz_row(pair: dict[str, bytes]) -> Row:
    request, skip = _saz_request(pair.get("c"))
    if request is None:
        return None, skip
    response, skip = _saz_response(pair.get("s"))
    return (HarEntry(**request, **response), None) if response is not None else (None, skip)


def parse_saz(data: bytes) -> list[Row]:
    with _zip(data) as archive:
        members = _saz_members(archive)
    return [_saz_row(members[n]) for n in sorted(members)]


def _json(data: bytes, what: str):
    try:
        doc = json.loads(data)
        app_scan.require_shallow(doc)
        return doc
    except (ValueError, UnicodeDecodeError, RecursionError) as e:
        raise _invalid(f"{what} is not shallow JSON: {e}") from None


def _seq_trace(data: bytes) -> dict:
    records = [_json(part, "a JSON-SEQ record") for part in data.split(b"\x1e")[1:] if part.strip()]
    header = records[0] if records and isinstance(records[0], dict) else {}
    trace = header.get("trace") if isinstance(header.get("trace"), dict) else {}
    return {"vantage_point": trace.get("vantage_point"), "events": records[1:]}


def _traces(data: bytes) -> list:
    if data[:1] == b"\x1e":
        return [_seq_trace(data)]
    doc = _json(data, "the qlog file")
    traces = doc.get("traces") if isinstance(doc, dict) else None
    if not isinstance(traces, list):
        raise _invalid("the qlog file has no traces list")
    return traces


@dataclass
class _Side:
    headers: list[dict] | None = None
    chunks: list[bytes] = field(default_factory=list)
    failure: str | None = None

    def body(self) -> tuple[bytes | None, str | None]:
        if self.failure:
            return None, self.failure
        return b"".join(self.chunks), None


def _qlog_headers(rows) -> list[dict] | None:
    if not isinstance(rows, list):
        return None
    items = [(r.get("name"), r.get("value")) for r in rows if isinstance(r, dict)]
    return _pairs((k, v) for k, v in items if isinstance(k, str) and isinstance(v, str))


def _qlog_chunk(side: _Side, raw) -> None:
    raw = raw if isinstance(raw, dict) else {}
    hex_data, size = raw.get("data"), raw.get("length")
    if isinstance(hex_data, str):
        try:
            side.chunks.append(bytes.fromhex(hex_data))
        except ValueError:
            side.failure = "body_invalid"
    elif isinstance(size, int) and size > 0:
        side.failure = side.failure or "body_missing"


def _dict(value) -> dict:
    return value if isinstance(value, dict) else {}


def _event_kind(name) -> int | None:
    prefix, _, kind = str(name).partition(":")
    return QLOG_KINDS.get(kind) if prefix in QLOG_PREFIXES else None


def _frame_event(event: dict) -> tuple[int, int, dict, object] | None:
    kind = _event_kind(event.get("name", ""))
    data = _dict(event.get("data"))
    if kind is None or not isinstance(data.get("stream_id"), int):
        return None
    frame = _dict(data.get("frame"))
    return data["stream_id"], kind, frame, data.get("raw", frame.get("raw"))


class _Streams:
    def __init__(self, sides: tuple[str, str]):
        self.sides = sides
        self.streams: dict[int, dict[str, _Side]] = {}
        self.skipped: list[str] = []

    def event(self, event) -> None:
        if not isinstance(event, dict):
            self.skipped.append("event_form")
            return
        found = _frame_event(event)
        if found is not None:
            stream, kind, frame, raw = found
            self.frame(stream, self.sides[kind], frame, raw)

    def frame(self, stream: int, side_name: str, frame: dict, raw) -> None:
        kind = frame.get("frame_type")
        if kind not in ("headers", "data"):
            return
        side = self.streams.setdefault(stream, {"request": _Side(), "response": _Side()})[side_name]
        if kind == "data":
            _qlog_chunk(side, raw)
        elif side.headers is None:
            side.headers = _qlog_headers(frame.get("headers"))

    def rows(self) -> list[Row]:
        return [(None, reason) for reason in self.skipped] + [_stream_row(s) for s in self.streams.values()]


def _pseudo(headers: list[dict] | None) -> dict[str, str]:
    return {row["name"]: row["value"] for row in headers or [] if row["name"].startswith(":")}


def _stream_request(side: _Side) -> dict | None:
    pseudo = _pseudo(side.headers)
    if any(not pseudo.get(name) for name in PSEUDO):
        return None
    body, _ = side.body()
    return {"url": f"{pseudo[':scheme']}://{pseudo[':authority']}{pseudo[':path']}",
            "method": pseudo[":method"][:16], "request_headers": side.headers, "request_body": body or None}


def _stream_response(side: _Side) -> dict | None:
    status = _pseudo(side.headers).get(":status", "")
    if not (status.isdigit() and len(status) == 3):
        return None
    body, failure = side.body()
    headers = side.headers or []
    return {"status": int(status), "mime": _header(headers, "content-type"), "response_headers": headers,
            "response_body": body, "redirect": _location(int(status), headers), "body_failure": failure}


def _stream_row(sides: dict[str, _Side]) -> Row:
    request = _stream_request(sides["request"])
    if request is None:
        return None, "headers_incomplete"
    response = _stream_response(sides["response"])
    return (HarEntry(**request, **response), None) if response is not None else (None, "no_response")


def _trace_rows(trace) -> list[Row]:
    vantage = trace.get("vantage_point") if isinstance(trace, dict) else None
    sides = VANTAGE.get(vantage.get("type")) if isinstance(vantage, dict) else None
    if sides is None:
        return [(None, "vantage_unknown")]
    streams = _Streams(sides)
    events = trace.get("events")
    for event in events if isinstance(events, list) else []:
        streams.event(event)
    return streams.rows()


def parse_qlog(data: bytes) -> list[Row]:
    return [row for trace in _traces(data) for row in _trace_rows(trace)]


PARSERS = {"mitmproxy": parse_mitmproxy, "saz": parse_saz, "qlog": parse_qlog}


class _Linked(web_observe.Recorder):
    def __init__(self, origins: list[str], allow, declared: list[str]):
        super().__init__("har", origins, allow, web_observe.new_capture_id(), declared)
        self.entry = -1
        self.owner: dict[int, tuple[dict, int]] = {}
        self.seqs: dict[int, int] = {}

    def add(self, key: str, record: dict) -> dict | None:
        row = super().add(key, record)
        if key == "http":
            _, entry = self.owner.pop(id(record), (record, self.entry))
            if row is not None:
                self.seqs[entry] = row["seq"]
        return row

    def feed(self, har: web_observe.HarImport, entry: int, e: HarEntry | None) -> None:
        self.entry = entry
        har.entry(e)
        for waiting in har.pending.values():
            for tx in waiting:
                self.owner.setdefault(id(tx), (tx, entry))

    def load(self, c, rows: list[Row]) -> web_observe.Scripts:
        har = web_observe.HarImport(self)
        for entry, (e, _) in enumerate(rows):
            self.feed(har, entry, e)
        store = web_observe.Scripts(c, self.capture_id)
        har.close(store)
        return store


def _bodies(e: HarEntry) -> list[protobuf_wire.Body]:
    path = web_observe.url_path(e.url)
    sides = (("request", e.request_headers, e.request_body), ("response", e.response_headers, e.response_body))
    return [protobuf_wire.Body(_header(h, "content-type"), _header(h, "grpc-encoding").strip().lower() or "identity",
                               path, direction, data) for direction, h, data in sides if data is not None]


@dataclass
class _Decoded:
    rows: list[dict] = field(default_factory=list)
    omitted: Counter = field(default_factory=Counter)

    def add(self, row: dict) -> None:
        if len(self.rows) >= MAX_DECODED:
            self.omitted["decoded_limit"] += 1
        else:
            self.rows.append(row)

    def extend(self, rows: list[dict]) -> None:
        for row in rows:
            self.add(row)


def _entry_rows(e: HarEntry, seq: int | None, entry: int, schema) -> list[dict]:
    parts = ((body.direction, protobuf_wire.decode_body(body, schema)) for body in _bodies(e))
    return [{"seq": seq, "entry": entry, "direction": side, **part} for side, part in parts if part is not None]


def _allowed(rows: list[Row], recorder: _Linked) -> list[tuple[int, HarEntry]]:
    return [(entry, e) for entry, (e, _) in enumerate(rows) if e is not None and recorder.allows(e.url)]


def _decode_all(rows: list[Row], recorder: _Linked, schema) -> _Decoded:
    found = _Decoded()
    for entry, e in _allowed(rows, recorder):
        found.extend(_entry_rows(e, recorder.seqs.get(entry), entry, schema))
    return found


@dataclass(frozen=True)
class _Input:
    fmt: str
    data: bytes
    rows: list[Row]


def _input_fields(source: _Input) -> dict:
    skipped = Counter(reason for _, reason in source.rows if reason)
    return {"format": source.fmt, "input_sha256": hashlib.sha256(source.data).hexdigest(),
            "input_bytes": len(source.data), "exchanges": len(source.rows), "skipped": dict(sorted(skipped.items()))}


def _record_data(out: web_observe.Output, req: Request, source: _Input, recorder: _Linked) -> dict:
    decoded = _decode_all(source.rows, recorder, req.schema)
    return {"capture_id": recorder.capture_id, "task_id": out.task_id, "created": task.now(),
            "capture": f"runs/{recorder.capture_id}/capture.json", **_input_fields(source),
            "schema": protobuf_wire.summary(req.schema), "decoded": decoded.rows,
            "omitted": dict(sorted(decoded.omitted.items()))}


def _limited(body: bytes) -> bytes:
    if len(body) > web_observe.ARTIFACT_LIMIT:
        raise WebError("record_too_large", f"{RECORD} would hold {len(body)} bytes; the limit is "
                       f"{web_observe.ARTIFACT_LIMIT}")
    return body


def _checked(out: web_observe.Output, data: dict) -> tuple[dict, bytes]:
    doc = web_observe.redacted(data, out.declared, Counter(), Counter())
    state.validate(out.c / RECORD, doc, "web-import")
    return doc, _limited(redact.serialize(doc))


def _read(req: Request) -> _Input:
    data = web_observe.read_input(req.path, INPUT_LIMIT)
    rows = PARSERS[req.fmt](data)
    if len(rows) > MAX_EXCHANGES:
        raise WebError("input_too_large", f"{req.path} holds more than {MAX_EXCHANGES} exchanges")
    return _Input(req.fmt, data, rows)


def _publish(out: web_observe.Output, recorder: _Linked, store: web_observe.Scripts, body: bytes) -> dict:
    capture = web_observe.write_capture(out, recorder, store)
    with state.transition(out.task):
        authority.record(out.task, out.c / "runs" / recorder.capture_id / RECORD, body)
    return capture


def import_capture(out: web_observe.Output, req: Request) -> tuple[dict, dict]:
    source = _read(req)
    recorder = _Linked(req.origins, req.allow.allows, out.declared)
    store = recorder.load(out.c, source.rows)
    record, body = _checked(out, _record_data(out, req, source, recorder))
    return _publish(out, recorder, store, body), record
