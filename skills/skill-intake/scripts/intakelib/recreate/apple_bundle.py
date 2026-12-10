from __future__ import annotations

import hashlib
import lzma
import os
import plistlib
import re
import stat
import struct
import zipfile
import zlib
from collections import defaultdict
from contextlib import contextmanager
from pathlib import Path, PurePosixPath
from typing import NamedTuple
from xml.parsers.expat import ExpatError

from ..acquire import Caps, Refused
from . import acquire_app, app_scan

MIB = 1024 * 1024
MAX_BUNDLES = 16
MAX_PLIST_BYTES = 4 * MIB
MAX_EXECUTABLE_BYTES = 512 * MIB
MAX_SLICES = 16
MAX_COMMANDS = 4096
MAX_COMMAND_BYTES = 4 * MIB
MAX_SECTION_BYTES = 32 * MIB
MAX_NAMES = 100_000
MAX_NAME = 1024
MAX_ENTRIES = 10_000
MAX_VALUE = 4096
NOT_READ = "Swift types, the content of compiled interface files, the code signature and provisioning profiles are not read"
ZIP_ERRORS = (zipfile.BadZipFile, zlib.error, lzma.LZMAError, EOFError, NotImplementedError)
PLIST_ERRORS = (plistlib.InvalidFileException, ValueError, TypeError, KeyError, IndexError, OverflowError,
                RecursionError, struct.error, ExpatError)
SURROGATE = re.compile(r"[\ud800-\udfff]")
PRINTABLE = re.compile(rb"[\x20-\x7e]+")
STRINGS_TOKEN = re.compile(r'\s+|/\*.*?\*/|//[^\n]*|"((?:[^"\\]|\\.)*)"\s*=\s*"((?:[^"\\]|\\.)*)"\s*;', re.S)
STRINGS_ESCAPE = re.compile(r"\\(U[0-9a-fA-F]{4}|.)", re.S)
ESCAPES = {"n": "\n", "t": "\t", "r": "\r"}
INFO_KEYS = {"identifier": "CFBundleIdentifier", "name": "CFBundleName", "display_name": "CFBundleDisplayName",
             "executable": "CFBundleExecutable", "version": "CFBundleShortVersionString", "build": "CFBundleVersion",
             "package_type": "CFBundlePackageType"}
INTERFACE = {".storyboardc": "compiled-storyboard", ".nib": "compiled-nib", ".storyboard": "storyboard",
             ".xib": "xib"}
STRINGS_SUFFIXES = (".strings", ".stringsdict")
ENTITLEMENT_SUFFIXES = (".entitlements", ".xcent")
FRAMEWORK_KINDS = {".framework": "framework", ".dylib": "library"}
FRAMEWORK_PLISTS = ("Info.plist", "Resources/Info.plist", "Versions/A/Resources/Info.plist")
PLUGIN_PLISTS = ("Info.plist", "Contents/Info.plist")
FAT = {0xCAFEBABE: ">IIIII", 0xCAFEBABF: ">IIQQII"}
THIN = {0xFEEDFACE: 32, 0xFEEDFACF: 64}
DYLIBS = {0xC: "load", 0x80000018: "weak", 0x8000001F: "reexport", 0x20: "lazy", 0x80000023: "upward"}
SEGMENTS = {0x1: ("<16sIIIIiiII", "<16s16sIIIIIIIII"), 0x19: ("<16sQQQQiiII", "<16s16sQQIIIIIIII")}
OBJC_SECTIONS = {b"__objc_classname": "objc_classes", b"__objc_methname": "objc_selectors"}
CPUS = {7: "x86", 0x01000007: "x86_64", 12: "arm", 0x0100000C: "arm64", 0x0200000C: "arm64_32", 18: "ppc",
        0x01000012: "ppc64"}


class SourceChanged(ValueError):
    pass


class BundleRefused(ValueError):
    pass


class Unreadable(ValueError):
    pass


class Damaged(ValueError):
    format = "damaged"


class OverLimit(Damaged):
    format = "over-limit"


def _clean(value) -> str | None:
    if not isinstance(value, str) or len(value) > MAX_VALUE or SURROGATE.search(value):
        return None
    return value


def _strings(value) -> list[str]:
    items = value if isinstance(value, list) else []
    return [s for s in (_clean(i) for i in items) if s is not None]


def _dicts(value) -> list[dict]:
    return [i for i in value if isinstance(i, dict)] if isinstance(value, list) else []


def _json_value(value):
    if isinstance(value, str):
        return _clean(value)
    if isinstance(value, (bool, int)) or (isinstance(value, float) and value == value and abs(value) != float("inf")):
        return value
    if isinstance(value, list):
        return [_json_value(v) for v in value]
    if isinstance(value, dict):
        return {k: _json_value(v) for k, v in value.items() if _clean(k) is not None}
    return None


def _parts(rel: str) -> list[str] | None:
    parts = rel.split("/")
    if rel.startswith("/") or "\0" in rel or any(p in ("", ".", "..") for p in parts):
        return None
    return parts


def _open_dir(name, parent: int | None) -> int:
    return os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)


def _open_chain(root: Path, parts: list[str]) -> int:
    fd = _open_dir(root, None)
    try:
        for part in parts[:-1]:
            nxt = _open_dir(part, fd)
            os.close(fd)
            fd = nxt
        return os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fd)
    finally:
        os.close(fd)


def _open_beneath(root: Path, rel: str) -> int:
    parts = _parts(rel)
    if parts is None:
        raise SourceChanged(f"{rel} is not a plain path of the quarantine")
    try:
        return _open_chain(root, parts)
    except OSError as e:
        raise SourceChanged(f"{rel} in the quarantine cannot be opened ({e.strerror})") from None


@contextmanager
def _verified(root: Path, rel: str, sha256: str):
    with os.fdopen(_open_beneath(root, rel), "rb") as fh:
        if not stat.S_ISREG(os.fstat(fh.fileno()).st_mode) or hashlib.file_digest(fh, "sha256").hexdigest() != sha256:
            raise SourceChanged(f"{rel} in the quarantine differs from its inventory record; "
                                "the reader reads only the acquired bytes")
        fh.seek(0)
        yield fh


class FolderSource:
    def __init__(self, root: Path, prefix: str, records: dict[str, dict]) -> None:
        self.root, self.prefix, self.records = root, prefix, records
        self.sizes = {rel: r["bytes"] for rel, r in records.items()}

    def unread(self, rel: str) -> str | None:
        if self.records[rel]["sha256"] is None:
            return f"{rel} is over the read limit of acquire and is not read; acquire again with a larger --max-read-bytes"
        return None

    def open(self, rel: str):
        return _verified(self.root, f"{self.prefix}/{rel}", self.records[rel]["sha256"])


class IpaSource:
    def __init__(self, zf: zipfile.ZipFile, prefix: str) -> None:
        self.zf = zf
        self.infos = {i.filename[len(prefix) + 1:]: i for i in zf.infolist()
                      if i.filename.startswith(prefix + "/") and not i.is_dir()}
        self.sizes = {rel: i.file_size for rel, i in self.infos.items()}

    def unread(self, rel: str) -> str | None:
        return None

    def open(self, rel: str):
        return self.zf.open(self.infos[rel])


def _read_open(src, rel: str, limit: int) -> bytes:
    try:
        with src.open(rel) as f:
            return f.read(limit + 1)
    except ZIP_ERRORS as e:
        raise Unreadable(f"{rel} cannot be read from the archive ({type(e).__name__})") from None


def read_member(src, rel: str, limit: int) -> bytes:
    reason = src.unread(rel)
    if reason:
        raise Unreadable(reason)
    data = b"" if src.sizes[rel] > limit else _read_open(src, rel, limit)
    if src.sizes[rel] > limit or len(data) > limit:
        raise Unreadable(f"{rel} is over {limit} bytes and is not read")
    return data


def _plist_doc(data: bytes, rel: str):
    try:
        doc = plistlib.loads(data)
    except PLIST_ERRORS:
        raise Unreadable(f"{rel} is not a readable property list") from None
    try:
        app_scan.require_shallow(doc)
    except ValueError:
        raise Unreadable(f"{rel} nests deeper than {app_scan.MAX_DEPTH} levels and is not read") from None
    return doc


def read_plist(src, rel: str) -> dict:
    doc = _plist_doc(read_member(src, rel, MAX_PLIST_BYTES), rel)
    if not isinstance(doc, dict):
        raise Unreadable(f"{rel} is not a readable property list: its root is not a dictionary")
    return doc


def plist_or_unknown(src, rel: str, unknowns: list[str]) -> dict | None:
    try:
        return read_plist(src, rel)
    except Unreadable as e:
        unknowns.append(str(e))
        return None


def first_plist(src, base: str, names: tuple[str, ...], unknowns: list[str]) -> dict | None:
    found = [f"{base}/{n}" for n in names if f"{base}/{n}" in src.sizes]
    if not found:
        unknowns.append(f"{base} has no Info.plist")
        return None
    return plist_or_unknown(src, found[0], unknowns)


def info_record(doc: dict) -> dict:
    out = {key: _clean(doc.get(name)) for key, name in INFO_KEYS.items()}
    out["minimum_os"] = _clean(doc.get("MinimumOSVersion")) or _clean(doc.get("LSMinimumSystemVersion"))
    out["platforms"] = _strings(doc.get("CFBundleSupportedPlatforms"))
    out["keys"] = sorted(k for k in doc if _clean(k) is not None)
    return out


def url_schemes(doc: dict) -> list[dict]:
    return [{"name": _clean(t.get("CFBundleURLName")), "schemes": _strings(t.get("CFBundleURLSchemes"))}
            for t in _dicts(doc.get("CFBundleURLTypes"))]


def document_types(doc: dict) -> list[dict]:
    return [{"name": _clean(t.get("CFBundleTypeName")), "role": _clean(t.get("CFBundleTypeRole")),
             "content_types": _strings(t.get("LSItemContentTypes")),
             "extensions": _strings(t.get("CFBundleTypeExtensions"))}
            for t in _dicts(doc.get("CFBundleDocumentTypes"))]


def layout(sizes: dict[str, int]) -> tuple[str, str]:
    if "Contents/Info.plist" in sizes:
        return "macos", "Contents/"
    if "Info.plist" in sizes:
        return "ios", ""
    return "unknown", ""


def own_files(sizes: dict[str, int], base: str) -> dict[str, int]:
    nested = (f"{base}Frameworks/", f"{base}PlugIns/")
    return {rel: n for rel, n in sizes.items() if not rel.startswith(nested)}


def _suffix(name: str) -> str:
    return PurePosixPath(name).suffix.lower()


def _unescape(text: str) -> str:
    def one(m: re.Match) -> str:
        code = m.group(1)
        return chr(int(code[1:], 16)) if len(code) == 5 else ESCAPES.get(code, code)

    return STRINGS_ESCAPE.sub(one, text)


def _decode_text(data: bytes, rel: str) -> str:
    codec = "utf-16" if data[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"
    try:
        return data.decode(codec)
    except UnicodeDecodeError:
        raise Unreadable(f"{rel} is not a readable strings table: not UTF-8 or UTF-16 text") from None


def text_strings(data: bytes, rel: str) -> list[tuple[str, str]]:
    text, pos, pairs = _decode_text(data, rel), 0, []
    while pos < len(text):
        m = STRINGS_TOKEN.match(text, pos)
        if not m:
            raise Unreadable(f"{rel} is not a readable strings table at character {pos}")
        if m.group(1) is not None:
            pairs.append((_unescape(m.group(1)), _unescape(m.group(2))))
        pos = m.end()
    return pairs


def _is_plist(data: bytes) -> bool:
    return data.startswith(b"bplist") or data.lstrip().startswith(b"<")


def _table_pairs(data: bytes, rel: str) -> tuple[str, list]:
    if _is_plist(data):
        doc = read_plist_bytes(data, rel)
        return ("binary-plist" if data.startswith(b"bplist") else "xml-plist"), list(doc.items())
    if rel.endswith(".stringsdict"):
        raise Unreadable(f"{rel} is not a readable property list")
    return "text", text_strings(data, rel)


def read_plist_bytes(data: bytes, rel: str) -> dict:
    doc = _plist_doc(data, rel)
    if not isinstance(doc, dict):
        raise Unreadable(f"{rel} is not a readable property list: its root is not a dictionary")
    return doc


def _entry_value(value) -> tuple[bool, str | None]:
    if not isinstance(value, str):
        return True, None
    text = _clean(value)
    return text is not None, text


def table_entries(pairs: list) -> tuple[dict, int]:
    entries, omitted = {}, 0
    for key, value in pairs:
        keep, text = _entry_value(value)
        if keep and _clean(key) is not None and len(entries) < MAX_ENTRIES:
            entries[key] = text
        else:
            omitted += 1
    return entries, omitted


def _table(src, rel: str) -> dict:
    parts = rel.split("/")
    fmt, pairs = _table_pairs(read_member(src, rel, MAX_PLIST_BYTES), rel)
    entries, omitted = table_entries(pairs)
    return {"path": rel, "language": parts[-2][:-len(".lproj")], "table": PurePosixPath(rel).stem, "format": fmt,
            "entries": entries, "omitted": omitted}


def _is_table(rel: str) -> bool:
    parts = rel.split("/")
    return len(parts) > 1 and parts[-2].endswith(".lproj") and rel.endswith(STRINGS_SUFFIXES)


def strings_tables(src, own: dict[str, int], unknowns: list[str]) -> list[dict]:
    tables = []
    for rel in sorted(r for r in own if _is_table(r)):
        try:
            tables.append(_table(src, rel))
        except Unreadable as e:
            unknowns.append(str(e))
    return tables


def entitlements(src, own: dict[str, int], unknowns: list[str]) -> list[dict]:
    found = []
    for rel in sorted(r for r in own if r.endswith(ENTITLEMENT_SUFFIXES)):
        doc = plist_or_unknown(src, rel, unknowns)
        if doc is not None:
            found.append({"path": rel, "values": _json_value(doc)})
    return found


def _grouped(own: dict[str, int], kinds: dict[str, str]) -> dict[tuple[str, str], int]:
    groups: dict[tuple[str, str], int] = defaultdict(int)
    for rel, size in own.items():
        parts = rel.split("/")
        at = next((i for i, p in enumerate(parts) if _suffix(p) in kinds), None)
        if at is not None:
            groups[("/".join(parts[:at + 1]), kinds[_suffix(parts[at])])] += size
    return groups


def interface_files(own: dict[str, int]) -> list[dict]:
    return [{"path": path, "kind": kind, "bytes": size}
            for (path, kind), size in sorted(_grouped(own, INTERFACE).items())]


def _members(own: dict[str, int], catalog: str) -> list[dict]:
    members: dict[str, int] = defaultdict(int)
    for rel, size in own.items():
        if rel.startswith(catalog + "/") and "/" in rel[len(catalog) + 1:]:
            members[rel[len(catalog) + 1:].split("/")[0]] += size
    return [{"name": PurePosixPath(m).stem, "kind": _suffix(m)[1:] or "folder", "bytes": size}
            for m, size in sorted(members.items())]


def asset_catalogs(own: dict[str, int], unknowns: list[str]) -> list[dict]:
    compiled = sorted(r for r in own if _suffix(r) == ".car")
    unknowns.extend(f"{r} is a compiled asset catalog: its members are not read" for r in compiled)
    found = [{"path": r, "kind": "compiled", "bytes": own[r], "members": None} for r in compiled]
    sources = _grouped(own, {".xcassets": "source"})
    return found + [{"path": p, "kind": "source", "bytes": size, "members": _members(own, p)}
                    for (p, _), size in sorted(sources.items())]


def _nested(sizes: dict[str, int], folder: str, suffixes) -> list[str]:
    names = {rel[len(folder):].split("/")[0] for rel in sizes if rel.startswith(folder)}
    return sorted(f"{folder}{n}" for n in names if _suffix(n) in suffixes)


def _framework(src, path: str, unknowns: list[str]) -> dict:
    kind = FRAMEWORK_KINDS[_suffix(path)]
    doc = first_plist(src, path, FRAMEWORK_PLISTS, unknowns) if kind == "framework" else None
    doc = doc or {}
    return {"path": path, "name": PurePosixPath(path).stem, "kind": kind,
            "identifier": _clean(doc.get("CFBundleIdentifier")), "version": _clean(doc.get("CFBundleShortVersionString"))}


def frameworks(src, base: str, unknowns: list[str]) -> list[dict]:
    return [_framework(src, p, unknowns) for p in _nested(src.sizes, f"{base}Frameworks/", FRAMEWORK_KINDS)]


def _extension_point(doc: dict) -> str | None:
    extension = doc.get("NSExtension")
    return _clean(extension.get("NSExtensionPointIdentifier")) if isinstance(extension, dict) else None


def _plugin(src, path: str, unknowns: list[str]) -> dict:
    doc = first_plist(src, path, PLUGIN_PLISTS, unknowns) or {}
    return {"path": path, "name": PurePosixPath(path).stem, "identifier": _clean(doc.get("CFBundleIdentifier")),
            "extension_point": _extension_point(doc)}


def plugins(src, base: str, unknowns: list[str]) -> list[dict]:
    return [_plugin(src, p, unknowns) for p in _nested(src.sizes, f"{base}PlugIns/", (".appex",))]


def resources(own: dict[str, int]) -> dict[str, dict]:
    out: dict[str, dict] = {}
    for rel, size in own.items():
        row = out.setdefault(_suffix(rel) or "(none)", {"files": 0, "bytes": 0})
        row["files"] += 1
        row["bytes"] += size
    return dict(sorted(out.items()))


class Slice(NamedTuple):
    base: int
    length: int


class Names(NamedTuple):
    found: list[str]
    omitted: int


def _read_at(f, offset: int, count: int, end: int) -> bytes:
    if offset + count > end:
        raise Damaged("a header or a section lies outside the file")
    f.seek(offset)
    data = f.read(count)
    if len(data) != count:
        raise Damaged("the file ends inside a header or a section")
    return data


def _fat_slices(f, size: int, magic: int) -> list[Slice]:
    count = struct.unpack(">I", _read_at(f, 4, 4, size))[0]
    if count > MAX_SLICES:
        raise OverLimit(f"more than {MAX_SLICES} slices")
    fmt = FAT[magic]
    width = struct.calcsize(fmt)
    table = _read_at(f, 8, count * width, size)
    slices = [Slice(*struct.unpack_from(fmt, table, n * width)[2:4]) for n in range(count)]
    if any(s.base + s.length > size for s in slices):
        raise Damaged("a slice lies outside the file")
    return slices


def plain_names(blob: bytes) -> Names:
    found, omitted = [], 0
    for raw in blob.split(b"\0"):
        if not raw:
            continue
        if len(raw) <= MAX_NAME and PRINTABLE.fullmatch(raw) and len(found) < MAX_NAMES:
            found.append(raw.decode("ascii"))
        else:
            omitted += 1
    return Names(list(dict.fromkeys(found)), omitted)


def _dylib(body: bytes, endian: str, kind: str) -> tuple[dict | None, int]:
    if len(body) < 24:
        raise Damaged("a library load command is shorter than its header")
    offset = struct.unpack_from(endian + "I", body, 8)[0]
    names = plain_names(body[offset:].split(b"\0", 1)[0]) if offset < len(body) else Names([], 1)
    if not names.found:
        return None, 1
    return {"name": names.found[0], "kind": kind, "embedded": None}, 0


def _sections(body: bytes, endian: str, formats: tuple[str, str]) -> list[tuple[str, int, int]]:
    head, sect = (endian + f[1:] for f in formats)
    at = 8 + struct.calcsize(head)
    if len(body) < at:
        raise Damaged("a segment load command is shorter than its header")
    nsects = struct.unpack_from(head, body, 8)[-2]
    width = struct.calcsize(sect)
    if at + nsects * width > len(body):
        raise Damaged("the sections of a segment lie outside their load command")
    rows = [struct.unpack_from(sect, body, at + n * width) for n in range(nsects)]
    return [(OBJC_SECTIONS[r[0].rstrip(b"\0")], r[4], r[3]) for r in rows if r[0].rstrip(b"\0") in OBJC_SECTIONS]


class _Commands:
    def __init__(self) -> None:
        self.libraries: list[dict] = []
        self.sections: list[tuple[str, int, int]] = []
        self.omitted = 0

    def add(self, cmd: int, body: bytes, endian: str) -> None:
        if cmd in DYLIBS:
            library, omitted = _dylib(body, endian, DYLIBS[cmd])
            self.libraries += [library] if library else []
            self.omitted += omitted
        elif cmd in SEGMENTS:
            self.sections += _sections(body, endian, SEGMENTS[cmd])


def load_commands(cmds: bytes, ncmds: int, endian: str) -> _Commands:
    found, at = _Commands(), 0
    for _ in range(ncmds):
        if at + 8 > len(cmds):
            raise Damaged("a load command lies outside the load command table")
        cmd, size = struct.unpack_from(endian + "II", cmds, at)
        if size < 8 or at + size > len(cmds):
            raise Damaged("a load command has a size outside the load command table")
        found.add(cmd, cmds[at:at + size], endian)
        at += size
    return found


def _endian(raw: bytes) -> tuple[str, int]:
    for endian in ("<", ">"):
        magic = struct.unpack(endian + "I", raw)[0]
        if magic in THIN:
            return endian, THIN[magic]
    raise Damaged("a slice does not start with a Mach-O header")


def _header(f, s: Slice) -> tuple[str, int, int, bytes, int]:
    end = s.base + s.length
    endian, bits = _endian(_read_at(f, s.base, 4, end))
    width = 28 if bits == 32 else 32
    _, cpu, _, _, ncmds, sizeofcmds, _ = struct.unpack(endian + "IiiIIII", _read_at(f, s.base, 28, end))
    if ncmds > MAX_COMMANDS:
        raise OverLimit(f"more than {MAX_COMMANDS} load commands")
    if sizeofcmds > MAX_COMMAND_BYTES:
        raise OverLimit(f"load commands over {MAX_COMMAND_BYTES} bytes")
    return endian, bits, cpu & 0xFFFFFFFF, _read_at(f, s.base + width, sizeofcmds, end), ncmds


def _section_names(f, s: Slice, sections: list[tuple[str, int, int]]) -> dict[str, Names]:
    out = {key: Names([], 0) for key in OBJC_SECTIONS.values()}
    for key, offset, size in sections:
        if size > MAX_SECTION_BYTES:
            raise OverLimit(f"an Objective-C name section over {MAX_SECTION_BYTES} bytes")
        names = plain_names(_read_at(f, s.base + offset, size, s.base + s.length))
        out[key] = Names(out[key].found + names.found, out[key].omitted + names.omitted)
    return out


def read_slice(f, s: Slice) -> dict:
    endian, bits, cpu, cmds, ncmds = _header(f, s)
    found = load_commands(cmds, ncmds, endian)
    names = _section_names(f, s, found.sections)
    omitted = found.omitted + sum(n.omitted for n in names.values())
    return {"cpu": CPUS.get(cpu, f"cpu-{cpu}"), "bits": bits, "libraries": found.libraries,
            **{key: n.found for key, n in names.items()}, "omitted": omitted}


def read_executable(f, size: int) -> tuple[str, list[dict]]:
    head = f.read(4)
    if len(head) < 4:
        return "not-mach-o", []
    magic = struct.unpack(">I", head)[0]
    if magic in FAT:
        return "fat", [read_slice(f, s) for s in _fat_slices(f, size, magic)]
    if magic in THIN or struct.unpack("<I", head)[0] in THIN:
        return "mach-o", [read_slice(f, Slice(0, size))]
    return "not-mach-o", []


def _embedded(name: str, found: list[dict]) -> str | None:
    if not name.startswith("@"):
        return None
    parts = name.split("/")
    wanted = next((p for p in parts if p.endswith(".framework")), parts[-1])
    return next((fw["path"] for fw in found if fw["path"].split("/")[-1] == wanted), None)


def _resolve(slices: list[dict], found: list[dict]) -> None:
    for s in slices:
        for library in s["libraries"]:
            library["embedded"] = _embedded(library["name"], found)


def _parse(src, rel: str) -> tuple[str, list[dict]]:
    try:
        with src.open(rel) as f:
            return read_executable(f, src.sizes[rel])
    except ZIP_ERRORS as e:
        raise Damaged(f"it cannot be read from the archive ({type(e).__name__})") from None


def _executable_body(src, rel: str, unknowns: list[str]) -> tuple[str, list[dict]]:
    reason = src.unread(rel)
    if reason or src.sizes[rel] > MAX_EXECUTABLE_BYTES:
        unknowns.append(reason or f"{rel} is over {MAX_EXECUTABLE_BYTES} bytes and is not read")
        return "unread", []
    try:
        return _parse(src, rel)
    except Damaged as e:
        unknowns.append(f"the main executable {rel} is not read in full: {e}")
        return e.format, []


def _executable_name(info: dict, unknowns: list[str]) -> str | None:
    name = _clean(info.get("CFBundleExecutable"))
    parts = _parts(name) if name else None
    if parts is None or len(parts) != 1:
        unknowns.append("Info.plist names no plain main executable")
        return None
    return name


def _executable_path(base: str, lay: str, info: dict | None, src, unknowns: list[str]) -> str | None:
    name = _executable_name(info, unknowns) if info is not None else None
    if name is None:
        return None
    rel = f"{base}MacOS/{name}" if lay == "macos" else name
    if rel not in src.sizes:
        unknowns.append(f"the main executable {rel} is not in the bundle")
        return None
    return rel


def executable(src, base: str, lay: str, info: dict | None, found: list[dict], unknowns: list[str]) -> dict | None:
    rel = _executable_path(base, lay, info, src, unknowns)
    if rel is None:
        return None
    fmt, slices = _executable_body(src, rel, unknowns)
    _resolve(slices, found)
    return {"path": rel, "bytes": src.sizes[rel], "format": fmt, "slices": slices}


class _Graph:
    def __init__(self) -> None:
        self.nodes: dict[str, str] = {"bundle": "bundle"}
        self.edges: dict[tuple[str, str, str], None] = {}

    def link(self, source: str, target: str, kind: str, target_kind: str) -> None:
        self.nodes.setdefault(target, target_kind)
        self.edges[(source, target, kind)] = None

    def doc(self) -> dict:
        return {"nodes": [{"id": n, "kind": k} for n, k in self.nodes.items()],
                "edges": [{"from": a, "to": b, "kind": k} for a, b, k in self.edges]}


def _link_executable(g: _Graph, exe: dict) -> None:
    node = f"executable:{exe['path']}"
    g.link("bundle", node, "contains", "executable")
    for library in (lib for s in exe["slices"] for lib in s["libraries"]):
        if library["embedded"]:
            g.link(node, f"framework:{library['embedded']}", "links", "framework")
        else:
            g.link(node, f"library:{library['name']}", "links", "library")


def app_graph(bundle: dict) -> dict:
    g = _Graph()
    for fw in bundle["frameworks"]:
        g.link("bundle", f"framework:{fw['path']}", "contains", "framework")
    for plugin in bundle["plugins"]:
        g.link("bundle", f"plugin:{plugin['path']}", "contains", "plugin")
    if bundle["executable"]:
        _link_executable(g, bundle["executable"])
    return g.doc()


def empty_bundle(path: str, source: str, status: str) -> dict:
    return {"path": path, "source": source, "layout": "unknown", "status": status, "info": None, "url_schemes": [],
            "document_types": [], "entitlements": [], "strings": [], "interface_files": [], "asset_catalogs": [],
            "frameworks": [], "plugins": [], "executable": None, "resources": {},
            "graph": {"nodes": [], "edges": []}, "unknowns": []}


def _info_part(src, lay: str, base: str, unknowns: list[str]) -> dict | None:
    if lay == "unknown":
        unknowns.append("the bundle has no Info.plist")
        return None
    return plist_or_unknown(src, f"{base}Info.plist", unknowns)


def _info_fields(info: dict | None) -> dict:
    doc = info or {}
    return {"info": info_record(info) if info is not None else None, "url_schemes": url_schemes(doc),
            "document_types": document_types(doc)}


def read_bundle(src, path: str, source: str) -> dict:
    unknowns: list[str] = []
    lay, base = layout(src.sizes)
    info = _info_part(src, lay, base, unknowns)
    own = own_files(src.sizes, base)
    found = frameworks(src, base, unknowns)
    bundle = {**empty_bundle(path, source, "read"), "layout": lay, **_info_fields(info),
              "entitlements": entitlements(src, own, unknowns), "strings": strings_tables(src, own, unknowns),
              "interface_files": interface_files(own), "asset_catalogs": asset_catalogs(own, unknowns),
              "frameworks": found, "plugins": plugins(src, base, unknowns),
              "executable": executable(src, base, lay, info, found, unknowns), "resources": resources(own)}
    bundle["graph"] = app_graph(bundle)
    bundle["unknowns"] = [*unknowns, NOT_READ]
    return bundle


def unread_bundle(path: str, reason: str) -> dict:
    return {**empty_bundle(path, "ipa", "unread"), "unknowns": [reason]}


def _bundle_prefix(rel: str) -> str | None:
    parts = rel.split("/")
    at = next((i for i, p in enumerate(parts[:-1]) if p.lower().endswith(".app")), None)
    return None if at is None else "/".join(parts[:at + 1])


def discover(files: list[dict]) -> dict[str, str]:
    found = {p: "folder" for p in (_bundle_prefix(f["path"]) for f in files) if p is not None}
    found.update({f["path"]: "ipa" for f in files
                  if f["path"].lower().endswith(".ipa") and _bundle_prefix(f["path"]) is None})
    return dict(sorted(found.items()))


def choose(found: dict[str, str], wanted: list[str]) -> dict[str, str]:
    if not found:
        raise BundleRefused("no .app folder or .ipa file in the inventory")
    unknown = [w for w in wanted if w not in found]
    if unknown:
        raise BundleRefused(f"{unknown[0]} is not a bundle of the inventory; bundles: {', '.join(list(found)[:20])}")
    chosen = {w: found[w] for w in wanted} if wanted else found
    if len(chosen) > MAX_BUNDLES:
        raise BundleRefused(f"the inventory holds more than {MAX_BUNDLES} bundles; pick at most {MAX_BUNDLES} "
                            "with --bundle")
    return chosen


def _safe_name(name: str) -> bool:
    return not name.startswith("/") and "\\" not in name and "\0" not in name and ".." not in name.split("/")


def _check_entry(info: zipfile.ZipInfo, caps: Caps) -> None:
    if info.flag_bits & 1:
        raise Refused("ACQ-01", "an encrypted entry", info.filename)
    if info.compress_type not in acquire_app.ZIP_METHODS:
        raise Refused("ACQ-01", f"an unsupported compression method {info.compress_type}", info.filename)
    if not _safe_name(info.filename):
        raise Refused("ACQ-01", "an entry with an unsafe path", info.filename)
    if info.file_size > caps.file_bytes:
        raise Refused("ACQ-04", f"an entry over {caps.file_bytes} bytes", info.filename)


def check_ipa(zf: zipfile.ZipFile, caps: Caps) -> None:
    infos = zf.infolist()
    if len(infos) > caps.files:
        raise Refused("ACQ-04", f"more than {caps.files} entries")
    for info in infos:
        _check_entry(info, caps)
    if sum(i.file_size for i in infos) > caps.total_bytes:
        raise Refused("ACQ-04", f"entries over {caps.total_bytes} bytes in all")


@contextmanager
def open_ipa(root: Path, record: dict, caps: Caps):
    with _verified(root, record["path"], record["sha256"]) as fh:
        acquire_app.check_zip_directory(root / record["path"], caps)
        try:
            zf = zipfile.ZipFile(fh)
        except (zipfile.BadZipFile, ValueError) as e:
            raise Refused("ACQ-01", f"not a readable zip archive ({type(e).__name__})", record["path"]) from None
        with zf:
            check_ipa(zf, caps)
            yield zf


def payload_apps(zf: zipfile.ZipFile) -> list[str]:
    parts = (i.filename.split("/") for i in zf.infolist())
    return sorted({"/".join(p[:2]) for p in parts if len(p) > 2 and p[0] == "Payload" and p[1].lower().endswith(".app")})


def _read_ipa(root: Path, record: dict) -> list[dict]:
    with open_ipa(root, record, acquire_app.APP_CAPS) as zf:
        apps = payload_apps(zf)
        if not apps:
            return [unread_bundle(record["path"], f"{record['path']} holds no Payload/<name>.app folder")]
        if len(apps) > MAX_BUNDLES:
            raise BundleRefused(f"{record['path']} holds more than {MAX_BUNDLES} bundles")
        return [read_bundle(IpaSource(zf, app), f"{record['path']}!{app}", "ipa") for app in apps]


def _ipa_bundles(root: Path, record: dict) -> list[dict]:
    if record["sha256"] is None:
        return [unread_bundle(record["path"], f"{record['path']} is over the read limit of acquire and is not "
                                              "read; acquire again with a larger --max-read-bytes")]
    return _read_ipa(root, record)


def _folder_bundle(root: Path, prefix: str, files: list[dict]) -> dict:
    records = {f["path"][len(prefix) + 1:]: f for f in files if f["path"].startswith(prefix + "/")}
    return read_bundle(FolderSource(root, prefix, records), prefix, "folder")


def summary(bundles: list[dict]) -> dict:
    return {"bundles": len(bundles), "read": sum(b["status"] == "read" for b in bundles),
            "unread": sum(b["status"] == "unread" for b in bundles),
            "unknowns": sum(len(b["unknowns"]) for b in bundles)}


def read_all(root: Path, files: list[dict], wanted: list[str]) -> dict:
    by_path = {f["path"]: f for f in files}
    bundles = []
    for path, kind in choose(discover(files), wanted).items():
        bundles += _ipa_bundles(root, by_path[path]) if kind == "ipa" else [_folder_bundle(root, path, files)]
    return {"bundles": bundles, "summary": summary(bundles)}
