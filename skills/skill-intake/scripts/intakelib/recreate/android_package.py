from __future__ import annotations

import hashlib
import re
import struct
import zipfile
import zlib
from collections import Counter
from itertools import accumulate
from typing import NamedTuple

MAX_ENTRIES = 65536
MAX_ENTRY_BYTES = 64 * 1024 * 1024
MAX_READ_BYTES = 512 * 1024 * 1024
MAX_DEX = 64
MAX_CLASSES = 100_000
MAX_METHODS = 300_000
MAX_REFERENCES = 300_000
MAX_XML_ELEMENTS = 20_000
MAX_XML_DEPTH = 64
MAX_RESOURCE_FILES = 20_000
MAX_FLUTTER_EVIDENCE = 20

NONE = 0xFFFFFFFF
ZIP_METHODS = frozenset((zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED))
DECODE_ERRORS = (zipfile.BadZipFile, zlib.error, EOFError, OSError, NotImplementedError, RuntimeError)
DAMAGE = (struct.error, IndexError, ValueError, UnicodeError, KeyError)
MANIFEST = "AndroidManifest.xml"
TABLE = "resources.arsc"
DEX_NAME = re.compile(r"classes([0-9]*)\.dex\Z")
V1_NAME = re.compile(r"META-INF/[^/]+\.(?:RSA|DSA|EC)\Z", re.IGNORECASE)
COMPONENTS = ("activity", "activity-alias", "service", "receiver", "provider")
PERMISSION_USES = ("uses-permission", "uses-permission-sdk-23")
DATA_KEYS = ("scheme", "host", "port", "path", "pathPrefix", "pathPattern", "mimeType")
SCHEMES = {0x7109871A: "v2", 0xF05368C0: "v3", 0x1B93AD61: "v3.1"}
SCHEME_ORDER = ("v1", "v2", "v3", "v3.1")
BLOCK_MAGIC = b"APK Sig Block 42"
ZIP_END = b"PK\x05\x06"
ZIP_TAIL = 65557
FLUTTER_LIBS = ("libflutter.so", "libapp.so")
FLUTTER_ASSETS = "assets/flutter_assets/"
CHUNK_POOL, CHUNK_XML, CHUNK_TABLE, CHUNK_START, CHUNK_END = 0x0001, 0x0003, 0x0002, 0x0102, 0x0103
CHUNK_PACKAGE, CHUNK_TYPE_SPEC = 0x0200, 0x0202
INVOKES = frozenset([*range(0x6E, 0x73), *range(0x74, 0x79), 0xFA, 0xFB])
WIDE = {2: (0x02, 0x05, 0x08, 0x13, 0x15, 0x16, 0x19, 0x1A, 0x1C, 0x1F, 0x20, 0x22, 0x23, 0x29,
            *range(0x2D, 0x3E), *range(0x44, 0x6E), *range(0x90, 0xB0), *range(0xD0, 0xE3), 0xFE, 0xFF),
        3: (0x03, 0x06, 0x09, 0x14, 0x17, 0x1B, 0x24, 0x25, 0x26, 0x2A, 0x2B, 0x2C, *range(0x6E, 0x73),
            *range(0x74, 0x79), 0xFC, 0xFD),
        4: (0xFA, 0xFB), 5: (0x18,)}
WIDTHS = bytes(next((w for w, ops in WIDE.items() if op in ops), 1) for op in range(256))
POOL_HEAD = struct.Struct("<HHIIIII")
ELEMENT = struct.Struct("<16xIIHHH")
CLASS_DEF = struct.Struct("<8I")
DEX_HEAD = struct.Struct("<8xI20xI4xI")
TABLES = (("strings", 4), ("types", 4), ("protos", 12), ("fields", 8), ("methods", 8), ("classes", 32))


class PackageRefused(ValueError):
    pass


class Damaged(ValueError):
    pass


class _Cut(Exception):
    pass


def limits() -> dict:
    return {"entries": MAX_ENTRIES, "entry_bytes": MAX_ENTRY_BYTES, "read_bytes": MAX_READ_BYTES,
            "dex_files": MAX_DEX, "classes": MAX_CLASSES, "methods": MAX_METHODS, "references": MAX_REFERENCES,
            "xml_elements": MAX_XML_ELEMENTS, "xml_depth": MAX_XML_DEPTH, "resource_files": MAX_RESOURCE_FILES}


def _u16(b: bytes, at: int) -> int:
    return struct.unpack_from("<H", b, at)[0]


def _u32(b: bytes, at: int) -> int:
    return struct.unpack_from("<I", b, at)[0]


def _need(ok: bool, reason: str) -> None:
    if not ok:
        raise Damaged(reason)


def _refuse(ok: bool, reason: str) -> None:
    if not ok:
        raise PackageRefused(reason)


def _check_info(info: zipfile.ZipInfo) -> None:
    if info.flag_bits & 1:
        raise PackageRefused(f"an encrypted entry: {info.filename}")
    if info.compress_type not in ZIP_METHODS:
        raise PackageRefused(f"an entry uses the compression method {info.compress_type}: {info.filename}")


def _open_zip(f) -> zipfile.ZipFile:
    try:
        zf = zipfile.ZipFile(f)
    except (zipfile.BadZipFile, OSError, ValueError, EOFError) as e:
        raise PackageRefused(f"not a readable zip archive ({type(e).__name__})") from None
    infos = zf.infolist()
    if len(infos) > MAX_ENTRIES:
        raise PackageRefused(f"more than {MAX_ENTRIES} entries")
    for info in infos:
        _check_info(info)
    return zf


class _Archive:
    def __init__(self, zf: zipfile.ZipFile) -> None:
        self.zf = zf
        self.left = MAX_READ_BYTES
        self.files = {i.filename: i for i in zf.infolist() if not i.is_dir()}

    def _decode(self, info: zipfile.ZipInfo) -> bytes:
        try:
            with self.zf.open(info) as fh:
                return fh.read(MAX_ENTRY_BYTES + 1)
        except DECODE_ERRORS as e:
            raise PackageRefused(f"{info.filename} cannot be decoded ({type(e).__name__})") from None

    def _spend(self, name: str, size: int) -> None:
        _refuse(size <= MAX_ENTRY_BYTES, f"{name} decodes to more than {MAX_ENTRY_BYTES} bytes")
        self.left -= size
        _refuse(self.left >= 0, f"the package needs more than {MAX_READ_BYTES} decoded bytes")

    def _take(self, info: zipfile.ZipInfo) -> bytes:
        data = self._decode(info)
        self._spend(info.filename, len(data))
        return data

    def read(self, name: str) -> bytes | None:
        info = self.files.get(name)
        return None if info is None else self._take(info)


def _chunks(b: bytes, start: int, end: int):
    at = start
    while at + 8 <= end:
        size = _u32(b, at + 4)
        _need(size >= 8 and at + size <= end, "a chunk does not fit in its parent")
        yield _u16(b, at), at, size
        at += size


def _len8(b: bytes, at: int) -> tuple[int, int]:
    n = b[at]
    return (((n & 0x7F) << 8) | b[at + 1], at + 2) if n & 0x80 else (n, at + 1)


def _len16(b: bytes, at: int) -> tuple[int, int]:
    n = _u16(b, at)
    return (((n & 0x7FFF) << 16) | _u16(b, at + 2), at + 4) if n & 0x8000 else (n, at + 2)


def _utf8(b: bytes, at: int) -> str:
    _, at = _len8(b, at)
    n, at = _len8(b, at)
    _need(at + n <= len(b), "a string runs past its pool")
    return b[at:at + n].decode("utf-8", "replace")


def _utf16(b: bytes, at: int) -> str:
    n, at = _len16(b, at)
    _need(at + 2 * n <= len(b), "a string runs past its pool")
    return b[at:at + 2 * n].decode("utf-16-le", "replace")


class _PoolHead(NamedTuple):
    kind: int
    header: int
    size: int
    count: int
    styles: int
    flags: int
    start: int


def _pool_strings(pool: bytes, head: _PoolHead) -> list[str]:
    decode = _utf8 if head.flags & 0x100 else _utf16
    return [decode(pool, head.start + o) for o in struct.unpack_from(f"<{head.count}I", pool, head.header)]


def string_pool(b: bytes, at: int) -> list[str]:
    head = _PoolHead(*POOL_HEAD.unpack_from(b, at))
    _need(head.kind == CHUNK_POOL, "a string pool is missing")
    _need(at + head.size <= len(b) and head.count <= head.size // 4, "the string pool does not fit")
    return _pool_strings(b[at:at + head.size], head)


def _int32(data: int) -> int:
    return data - (1 << 32) if data & 0x80000000 else data


VALUES = {
    0x03: lambda strings, data: strings[data],
    0x12: lambda strings, data: data != 0,
    0x10: lambda strings, data: _int32(data),
    0x11: lambda strings, data: data,
    0x01: lambda strings, data: f"@0x{data:08x}",
}


class _Element(NamedTuple):
    ns: int
    name: int
    first: int
    step: int
    count: int


class _Xml:
    def __init__(self, b: bytes) -> None:
        self.b = b
        self.strings: list[str] | None = None
        self.stack = [{"tag": None, "attrs": {}, "kids": []}]
        self.elements = 0
        self.nameless = 0
        self.opaque = 0

    def pool(self, at: int) -> None:
        self.strings = string_pool(self.b, at)

    def _attr(self, node: dict, a: int) -> None:
        name = self.strings[_u32(self.b, a + 4)]
        convert = VALUES.get(self.b[a + 15])
        if not name:
            self.nameless += 1
        elif convert is None:
            self.opaque += 1
        else:
            node["attrs"][name] = convert(self.strings, _u32(self.b, a + 16))

    def _admit(self) -> None:
        _need(self.strings is not None, "an element comes before the string pool")
        self.elements += 1
        _need(self.elements <= MAX_XML_ELEMENTS and len(self.stack) <= MAX_XML_DEPTH,
              "the manifest is over its element or depth limit")

    def start(self, at: int) -> None:
        self._admit()
        e = _Element(*ELEMENT.unpack_from(self.b, at))
        node = {"tag": self.strings[e.name], "attrs": {}, "kids": []}
        for i in range(e.count):
            self._attr(node, at + 16 + e.first + i * e.step)
        self.stack[-1]["kids"].append(node)
        self.stack.append(node)

    def end(self, at: int) -> None:
        _need(len(self.stack) > 1, "an end tag has no start tag")
        self.stack.pop()

    def parse(self) -> list[dict]:
        _need(_u16(self.b, 0) == CHUNK_XML, "not a binary XML document")
        steps = {CHUNK_POOL: self.pool, CHUNK_START: self.start, CHUNK_END: self.end}
        for kind, at, _ in _chunks(self.b, _u16(self.b, 2), min(_u32(self.b, 4), len(self.b))):
            steps.get(kind, lambda at: None)(at)
        return self.stack[0]["kids"]


def _kids(node: dict, tag: str) -> list[dict]:
    return [k for k in node["kids"] if k["tag"] == tag]


def _first(node: dict, tag: str) -> dict:
    found = _kids(node, tag)
    return found[0] if found else {"tag": tag, "attrs": {}, "kids": []}


def _scalar(value):
    return value if isinstance(value, (int, str)) and not isinstance(value, bool) else None


def _text(value) -> str | None:
    return value if isinstance(value, str) else None


def _names(node: dict, tags: tuple[str, ...]) -> list[str]:
    return sorted({n for t in tags for k in _kids(node, t) if (n := _text(k["attrs"].get("name")))})


def _data(node: dict) -> dict:
    return {k: str(node["attrs"][k]) for k in sorted(DATA_KEYS) if k in node["attrs"]}


def _intent_filter(node: dict) -> dict:
    return {"actions": [n for k in _kids(node, "action") if (n := _text(k["attrs"].get("name")))],
            "categories": [n for k in _kids(node, "category") if (n := _text(k["attrs"].get("name")))],
            "data": [_data(k) for k in _kids(node, "data")]}


def _component(node: dict) -> dict:
    exported = node["attrs"].get("exported")
    return {"kind": node["tag"], "name": _text(node["attrs"].get("name")),
            "exported": exported if isinstance(exported, bool) else None,
            "intent_filters": [_intent_filter(k) for k in _kids(node, "intent-filter")]}


def _versions(root: dict) -> dict:
    attrs, sdk = root["attrs"], _first(root, "uses-sdk")["attrs"]
    return {"package": _text(attrs.get("package")), "version_code": _scalar(attrs.get("versionCode")),
            "version_name": _scalar(attrs.get("versionName")), "min_sdk": _scalar(sdk.get("minSdkVersion")),
            "target_sdk": _scalar(sdk.get("targetSdkVersion"))}


def manifest_facts(roots: list[dict]) -> dict:
    found = [r for r in roots if r["tag"] == "manifest"]
    _need(len(found) == 1, "the document has no single manifest element")
    app = _first(found[0], "application")
    return {**_versions(found[0]), "uses_permissions": _names(found[0], PERMISSION_USES),
            "permissions": _names(found[0], ("permission",)),
            "components": [_component(k) for k in app["kids"] if k["tag"] in COMPONENTS]}


def _xml_notes(xml: _Xml) -> list[str]:
    notes = [f"the manifest has {xml.nameless} attributes with no name string"] if xml.nameless else []
    if xml.opaque:
        notes.append(f"the manifest has {xml.opaque} attribute values of a type the reader does not decode")
    return notes


def _parsed(raw: bytes, notes: list[str]) -> dict | None:
    xml = _Xml(raw)
    try:
        facts = manifest_facts(xml.parse())
    except DAMAGE as e:
        notes.append(f"the manifest is damaged: {e}")
        return None
    notes.extend(_xml_notes(xml))
    return facts


def _manifest(archive: _Archive, notes: list[str]) -> dict | None:
    raw = archive.read(MANIFEST)
    if raw is None:
        notes.append(f"the package has no {MANIFEST}")
    return None if raw is None else _parsed(raw, notes)


def _mutf8(raw: bytes) -> str:
    try:
        wide = raw.replace(b"\xc0\x80", b"\0").decode("utf-8", "surrogatepass").encode("utf-16-le", "surrogatepass")
        return wide.decode("utf-16-le")
    except UnicodeError:
        return raw.decode("utf-8", "replace")


def _uleb(b: bytes, at: int) -> tuple[int, int]:
    value = shift = 0
    while True:
        byte = b[at]
        value |= (byte & 0x7F) << shift
        at, shift = at + 1, shift + 7
        if not byte & 0x80 or shift >= 35:
            return value, at


class _Listing:
    def __init__(self, before: "_Listing | None" = None) -> None:
        self.classes: list[dict] = []
        self.refs: Counter = Counter()
        self.methods = 0
        self.cut: str | None = None
        self.prior = (len(before.classes), before.methods) if before else (0, 0)

    def full(self, what: str) -> bool:
        if what == "methods":
            return self.prior[1] + self.methods >= MAX_METHODS
        return self.prior[0] + len(self.classes) >= MAX_CLASSES

    def merge(self, other: "_Listing") -> None:
        self.classes += other.classes
        self.refs.update(other.refs)
        self.methods += other.methods
        self.cut = self.cut or other.cut


def _check_dex_header(b: bytes) -> None:
    _need(len(b) >= 0x70 and b[:4] == b"dex\n" and b[7] == 0, "the header is not a DEX header")
    checksum, size, order = DEX_HEAD.unpack_from(b)
    _need(zlib.adler32(b[12:]) == checksum, "the checksum differs")
    _need(size == len(b), "the file size differs from its header")
    _need(order == 0x12345678, "the byte order is not little-endian")


def _dex_table(b: bytes, at: int, width: int) -> tuple[int, int]:
    size, off = _u32(b, at), _u32(b, at + 4)
    _need(off + size * width <= len(b), "a table runs past the file")
    return size, off


def _dex_tables(b: bytes) -> dict[str, tuple[int, int]]:
    return {name: _dex_table(b, 56 + 8 * i, width) for i, (name, width) in enumerate(TABLES)}


def _payload_width(b: bytes, unit: int, at: int) -> int | None:
    sizers = {0x0100: lambda: _u16(b, at + 2) * 2 + 4, 0x0200: lambda: _u16(b, at + 2) * 4 + 2,
              0x0300: lambda: (_u16(b, at + 2) * _u32(b, at + 4) + 1) // 2 + 4}
    sizer = sizers.get(unit)
    return sizer() if sizer else None


class _ClassDef(NamedTuple):
    cls: int
    flags: int
    sup: int
    interfaces: int
    source: int
    annotations: int
    data: int
    statics: int


class _Dex:
    def __init__(self, b: bytes, budget: _Listing) -> None:
        _check_dex_header(b)
        self.b, self.budget, self.cache, self.tables = b, budget, {}, _dex_tables(b)

    def _row(self, table: str, i: int, width: int) -> int:
        size, off = self.tables[table]
        _need(i < size, f"an index runs past the {table} table")
        return off + i * width

    def string(self, i: int) -> str:
        if i not in self.cache:
            _, at = _uleb(self.b, _u32(self.b, self._row("strings", i, 4)))
            self.cache[i] = _mutf8(self.b[at:self.b.index(0, at)])
        return self.cache[i]

    def type(self, i: int) -> str:
        return self.string(_u32(self.b, self._row("types", i, 4)))

    def type_list(self, off: int) -> list[str]:
        if not off:
            return []
        n = _u32(self.b, off)
        _need(off + 4 + 2 * n <= len(self.b), "a type list runs past the file")
        return [self.type(_u16(self.b, off + 4 + 2 * k)) for k in range(n)]

    def descriptor(self, proto: int) -> str:
        row = self._row("protos", proto, 12)
        return f"({''.join(self.type_list(_u32(self.b, row + 8)))}){self.type(_u32(self.b, row + 4))}"

    def method_id(self, i: int) -> tuple[str, str, str]:
        row = self._row("methods", i, 8)
        return self.type(_u16(self.b, row)), self.string(_u32(self.b, row + 4)), self.descriptor(_u16(self.b, row + 2))

    def _width(self, unit: int, at: int) -> int:
        payload = _payload_width(self.b, unit, at)
        return WIDTHS[unit & 0xFF] if payload is None else payload

    def _span(self, code: int) -> tuple[int, int]:
        n = _u32(self.b, code + 12)
        _need(code + 16 + 2 * n <= len(self.b), "a method body runs past the file")
        return code + 16, n

    def _step(self, start: int, pc: int, n: int, found: list[int]) -> int:
        at = start + 2 * pc
        unit = _u16(self.b, at)
        if unit & 0xFF in INVOKES:
            _need(pc + 1 < n, "an invoke instruction runs past its method")
            found.append(_u16(self.b, at + 2))
        return pc + self._width(unit, at)

    def invoked(self, code: int) -> list[int]:
        start, n = self._span(code)
        found, pc = [], 0
        while pc < n:
            pc = self._step(start, pc, n, found)
        _need(pc == n, "an instruction runs past its method")
        return found

    def _refs(self, owner: str, code: int) -> None:
        for target in self.invoked(code) if code else ():
            self.budget.refs[(owner, self.method_id(target)[0])] += 1

    def _method(self, owner: str, row: tuple[int, int, int]) -> dict:
        if self.budget.full("methods"):
            self._cut("methods")
        self._refs(owner, row[2])
        self.budget.methods += 1
        ident = self.method_id(row[0])
        return {"name": ident[1], "descriptor": ident[2], "access_flags": row[1],
                "code_units": _u32(self.b, row[2] + 12) if row[2] else 0}

    def _cut(self, what: str) -> None:
        limit = MAX_METHODS if what == "methods" else MAX_CLASSES
        self.budget.cut = f"the classes are cut at the limit of {limit} {what}"
        raise _Cut

    def _ulebs(self, at: int, count: int) -> tuple[list[int], int]:
        values = []
        for _ in range(count):
            value, at = _uleb(self.b, at)
            values.append(value)
        return values, at

    def _method_rows(self, at: int, count: int) -> tuple[list[tuple[int, int, int]], int]:
        v, at = self._ulebs(at, 3 * count)
        return list(zip(accumulate(v[0::3]), v[1::3], v[2::3])), at

    def _class_rows(self, at: int) -> list[tuple[int, int, int]]:
        sizes, at = self._ulebs(at, 4)
        _, at = self._ulebs(at, 2 * (sizes[0] + sizes[1]))
        direct, at = self._method_rows(at, sizes[2])
        return direct + self._method_rows(at, sizes[3])[0]

    def _class_data(self, owner: str, at: int, out: list[dict]) -> None:
        for row in self._class_rows(at):
            out.append(self._method(owner, row))

    def _class_entry(self, d: _ClassDef) -> dict:
        return {"name": self.type(d.cls), "superclass": None if d.sup == NONE else self.type(d.sup),
                "interfaces": self.type_list(d.interfaces), "access_flags": d.flags, "methods": []}

    def _class(self, k: int) -> None:
        if self.budget.full("classes"):
            self._cut("classes")
        d = _ClassDef(*CLASS_DEF.unpack_from(self.b, self._row("classes", k, 32)))
        entry = self._class_entry(d)
        self.budget.classes.append(entry)
        if d.data:
            self._class_data(entry["name"], d.data, entry["methods"])

    def read(self) -> None:
        for k in range(self.tables["classes"][0]):
            self._class(k)


def _dex_row(entry: str, version: str | None, listing: _Listing, reason: str | None) -> dict:
    return {"entry": entry, "version": version, "status": "damaged" if reason else "read",
            "classes": len(listing.classes), "methods": listing.methods, "reason": reason}


def _version(raw: bytes) -> str | None:
    text = raw[4:7].decode("ascii", "replace")
    return text if raw[:4] == b"dex\n" and text.isdigit() else None


def _one_dex(entry: str, raw: bytes, total: _Listing) -> dict:
    local = _Listing(total)
    try:
        _Dex(raw, local).read()
    except _Cut:
        pass
    except DAMAGE as e:
        return _dex_row(entry, _version(raw), _Listing(), str(e))
    total.merge(local)
    return _dex_row(entry, _version(raw), local, None)


def _dex_order(name: str) -> int:
    digits = DEX_NAME.match(name).group(1)
    return int(digits) if digits else 1


def _dex_entries(archive: _Archive, notes: list[str]) -> list[str]:
    names = sorted((n for n in archive.files if DEX_NAME.match(n)), key=_dex_order)
    if len(names) > MAX_DEX:
        notes.append(f"the DEX files are cut at the limit of {MAX_DEX} files")
    return names[:MAX_DEX]


def _references(listing: _Listing, notes: list[str]) -> list[dict]:
    defined = {c["name"] for c in listing.classes}
    rows = [{"from": a, "to": b, "count": n, "to_defined": b in defined}
            for (a, b), n in sorted(listing.refs.items()) if a != b]
    if len(rows) > MAX_REFERENCES:
        notes.append(f"the references are cut at the limit of {MAX_REFERENCES} rows")
    return rows[:MAX_REFERENCES]


def _code(archive: _Archive, notes: list[str]) -> dict:
    total, rows = _Listing(), []
    for name in _dex_entries(archive, notes):
        if total.cut:
            break
        rows.append(_one_dex(name, archive.read(name), total))
    notes.extend(f"{r['entry']} is damaged: {r['reason']}" for r in rows if r["reason"])
    notes.extend([total.cut] if total.cut else [])
    return {"dex": rows, "classes": total.classes, "references": _references(total, notes)}


def _type_name(types: list[str], tid: int) -> str | None:
    return types[tid - 1] if 0 < tid <= len(types) else None


def _type_specs(b: bytes, start: int, end: int, types: list[str]) -> list[dict]:
    return [{"name": _type_name(types, b[c + 8]), "entries": _u32(b, c + 12)}
            for kind, c, _ in _chunks(b, start, end) if kind == CHUNK_TYPE_SPEC]


def _package_name(b: bytes, at: int) -> str:
    return b[at + 12:at + 268].decode("utf-16-le", "replace").split("\0")[0]


def _table_package(b: bytes, at: int, size: int) -> dict:
    types = string_pool(b, at + _u32(b, at + 268))
    return {"id": _u32(b, at + 8), "name": _package_name(b, at),
            "types": _type_specs(b, at + _u16(b, at + 2), at + size, types)}


def resource_table(b: bytes) -> list[dict]:
    _need(_u16(b, 0) == CHUNK_TABLE, "not a resource table")
    size = _u32(b, 4)
    _need(size <= len(b), "the table runs past the entry")
    return [_table_package(b, at, n) for kind, at, n in _chunks(b, _u16(b, 2), size) if kind == CHUNK_PACKAGE]


def _resource_files(archive: _Archive, notes: list[str]) -> list[dict]:
    files = [{"path": n, "bytes": i.file_size} for n, i in sorted(archive.files.items())
             if n.startswith(("res/", "assets/"))]
    if len(files) > MAX_RESOURCE_FILES:
        notes.append(f"the resource files are cut at the limit of {MAX_RESOURCE_FILES} files")
    return files[:MAX_RESOURCE_FILES]


def _resources(archive: _Archive, notes: list[str]) -> dict:
    raw, packages = archive.read(TABLE), []
    try:
        packages = resource_table(raw) if raw is not None else []
    except DAMAGE as e:
        notes.append(f"{TABLE} is damaged: {e}")
    return {"table": raw is not None, "packages": packages, "files": _resource_files(archive, notes)}


def _der(b: bytes, at: int) -> tuple[int, int, int]:
    tag, n, at = b[at], b[at + 1], at + 2
    if n & 0x80:
        k = n & 0x7F
        _need(0 < k <= 4, "a DER length is not supported")
        n, at = int.from_bytes(b[at:at + k], "big"), at + k
    _need(at + n <= len(b), "a DER value runs past its file")
    return tag, at, at + n


class _Node(NamedTuple):
    tag: int
    at: int
    body: int
    end: int


def _der_children(b: bytes, start: int, end: int) -> list[_Node]:
    out, at = [], start
    while at < end:
        tag, body, stop = _der(b, at)
        out.append(_Node(tag, at, body, stop))
        at = stop
    return out


def _sequence(b: bytes, at: int) -> tuple[int, int]:
    tag, body, end = _der(b, at)
    _need(tag == 0x30, "a DER value is not a sequence")
    return body, end


def _signed_data(b: bytes) -> tuple[int, int]:
    outer = _der_children(b, *_sequence(b, 0))
    _need(len(outer) >= 2 and outer[1].tag == 0xA0, "no signed data")
    return _sequence(b, outer[1].body)


def pkcs7_certificates(b: bytes) -> list[bytes]:
    sets = [c for c in _der_children(b, *_signed_data(b)) if c.tag == 0xA0]
    return [b[c.at:c.end] for c in _der_children(b, sets[0].body, sets[0].end)] if sets else []


def _lp(b: bytes, at: int = 0) -> bytes:
    n = _u32(b, at)
    _need(at + 4 + n <= len(b), "a length-prefixed value runs past its parent")
    return b[at + 4:at + 4 + n]


def _lp_items(b: bytes) -> list[bytes]:
    out, at = [], 0
    while at < len(b):
        out.append(_lp(b, at))
        at += 4 + len(out[-1])
    return out


def scheme_certificates(value: bytes) -> list[bytes]:
    certs = []
    for signer in _lp_items(_lp(value)):
        signed = _lp(signer)
        certs += _lp_items(_lp(signed, 4 + len(_lp(signed))))
    return certs


def _block_pairs(block: bytes) -> list[tuple[int, bytes]]:
    out, at, end = [], 8, len(block) - 24
    while at < end:
        n, kind = struct.unpack_from("<QI", block, at)
        _need(n >= 4 and at + 8 + n <= end, "a pair runs past the block")
        out.append((kind, block[at + 12:at + 8 + n]))
        at += 8 + n
    return out


def _directory_offset(f) -> int | None:
    size = f.seek(0, 2)
    f.seek(max(0, size - ZIP_TAIL))
    tail = f.read()
    at = tail.rfind(ZIP_END)
    offset = _u32(tail, at + 16) if at >= 0 and at + 20 <= len(tail) else NONE
    return None if offset == NONE or offset < 32 else offset


def _block_size(f, cd: int) -> int | None:
    f.seek(cd - 24)
    footer = f.read(24)
    if footer[8:] != BLOCK_MAGIC:
        return None
    size = struct.unpack_from("<Q", footer)[0]
    _need(24 <= size <= min(cd - 8, MAX_ENTRY_BYTES), "the block size does not fit")
    return size


def _block_bytes(f, cd: int, size: int) -> bytes:
    f.seek(cd - size - 8)
    block = f.read(size + 8)
    _need(struct.unpack_from("<Q", block)[0] == size, "the two sizes of the block differ")
    return block


def signing_block(f) -> list[tuple[int, bytes]]:
    cd = _directory_offset(f)
    size = None if cd is None else _block_size(f, cd)
    return [] if size is None else _block_pairs(_block_bytes(f, cd, size))


def _cert_rows(scheme: str, entry: str | None, certs: list[bytes]) -> list[dict]:
    return [{"scheme": scheme, "entry": entry, "sha256": hashlib.sha256(c).hexdigest()} for c in certs]


def _v1(archive: _Archive, notes: list[str]) -> tuple[list[str], list[dict]]:
    names = sorted(n for n in archive.files if V1_NAME.match(n))
    rows = []
    for name in names:
        try:
            rows += _cert_rows("v1", name, pkcs7_certificates(archive.read(name)))
        except DAMAGE:
            notes.append(f"{name} is damaged")
    return (["v1"] if names else []), rows


def _scheme(kind: int, value: bytes, notes: list[str]) -> list[dict]:
    try:
        return _cert_rows(SCHEMES[kind], None, scheme_certificates(value))
    except DAMAGE:
        notes.append(f"the {SCHEMES[kind]} signature is damaged")
        return []


def _block(f, notes: list[str]) -> tuple[list[str], list[dict]]:
    try:
        pairs = [(k, v) for k, v in signing_block(f) if k in SCHEMES]
    except DAMAGE as e:
        notes.append(f"the signing block is damaged: {e}")
        return [], []
    return [SCHEMES[k] for k, _ in pairs], [row for k, v in pairs for row in _scheme(k, v, notes)]


def _signing(f, archive: _Archive, notes: list[str]) -> dict:
    parts = [_v1(archive, notes), _block(f, notes)]
    found = {s for p in parts for s in p[0]}
    schemes = [s for s in SCHEME_ORDER if s in found]
    notes.extend([] if schemes else ["the package has no signature"])
    return {"schemes": schemes, "certificates": [row for p in parts for row in p[1]], "verified": False}


def _flutter_file(name: str) -> bool:
    return name.startswith(FLUTTER_ASSETS) or (name.startswith("lib/") and name.rsplit("/", 1)[-1] in FLUTTER_LIBS)


def _flutter(archive: _Archive) -> dict:
    evidence = sorted(n for n in archive.files if _flutter_file(n))
    detected = any(n.startswith(FLUTTER_ASSETS) or n.endswith("/libflutter.so") for n in evidence)
    return {"detected": detected, "evidence": evidence[:MAX_FLUTTER_EVIDENCE]}


def _facts(f, archive: _Archive, entries: int) -> dict:
    notes: list[str] = []
    doc = {"entries": entries, "manifest": _manifest(archive, notes)}
    doc.update(_code(archive, notes))
    doc.update(resources=_resources(archive, notes), signing=_signing(f, archive, notes), flutter=_flutter(archive))
    return {**doc, "unknowns": notes}


def read(f) -> dict:
    with _open_zip(f) as zf:
        return _facts(f, _Archive(zf), len(zf.infolist()))
