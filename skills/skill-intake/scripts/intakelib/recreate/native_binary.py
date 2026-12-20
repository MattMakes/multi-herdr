from __future__ import annotations

import hashlib
import itertools
import os
import re
import stat
import struct
import uuid
from pathlib import Path
from typing import Callable, NamedTuple

SCHEMA_VERSION = 1
MAX_BINARIES = 200
MAX_BINARY_BYTES = 64 * 1024 * 1024
MAX_FAT_SLICES = 20
MAX_TABLE = 1024
MAX_LOAD_COMMANDS = 4096
MAX_SYMBOL_ENTRIES = 200_000
MAX_KEPT = 5000
MAX_NAME = 512
MAX_STRINGS = 2000
MIN_STRING = 6
MAX_STRING = 200
MAX_COMMENTS = 16
HEAD_BYTES = 4096
NO_DECOMPILER = ("The record holds no pseudocode, no disassembly, no call graph and no cross-references: "
                 "the reader is static and has no decompiler")
MACHO_EXPORTS = "Mach-O: exports come from the symbol table only; the export trie is not read"
FORMAT_UNKNOWNS = {
    "elf": "ELF: an import names no library, because the dynamic symbol table does not bind a symbol to a library",
    "mach-o": MACHO_EXPORTS,
    "mach-o-fat": MACHO_EXPORTS,
    "pe": "PE: the COFF symbol table is not read, so symbols is null",
}
STRING_RUN = re.compile(rb"[\x20-\x7e\t]{%d,}" % MIN_STRING)
FLAG = re.compile(r"(?<![\w-])--?[A-Za-z][A-Za-z0-9-]{0,40}(?![\w-])")
USAGE = "usage:"
PARTS = ("sections", "segments", "symbols", "libraries", "imports", "exports")
KEPT_PARTS = ("libraries", "imports", "exports")
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK

ELF_MACHINES = {3: "x86", 62: "x86_64", 40: "arm", 183: "arm64", 243: "riscv", 8: "mips", 20: "ppc", 21: "ppc64"}
ELF_KINDS = {1: "object", 2: "executable", 3: "shared-object", 4: "core"}
ELF_HEADER = {64: "HHIQQQIHHHHHH", 32: "HHIIIIIHHHHHH"}
ELF_SECTION = {64: "IIQQQQIIQQ", 32: "IIIIIIIIII"}
ELF_SEGMENT = {64: ("IIQQQQQQ", (0, 2, 5, 1)), 32: ("IIIIIIII", (0, 1, 4, 6))}
ELF_SYMBOL = {64: ("IBBHQQ", (0, 1, 2, 3)), 32: ("IIIBBH", (0, 3, 4, 5))}
ELF_DYNAMIC = {64: "qQ", 32: "iI"}
ELF_SEGMENT_NAMES = {1: "load", 2: "dynamic", 3: "interp", 4: "note", 6: "phdr", 7: "tls", 0x6474E550: "gnu-eh-frame",
                     0x6474E551: "gnu-stack", 0x6474E552: "gnu-relro"}
ELF_EXPORT_KINDS = {1: "data", 2: "function", 6: "data", 10: "function"}
ELF_ABI_OS = {0: "linux", 1: "hurd", 2: "solaris", 3: "freebsd"}
SHT_SYMTAB, SHT_DYNAMIC, SHT_NOTE, SHT_NOBITS, SHT_DYNSYM = 2, 6, 7, 8, 11
SHF_EXECINSTR, PF_X = 4, 1
STT_SECTION, STT_FILE = 3, 4
DT_NEEDED, DT_SONAME = 1, 14
NOTE_HEAD = 12

MACHO_THIN = {0xFEEDFACE: (32, True), 0xFEEDFACF: (64, True), 0xCEFAEDFE: (32, False), 0xCFFAEDFE: (64, False)}
MACHO_CPUS = {7: "x86", 0x01000007: "x86_64", 12: "arm", 0x0100000C: "arm64", 0x0200000C: "arm64_32", 18: "ppc",
              0x01000012: "ppc64"}
MACHO_KINDS = {1: "object", 2: "executable", 4: "core", 6: "shared-library", 8: "bundle"}
FAT_MAGIC, FAT_MAGIC_64 = 0xCAFEBABE, 0xCAFEBABF
FAT = {FAT_MAGIC: ("iiIII", 20), FAT_MAGIC_64: ("iiQQII", 32)}
NLIST = {64: ("IBBHQ", 16), 32: ("IBBHI", 12)}
MACH_HEADER_SIZE = {64: 32, 32: 28}
LC_SYMTAB, LC_ID_DYLIB, LC_UUID, LC_SOURCE_VERSION, LC_BUILD_VERSION = 0x2, 0xD, 0x1B, 0x2A, 0x32
DYLIB_COMMANDS = {0xC, 0x20, 0x80000018, 0x8000001F, 0x80000023}
VERSION_MIN = {0x24: "macos", 0x25: "ios", 0x2F: "tvos", 0x30: "watchos"}
PLATFORMS = {1: "macos", 2: "ios", 3: "tvos", 4: "watchos", 5: "bridgeos", 6: "mac-catalyst", 7: "ios-simulator",
             8: "tvos-simulator", 9: "watchos-simulator", 10: "driverkit", 11: "visionos", 12: "visionos-simulator"}
ZEROFILL = {0x1, 0xC, 0x12}
INSTRUCTIONS = 0x80000400
MH_TWOLEVEL = 0x80
N_STAB, N_TYPE, N_EXT, N_UNDF, N_SECT = 0xE0, 0x0E, 0x01, 0x0, 0xE
VM_EXECUTE = 4

PE_MACHINES = {0x14C: "x86", 0x8664: "x86_64", 0xAA64: "arm64", 0x1C0: "arm", 0x1C4: "arm", 0x200: "ia64"}
PE_OPTIONAL = {0x10B: (32, 96), 0x20B: (64, 112)}
SUBSYSTEMS = {1: "native", 2: "windows-gui", 3: "console", 7: "posix-console", 9: "windows-ce",
              10: "efi-application", 11: "efi-boot-driver", 12: "efi-runtime-driver", 13: "efi-rom", 14: "xbox",
              16: "windows-boot"}
IMAGE_DLL, IMAGE_EXECUTABLE, SCN_EXECUTE = 0x2000, 0x0002, 0x20000000
MAX_DIRECTORIES = 16
DESCRIPTOR = 20


class Unreadable(ValueError):
    pass


class SourceChanged(ValueError):
    pass


class Table(NamedTuple):
    offset: int
    size: int


class Area(NamedTuple):
    name: str
    offset: int
    size: int
    executable: bool


class Reader:
    def __init__(self, data: bytes, little: bool, start: int = 0, end: int | None = None) -> None:
        self.data = data
        self.start = start
        self.size = (len(data) if end is None else end) - start
        self.order = "<" if little else ">"
        self.cut = 0

    def check(self, offset: int, size: int) -> Table:
        if offset < 0 or size < 0 or offset + size > self.size:
            raise Unreadable(f"the range {offset:#x}+{size:#x} is past the end of the data ({self.size} bytes)")
        return Table(offset, size)

    def unpack(self, fmt: str, offset: int) -> tuple:
        layout = struct.Struct(self.order + fmt)
        self.check(offset, layout.size)
        return layout.unpack_from(self.data, self.start + offset)

    def raw(self, offset: int, size: int) -> bytes:
        self.check(offset, size)
        return self.data[self.start + offset:self.start + offset + size]

    def _end(self, low: int, high: int) -> int:
        end = self.data.find(b"\0", low, high)
        if end < 0:
            raise Unreadable("a name has no end inside its string table")
        if end - low <= MAX_NAME:
            return end
        self.cut += 1
        return low + MAX_NAME

    def text(self, table: Table, index: int) -> str:
        if not 0 <= index < table.size:
            raise Unreadable(f"the name index {index:#x} is outside its string table")
        low = self.start + table.offset + index
        return self.data[low:self._end(low, low - index + table.size)].decode("utf-8", errors="replace")


def bounded(count: int, limit: int, what: str) -> int:
    if count > limit:
        raise Unreadable(f"{count} {what} is over the limit of {limit}")
    return count


def entries(r: Reader, fmt: str, place: Table, stride: int) -> list[tuple]:
    need = struct.calcsize(r.order + fmt)
    if stride < need:
        raise Unreadable(f"the entry size {stride} is smaller than {need}")
    r.check(place.offset, stride * place.size)
    return [r.unpack(fmt, place.offset + n * stride) for n in range(place.size)]


def pick(values: tuple, fields: tuple) -> tuple:
    return tuple(values[i] for i in fields)


def new_slice(arch: str, machine: int, bits: int | None, little: bool | None, kind: str) -> dict:
    endian = None if little is None else ("little" if little else "big")
    return {"arch": arch, "machine": machine, "bits": bits, "endian": endian, "kind": kind,
            **dict.fromkeys(PARTS), "notes": [], "problems": []}


def guarded(part: dict, name: str, read: Callable[[], object]):
    try:
        return read()
    except Unreadable as e:
        part["problems"].append(f"{name}: {e}")
        return None


def _keep(part: dict, name: str) -> None:
    items = part[name]
    if items is not None and len(items) > MAX_KEPT:
        part["problems"].append(f"{name}: {len(items)} entries, only the first {MAX_KEPT} are kept")
        part[name] = items[:MAX_KEPT]


def finish(part: dict, r: Reader) -> dict:
    for name in KEPT_PARTS:
        _keep(part, name)
    if r.cut:
        part["problems"].append(f"names: {r.cut} names over {MAX_NAME} bytes were cut to {MAX_NAME} bytes")
    return part


def symbol_summary(total: int, defined: int, functions: list[str]) -> dict:
    return {"total": total, "defined": defined, "undefined": total - defined, "functions": functions[:MAX_KEPT],
            "truncated": len(functions) > MAX_KEPT}


def fixed(raw: bytes) -> str:
    return raw.split(b"\0", 1)[0].decode("utf-8", errors="replace")


def _version(v: int) -> str:
    return f"{v >> 16}.{(v >> 8) & 0xFF}.{v & 0xFF}"


def note(kind: str, value: str) -> dict:
    return {"kind": kind, "value": value}


def _name(r: Reader, names: Table, index: int) -> str:
    return r.text(names, index) if index else ""


class ElfHeader(NamedTuple):
    kind: int
    machine: int
    phoff: int
    shoff: int
    phentsize: int
    phnum: int
    shentsize: int
    shnum: int
    shstrndx: int
    bits: int


class Elf(NamedTuple):
    r: Reader
    h: ElfHeader


class Section(NamedTuple):
    name: str
    kind: int
    flags: int
    offset: int
    size: int
    link: int
    entsize: int


class Symbol(NamedTuple):
    name: str
    bind: int
    kind: int
    other: int
    shndx: int


class NoteHead(NamedTuple):
    at: int
    namesz: int
    descsz: int
    kind: int

    @property
    def desc_at(self) -> int:
        return self.at + NOTE_HEAD + _align4(self.namesz)

    @property
    def end(self) -> int:
        return self.desc_at + _align4(self.descsz)


def _elf_reader(data: bytes) -> tuple[Reader, int]:
    ident = data[4:6].ljust(2, b"\0")
    bits = {1: 32, 2: 64}.get(ident[0])
    little = {1: True, 2: False}.get(ident[1])
    if bits is None or little is None:
        raise Unreadable("the ELF class or byte order is not valid")
    return Reader(data, little), bits


def _elf_open(data: bytes) -> Elf:
    r, bits = _elf_reader(data)
    f = r.unpack(ELF_HEADER[bits], 16)
    return Elf(r, ElfHeader(*pick(f, (0, 1, 4, 5, 8, 9, 10, 11, 12)), bits))


def _elf_section(r: Reader, names: Table, e: tuple) -> Section:
    s = Section(r.text(names, e[0]), *pick(e, (1, 2, 4, 5, 6, 9)))
    r.check(s.offset, 0 if s.kind == SHT_NOBITS else s.size)
    return s


def _elf_section_names(r: Reader, raw: list[tuple], index: int) -> Table:
    if index >= len(raw):
        raise Unreadable("the section name table index is outside the section table")
    return r.check(raw[index][4], raw[index][5])


def _elf_sections(elf_file: Elf) -> list[Section]:
    r, h = elf_file
    if h.shnum == 0:
        return []
    raw = entries(r, ELF_SECTION[h.bits], Table(h.shoff, bounded(h.shnum, MAX_TABLE, "sections")), h.shentsize)
    names = _elf_section_names(r, raw, h.shstrndx)
    return [_elf_section(r, names, e) for e in raw]


def _elf_segment(r: Reader, values: tuple) -> dict:
    kind, offset, size, flags = values
    r.check(offset, size)
    return Area(ELF_SEGMENT_NAMES.get(kind, "other"), offset, size, bool(flags & PF_X))._asdict()


def _elf_segments(elf_file: Elf) -> list[dict]:
    r, h = elf_file
    fmt, fields = ELF_SEGMENT[h.bits]
    raw = entries(r, fmt, Table(h.phoff, bounded(h.phnum, MAX_TABLE, "segments")), h.phentsize)
    return [_elf_segment(r, pick(e, fields)) for e in raw]


def _interpreters(r: Reader, segments: list[dict]) -> list[dict]:
    return [note("interpreter", r.text(r.check(s["offset"], s["size"]), 0)) for s in segments if s["name"] == "interp"]


def _first(sections: list[Section], kind: int) -> Section | None:
    return next((s for s in sections if s.kind == kind), None)


def _linked(r: Reader, sections: list[Section], table: Section) -> Table:
    if table.link >= len(sections):
        raise Unreadable(f"the table {table.name} links to a section that does not exist")
    linked = sections[table.link]
    return r.check(linked.offset, linked.size)


def _count(r: Reader, fmt: str, table: Section) -> tuple[Table, int]:
    stride = table.entsize or struct.calcsize(r.order + fmt)
    return Table(table.offset, bounded(table.size // stride, MAX_SYMBOL_ENTRIES, "table entries")), stride


def _elf_symbol(r: Reader, names: Table, values: tuple) -> Symbol:
    return Symbol(_name(r, names, values[0]), values[1] >> 4, values[1] & 0xF, values[2], values[3])


def _read_symbols(elf_file: Elf, names: Table, table: Section) -> list[Symbol]:
    r = elf_file.r
    fmt, fields = ELF_SYMBOL[elf_file.h.bits]
    return [_elf_symbol(r, names, pick(e, fields)) for e in entries(r, fmt, *_count(r, fmt, table))[1:]]


def _elf_symbols(elf_file: Elf, sections: list[Section], kind: int) -> list[Symbol]:
    table = _first(sections, kind)
    if table is None:
        return []
    return _read_symbols(elf_file, _linked(elf_file.r, sections, table), table)


def _elf_summary(symbols: list[Symbol]) -> dict:
    defined = [s for s in symbols if s.shndx != 0]
    functions = sorted({s.name for s in defined if s.name and ELF_EXPORT_KINDS.get(s.kind) == "function"})
    return symbol_summary(len(symbols), len(defined), functions)


def _elf_exported(s: Symbol) -> bool:
    visible = s.bind in (1, 2) and s.other & 3 == 0
    return visible and s.shndx != 0 and bool(s.name) and s.kind not in (STT_SECTION, STT_FILE)


def _elf_exports(dynamic: list[Symbol]) -> list[dict]:
    return [{"name": s.name, "kind": ELF_EXPORT_KINDS.get(s.kind, "unknown")} for s in dynamic if _elf_exported(s)]


def _elf_imports(dynamic: list[Symbol]) -> list[dict]:
    return [{"library": None, "name": s.name} for s in dynamic if s.shndx == 0 and s.name]


def _live(entry: tuple) -> bool:
    return entry[0] != 0


def _dynamic_entries(elf_file: Elf, table: Section) -> list[tuple]:
    fmt = ELF_DYNAMIC[elf_file.h.bits]
    return list(itertools.takewhile(_live, entries(elf_file.r, fmt, *_count(elf_file.r, fmt, table))))


def _dynamic_strings(elf_file: Elf, sections: list[Section]) -> list[tuple[int, str]]:
    table = _first(sections, SHT_DYNAMIC)
    if table is None:
        return []
    names = _linked(elf_file.r, sections, table)
    tagged = [e for e in _dynamic_entries(elf_file, table) if e[0] in (DT_NEEDED, DT_SONAME)]
    return [(tag, elf_file.r.text(names, value)) for tag, value in tagged]


def _align4(n: int) -> int:
    return n + (-n % 4)


def _gnu_note(r: Reader, kind: int, desc: bytes) -> dict | None:
    if kind == 3:
        return note("build-id", desc.hex())
    if kind != 1 or len(desc) < 16:
        return None
    os_id, major, minor, patch = struct.unpack_from(r.order + "IIII", desc)
    return note("abi-tag", f"{ELF_ABI_OS.get(os_id, f'unknown ({os_id})')} {major}.{minor}.{patch}")


def _note(r: Reader, name: bytes, kind: int, desc: bytes) -> dict:
    found = _gnu_note(r, kind, desc) if name == b"GNU\0" else None
    return found or note("note", f"{fixed(name)} type {kind}")


def _note_at(r: Reader, at: int, end: int) -> tuple[dict, int]:
    head = NoteHead(at, *r.unpack("III", at))
    if head.end > end:
        raise Unreadable(f"the note at {at:#x} runs past the end of its section")
    name = r.raw(at + NOTE_HEAD, head.namesz)
    return _note(r, name, head.kind, r.raw(head.desc_at, head.descsz)), head.end


def _note_entries(r: Reader, s: Section) -> list[dict]:
    found, at, end = [], s.offset, s.offset + s.size
    while at + NOTE_HEAD <= end and len(found) < MAX_TABLE:
        entry, at = _note_at(r, at, end)
        found.append(entry)
    return found


def _comments(r: Reader, s: Section) -> list[dict]:
    texts = [t for t in r.raw(s.offset, s.size).split(b"\0") if t][:MAX_COMMENTS]
    return [note("comment", t[:MAX_NAME].decode("utf-8", errors="replace")) for t in texts]


def _section_notes(r: Reader, s: Section) -> list[dict]:
    if s.kind == SHT_NOTE:
        return _note_entries(r, s)
    return _comments(r, s) if s.name == ".comment" and s.kind != SHT_NOBITS else []


def _elf_notes(r: Reader, sections: list[Section]) -> list[dict]:
    return [n for s in sections for n in _section_notes(r, s)]


def _elf_symbol_parts(elf_file: Elf, part: dict, sections: list[Section]) -> None:
    static = guarded(part, "static symbols", lambda: _elf_symbols(elf_file, sections, SHT_SYMTAB))
    dynamic = guarded(part, "dynamic symbols", lambda: _elf_symbols(elf_file, sections, SHT_DYNSYM))
    source = static if static else dynamic
    part["symbols"] = None if source is None else _elf_summary(source)
    if dynamic is not None:
        part["imports"], part["exports"] = _elf_imports(dynamic), _elf_exports(dynamic)


def _elf_libraries(part: dict, tagged: list[tuple[int, str]] | None) -> None:
    if tagged is not None:
        part["libraries"] = [text for tag, text in tagged if tag == DT_NEEDED]
        part["notes"] += [note("soname", text) for tag, text in tagged if tag == DT_SONAME]


def _elf_tables(elf_file: Elf, part: dict, sections: list[Section]) -> None:
    if not sections:
        part["problems"].append("symbols: the file has no section header table; the reader does not rebuild the "
                                "dynamic table from the program headers")
        return
    _elf_symbol_parts(elf_file, part, sections)
    _elf_libraries(part, guarded(part, "libraries", lambda: _dynamic_strings(elf_file, sections)))
    part["notes"] += guarded(part, "notes", lambda: _elf_notes(elf_file.r, sections)) or []


def _elf_slice(elf_file: Elf) -> dict:
    h = elf_file.h
    kind = ELF_KINDS.get(h.kind, "other")
    return new_slice(ELF_MACHINES.get(h.machine, "unknown"), h.machine, h.bits, elf_file.r.order == "<", kind)


def _elf_rows(sections: list[Section]) -> list[dict]:
    return [Area(s.name, s.offset, s.size, bool(s.flags & SHF_EXECINSTR))._asdict() for s in sections]


def _elf_segment_part(elf_file: Elf, part: dict) -> None:
    part["segments"] = guarded(part, "segments", lambda: _elf_segments(elf_file))
    part["notes"] += guarded(part, "notes", lambda: _interpreters(elf_file.r, part["segments"] or [])) or []


def elf(data: bytes) -> list[dict]:
    elf_file = _elf_open(data)
    part = _elf_slice(elf_file)
    sections = guarded(part, "sections", lambda: _elf_sections(elf_file))
    _elf_segment_part(elf_file, part)
    if sections is not None:
        part["sections"] = _elf_rows(sections)
        _elf_tables(elf_file, part, sections)
    return [finish(part, elf_file.r)]


class MachHeader(NamedTuple):
    cpu: int
    kind: int
    ncmds: int
    sizeofcmds: int
    flags: int
    bits: int

    @property
    def size(self) -> int:
        return MACH_HEADER_SIZE[self.bits]


class Command(NamedTuple):
    cmd: int
    offset: int
    size: int


class Mach(NamedTuple):
    r: Reader
    h: MachHeader
    commands: list[Command]


class MachSymbol(NamedTuple):
    name: str
    kind: int
    sect: int
    desc: int


class Symtab(NamedTuple):
    symoff: int
    nsyms: int
    stroff: int
    strsize: int


class SegmentShape(NamedTuple):
    cmd: int
    fmt: str
    head: int
    section_fmt: str
    section_size: int


SEGMENT = {64: SegmentShape(0x19, "16sQQQQiiII", 72, "16s16sQQIIIIIIII", 80),
           32: SegmentShape(0x1, "16sIIIIiiII", 56, "16s16sIIIIIIIII", 68)}


def _mach_header(r: Reader, bits: int) -> MachHeader:
    return MachHeader(*pick(r.unpack("IiiIIII", 0), (1, 3, 4, 5, 6)), bits)


def _command(r: Reader, at: int, end: int) -> Command:
    cmd, size = r.unpack("II", at)
    if size < 8 or size % 4 or at + size > end:
        raise Unreadable(f"the load command at {at:#x} has the size {size}, which does not fit its table")
    return Command(cmd, at, size)


def _commands(r: Reader, h: MachHeader) -> list[Command]:
    end = h.size + r.check(h.size, h.sizeofcmds).size
    found, at = [], h.size
    for _ in range(bounded(h.ncmds, MAX_LOAD_COMMANDS, "load commands")):
        found.append(_command(r, at, end))
        at += found[-1].size
    return found


def _fields(r: Reader, c: Command, fmt: str) -> tuple:
    if 8 + struct.calcsize(r.order + fmt) > c.size:
        raise Unreadable(f"the load command at {c.offset:#x} is too small for its fields")
    return r.unpack(fmt, c.offset + 8)


def _command_text(r: Reader, c: Command, at: int) -> str:
    if not 8 <= at < c.size:
        raise Unreadable(f"a name offset of the load command at {c.offset:#x} is outside the command")
    return r.text(Table(c.offset, c.size), at)


def _mach_section(r: Reader, s: tuple) -> Area:
    if s[8] & 0xFF not in ZEROFILL:
        r.check(s[4], s[3])
    return Area(f"{fixed(s[1])},{fixed(s[0])}", s[4], s[3], bool(s[8] & INSTRUCTIONS))


def _mach_sections(mach: Mach, c: Command, count: int) -> list[Area]:
    shape = SEGMENT[mach.h.bits]
    if shape.head + count * shape.section_size > c.size:
        raise Unreadable(f"the segment at {c.offset:#x} lists more sections than it holds")
    starts = (c.offset + shape.head + n * shape.section_size for n in range(count))
    return [_mach_section(mach.r, mach.r.unpack(shape.section_fmt, at)) for at in starts]


def _segment(mach: Mach, c: Command) -> tuple[dict, list[Area]]:
    seg = _fields(mach.r, c, SEGMENT[mach.h.bits].fmt)
    mach.r.check(seg[3], seg[4])
    row = Area(fixed(seg[0]), seg[3], seg[4], bool(seg[6] & VM_EXECUTE))._asdict()
    return row, _mach_sections(mach, c, seg[7])


def _segments(mach: Mach) -> tuple[list[dict], list[dict]]:
    found = [_segment(mach, c) for c in mach.commands if c.cmd == SEGMENT[mach.h.bits].cmd]
    sections = [a._asdict() for _, areas in found for a in areas]
    bounded(len(found), MAX_TABLE, "segments")
    bounded(len(sections), MAX_TABLE, "sections")
    return [row for row, _ in found], sections


def _dylibs(mach: Mach) -> list[str]:
    r = mach.r
    return [_command_text(r, c, _fields(r, c, "I")[0]) for c in mach.commands if c.cmd in DYLIB_COMMANDS]


def _uuid_note(r: Reader, c: Command) -> list[dict]:
    return [note("uuid", str(uuid.UUID(bytes=bytes(_fields(r, c, "16s")[0]))))]


def _platform_notes(platform: str, minos: int, sdk: int) -> list[dict]:
    return [note("platform", platform), note("min-os", _version(minos)), note("sdk", _version(sdk))]


def _build_notes(r: Reader, c: Command) -> list[dict]:
    platform, minos, sdk = _fields(r, c, "III")
    return _platform_notes(PLATFORMS.get(platform, f"unknown ({platform})"), minos, sdk)


def _min_notes(r: Reader, c: Command) -> list[dict]:
    return _platform_notes(VERSION_MIN[c.cmd], *_fields(r, c, "II"))


def _id_notes(r: Reader, c: Command) -> list[dict]:
    name_at, _stamp, current, compat = _fields(r, c, "IIII")
    return [note("install-name", _command_text(r, c, name_at)), note("current-version", _version(current)),
            note("compatibility-version", _version(compat))]


def _source_note(r: Reader, c: Command) -> list[dict]:
    v = _fields(r, c, "Q")[0]
    parts = [v >> 40] + [(v >> shift) & 0x3FF for shift in (30, 20, 10, 0)]
    return [note("source-version", ".".join(map(str, parts)))]


NOTE_READERS = {LC_UUID: _uuid_note, LC_BUILD_VERSION: _build_notes, LC_ID_DYLIB: _id_notes,
                LC_SOURCE_VERSION: _source_note, **dict.fromkeys(VERSION_MIN, _min_notes)}


def _macho_notes(mach: Mach) -> list[dict]:
    return [n for c in mach.commands if c.cmd in NOTE_READERS for n in NOTE_READERS[c.cmd](mach.r, c)]


def _mach_symbol(r: Reader, names: Table, e: tuple) -> MachSymbol:
    return MachSymbol(_name(r, names, e[0]), e[1], e[2], e[3])


def _read_nlist(mach: Mach, t: Symtab) -> list[MachSymbol]:
    names = mach.r.check(t.stroff, t.strsize)
    fmt, stride = NLIST[mach.h.bits]
    raw = entries(mach.r, fmt, Table(t.symoff, bounded(t.nsyms, MAX_SYMBOL_ENTRIES, "symbol entries")), stride)
    return [_mach_symbol(mach.r, names, e) for e in raw if not e[1] & N_STAB]


def _nlist(mach: Mach) -> list[MachSymbol]:
    table = next((c for c in mach.commands if c.cmd == LC_SYMTAB), None)
    if table is None:
        return []
    return _read_nlist(mach, Symtab(*_fields(mach.r, table, "IIII")))


def _section_kind(sections: list[Area], s: MachSymbol) -> str:
    if s.kind & N_TYPE != N_SECT or not 1 <= s.sect <= len(sections):
        return "unknown"
    return "function" if sections[s.sect - 1].executable else "data"


def _macho_summary(symbols: list[MachSymbol], sections: list[Area]) -> dict:
    defined = [s for s in symbols if s.kind & N_TYPE != N_UNDF]
    functions = sorted({s.name for s in defined if s.name and _section_kind(sections, s) == "function"})
    return symbol_summary(len(symbols), len(defined), functions)


def _external(s: MachSymbol, undefined: bool) -> bool:
    return bool(s.kind & N_EXT) and bool(s.name) and (s.kind & N_TYPE == N_UNDF) == undefined


def _library(s: MachSymbol, libraries: list[str], twolevel: bool) -> str | None:
    ordinal = s.desc >> 8
    return libraries[ordinal - 1] if twolevel and 1 <= ordinal <= len(libraries) else None


def _macho_imports(symbols: list[MachSymbol], libraries: list[str] | None, flags: int) -> list[dict]:
    if libraries is None:
        raise Unreadable("the libraries are not readable, so no import can name its library")
    twolevel = bool(flags & MH_TWOLEVEL)
    return [{"library": _library(s, libraries, twolevel), "name": s.name} for s in symbols if _external(s, True)]


def _macho_exports(symbols: list[MachSymbol], areas: list[Area]) -> list[dict]:
    return [{"name": s.name, "kind": _section_kind(areas, s)} for s in symbols if _external(s, False)]


def _macho_symbol_fields(mach: Mach, part: dict, symbols: list[MachSymbol], areas: list[Area]) -> None:
    part["symbols"] = _macho_summary(symbols, areas)
    part["exports"] = _macho_exports(symbols, areas)
    part["imports"] = guarded(part, "imports", lambda: _macho_imports(symbols, part["libraries"], mach.h.flags))


def _macho_symbol_parts(mach: Mach, part: dict) -> None:
    symbols = guarded(part, "symbols", lambda: _nlist(mach))
    if symbols is not None:
        _macho_symbol_fields(mach, part, symbols, [Area(**s) for s in part["sections"]])


def _macho_parts(mach: Mach, part: dict) -> None:
    layout = guarded(part, "sections", lambda: _segments(mach))
    part["libraries"] = guarded(part, "libraries", lambda: _dylibs(mach))
    part["notes"] = guarded(part, "notes", lambda: _macho_notes(mach)) or []
    if layout is not None:
        part["segments"], part["sections"] = layout
        _macho_symbol_parts(mach, part)


def _thin_reader(data: bytes, start: int, end: int) -> tuple[Reader, int]:
    magic = int.from_bytes(data[start:start + 4], "little") if end - start >= 4 else 0
    if magic not in MACHO_THIN:
        raise Unreadable("the data holds no thin Mach-O header")
    bits, little = MACHO_THIN[magic]
    return Reader(data, little, start, end), bits


def _mach_slice(r: Reader, h: MachHeader) -> dict:
    kind = MACHO_KINDS.get(h.kind, "other")
    return new_slice(MACHO_CPUS.get(h.cpu, "unknown"), h.cpu, h.bits, r.order == "<", kind)


def _thin(data: bytes, start: int, end: int) -> dict:
    r, bits = _thin_reader(data, start, end)
    h = _mach_header(r, bits)
    part = _mach_slice(r, h)
    commands = guarded(part, "load commands", lambda: _commands(r, h))
    if commands is not None:
        _macho_parts(Mach(r, h, commands), part)
    return finish(part, r)


def macho(data: bytes) -> list[dict]:
    return [_thin(data, 0, len(data))]


def _broken_slice(cpu: int, problem: Unreadable) -> dict:
    part = new_slice(MACHO_CPUS.get(cpu, "unknown"), cpu, None, None, "unknown")
    part["problems"].append(f"slice: {problem}")
    return part


def _fat_slice(data: bytes, entry: tuple) -> dict:
    cpu, _sub, offset, size = entry[:4]
    try:
        Reader(data, False).check(offset, size)
        return _thin(data, offset, offset + size)
    except Unreadable as e:
        return _broken_slice(cpu, e)


def fat(data: bytes) -> list[dict]:
    r = Reader(data, False)
    magic, count = r.unpack("II", 0)
    fmt, size = FAT[magic]
    return [_fat_slice(data, r.unpack(fmt, 8 + n * size)) for n in range(bounded(count, MAX_FAT_SLICES, "slices"))]


class PeSection(NamedTuple):
    name: str
    va: int
    vsize: int
    raw: int
    rawsize: int
    flags: int


class PeImage(NamedTuple):
    r: Reader
    bits: int
    sections: list[PeSection]
    directories: list[tuple]


class PeHeader(NamedTuple):
    machine: int
    sections: int
    stamp: int
    optional: int
    optsize: int
    flags: int
    bits: int
    directories: int


class ExportTable(NamedTuple):
    own: Table
    count: int
    functions: int
    names: int
    ordinals: int


class Thunk(NamedTuple):
    fmt: str
    width: int
    flag: int


PE_THUNK = {32: Thunk("I", 4, 1 << 31), 64: Thunk("Q", 8, 1 << 63)}


def pe_offset(head: bytes) -> int | None:
    if head[:2] != b"MZ" or len(head) < 64:
        return None
    at = int.from_bytes(head[0x3C:0x40], "little")
    return at if head[at:at + 4] == b"PE\0\0" else None


def _pe_kind(flags: int) -> str:
    if flags & IMAGE_DLL:
        return "shared-library"
    return "executable" if flags & IMAGE_EXECUTABLE else "other"


def _pe_optional(r: Reader, at: int) -> tuple[int, int]:
    magic = r.unpack("H", at)[0]
    if magic not in PE_OPTIONAL:
        raise Unreadable(f"the optional header magic {magic:#x} is not PE32 or PE32+")
    return PE_OPTIONAL[magic]


def _pe_header(r: Reader, at: int) -> PeHeader:
    coff = r.unpack("HHIIIHH", at + 4)
    return PeHeader(*coff[:3], at + 24, coff[5], coff[6], *_pe_optional(r, at + 24))


def _pair(values: tuple) -> str:
    return f"{values[0]}.{values[1]}"


def _pe_notes(r: Reader, h: PeHeader) -> list[dict]:
    versions = r.unpack("HHHH", h.optional + 40)
    subsystem = r.unpack("H", h.optional + 68)[0]
    return [note("linker-version", _pair(r.unpack("BB", h.optional + 2))), note("os-version", _pair(versions[:2])),
            note("image-version", _pair(versions[2:])),
            note("subsystem", SUBSYSTEMS.get(subsystem, f"unknown ({subsystem})")), note("coff-timestamp", str(h.stamp))]


def _pe_section(r: Reader, s: tuple) -> PeSection:
    r.check(s[4], s[3])
    return PeSection(fixed(s[0]), *pick(s, (2, 1, 4, 3, 9)))


def _pe_directories(r: Reader, h: PeHeader) -> list[tuple]:
    table = h.optional + h.directories
    count = min(r.unpack("I", table - 4)[0], MAX_DIRECTORIES)
    if h.directories + 8 * count > h.optsize:
        raise Unreadable("the data directories do not fit the optional header")
    return [r.unpack("II", table + 8 * n) for n in range(count)]


def _pe_sections(r: Reader, h: PeHeader) -> list[PeSection]:
    starts = (h.optional + h.optsize + 40 * n for n in range(bounded(h.sections, MAX_TABLE, "sections")))
    return [_pe_section(r, r.unpack("8sIIIIIIHHI", at)) for at in starts]


def _pe_image(r: Reader, h: PeHeader) -> PeImage:
    return PeImage(r, h.bits, _pe_sections(r, h), _pe_directories(r, h))


def _area(image: PeImage, rva: int) -> Table:
    for s in image.sections:
        if s.va <= rva < s.va + s.rawsize:
            return Table(s.raw + rva - s.va, s.va + s.rawsize - rva)
    raise Unreadable(f"the address {rva:#x} is in no section of the file")


def _at(image: PeImage, rva: int, size: int) -> int:
    area = _area(image, rva)
    if size > area.size:
        raise Unreadable(f"the data at {rva:#x} runs past the end of its section")
    return area.offset


def _name_at(image: PeImage, rva: int) -> str:
    return image.r.text(_area(image, rva), 0)


def _word(image: PeImage, fmt: str, rva: int) -> int:
    return image.r.unpack(fmt, _at(image, rva, struct.calcsize("<" + fmt)))[0]


def _directory(image: PeImage, n: int) -> tuple:
    return image.directories[n] if n < len(image.directories) else (0, 0)


def _thunk(image: PeImage, rva: int) -> str | None:
    shape = PE_THUNK[image.bits]
    value = _word(image, shape.fmt, rva)
    if value == 0:
        return None
    return f"#{value & 0xFFFF}" if value & shape.flag else _name_at(image, (value & 0x7FFFFFFF) + 2)


def _pe_thunks(image: PeImage, library: str, rva: int, used: int) -> list[dict]:
    found = []
    while True:
        bounded(used + len(found), MAX_SYMBOL_ENTRIES, "import entries")
        name = _thunk(image, rva + PE_THUNK[image.bits].width * len(found))
        if name is None:
            return found
        found.append({"library": library, "name": name})


def _descriptor(image: PeImage, rva: int, n: int) -> tuple | None:
    desc = image.r.unpack("IIIII", _at(image, rva + DESCRIPTOR * n, DESCRIPTOR))
    return desc if any(desc) else None


def _descriptors(image: PeImage, rva: int) -> list[tuple]:
    found = []
    for n in range(MAX_TABLE):
        desc = _descriptor(image, rva, n)
        if desc is None:
            return found
        found.append(desc)
    raise Unreadable(f"the import table holds more than {MAX_TABLE} libraries")


def _import_table(image: PeImage, rva: int) -> tuple[list[str], list[dict]]:
    libraries, found = [], []
    for desc in _descriptors(image, rva):
        libraries.append(_name_at(image, desc[3]))
        found += _pe_thunks(image, libraries[-1], desc[0] or desc[4], len(found))
    return libraries, found


def _pe_imports(image: PeImage) -> tuple[list[str], list[dict]]:
    rva = _directory(image, 1)[0]
    return _import_table(image, rva) if rva else ([], [])


def _holder(image: PeImage, rva: int) -> PeSection | None:
    return next((s for s in image.sections if s.va <= rva < s.va + max(s.vsize, s.rawsize)), None)


def _pe_target_kind(image: PeImage, table: ExportTable, target: int) -> str:
    holder = None if table.own.offset <= target < table.own.offset + table.own.size else _holder(image, target)
    if holder is None:
        return "unknown"
    return "function" if holder.flags & SCN_EXECUTE else "data"


def _pe_export(image: PeImage, table: ExportTable, n: int) -> dict:
    name = _name_at(image, _word(image, "I", table.names + 4 * n))
    index = _word(image, "H", table.ordinals + 2 * n)
    if index >= table.count:
        raise Unreadable(f"the export {name} names a function index outside its table")
    return {"name": name, "kind": _pe_target_kind(image, table, _word(image, "I", table.functions + 4 * index))}


def _export_table(image: PeImage, rva: int, size: int) -> list[dict]:
    e = image.r.unpack("IIHHIIIIIII", _at(image, rva, 40))
    table = ExportTable(Table(rva, size), e[6], *e[8:11])
    return [_pe_export(image, table, n) for n in range(bounded(e[7], MAX_SYMBOL_ENTRIES, "export names"))]


def _pe_exports(image: PeImage) -> list[dict]:
    rva, size = _directory(image, 0)
    return _export_table(image, rva, size) if rva else []


def _pe_parts(image: PeImage, part: dict) -> None:
    part["sections"] = [Area(s.name, s.raw, s.rawsize, bool(s.flags & SCN_EXECUTE))._asdict() for s in image.sections]
    part["segments"] = []
    tables = guarded(part, "imports", lambda: _pe_imports(image))
    part["libraries"], part["imports"] = tables if tables is not None else (None, None)
    part["exports"] = guarded(part, "exports", lambda: _pe_exports(image))


def _pe_slice(h: PeHeader) -> dict:
    return new_slice(PE_MACHINES.get(h.machine, "unknown"), h.machine, h.bits, True, _pe_kind(h.flags))


def pe(data: bytes) -> list[dict]:
    r = Reader(data, True)
    h = _pe_header(r, pe_offset(data))
    part = _pe_slice(h)
    part["notes"] = guarded(part, "notes", lambda: _pe_notes(r, h)) or []
    image = guarded(part, "sections", lambda: _pe_image(r, h))
    if image is not None:
        _pe_parts(image, part)
    return [finish(part, r)]


def _is_elf(head: bytes) -> bool:
    return head[:4] == b"\x7fELF"


def _is_thin(head: bytes) -> bool:
    return len(head) >= 4 and int.from_bytes(head[:4], "little") in MACHO_THIN


def _is_fat(head: bytes) -> bool:
    magic = int.from_bytes(head[:4], "big")
    return magic == FAT_MAGIC_64 or (magic == FAT_MAGIC and 1 <= int.from_bytes(head[4:8], "big") <= MAX_FAT_SLICES)


def _is_pe(head: bytes) -> bool:
    return pe_offset(head) is not None


PARSERS = {"elf": elf, "mach-o": macho, "mach-o-fat": fat, "pe": pe}
DETECTORS = (("elf", _is_elf), ("mach-o", _is_thin), ("mach-o-fat", _is_fat), ("pe", _is_pe))


def detect(head: bytes) -> str | None:
    return next((name for name, test in DETECTORS if test(head)), None)


def strings(data: bytes) -> dict:
    found, cut = {}, 0
    for m in STRING_RUN.finditer(data):
        cut += len(m.group()) > MAX_STRING
        text = m.group()[:MAX_STRING].decode("ascii")
        if text not in found and len(found) >= MAX_STRINGS:
            return {"items": list(found), "truncated": True, "cut": cut}
        found[text] = None
    return {"items": list(found), "truncated": False, "cut": cut}


def _plain(rel: str) -> list[str]:
    parts = rel.split("/")
    if any(p in ("", ".", "..") for p in parts):
        raise OSError(0, "not a plain relative path")
    return parts


def _step(fd: int, name: str) -> int:
    try:
        return os.open(name, DIR_FLAGS, dir_fd=fd)
    finally:
        os.close(fd)


def _open(src: Path, rel: str) -> int:
    parts = _plain(rel)
    fd = os.open(src, DIR_FLAGS)
    for name in parts[:-1]:
        fd = _step(fd, name)
    try:
        return os.open(parts[-1], FILE_FLAGS, dir_fd=fd)
    finally:
        os.close(fd)


def _read(src: Path, rel: str, limit: int) -> bytes:
    try:
        fd = _open(src, rel)
    except OSError as e:
        raise SourceChanged(f"{rel} cannot be opened in the quarantine ({e.strerror}); run recreate acquire again") \
            from None
    with os.fdopen(fd, "rb") as fh:
        if not stat.S_ISREG(os.fstat(fh.fileno()).st_mode):
            raise SourceChanged(f"{rel} in the quarantine is not a regular file")
        return fh.read(limit)


def _body(src: Path, record: dict) -> bytes:
    data = _read(src, record["path"], MAX_BINARY_BYTES + 1)
    if hashlib.sha256(data).hexdigest() != record["sha256"]:
        raise SourceChanged(f"{record['path']} in the quarantine differs from its inventory record; "
                            "the reader reads only the acquired bytes")
    return data


def read_binary(src: Path, record: dict, kind: str) -> dict:
    data = _body(src, record)
    entry = {"path": record["path"], "sha256": record["sha256"], "bytes": len(data), "format": kind, "slices": [],
             "strings": strings(data), "problems": []}
    try:
        entry["slices"] = PARSERS[kind](data)
    except Unreadable as e:
        entry["problems"].append(f"header: {e}")
    return entry


def _export_names(slices: list[dict]) -> set[str]:
    return {e["name"] for s in slices for e in s["exports"] or ()}


def _library_names(slices: list[dict]) -> set[str]:
    return {name for s in slices for name in s["libraries"] or ()}


def _flags(texts: list[str]) -> set[str]:
    return {f for t in texts for f in FLAG.findall(t)}


def _usage_lines(texts: list[str]) -> set[str]:
    return {t.strip() for t in texts if t.strip().lower().startswith(USAGE)}


def _capped(lists: dict[str, set[str]]) -> dict:
    return {**{k: sorted(v)[:MAX_KEPT] for k, v in lists.items()},
            "truncated": any(len(v) > MAX_KEPT for v in lists.values())}


def _surface(binaries: list[dict]) -> dict:
    slices = [s for b in binaries for s in b["slices"]]
    texts = [t for b in binaries for t in b["strings"]["items"]]
    return _capped({"exports": _export_names(slices), "libraries": _library_names(slices), "flags": _flags(texts),
                    "usage_lines": _usage_lines(texts)})


def _with_problems(b: dict) -> bool:
    return bool(b["problems"]) or any(s["problems"] for s in b["slices"])


class _Scan:
    def __init__(self, src: Path) -> None:
        self.src = src
        self.binaries: list[dict] = []
        self.unknowns: list[str] = []
        self.unread = 0
        self.no_digest = 0
        self.over_count = 0

    def _over(self, record: dict) -> bool:
        if record["bytes"] > MAX_BINARY_BYTES:
            self.unknowns.append(f"{record['path']}: {record['bytes']} bytes is over the limit of {MAX_BINARY_BYTES}; "
                                 "the reader did not read it")
        elif len(self.binaries) >= MAX_BINARIES:
            self.over_count += 1
        else:
            return False
        self.unread += 1
        return True

    def visit(self, record: dict) -> None:
        if record["sha256"] is None:
            self.no_digest += 1
            return
        kind = detect(_read(self.src, record["path"], HEAD_BYTES))
        if kind is not None and not self._over(record):
            self.binaries.append(read_binary(self.src, record, kind))

    def _unknowns(self) -> list[str]:
        lines = [NO_DECOMPILER, *self.unknowns]
        if self.no_digest:
            lines.append(f"{self.no_digest} inventory files have no SHA-256; the reader did not open them")
        if self.over_count:
            lines.append(f"{self.over_count} binaries over the limit of {MAX_BINARIES} are not read")
        return lines + list(dict.fromkeys(FORMAT_UNKNOWNS[b["format"]] for b in self.binaries))

    def _summary(self, surface: dict) -> dict:
        found = self.binaries
        return {"binaries": len(found), "slices": sum(len(b["slices"]) for b in found),
                "with_problems": sum(1 for b in found if _with_problems(b)), "unread": self.unread,
                "exports": len(surface["exports"]), "libraries": len(surface["libraries"]),
                "strings": sum(len(b["strings"]["items"]) for b in found)}

    def result(self) -> dict:
        surface = _surface(self.binaries)
        return {"schema_version": SCHEMA_VERSION, "summary": self._summary(surface), "binaries": self.binaries,
                "surface": surface, "unknowns": self._unknowns()}


def analyze(src: Path, files: list[dict]) -> dict:
    scan = _Scan(src)
    for record in sorted(files, key=lambda f: f["path"]):
        scan.visit(record)
    return scan.result()
