from __future__ import annotations

import struct
from typing import NamedTuple

MAX_ASSEMBLY_BYTES = 64 * 1024 * 1024
MAX_SECTIONS = 96
MAX_STREAMS = 8
MAX_STREAM_NAME = 32
MAX_NAME = 1024
MAX_ROWS = 100_000
MAX_CALLS = 512
MAX_NESTING = 16
CLI_DIRECTORY = 14
CLI_HEADER_BYTES = 72
FAT_HEADER_BYTES = 12
KNOWN_TABLES = 0x2D
POINTER_TABLES = (0x03, 0x05, 0x07, 0x13, 0x16)
SWITCH = -2
UNKNOWNS = (
    "signatures are not decoded: parameter, return, field and property types are unknown",
    "custom attributes are not read: routes, views and serializer hints are unknown",
    "resource bodies are not read: embedded schemas and views are unknown",
    "CIL is not decompiled: only the size and the call targets of each body are known",
)
OPTIONAL = {0x10B: (92, 96), 0x20B: (108, 112)}

TYPEDEF, TYPEREF, TYPESPEC = 0x02, 0x01, 0x1B
FIELD, METHOD, PARAM, PROPERTY = 0x04, 0x06, 0x08, 0x17
MEMBERREF, MODULEREF, METHODSPEC = 0x0A, 0x1A, 0x2B
ASSEMBLY, ASSEMBLYREF, FILE, EXPORTED = 0x20, 0x23, 0x26, 0x27

CODED = {
    "tdor": (2, (TYPEDEF, TYPEREF, TYPESPEC)),
    "hc": (2, (FIELD, PARAM, PROPERTY)),
    "hca": (5, (METHOD, FIELD, TYPEREF, TYPEDEF, PARAM, 0x09, MEMBERREF, 0x00, 0x0E, PROPERTY, 0x14, 0x11,
                MODULEREF, TYPESPEC, ASSEMBLY, ASSEMBLYREF, FILE, EXPORTED, 0x28, 0x2A, 0x2C, METHODSPEC)),
    "hfm": (1, (FIELD, PARAM)),
    "hds": (2, (TYPEDEF, METHOD, ASSEMBLY)),
    "mrp": (3, (TYPEDEF, TYPEREF, MODULEREF, METHOD, TYPESPEC)),
    "hs": (1, (0x14, PROPERTY)),
    "mdor": (1, (METHOD, MEMBERREF)),
    "mf": (1, (FIELD, METHOD)),
    "impl": (2, (FILE, ASSEMBLYREF, EXPORTED)),
    "cat": (3, (None, None, METHOD, MEMBERREF, None)),
    "rs": (2, (0x00, MODULEREF, ASSEMBLYREF, TYPEREF)),
    "tomd": (1, (TYPEDEF, METHOD)),
}

S, G, B = "s", "g", "b"
T_TYPEDEF, T_FIELD, T_METHOD, T_PARAM = ("t", TYPEDEF), ("t", FIELD), ("t", METHOD), ("t", PARAM)
T_EVENT, T_PROPERTY, T_MODULEREF, T_ASSEMBLYREF = ("t", 0x14), ("t", PROPERTY), ("t", MODULEREF), ("t", ASSEMBLYREF)
SCHEMA = {
    0x00: (2, S, G, G, G), 0x01: ("rs", S, S), 0x02: (4, S, S, "tdor", T_FIELD, T_METHOD), 0x03: (T_FIELD,),
    0x04: (2, S, B), 0x05: (T_METHOD,), 0x06: (4, 2, 2, S, B, T_PARAM), 0x07: (T_PARAM,), 0x08: (2, 2, S),
    0x09: (T_TYPEDEF, "tdor"), 0x0A: ("mrp", S, B), 0x0B: (1, 1, "hc", B), 0x0C: ("hca", "cat", B),
    0x0D: ("hfm", B), 0x0E: (2, "hds", B), 0x0F: (2, 4, T_TYPEDEF), 0x10: (4, T_FIELD), 0x11: (B,),
    0x12: (T_TYPEDEF, T_EVENT), 0x13: (T_EVENT,), 0x14: (2, S, "tdor"), 0x15: (T_TYPEDEF, T_PROPERTY),
    0x16: (T_PROPERTY,), 0x17: (2, S, B), 0x18: (2, T_METHOD, "hs"), 0x19: (T_TYPEDEF, "mdor", "mdor"),
    0x1A: (S,), 0x1B: (B,), 0x1C: (2, "mf", S, T_MODULEREF), 0x1D: (4, T_FIELD), 0x1E: (4, 4), 0x1F: (4,),
    0x20: (4, 2, 2, 2, 2, 4, B, S, S), 0x21: (4,), 0x22: (4, 4, 4), 0x23: (2, 2, 2, 2, 4, B, S, S, B),
    0x24: (4, T_ASSEMBLYREF), 0x25: (4, 4, 4, T_ASSEMBLYREF), 0x26: (4, S, B), 0x27: (4, 4, S, S, "impl"),
    0x28: (4, 4, S, "impl"), 0x29: (T_TYPEDEF, T_TYPEDEF), 0x2A: (2, 2, "tomd", S), 0x2B: ("mdor", B),
    0x2C: (("t", 0x2A), "tdor"),
}

ONE_BYTE = ((0x00, 0x0D, 0), (0x0E, 0x13, 1), (0x14, 0x1E, 0), (0x1F, 0x1F, 1), (0x20, 0x20, 4), (0x21, 0x21, 8),
            (0x22, 0x22, 4), (0x23, 0x23, 8), (0x25, 0x26, 0), (0x27, 0x29, 4), (0x2A, 0x2A, 0), (0x2B, 0x37, 1),
            (0x38, 0x44, 4), (0x45, 0x45, SWITCH), (0x46, 0x6E, 0), (0x6F, 0x75, 4), (0x76, 0x76, 0),
            (0x79, 0x79, 4), (0x7A, 0x7A, 0), (0x7B, 0x81, 4), (0x82, 0x8B, 0), (0x8C, 0x8D, 4), (0x8E, 0x8E, 0),
            (0x8F, 0x8F, 4), (0x90, 0xA2, 0), (0xA3, 0xA5, 4), (0xB3, 0xBA, 0), (0xC2, 0xC2, 4), (0xC3, 0xC3, 0),
            (0xC6, 0xC6, 4), (0xD0, 0xD0, 4), (0xD1, 0xDC, 0), (0xDD, 0xDD, 4), (0xDE, 0xDE, 1), (0xDF, 0xE0, 0))
TWO_BYTE = ((0x00, 0x05, 0), (0x06, 0x07, 4), (0x09, 0x0E, 2), (0x0F, 0x0F, 0), (0x11, 0x11, 0), (0x12, 0x12, 1),
            (0x13, 0x14, 0), (0x15, 0x16, 4), (0x17, 0x18, 0), (0x19, 0x19, 1), (0x1A, 0x1A, 0), (0x1C, 0x1C, 4),
            (0x1D, 0x1E, 0))
CALLS_ONE = (0x27, 0x28, 0x6F, 0x73)
CALLS_TWO = (0x06, 0x07)
PREFIX = 0xFE


class Stop(Exception):
    def __init__(self, status: str, reason: str) -> None:
        super().__init__(reason)
        self.status = status
        self.reason = reason


class BodyUnknown(Exception):
    def __init__(self, reason: str, size: int | None) -> None:
        super().__init__(reason)
        self.reason = reason
        self.size = size


def _damaged(reason: str) -> Stop:
    return Stop("damaged", reason)


def _operands(ranges) -> tuple[int, ...]:
    sizes = [-1] * 256
    for first, last, size in ranges:
        sizes[first:last + 1] = [size] * (last - first + 1)
    return tuple(sizes)


OPERANDS_ONE = _operands(ONE_BYTE)
OPERANDS_TWO = _operands(TWO_BYTE)


def _unpack(data: bytes, fmt: str, offset: int) -> tuple:
    if offset < 0 or offset + struct.calcsize(fmt) > len(data):
        raise _damaged(f"a read at offset {offset} runs past the end of the data")
    return struct.unpack_from(fmt, data, offset)


def _span(data: bytes, offset: int, size: int) -> bytes:
    if offset < 0 or size < 0 or offset + size > len(data):
        raise _damaged(f"{size} bytes at offset {offset} run past the end of the data")
    return data[offset:offset + size]


class Section(NamedTuple):
    rva: int
    size: int
    offset: int


class Image(NamedTuple):
    data: bytes
    sections: tuple[Section, ...]

    def locate(self, rva: int, size: int) -> int:
        for s in self.sections:
            if s.rva <= rva and rva + size <= s.rva + s.size:
                return s.offset + rva - s.rva
        raise _damaged(f"the RVA {rva:#x} with {size} bytes is outside every section")

    def at(self, rva: int, size: int) -> bytes:
        return _span(self.data, self.locate(rva, size), size)


def _check_signature(data: bytes, lfanew: int) -> None:
    if lfanew + 24 > len(data):
        raise _damaged("the PE header offset points past the end of the file")
    if data[lfanew:lfanew + 4] != b"PE\0\0":
        raise Stop("not_pe", "the file has no PE signature")


def _pe_offset(data: bytes) -> int:
    if data[:2] != b"MZ":
        raise Stop("not_pe", "the file has no MZ header")
    (lfanew,) = _unpack(data, "<I", 0x3C)
    _check_signature(data, lfanew)
    return lfanew


def _cli_directory(data: bytes, opt: int, opt_size: int) -> tuple[int, int]:
    (magic,) = _unpack(data, "<H", opt)
    if magic not in OPTIONAL:
        raise _damaged(f"the optional header magic {magic:#x} is not PE32 or PE32+")
    count_at, dirs = OPTIONAL[magic]
    (count,) = _unpack(data, "<I", opt + count_at)
    entry = dirs + CLI_DIRECTORY * 8
    if count <= CLI_DIRECTORY or entry + 8 > opt_size:
        raise Stop("not_managed", "the PE file has no CLI directory")
    return _unpack(data, "<II", opt + entry)


def _sections(data: bytes, first: int, count: int) -> tuple[Section, ...]:
    if count > MAX_SECTIONS:
        raise _damaged(f"the PE file declares {count} sections, over {MAX_SECTIONS}")
    rows = [_unpack(data, "<IIII", first + 40 * n + 8) for n in range(count)]
    return tuple(Section(rva, raw_size, raw_at) for _, rva, raw_size, raw_at in rows)


def _image(data: bytes) -> tuple[Image, int]:
    lfanew = _pe_offset(data)
    _, count, _, _, _, opt_size, _ = _unpack(data, "<HHIIIHH", lfanew + 4)
    opt = lfanew + 24
    cli_rva, cli_size = _cli_directory(data, opt, opt_size)
    if cli_rva == 0:
        raise Stop("not_managed", "the CLI directory is empty")
    if cli_size < CLI_HEADER_BYTES:
        raise _damaged(f"the CLI header is {cli_size} bytes, under {CLI_HEADER_BYTES}")
    return Image(data, _sections(data, opt + opt_size, count)), cli_rva


def _metadata_bytes(image: Image, cli_rva: int) -> bytes:
    meta_rva, meta_size = _unpack(image.at(cli_rva, CLI_HEADER_BYTES), "<II", 8)
    return image.at(meta_rva, meta_size)


def _stream_name(meta: bytes, at: int) -> tuple[str, int]:
    end = meta.find(b"\0", at, at + MAX_STREAM_NAME)
    if end < 0:
        raise _damaged("a stream name has no end")
    try:
        name = meta[at:end].decode("ascii")
    except UnicodeDecodeError:
        raise _damaged("a stream name is not ASCII") from None
    return name, at + (end - at + 4) // 4 * 4


def _version(meta: bytes) -> tuple[str, int]:
    if meta[:4] != b"BSJB":
        raise _damaged("the metadata signature is not BSJB")
    (length,) = _unpack(meta, "<I", 12)
    raw = _span(meta, 16, length).split(b"\0")[0]
    try:
        return raw.decode("ascii"), 16 + length
    except UnicodeDecodeError:
        raise _damaged("the metadata version is not ASCII") from None


def _streams(meta: bytes, at: int) -> dict[str, bytes]:
    (count,) = _unpack(meta, "<H", at + 2)
    if count > MAX_STREAMS:
        raise _damaged(f"the metadata declares {count} streams, over {MAX_STREAMS}")
    found, at = {}, at + 4
    for _ in range(count):
        offset, size = _unpack(meta, "<II", at)
        name, at = _stream_name(meta, at + 8)
        found[name] = _span(meta, offset, size)
    return found


def _lowest_bit(mask: int) -> int:
    return (mask & -mask).bit_length() - 1


def _row_counts(stream: bytes, valid: int) -> dict[int, int]:
    present = [n for n in range(KNOWN_TABLES) if valid >> n & 1]
    counts = {n: _unpack(stream, "<I", 24 + 4 * i)[0] for i, n in enumerate(present)}
    if any(counts.get(n) for n in POINTER_TABLES):
        raise Stop("unsupported", "the metadata uses pointer tables, which this reader does not read")
    over = [n for n, rows in counts.items() if rows > MAX_ROWS]
    if over:
        raise Stop("over_limit", f"the table {over[0]:#04x} has over {MAX_ROWS} rows")
    return counts


def _known_tables(valid: int) -> int:
    if valid >> KNOWN_TABLES:
        first = _lowest_bit(valid >> KNOWN_TABLES << KNOWN_TABLES)
        raise Stop("unsupported", f"the table {first:#04x} is not a table of an assembly")
    return valid


def _heap_widths(flags: int) -> dict[str, int]:
    return {heap: 4 if flags & bit else 2 for heap, bit in ((S, 1), (G, 2), (B, 4))}


def _index_width(rows: int, bits: int) -> int:
    return 2 if rows < 1 << bits else 4


def _table_starts(at: int, sizes: dict[int, int], rows: dict[int, int]) -> tuple[dict[int, int], int]:
    starts = {}
    for table in sorted(rows):
        starts[table] = at
        at += sizes[table] * rows[table]
    return starts, at


class Tables:
    def __init__(self, stream: bytes) -> None:
        _, _, _, heaps, _, valid, _ = _unpack(stream, "<IBBBBQQ", 0)
        self.stream = stream
        self.rows = _row_counts(stream, _known_tables(valid))
        self.heap = _heap_widths(heaps)
        self._place(24 + 4 * len(self.rows))

    def count(self, table: int) -> int:
        return self.rows.get(table, 0)

    def _coded_width(self, kind: str) -> int:
        bits, targets = CODED[kind]
        return _index_width(max(self.count(t) for t in targets if t is not None), 16 - bits)

    def _width(self, column) -> int:
        if isinstance(column, int):
            return column
        if isinstance(column, tuple):
            return _index_width(self.count(column[1]), 16)
        return self.heap[column] if column in self.heap else self._coded_width(column)

    def _columns(self, table: int) -> tuple[tuple[int, int], ...]:
        at, out = 0, []
        for column in SCHEMA[table]:
            width = self._width(column)
            out.append((at, width))
            at += width
        return tuple(out)

    def _place(self, at: int) -> None:
        self.columns = {table: self._columns(table) for table in sorted(self.rows)}
        self.sizes = {table: sum(w for _, w in columns) for table, columns in self.columns.items()}
        self.starts, end = _table_starts(at, self.sizes, self.rows)
        if end > len(self.stream):
            raise _damaged("the tables run past the end of the #~ stream")

    def _row_at(self, table: int, rid: int) -> int:
        if not 1 <= rid <= self.count(table):
            raise _damaged(f"the row {rid} of table {table:#04x} is out of range")
        return self.starts[table] + self.sizes[table] * (rid - 1)

    def cell(self, table: int, rid: int, column: int) -> int:
        row = self._row_at(table, rid)
        offset, width = self.columns[table][column]
        return int.from_bytes(self.stream[row + offset:row + offset + width], "little")


TYPE_FLAGS = ((0x20, "interface"), (0x80, "abstract"), (0x100, "sealed"))
METHOD_FLAGS = ((0x10, "static"), (0x40, "virtual"), (0x400, "abstract"), (0x2000, "pinvoke"))
FIELD_FLAGS = ((0x10, "static"), (0x40, "literal"))
LOCATIONS = {FILE: "file", ASSEMBLYREF: "assembly"}
VISIBILITY_MASK = 0x7
NESTED_FIRST = 2
PUBLIC = (1, 2)


def _string_end(heap: bytes, index: int) -> int:
    if index >= len(heap):
        raise _damaged(f"the string index {index} is past the #Strings heap")
    end = heap.find(b"\0", index, index + MAX_NAME + 1)
    if end < 0:
        raise _damaged(f"a string is over {MAX_NAME} bytes or has no end")
    return end


def _utf8(raw: bytes) -> str:
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError:
        raise _damaged("a string is not UTF-8") from None


def _string(heap: bytes, index: int) -> str:
    return _utf8(heap[index:_string_end(heap, index)]) if index else ""


def _flags(value: int, words) -> list[str]:
    return [word for bit, word in words if value & bit]


def _dotted(namespace: str, name: str) -> str:
    return f"{namespace}.{name}" if namespace else name


def _ranges(starts: list[int], total: int) -> list[range]:
    ends = [*starts[1:], total + 1]
    if any(not 1 <= s <= e <= total + 1 for s, e in zip(starts, ends)):
        raise _damaged("a member list is out of order or out of range")
    return [range(s, e) for s, e in zip(starts, ends)]


def _tag_table(targets: tuple, tag: int) -> int | None:
    return targets[tag] if tag < len(targets) else None


def _owners(ranges: list[range], names: list[str]) -> dict[int, str]:
    return {rid: names[index] for index, members in enumerate(ranges) for rid in members}


class Model:
    def __init__(self, image: Image, tables: Tables, strings: bytes) -> None:
        self.image, self.t, self.heap = image, tables, strings
        self.enclosing = {self.t.cell(0x29, r, 0): self.t.cell(0x29, r, 1) for r in self.row_ids(0x29)}
        self.types = [self._typedef_name(rid, 0) for rid in self.row_ids(TYPEDEF)]
        self.field_ranges = self._lists(4, FIELD)
        self.method_ranges = self._lists(5, METHOD)
        self.field_owner = _owners(self.field_ranges, self.types)
        self.method_owner = _owners(self.method_ranges, self.types)
        self.property_ranges = self._properties()

    def row_ids(self, table: int) -> range:
        return range(1, self.t.count(table) + 1)

    def s(self, index: int) -> str:
        return _string(self.heap, index)

    def name(self, table: int, rid: int, column: int) -> str:
        return self.s(self.t.cell(table, rid, column))

    def _lists(self, column: int, table: int) -> list[range]:
        return _ranges([self.t.cell(TYPEDEF, r, column) for r in self.row_ids(TYPEDEF)], self.t.count(table))

    def _properties(self) -> dict[int, range]:
        parents = [self.t.cell(0x15, r, 0) for r in self.row_ids(0x15)]
        if any(not 1 <= p <= self.t.count(TYPEDEF) for p in parents):
            raise _damaged("a property map names a type that does not exist")
        starts = [self.t.cell(0x15, r, 1) for r in self.row_ids(0x15)]
        return dict(zip(parents, _ranges(starts, self.t.count(PROPERTY))))

    def coded(self, kind: str, value: int) -> tuple[int, int]:
        bits, targets = CODED[kind]
        table = _tag_table(targets, value & ((1 << bits) - 1))
        rid = value >> bits
        if table is None or not 1 <= rid <= self.t.count(table):
            raise _damaged(f"a {kind} coded index is out of range")
        return table, rid

    def _typedef_name(self, rid: int, depth: int) -> str:
        if depth > MAX_NESTING:
            raise _damaged(f"type nesting is deeper than {MAX_NESTING} levels or has a cycle")
        name = self.name(TYPEDEF, rid, 1)
        if rid in self.enclosing:
            return f"{self._typedef_name(self.enclosing[rid], depth + 1)}/{name}"
        return _dotted(self.name(TYPEDEF, rid, 2), name)

    def typeref_name(self, rid: int, depth: int = 0) -> str:
        if depth > MAX_NESTING:
            raise _damaged(f"type nesting is deeper than {MAX_NESTING} levels or has a cycle")
        scope, name = self.t.cell(TYPEREF, rid, 0), self.name(TYPEREF, rid, 1)
        if scope >> 2 and self.coded("rs", scope)[0] == TYPEREF:
            return f"{self.typeref_name(scope >> 2, depth + 1)}/{name}"
        return _dotted(self.name(TYPEREF, rid, 2), name)

    def _typedef_at(self, rid: int) -> str:
        return self.types[rid - 1]

    def _module_ref(self, rid: int) -> str:
        return self.name(MODULEREF, rid, 0)

    def owner_of(self, table: int, rid: int) -> str | None:
        finders = {TYPEDEF: self._typedef_at, TYPEREF: self.typeref_name, MODULEREF: self._module_ref,
                   METHOD: self.method_owner.get}
        finder = finders.get(table)
        return finder(rid) if finder else None

    def type_name(self, value: int) -> str | None:
        return self.owner_of(*self.coded("tdor", value)) if value >> 2 else None

    def _method_call(self, rid: int, _depth: int) -> tuple[str | None, str]:
        return self.method_owner[rid], self.name(METHOD, rid, 3)

    def _member_call(self, rid: int, _depth: int) -> tuple[str | None, str]:
        owner = self.owner_of(*self.coded("mrp", self.t.cell(MEMBERREF, rid, 0)))
        return owner, self.name(MEMBERREF, rid, 1)

    def _spec_call(self, rid: int, depth: int) -> tuple[str | None, str] | None:
        target, row = self.coded("mdor", self.t.cell(METHODSPEC, rid, 0))
        return self.call(target << 24 | row, depth + 1)

    def call(self, token: int, depth: int = 0) -> tuple[str | None, str] | None:
        table, rid = token >> 24, token & 0xFFFFFF
        resolve = {METHOD: self._method_call, MEMBERREF: self._member_call, METHODSPEC: self._spec_call}.get(table)
        if resolve is None or depth > 1 or not 1 <= rid <= self.t.count(table):
            return None
        return resolve(rid, depth)


def _code(image: Image, rva: int, size: int) -> bytes:
    try:
        return image.at(rva, size)
    except Stop:
        raise BodyUnknown("the code runs outside its section", size) from None


def _fat(image: Image, rva: int) -> bytes:
    try:
        flags_size, _, size, _ = struct.unpack("<HHII", image.at(rva, FAT_HEADER_BYTES))
    except Stop:
        raise BodyUnknown("the fat header runs outside its section", None) from None
    header = (flags_size >> 12) * 4
    if header < FAT_HEADER_BYTES:
        raise BodyUnknown(f"the fat header size is under {FAT_HEADER_BYTES} bytes", None)
    return _code(image, rva + header, size)


def _body(image: Image, rva: int) -> bytes:
    try:
        header = image.at(rva, 1)[0]
    except Stop:
        raise BodyUnknown("the body is outside every section", None) from None
    if header & 3 == 2:
        return _code(image, rva + 1, header >> 2)
    if header & 3 == 3:
        return _fat(image, rva)
    raise BodyUnknown("the body header is neither tiny nor fat", None)


def _opcode(code: bytes, pos: int) -> tuple[int, bool, int]:
    op = code[pos]
    if op != PREFIX:
        return OPERANDS_ONE[op], op in CALLS_ONE, pos + 1
    if pos + 1 >= len(code):
        raise BodyUnknown("a two-byte opcode is cut at the end of the body", len(code))
    second = code[pos + 1]
    return OPERANDS_TWO[second], second in CALLS_TWO, pos + 2


def _switch_size(code: bytes, pos: int) -> int:
    targets = int.from_bytes(code[pos:pos + 4], "little") if pos + 4 <= len(code) else 0
    return 4 + 4 * targets


def _operand_size(code: bytes, pos: int, size: int) -> int:
    size = _switch_size(code, pos) if size == SWITCH else size
    if size < 0:
        raise BodyUnknown("an opcode does not decode", len(code))
    if pos + size > len(code):
        raise BodyUnknown("an operand runs past the end of the body", len(code))
    return size


def _instruction(code: bytes, pos: int) -> tuple[int, int | None]:
    size, is_call, pos = _opcode(code, pos)
    size = _operand_size(code, pos, size)
    token = int.from_bytes(code[pos:pos + 4], "little") if is_call else None
    return pos + size, token


def _call_tokens(code: bytes) -> list[int]:
    pos, tokens = 0, []
    while pos < len(code):
        pos, token = _instruction(code, pos)
        if token is not None:
            tokens.append(token)
    return tokens


def _call_key(call: tuple[str | None, str]) -> tuple[str, str]:
    return call[0] or "", call[1]


def _calls(model: Model, size: int, tokens: list[int]) -> dict:
    hits = [model.call(t) for t in tokens]
    found = sorted({h for h in hits if h is not None}, key=_call_key)
    return {"bytes": size, "calls": [{"owner": o, "name": n} for o, n in found[:MAX_CALLS]],
            "more_calls": max(0, len(found) - MAX_CALLS), "unresolved": hits.count(None), "unknown": None}


def _cil(model: Model, rva: int) -> dict | None:
    if rva == 0:
        return None
    try:
        code = _body(model.image, rva)
        tokens = _call_tokens(code)
    except BodyUnknown as e:
        return {"bytes": e.size, "calls": None, "more_calls": 0, "unresolved": 0, "unknown": e.reason}
    return _calls(model, len(code), tokens)


def _method(model: Model, rid: int) -> dict:
    return {"name": model.name(METHOD, rid, 3), "flags": _flags(model.t.cell(METHOD, rid, 2), METHOD_FLAGS),
            "cil": _cil(model, model.t.cell(METHOD, rid, 0))}


def _field(model: Model, rid: int) -> dict:
    return {"name": model.name(FIELD, rid, 1), "flags": _flags(model.t.cell(FIELD, rid, 0), FIELD_FLAGS)}


def _type_flags(flags: int) -> list[str]:
    visibility = flags & VISIBILITY_MASK
    nested = ["nested"] if visibility >= NESTED_FIRST else []
    public = ["public"] if visibility in PUBLIC else []
    return nested + public + _flags(flags, TYPE_FLAGS)


def _type(model: Model, index: int) -> dict:
    rid = index + 1
    return {"name": model.types[index], "extends": model.type_name(model.t.cell(TYPEDEF, rid, 3)),
            "flags": _type_flags(model.t.cell(TYPEDEF, rid, 0)),
            "fields": [_field(model, f) for f in model.field_ranges[index]],
            "methods": [_method(model, m) for m in model.method_ranges[index]],
            "properties": [model.name(PROPERTY, p, 1) for p in model.property_ranges.get(rid, ())]}


def _member(model: Model, value: int) -> str:
    table, rid = model.coded("mf", value)
    if table == METHOD:
        return f"{model.method_owner[rid]}::{model.name(METHOD, rid, 3)}"
    return f"{model.field_owner[rid]}::{model.name(FIELD, rid, 1)}"


def _pinvoke(model: Model, rid: int) -> dict:
    scope = model.t.cell(0x1C, rid, 3)
    return {"member": _member(model, model.t.cell(0x1C, rid, 1)),
            "module": model.name(MODULEREF, scope, 0) if scope else None, "entry": model.name(0x1C, rid, 2)}


def _resource(model: Model, rid: int) -> dict:
    implementation = model.t.cell(0x28, rid, 3)
    location = "embedded"
    if implementation >> 2:
        table = model.coded("impl", implementation)[0]
        if table not in LOCATIONS:
            raise _damaged("a resource names an exported type as its place")
        location = LOCATIONS[table]
    return {"name": model.name(0x28, rid, 2), "location": location}


def _version_of(model: Model, table: int, rid: int, first: int) -> str:
    return ".".join(str(model.t.cell(table, rid, c)) for c in range(first, first + 4))


def _assembly(model: Model) -> dict | None:
    if not model.t.count(ASSEMBLY):
        return None
    return {"name": model.name(ASSEMBLY, 1, 7), "version": _version_of(model, ASSEMBLY, 1, 1),
            "culture": model.name(ASSEMBLY, 1, 8) or None}


def _reference(model: Model, rid: int) -> dict:
    return {"name": model.name(ASSEMBLYREF, rid, 6), "version": _version_of(model, ASSEMBLYREF, rid, 0),
            "culture": model.name(ASSEMBLYREF, rid, 7) or None}


def _module(model: Model) -> str:
    if not model.t.count(0x00):
        raise _damaged("the metadata has no Module row")
    return model.name(0x00, 1, 1)


def _surface(model: Model) -> dict:
    rows = model.row_ids
    return {"assembly": _assembly(model), "module": _module(model),
            "references": [_reference(model, r) for r in rows(ASSEMBLYREF)],
            "module_refs": [model.name(MODULEREF, r, 0) for r in rows(MODULEREF)],
            "types": [_type(model, i) for i in range(len(model.types))],
            "pinvoke": [_pinvoke(model, r) for r in rows(0x1C)],
            "resources": [_resource(model, r) for r in rows(0x28)]}


def _table_stream(streams: dict[str, bytes]) -> bytes:
    if "#-" in streams:
        raise Stop("unsupported", "the uncompressed table stream #- is not read")
    if "#~" not in streams:
        raise _damaged("the metadata has no #~ stream")
    return streams["#~"]


def _metadata(data: bytes) -> dict:
    image, cli_rva = _image(data)
    meta = _metadata_bytes(image, cli_rva)
    version, at = _version(meta)
    streams = _streams(meta, at)
    model = Model(image, Tables(_table_stream(streams)), streams.get("#Strings", b""))
    return {"runtime": version, **_surface(model), "unknowns": list(UNKNOWNS)}


def _entry(status: str, reason: str | None, metadata: dict | None) -> dict:
    return {"status": status, "reason": reason, "metadata": metadata}


def read(data: bytes) -> dict:
    if len(data) > MAX_ASSEMBLY_BYTES:
        return _entry("over_limit", f"the file is over {MAX_ASSEMBLY_BYTES} bytes", None)
    try:
        return _entry("managed", None, _metadata(data))
    except Stop as e:
        return _entry(e.status, e.reason, None)
