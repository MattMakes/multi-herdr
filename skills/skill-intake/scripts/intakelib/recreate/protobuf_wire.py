from __future__ import annotations

import base64
import binascii
import math
import re
import struct
import zlib
from dataclasses import dataclass, field

PROTO_LIMIT = 1 << 20
MAX_PROTO_FILES = 64
MAX_TYPES = 10000
MAX_NESTING = 24
MAX_FIELDS = 10000
MAX_FRAMES = 1000
FRAME_LIMIT = 64 << 20
MAX_VARINT = 10
WIRE_NAMES = {0: "varint", 1: "fixed64", 2: "len", 5: "fixed32"}
FATAL = frozenset({"too_deep", "too_many_fields"})
TOKEN = re.compile(r"""\s+|//[^\n]*|/\*.*?\*/|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*'"""
                   r"""|\.?[A-Za-z_][A-Za-z0-9_.]*|-?[0-9][0-9A-Za-z_.+-]*|[{}\[\]()<>;=,:]""", re.S)
SKIPPED = frozenset({"/", " ", "\t", "\n", "\r", "\f", "\v"})
INT_TOKEN = re.compile(r"^(0[xX][0-9a-fA-F]+|0[0-7]*|[1-9][0-9]*)$")
NAME = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
TYPE_NAME = re.compile(r"^\.?[A-Za-z_][A-Za-z0-9_]*(\.[A-Za-z_][A-Za-z0-9_]*)*$")
LABELS = frozenset({"optional", "required", "repeated"})
SKIP_STATEMENTS = frozenset({"option", "reserved", "extensions"})
VARINT_SCALARS = {
    "int32": lambda v: _signed(v, 64), "int64": lambda v: _signed(v, 64), "uint32": lambda v: v & 0xFFFFFFFF,
    "uint64": lambda v: v, "sint32": lambda v: (v >> 1) ^ -(v & 1), "sint64": lambda v: (v >> 1) ^ -(v & 1),
    "bool": lambda v: v != 0,
}
FIXED_SCALARS = {
    "fixed64": (1, "<Q"), "sfixed64": (1, "<q"), "double": (1, "<d"),
    "fixed32": (5, "<I"), "sfixed32": (5, "<i"), "float": (5, "<f"),
}
LEN_SCALARS = frozenset({"string", "bytes"})
SCALARS = frozenset(VARINT_SCALARS) | frozenset(FIXED_SCALARS) | LEN_SCALARS
GRPC_TYPES = {
    "application/grpc": "grpc", "application/grpc+proto": "grpc",
    "application/grpc-web": "grpc-web", "application/grpc-web+proto": "grpc-web",
    "application/grpc-web-text": "grpc-web-text", "application/grpc-web-text+proto": "grpc-web-text",
}
PROTO_TYPES = frozenset({"application/x-protobuf", "application/protobuf", "application/vnd.google.protobuf",
                         "application/x-google-protobuf"})
TYPE_PARAMS = ("proto", "messagetype")
BASE64_SEGMENT = re.compile(rb"[A-Za-z0-9+/]+={0,2}")


class ProtoError(ValueError):
    pass


class WireError(ValueError):
    def __init__(self, code: str):
        super().__init__(code)
        self.code = code


class TooLarge(ValueError):
    pass


class _Mismatch(Exception):
    def __init__(self, reason: str):
        super().__init__(reason)
        self.reason = reason


@dataclass
class Field:
    name: str
    number: int
    type: str
    repeated: bool
    scope: str
    target: str | None = None
    kind: str = "scalar"
    entry: "Message | None" = None


@dataclass
class Message:
    name: str
    fields: dict[int, Field] = field(default_factory=dict)


@dataclass
class Schema:
    files: int = 0
    messages: dict[str, Message] = field(default_factory=dict)
    enums: dict[str, dict[int, str]] = field(default_factory=dict)
    rpcs: dict[str, tuple[str, str]] = field(default_factory=dict)
    services: int = 0
    unresolved: set[str] = field(default_factory=set)
    pending_rpcs: list[tuple[str, str, str, str]] = field(default_factory=list)


def _signed(value: int, bits: int) -> int:
    return value - (1 << bits) if value >= 1 << (bits - 1) else value


def expand(data: bytes, wbits: int, limit: int) -> bytes:
    inflater = zlib.decompressobj(wbits)
    out = inflater.decompress(data, limit + 1)
    if len(out) > limit:
        raise TooLarge(f"the expanded body is larger than {limit} bytes")
    if not inflater.eof:
        raise zlib.error("the compressed body is truncated")
    return out


def tokens(text: str) -> list[str]:
    found, pos = [], 0
    while pos < len(text):
        match = TOKEN.match(text, pos)
        if match is None:
            raise ProtoError(f"unexpected text at offset {pos}")
        pos = match.end()
        if match.group()[0] not in SKIPPED:
            found.append(match.group())
    return found


class _Parser:
    def __init__(self, schema: Schema, words: list[str]):
        self.schema = schema
        self.words = words
        self.pos = 0
        self.package = ""

    def peek(self) -> str | None:
        return self.words[self.pos] if self.pos < len(self.words) else None

    def take(self) -> str:
        word = self.peek()
        if word is None:
            raise ProtoError("the file ends inside a declaration")
        self.pos += 1
        return word

    def expect(self, wanted: str) -> None:
        word = self.take()
        if word != wanted:
            raise ProtoError(f"expected {wanted!r}, found {word!r}")

    def name(self) -> str:
        word = self.take()
        if not NAME.match(word):
            raise ProtoError(f"{word!r} is not a name")
        return word

    def type_name(self) -> str:
        word = self.take()
        if not TYPE_NAME.match(word):
            raise ProtoError(f"{word!r} is not a type name")
        return word

    def number(self) -> int:
        word = self.take()
        if not INT_TOKEN.match(word):
            raise ProtoError(f"{word!r} is not a field number")
        return int(word, 0) if not word.startswith("0") or word.lower().startswith("0x") else int(word, 8)

    def skip_statement(self) -> None:
        depth = 0
        while True:
            word = self.take()
            depth += (word in "([{") - (word in ")]}")
            if word == ";" and depth == 0:
                return
            if depth < 0:
                raise ProtoError("unbalanced brackets in a statement")

    def skip_block(self) -> None:
        while self.take() != "{":
            pass
        depth = 1
        while depth:
            word = self.take()
            depth += (word == "{") - (word == "}")

    def skip_options(self) -> None:
        if self.peek() == "[":
            depth = 0
            while True:
                word = self.take()
                depth += (word == "[") - (word == "]")
                if depth == 0:
                    return

    def file(self) -> None:
        while self.peek() is not None:
            self.top_item()

    def top_item(self) -> None:
        word = self.take()
        if word == "package":
            self.package = self.type_name()
            self.expect(";")
        elif word in ("syntax", "edition", "import", "option"):
            self.skip_statement()
        elif word == "extend":
            self.skip_block()
        elif word != ";":
            self.declaration(word, self.package, 1)

    def declaration(self, word: str, scope: str, depth: int) -> None:
        if word == "message":
            self.message(scope, depth)
        elif word == "enum":
            self.enum(scope)
        elif word == "service":
            self.service(scope)
        else:
            raise ProtoError(f"unexpected {word!r}")

    def qualified(self, scope: str, name: str) -> str:
        full = f"{scope}.{name}" if scope else name
        if full in self.schema.messages or full in self.schema.enums:
            raise ProtoError(f"{full} is declared twice")
        if len(self.schema.messages) + len(self.schema.enums) >= MAX_TYPES:
            raise ProtoError(f"the files declare more than {MAX_TYPES} types")
        return full

    def message(self, scope: str, depth: int) -> None:
        if depth > MAX_NESTING:
            raise ProtoError(f"messages nest deeper than {MAX_NESTING} levels")
        full = self.qualified(scope, self.name())
        message = self.schema.messages[full] = Message(full)
        self.expect("{")
        while self.peek() != "}":
            self.message_item(message, depth)
        self.take()

    def message_item(self, message: Message, depth: int) -> None:
        word = self.take()
        if word in ("message", "enum"):
            self.declaration(word, message.name, depth + 1)
        elif word in SKIP_STATEMENTS:
            self.skip_statement()
        elif word == "extend":
            self.skip_block()
        elif word == "oneof":
            self.oneof(message)
        elif word != ";":
            self.field(message, word)

    def oneof(self, message: Message) -> None:
        self.name()
        self.expect("{")
        while self.peek() != "}":
            word = self.take()
            if word == "option":
                self.skip_statement()
            elif word != ";":
                self.field(message, word)
        self.take()

    def field(self, message: Message, word: str) -> None:
        repeated = word == "repeated"
        if word in LABELS:
            word = self.take()
        if word == "group":
            raise ProtoError("proto2 group fields are not supported")
        if word == "map":
            return self.map_field(message)
        self.add_field(message, Field("", 0, word, repeated, message.name))

    def add_field(self, message: Message, found: Field) -> None:
        if found.kind != "map" and not TYPE_NAME.match(found.type):
            raise ProtoError(f"{found.type!r} is not a type name")
        found.name = self.name()
        self.expect("=")
        found.number = self.number()
        self.skip_options()
        self.expect(";")
        if found.number in message.fields or not 0 < found.number < 1 << 29:
            raise ProtoError(f"{message.name} has a bad or repeated field number {found.number}")
        message.fields[found.number] = found

    def map_field(self, message: Message) -> None:
        self.expect("<")
        key = self.type_name()
        self.expect(",")
        value = self.type_name()
        self.expect(">")
        entry = Message(f"{message.name}.<map>")
        entry.fields = {1: Field("key", 1, key, False, message.name), 2: Field("value", 2, value, False, message.name)}
        self.add_field(message, Field("", 0, "<map>", True, message.name, kind="map", entry=entry))

    def enum(self, scope: str) -> None:
        full = self.qualified(scope, self.name())
        values: dict[int, str] = {}
        self.expect("{")
        while self.peek() != "}":
            self.enum_item(values)
        self.take()
        self.schema.enums[full] = values

    def enum_item(self, values: dict[int, str]) -> None:
        word = self.take()
        if word in SKIP_STATEMENTS:
            return self.skip_statement()
        if word == ";":
            return None
        self.expect("=")
        number = self.take()
        if not re.match(r"^-?(0[xX][0-9a-fA-F]+|[0-9]+)$", number):
            raise ProtoError(f"{number!r} is not an enum value")
        values.setdefault(int(number, 0) if "x" in number.lower() else int(number), word)
        self.skip_options()
        self.expect(";")

    def service(self, scope: str) -> None:
        full = f"{scope}.{self.name()}" if scope else self.name()
        self.schema.services += 1
        self.expect("{")
        while self.peek() != "}":
            self.service_item(full, scope)
        self.take()

    def service_item(self, service: str, scope: str) -> None:
        word = self.take()
        if word == "option":
            return self.skip_statement()
        if word == ";":
            return None
        if word != "rpc":
            raise ProtoError(f"unexpected {word!r} in service {service}")
        method = self.name()
        given = self.rpc_type()
        self.expect("returns")
        returned = self.rpc_type()
        self.schema.pending_rpcs.append((f"/{service}/{method}", scope, given, returned))
        if self.peek() == "{":
            self.skip_block()
        else:
            self.expect(";")

    def rpc_type(self) -> str:
        self.expect("(")
        if self.peek() == "stream":
            self.take()
        name = self.type_name()
        self.expect(")")
        return name


def _lookup(schema: Schema, name: str, scope: str) -> str | None:
    if name.startswith("."):
        return name[1:] if name[1:] in schema.messages or name[1:] in schema.enums else None
    parts = scope.split(".") if scope else []
    for cut in range(len(parts), -1, -1):
        candidate = ".".join(parts[:cut] + [name])
        if candidate in schema.messages or candidate in schema.enums:
            return candidate
    return None


def _resolve_field(schema: Schema, found: Field) -> None:
    if found.kind == "map":
        for inner in found.entry.fields.values():
            _resolve_field(schema, inner)
        return
    if found.type in SCALARS:
        return
    target = _lookup(schema, found.type, found.scope)
    found.target = target
    found.kind = "unresolved" if target is None else "message" if target in schema.messages else "enum"
    if target is None:
        schema.unresolved.add(found.type)


def _resolve_rpcs(schema: Schema) -> None:
    for path, scope, given, returned in schema.pending_rpcs:
        found = (_lookup(schema, given, scope), _lookup(schema, returned, scope))
        schema.unresolved.update(name for name, target in zip((given, returned), found) if target is None)
        schema.rpcs[path] = (found[0] or given.lstrip("."), found[1] or returned.lstrip("."))


def parse_proto(files: list[tuple[str, str]]) -> Schema:
    if len(files) > MAX_PROTO_FILES:
        raise ProtoError(f"give at most {MAX_PROTO_FILES} .proto files")
    schema = Schema(files=len(files))
    for name, text in files:
        if len(text.encode("utf-8", "surrogatepass")) > PROTO_LIMIT:
            raise ProtoError(f"{name} is larger than {PROTO_LIMIT} bytes")
        try:
            _Parser(schema, tokens(text)).file()
        except ProtoError as e:
            raise ProtoError(f"{name}: {e}") from None
    for message in schema.messages.values():
        for found in message.fields.values():
            _resolve_field(schema, found)
    _resolve_rpcs(schema)
    return schema


def summary(schema: Schema | None) -> dict:
    if schema is None:
        return {"files": 0, "messages": 0, "services": 0, "unresolved": []}
    return {"files": schema.files, "messages": len(schema.messages), "services": schema.services,
            "unresolved": sorted(schema.unresolved)}


def _varint(data: bytes, pos: int) -> tuple[int, int]:
    value = 0
    for shift in range(MAX_VARINT):
        if pos >= len(data):
            raise WireError("wire_invalid")
        byte = data[pos]
        pos += 1
        value |= (byte & 0x7F) << (7 * shift)
        if not byte & 0x80:
            return value & 0xFFFFFFFFFFFFFFFF, pos
    raise WireError("wire_invalid")


def _take(data: bytes, pos: int, size: int) -> tuple[bytes, int]:
    if size > len(data) - pos:
        raise WireError("wire_invalid")
    return data[pos:pos + size], pos + size


def _payload(data: bytes, pos: int, wire: int) -> tuple[object, int]:
    if wire == 0:
        return _varint(data, pos)
    if wire == 2:
        size, pos = _varint(data, pos)
        return _take(data, pos, size)
    if wire in (1, 5):
        return _take(data, pos, 8 if wire == 1 else 4)
    raise WireError("group_unsupported" if wire in (3, 4) else "wire_invalid")


def read_fields(data: bytes) -> list[tuple[int, int, object]]:
    found, pos = [], 0
    while pos < len(data):
        if len(found) >= MAX_FIELDS:
            raise WireError("too_many_fields")
        key, pos = _varint(data, pos)
        number, wire = key >> 3, key & 7
        if number == 0:
            raise WireError("wire_invalid")
        value, pos = _payload(data, pos, wire)
        found.append((number, wire, value))
    return found


def _utf8(raw: bytes) -> str | None:
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        return None


def blob(raw: bytes) -> dict:
    return {"bytes": len(raw), "text": _utf8(raw)}


def _wire_value(wire: int, raw: object) -> object:
    if wire == 0:
        return raw
    if wire == 2:
        return blob(raw)
    return int.from_bytes(raw, "little")


def _unknown(number: int, name: str | None, wire: int, raw: object, reason: str) -> dict:
    return {"field": number, "name": name, "wire": WIRE_NAMES[wire], "value": _wire_value(wire, raw),
            "reason": reason}


def _json_float(value: float) -> float | str:
    if math.isnan(value):
        return "NaN"
    if math.isinf(value):
        return "Infinity" if value > 0 else "-Infinity"
    return value


def _fixed(kind: str, raw: bytes) -> object:
    value = struct.unpack(FIXED_SCALARS[kind][1], raw)[0]
    return _json_float(value) if isinstance(value, float) else value


def _packed(kind: str, raw: bytes) -> list:
    if kind in VARINT_SCALARS:
        values, pos = [], 0
        while pos < len(raw):
            value, pos = _varint(raw, pos)
            values.append(VARINT_SCALARS[kind](value))
        return values
    size = 8 if FIXED_SCALARS[kind][0] == 1 else 4
    if len(raw) % size:
        raise _Mismatch("packed_invalid")
    return [_fixed(kind, raw[i:i + size]) for i in range(0, len(raw), size)]


def _scalar(kind: str, wire: int, raw: object, repeated: bool) -> object:
    if kind in LEN_SCALARS:
        return _text_scalar(kind, wire, raw)
    if wire == 2 and repeated:
        return _packed(kind, raw)
    expected = 0 if kind in VARINT_SCALARS else FIXED_SCALARS[kind][0]
    if wire != expected:
        raise _Mismatch("wire_mismatch")
    return VARINT_SCALARS[kind](raw) if wire == 0 else _fixed(kind, raw)


def _text_scalar(kind: str, wire: int, raw: object) -> object:
    if wire != 2:
        raise _Mismatch("wire_mismatch")
    if kind == "bytes":
        return blob(raw)
    text = _utf8(raw)
    if text is None:
        raise _Mismatch("utf8_invalid")
    return text


def _enum(schema: Schema, found: Field, wire: int, raw: object) -> object:
    names = schema.enums[found.target]
    values = _scalar("int32", wire, raw, found.repeated)
    if isinstance(values, list):
        return [names.get(v, v) for v in values]
    return names.get(values, values)


def _nested(schema: Schema, message: Message, wire: int, raw: object, depth: int) -> dict:
    if wire != 2:
        raise _Mismatch("wire_mismatch")
    try:
        return _decode(raw, schema, message, depth + 1)
    except WireError as e:
        if e.code in FATAL:
            raise
        raise _Mismatch("message_invalid") from None


def _map_entry(schema: Schema, found: Field, wire: int, raw: object, depth: int) -> dict:
    entry = _nested(schema, found.entry, wire, raw, depth)
    fields = entry["fields"]
    key = fields.get("key", "")
    shown = ("true" if key else "false") if isinstance(key, bool) else str(key)
    return {shown: fields.get("value")}


def _value(schema: Schema, found: Field, wire: int, raw: object, depth: int) -> object:
    if found.kind == "unresolved":
        raise _Mismatch("type_unresolved")
    if found.kind == "message":
        return _nested(schema, schema.messages[found.target], wire, raw, depth)
    if found.kind == "enum":
        return _enum(schema, found, wire, raw)
    if found.kind == "map":
        return _map_entry(schema, found, wire, raw, depth)
    return _scalar(found.type, wire, raw, found.repeated)


def _store(out: dict, found: Field, value: object) -> None:
    fields = out["fields"]
    if found.kind == "map":
        fields.setdefault(found.name, {}).update(value)
    elif not found.repeated:
        fields[found.name] = value
    elif isinstance(value, list) and found.kind != "message":
        fields.setdefault(found.name, []).extend(value)
    else:
        fields.setdefault(found.name, []).append(value)


def _apply(out: dict, schema: Schema, found: Field, item: tuple[int, int, object], depth: int) -> None:
    number, wire, raw = item
    try:
        value = _value(schema, found, wire, raw, depth)
    except _Mismatch as e:
        out["unknown"].append(_unknown(number, found.name, wire, raw, e.reason))
        return
    _store(out, found, value)


def _decode(data: bytes, schema: Schema | None, message: Message | None, depth: int) -> dict:
    if depth > MAX_NESTING:
        raise WireError("too_deep")
    out: dict = {"fields": {}, "unknown": []}
    for number, wire, raw in read_fields(data):
        found = message.fields.get(number) if message else None
        if found is None:
            out["unknown"].append(_unknown(number, None, wire, raw, "field_unknown" if message else "no_type"))
        else:
            _apply(out, schema, found, (number, wire, raw), depth)
    return out


def decode(data: bytes, schema: Schema | None, type_name: str | None) -> dict:
    message = schema.messages[type_name] if schema is not None and type_name is not None else None
    return _decode(data, schema, message, 0)


@dataclass
class Frame:
    index: int
    compressed: bool = False
    trailer: bool = False
    size: int = 0
    payload: bytes | None = None
    error: str | None = None


def _expanded(payload: bytes, coding: str) -> tuple[bytes | None, str | None]:
    if coding != "gzip":
        return None, "compression_unsupported"
    try:
        return expand(payload, 31, FRAME_LIMIT), None
    except TooLarge:
        return None, "body_too_large"
    except zlib.error:
        return None, "compression_invalid"


def _frame(index: int, flags: int, payload: bytes, coding: str) -> Frame:
    found = Frame(index, bool(flags & 0x01), bool(flags & 0x80), len(payload), payload)
    if found.compressed:
        found.payload, found.error = _expanded(payload, coding)
    return found


def read_frames(data: bytes, coding: str) -> list[Frame]:
    found: list[Frame] = []
    pos = 0
    while pos < len(data):
        if len(found) >= MAX_FRAMES:
            found.append(Frame(len(found), error="frame_limit"))
            break
        size = int.from_bytes(data[pos + 1:pos + 5], "big")
        if len(data) - pos < 5 or size > len(data) - pos - 5:
            found.append(Frame(len(found), size=len(data) - pos, error="frame_truncated"))
            break
        found.append(_frame(len(found), data[pos], data[pos + 5:pos + 5 + size], coding))
        pos += 5 + size
    return found


def _text_frames(data: bytes, coding: str) -> list[Frame]:
    try:
        raw = b"".join(base64.b64decode(s, validate=True) for s in BASE64_SEGMENT.findall(data.strip()))
    except (binascii.Error, ValueError):
        return [Frame(0, size=len(data), error="base64_invalid")]
    return read_frames(raw, coding)


def _media(content_type: str) -> tuple[str, dict[str, str]]:
    head, *params = content_type.split(";")
    found = {}
    for param in params:
        key, _, value = param.partition("=")
        found[key.strip().lower()] = value.strip().strip('"').lstrip(".")
    return head.strip().lower(), found


def _rpc_type(schema: Schema | None, path: str, direction: str) -> tuple[str | None, str | None, str | None]:
    if schema is None:
        return None, None, "no_schema"
    rpc = schema.rpcs.get(path)
    if rpc is None:
        return None, None, "rpc_unknown"
    name = rpc[0] if direction == "request" else rpc[1]
    return (name, "rpc", None) if name in schema.messages else (None, None, "type_not_in_schema")


def _param_type(schema: Schema | None, params: dict[str, str]) -> tuple[str | None, str | None, str | None]:
    if schema is None:
        return None, None, "no_schema"
    name = next((params[k] for k in TYPE_PARAMS if params.get(k)), None)
    if name is None:
        return None, None, "type_unknown"
    return (name, "content-type", None) if name in schema.messages else (None, None, "type_not_in_schema")


def _message_row(frame: Frame, schema: Schema | None, type_name: str | None) -> dict:
    row = {"index": frame.index, "compressed": frame.compressed, "trailer": frame.trailer, "bytes": frame.size,
           "message": None, "text": None, "error": frame.error}
    if frame.payload is None or frame.error:
        return row
    if frame.trailer:
        return {**row, "text": frame.payload.decode("utf-8", "replace")}
    try:
        return {**row, "message": decode(frame.payload, schema, type_name)}
    except WireError as e:
        return {**row, "error": e.code}


@dataclass(frozen=True)
class Body:
    content_type: str
    coding: str
    path: str
    direction: str
    data: bytes


def _frames(framing: str, body: Body) -> list[Frame]:
    if framing == "protobuf":
        return [Frame(0, size=len(body.data), payload=body.data)]
    if framing == "grpc-web-text":
        return _text_frames(body.data, body.coding)
    return read_frames(body.data, body.coding)


def decode_body(body: Body, schema: Schema | None) -> dict | None:
    media, params = _media(body.content_type)
    framing = "protobuf" if media in PROTO_TYPES else GRPC_TYPES.get(media)
    if framing is None:
        return None
    if framing == "protobuf":
        type_name, source, unknown = _param_type(schema, params)
    else:
        type_name, source, unknown = _rpc_type(schema, body.path, body.direction)
    messages = [_message_row(f, schema, type_name) for f in _frames(framing, body)]
    return {"framing": framing, "type": type_name, "type_source": source, "unknown": unknown, "messages": messages}
