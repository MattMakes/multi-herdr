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
OCTAL = re.compile(r"^0[0-7]+$")
ENUM_VALUE = re.compile(r"^-?(0[xX][0-9a-fA-F]+|[0-9]+)$")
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
FIXED_SIZES = {1: 8, 5: 4}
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


def _field_number(word: str) -> int:
    if not INT_TOKEN.match(word):
        raise ProtoError(f"{word!r} is not a field number")
    return int(word, 8) if OCTAL.match(word) else int(word, 0)


def _enum_number(word: str) -> int:
    if not ENUM_VALUE.match(word):
        raise ProtoError(f"{word!r} is not an enum value")
    return int(word, 16) if "x" in word.lower() else int(word)


def _place(message: Message, found: Field) -> None:
    if found.number in message.fields or not 0 < found.number < 1 << 29:
        raise ProtoError(f"{message.name} has a bad or repeated field number {found.number}")
    message.fields[found.number] = found


def _bracket(word: str) -> int:
    return (word in ("(", "[", "{")) - (word in (")", "]", "}"))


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

    def skip_statement(self) -> None:
        depth = _bracket(self.take())
        while depth or self.words[self.pos - 1] != ";":
            depth += _bracket(self.take())
            if depth < 0:
                raise ProtoError("unbalanced brackets in a statement")

    def skip_block(self) -> None:
        while self.take() != "{":
            pass
        self.skip_until(1, "{", "}")

    def skip_until(self, depth: int, opener: str, closer: str) -> None:
        while depth:
            word = self.take()
            depth += (word == opener) - (word == closer)

    def skip_options(self) -> None:
        if self.peek() == "[":
            self.take()
            self.skip_until(1, "[", "]")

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
        MESSAGE_ITEMS.get(word, _Parser.item_field)(self, message, word, depth)

    def item_nested(self, message: Message, word: str, depth: int) -> None:
        self.declaration(word, message.name, depth + 1)

    def item_statement(self, message: Message, word: str, depth: int) -> None:
        self.skip_statement()

    def item_block(self, message: Message, word: str, depth: int) -> None:
        self.skip_block()

    def item_oneof(self, message: Message, word: str, depth: int) -> None:
        self.oneof(message)

    def item_empty(self, message: Message, word: str, depth: int) -> None:
        return None

    def item_field(self, message: Message, word: str, depth: int) -> None:
        self.field(message, word)

    def oneof(self, message: Message) -> None:
        self.name()
        self.expect("{")
        while self.peek() != "}":
            self.oneof_item(message, self.take())
        self.take()

    def oneof_item(self, message: Message, word: str) -> None:
        if word == "option":
            self.skip_statement()
        elif word != ";":
            self.field(message, word)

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
        found.number = self.assigned()
        self.skip_options()
        self.expect(";")
        _place(message, found)

    def assigned(self) -> int:
        self.expect("=")
        return _field_number(self.take())

    def map_types(self) -> tuple[str, str]:
        self.expect("<")
        key = self.type_name()
        self.expect(",")
        value = self.type_name()
        self.expect(">")
        return key, value

    def map_field(self, message: Message) -> None:
        key, value = self.map_types()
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
            self.skip_statement()
        elif word != ";":
            self.enum_value(values, word)

    def enum_value(self, values: dict[int, str], word: str) -> None:
        self.expect("=")
        values.setdefault(_enum_number(self.take()), word)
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
            self.skip_statement()
        elif word == "rpc":
            self.rpc(service, scope)
        elif word != ";":
            raise ProtoError(f"unexpected {word!r} in service {service}")

    def rpc(self, service: str, scope: str) -> None:
        method = self.name()
        given = self.rpc_type()
        self.expect("returns")
        self.schema.pending_rpcs.append((f"/{service}/{method}", scope, given, self.rpc_type()))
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


MESSAGE_ITEMS = {"message": _Parser.item_nested, "enum": _Parser.item_nested, "option": _Parser.item_statement,
                 "reserved": _Parser.item_statement, "extensions": _Parser.item_statement,
                 "extend": _Parser.item_block, "oneof": _Parser.item_oneof, ";": _Parser.item_empty}


def _scopes(scope: str) -> list[str]:
    parts = scope.split(".") if scope else []
    return [".".join(parts[:cut]) for cut in range(len(parts), -1, -1)]


def _candidates(name: str, scope: str) -> list[str]:
    if name.startswith("."):
        return [name[1:]]
    return [f"{prefix}.{name}" if prefix else name for prefix in _scopes(scope)]


def _declared(schema: Schema, name: str) -> bool:
    return name in schema.messages or name in schema.enums


def _lookup(schema: Schema, name: str, scope: str) -> str | None:
    return next((c for c in _candidates(name, scope) if _declared(schema, c)), None)


def _kind(schema: Schema, target: str | None) -> str:
    if target is None:
        return "unresolved"
    return "message" if target in schema.messages else "enum"


def _resolve_named(schema: Schema, found: Field) -> None:
    found.target = _lookup(schema, found.type, found.scope)
    found.kind = _kind(schema, found.target)
    if found.target is None:
        schema.unresolved.add(found.type)


def _resolve_field(schema: Schema, found: Field) -> None:
    if found.kind == "map":
        _resolve_fields(schema, found.entry)
    elif found.type not in SCALARS:
        _resolve_named(schema, found)


def _resolve_fields(schema: Schema, message: Message) -> None:
    for found in message.fields.values():
        _resolve_field(schema, found)


def _rpc_side(schema: Schema, name: str, scope: str) -> str:
    target = _lookup(schema, name, scope)
    if target is None:
        schema.unresolved.add(name)
    return target or name.lstrip(".")


def _resolve_rpcs(schema: Schema) -> None:
    for path, scope, given, returned in schema.pending_rpcs:
        schema.rpcs[path] = (_rpc_side(schema, given, scope), _rpc_side(schema, returned, scope))


def _parse_file(schema: Schema, name: str, text: str) -> None:
    if len(text.encode("utf-8", "surrogatepass")) > PROTO_LIMIT:
        raise ProtoError(f"{name} is larger than {PROTO_LIMIT} bytes")
    try:
        _Parser(schema, tokens(text)).file()
    except ProtoError as e:
        raise ProtoError(f"{name}: {e}") from None


def parse_proto(files: list[tuple[str, str]]) -> Schema:
    if len(files) > MAX_PROTO_FILES:
        raise ProtoError(f"give at most {MAX_PROTO_FILES} .proto files")
    schema = Schema(files=len(files))
    for name, text in files:
        _parse_file(schema, name, text)
    for message in schema.messages.values():
        _resolve_fields(schema, message)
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
        value |= (data[pos] & 0x7F) << (7 * shift)
        pos += 1
        if not data[pos - 1] & 0x80:
            return value & 0xFFFFFFFFFFFFFFFF, pos
    raise WireError("wire_invalid")


def _take(data: bytes, pos: int, size: int) -> tuple[bytes, int]:
    if size > len(data) - pos:
        raise WireError("wire_invalid")
    return data[pos:pos + size], pos + size


def _sized(data: bytes, pos: int) -> tuple[bytes, int]:
    size, pos = _varint(data, pos)
    return _take(data, pos, size)


def _payload(data: bytes, pos: int, wire: int) -> tuple[object, int]:
    if wire == 0:
        return _varint(data, pos)
    if wire == 2:
        return _sized(data, pos)
    if wire in FIXED_SIZES:
        return _take(data, pos, FIXED_SIZES[wire])
    raise WireError("group_unsupported" if wire in (3, 4) else "wire_invalid")


def _field_at(data: bytes, pos: int) -> tuple[tuple[int, int, object], int]:
    key, pos = _varint(data, pos)
    if key >> 3 == 0:
        raise WireError("wire_invalid")
    value, pos = _payload(data, pos, key & 7)
    return (key >> 3, key & 7, value), pos


def read_fields(data: bytes) -> list[tuple[int, int, object]]:
    found, pos = [], 0
    while pos < len(data):
        if len(found) >= MAX_FIELDS:
            raise WireError("too_many_fields")
        item, pos = _field_at(data, pos)
        found.append(item)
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


def _unknown(item: tuple[int, int, object], name: str | None, reason: str) -> dict:
    number, wire, raw = item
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


def _packed_varints(kind: str, raw: bytes) -> list:
    values, pos = [], 0
    while pos < len(raw):
        value, pos = _varint(raw, pos)
        values.append(VARINT_SCALARS[kind](value))
    return values


def _packed_fixed(kind: str, raw: bytes) -> list:
    size = FIXED_SIZES[FIXED_SCALARS[kind][0]]
    if len(raw) % size:
        raise _Mismatch("packed_invalid")
    return [_fixed(kind, raw[i:i + size]) for i in range(0, len(raw), size)]


def _packed(kind: str, raw: bytes) -> list:
    return _packed_varints(kind, raw) if kind in VARINT_SCALARS else _packed_fixed(kind, raw)


def _number(kind: str, wire: int, raw: object) -> object:
    expected = 0 if kind in VARINT_SCALARS else FIXED_SCALARS[kind][0]
    if wire != expected:
        raise _Mismatch("wire_mismatch")
    return VARINT_SCALARS[kind](raw) if wire == 0 else _fixed(kind, raw)


def _string(raw: bytes) -> str:
    text = _utf8(raw)
    if text is None:
        raise _Mismatch("utf8_invalid")
    return text


def _text_scalar(kind: str, wire: int, raw: object) -> object:
    if wire != 2:
        raise _Mismatch("wire_mismatch")
    return blob(raw) if kind == "bytes" else _string(raw)


def _scalar(kind: str, wire: int, raw: object, repeated: bool) -> object:
    if kind in LEN_SCALARS:
        return _text_scalar(kind, wire, raw)
    return _packed(kind, raw) if wire == 2 and repeated else _number(kind, wire, raw)


def _enum(names: dict[int, str], found: Field, wire: int, raw: object) -> object:
    values = _scalar("int32", wire, raw, found.repeated)
    if isinstance(values, list):
        return [names.get(v, v) for v in values]
    return names.get(values, values)


def _map_entry(entry: dict) -> dict:
    key = entry["fields"].get("key", "")
    shown = ("true" if key else "false") if isinstance(key, bool) else str(key)
    return {shown: entry["fields"].get("value")}


def _escalated(error: WireError) -> Exception:
    return error if error.code in FATAL else _Mismatch("message_invalid")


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


class _Decoder:
    def __init__(self, schema: Schema | None, depth: int):
        self.schema = schema
        self.depth = depth

    def message(self, data: bytes, message: Message | None) -> dict:
        if self.depth > MAX_NESTING:
            raise WireError("too_deep")
        out: dict = {"fields": {}, "unknown": []}
        for item in read_fields(data):
            self.field(out, message, item)
        return out

    def field(self, out: dict, message: Message | None, item: tuple[int, int, object]) -> None:
        found = message.fields.get(item[0]) if message else None
        if found is None:
            out["unknown"].append(_unknown(item, None, "field_unknown" if message else "no_type"))
        else:
            self.known(out, found, item)

    def known(self, out: dict, found: Field, item: tuple[int, int, object]) -> None:
        try:
            _store(out, found, VALUE_READERS[found.kind](self, found, item[1], item[2]))
        except _Mismatch as e:
            out["unknown"].append(_unknown(item, found.name, e.reason))

    def nested(self, message: Message, wire: int, raw: object) -> dict:
        if wire != 2:
            raise _Mismatch("wire_mismatch")
        try:
            return _Decoder(self.schema, self.depth + 1).message(raw, message)
        except WireError as e:
            raise _escalated(e) from None


def _message_value(decoder: _Decoder, found: Field, wire: int, raw: object) -> object:
    return decoder.nested(decoder.schema.messages[found.target], wire, raw)


def _enum_value(decoder: _Decoder, found: Field, wire: int, raw: object) -> object:
    return _enum(decoder.schema.enums[found.target], found, wire, raw)


def _map_value(decoder: _Decoder, found: Field, wire: int, raw: object) -> object:
    return _map_entry(decoder.nested(found.entry, wire, raw))


def _scalar_value(decoder: _Decoder, found: Field, wire: int, raw: object) -> object:
    return _scalar(found.type, wire, raw, found.repeated)


def _unresolved_value(decoder: _Decoder, found: Field, wire: int, raw: object) -> object:
    raise _Mismatch("type_unresolved")


VALUE_READERS = {"message": _message_value, "enum": _enum_value, "map": _map_value, "scalar": _scalar_value,
                 "unresolved": _unresolved_value}


def decode(data: bytes, schema: Schema | None, type_name: str | None) -> dict:
    message = schema.messages[type_name] if schema is not None and type_name is not None else None
    return _Decoder(schema, 0).message(data, message)


@dataclass
class Frame:
    index: int
    compressed: bool = False
    trailer: bool = False
    size: int = 0
    payload: bytes | None = None
    error: str | None = None


def _gunzip(payload: bytes) -> tuple[bytes | None, str | None]:
    try:
        return expand(payload, 31, FRAME_LIMIT), None
    except TooLarge:
        return None, "body_too_large"
    except zlib.error:
        return None, "compression_invalid"


def _expanded(payload: bytes, coding: str) -> tuple[bytes | None, str | None]:
    if coding != "gzip":
        return None, "compression_unsupported"
    return _gunzip(payload)


def _frame(index: int, flags: int, payload: bytes, coding: str) -> Frame:
    found = Frame(index, bool(flags & 0x01), bool(flags & 0x80), len(payload), payload)
    if found.compressed:
        found.payload, found.error = _expanded(payload, coding)
    return found


def _frame_size(data: bytes, pos: int) -> int | None:
    size = int.from_bytes(data[pos + 1:pos + 5], "big")
    return size if len(data) - pos >= 5 and size <= len(data) - pos - 5 else None


def _next_frame(data: bytes, pos: int, index: int, coding: str) -> tuple[Frame, int]:
    if index >= MAX_FRAMES:
        return Frame(index, error="frame_limit"), len(data)
    size = _frame_size(data, pos)
    if size is None:
        return Frame(index, size=len(data) - pos, error="frame_truncated"), len(data)
    return _frame(index, data[pos], data[pos + 5:pos + 5 + size], coding), pos + 5 + size


def read_frames(data: bytes, coding: str) -> list[Frame]:
    found: list[Frame] = []
    pos = 0
    while pos < len(data):
        frame, pos = _next_frame(data, pos, len(found), coding)
        found.append(frame)
    return found


def _text_frames(data: bytes, coding: str) -> list[Frame]:
    try:
        raw = b"".join(base64.b64decode(s, validate=True) for s in BASE64_SEGMENT.findall(data.strip()))
    except (binascii.Error, ValueError):
        return [Frame(0, size=len(data), error="base64_invalid")]
    return read_frames(raw, coding)


def _media(content_type: str) -> tuple[str, dict[str, str]]:
    head, *params = content_type.split(";")
    pairs = (param.partition("=") for param in params)
    return head.strip().lower(), {k.strip().lower(): v.strip().strip('"').lstrip(".") for k, _, v in pairs}


def _typed(name: str | None, source: str | None, unknown: str | None) -> dict:
    return {"type": name, "type_source": source, "unknown": unknown}


def _known_type(schema: Schema, name: str, source: str) -> dict:
    return _typed(name, source, None) if name in schema.messages else _typed(None, None, "type_not_in_schema")


def _rpc_type(schema: Schema | None, path: str, direction: str) -> dict:
    if schema is None:
        return _typed(None, None, "no_schema")
    rpc = schema.rpcs.get(path)
    if rpc is None:
        return _typed(None, None, "rpc_unknown")
    return _known_type(schema, rpc[0] if direction == "request" else rpc[1], "rpc")


def _param_type(schema: Schema | None, params: dict[str, str]) -> dict:
    if schema is None:
        return _typed(None, None, "no_schema")
    name = next((params[k] for k in TYPE_PARAMS if params.get(k)), None)
    if name is None:
        return _typed(None, None, "type_unknown")
    return _known_type(schema, name, "content-type")


def _frame_row(frame: Frame) -> dict:
    return {"index": frame.index, "compressed": frame.compressed, "trailer": frame.trailer, "bytes": frame.size,
            "message": None, "text": None, "error": frame.error}


def _frame_content(frame: Frame, schema: Schema | None, type_name: str | None) -> dict:
    if frame.trailer:
        return {"text": frame.payload.decode("utf-8", "replace")}
    try:
        return {"message": decode(frame.payload, schema, type_name)}
    except WireError as e:
        return {"error": e.code}


def _message_row(frame: Frame, schema: Schema | None, type_name: str | None) -> dict:
    row = _frame_row(frame)
    if frame.payload is not None and not frame.error:
        row.update(_frame_content(frame, schema, type_name))
    return row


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


def _framing(content_type: str) -> str | None:
    media = _media(content_type)[0]
    return "protobuf" if media in PROTO_TYPES else GRPC_TYPES.get(media)


def _body_type(framing: str, body: Body, schema: Schema | None) -> dict:
    if framing == "protobuf":
        return _param_type(schema, _media(body.content_type)[1])
    return _rpc_type(schema, body.path, body.direction)


def decode_body(body: Body, schema: Schema | None) -> dict | None:
    framing = _framing(body.content_type)
    if framing is None:
        return None
    typed = _body_type(framing, body, schema)
    messages = [_message_row(f, schema, typed["type"]) for f in _frames(framing, body)]
    return {"framing": framing, **typed, "messages": messages}
