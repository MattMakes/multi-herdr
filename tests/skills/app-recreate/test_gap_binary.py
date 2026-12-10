from __future__ import annotations

import hashlib
import json
import struct
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from base import RecreateTestCase, write_files  # noqa: E402

from intakelib.recreate import authority, native_binary, state  # noqa: E402

RODATA = b"usage: fixture-tool [--verbose] sync <path>\0--dry-run\0fixture status report\0"
BUILD_ID = bytes(range(1, 9))
UUID = bytes.fromhex("00112233445566778899aabbccddeeff")
ARM64 = 0x0100000C
X86_64 = 0x01000007


def strtab(names: list[str]) -> tuple[bytes, dict[str, int]]:
    data, offsets = b"\0", {}
    for name in names:
        offsets[name] = len(data)
        data += name.encode() + b"\0"
    return data, offsets


def pad(data: bytes, align: int = 8) -> bytes:
    return data + b"\0" * (-len(data) % align)


class Layout:
    def __init__(self, start: int) -> None:
        self.body = b""
        self.start = start

    def put(self, data: bytes) -> tuple[int, int]:
        self.body = pad(self.body)
        offset = self.start + len(self.body)
        self.body += data
        return offset, len(data)


def elf_sym(name: int, info: int, shndx: int) -> bytes:
    return struct.pack("<IBBHQQ", name, info, 0, shndx, 0, 0)


def elf_note() -> bytes:
    return struct.pack("<III", 4, len(BUILD_ID), 3) + b"GNU\0" + BUILD_ID


ELF_SECTIONS = [".text", ".rodata", ".dynsym", ".dynstr", ".dynamic", ".note.gnu.build-id", ".symtab", ".strtab",
                ".shstrtab"]


def elf_tables(local: str) -> dict[str, tuple[bytes, int, int, int, int]]:
    dynstr, d = strtab(["libfixture.so.1", "fx_open", "fx_export", "fx_data"])
    plain, s = strtab([local, "fx_export"])
    dynsym = elf_sym(0, 0, 0) + elf_sym(d["fx_open"], 0x12, 0) + elf_sym(d["fx_export"], 0x12, 1)
    dynsym += elf_sym(d["fx_data"], 0x11, 2)
    symtab = elf_sym(0, 0, 0) + elf_sym(s[local], 0x02, 1) + elf_sym(s["fx_export"], 0x12, 1)
    dynamic = struct.pack("<qQqQ", 1, d["libfixture.so.1"], 0, 0)
    return {".text": (b"\xc3" * 16, 1, 6, 0, 0), ".rodata": (RODATA, 1, 2, 0, 0),
            ".dynsym": (dynsym, 11, 2, 4, 24), ".dynstr": (dynstr, 3, 2, 0, 0), ".dynamic": (dynamic, 6, 3, 4, 16),
            ".note.gnu.build-id": (elf_note(), 7, 2, 0, 0), ".symtab": (symtab, 2, 0, 8, 24),
            ".strtab": (plain, 3, 0, 0, 0)}


def elf64(local: str = "fx_local_helper", shnum: int | None = None, shoff: int | None = None) -> bytes:
    shstr, names = strtab(ELF_SECTIONS)
    tables = {**elf_tables(local), ".shstrtab": (shstr, 3, 0, 0, 0)}
    layout = Layout(64)
    headers = [b"\0" * 64]
    for name in ELF_SECTIONS:
        data, kind, flags, link, entsize = tables[name]
        offset, size = layout.put(data)
        headers.append(struct.pack("<IIQQQQIIQQ", names[name], kind, flags, 0, offset, size, link, 0, 1, entsize))
    table_at = 64 + len(pad(layout.body))
    ident = b"\x7fELF" + bytes([2, 1, 1, 0]) + b"\0" * 8
    header = ident + struct.pack("<HHIQQQIHHHHHH", 3, 62, 1, 0, 0, table_at if shoff is None else shoff, 0, 64, 56, 0,
                                 64, len(headers) if shnum is None else shnum, len(headers) - 1)
    return header + pad(layout.body) + b"".join(headers)


def elf32_big_header_only() -> bytes:
    ident = b"\x7fELF" + bytes([1, 2, 1, 0]) + b"\0" * 8
    return ident + struct.pack(">HHIIIIIHHHHHH", 2, 20, 1, 0, 0, 0, 0, 52, 32, 0, 40, 0, 0)


def lc_dylib(name: str) -> bytes:
    text = pad(name.encode() + b"\0")
    return struct.pack("<IIIIII", 0xC, 24 + len(text), 24, 0, 0x10000, 0x10000) + text


def macho_section(name: bytes, offset: int, size: int, flags: int) -> bytes:
    return struct.pack("<16s16sQQIIIIIIII", name, b"__TEXT", 0, size, offset, 0, 0, 0, flags, 0, 0, 0)


def nlist(strx: int, kind: int, sect: int, desc: int) -> bytes:
    return struct.pack("<IBBHQ", strx, kind, sect, desc, 0)


def macho_symbols() -> tuple[bytes, bytes, int]:
    names, n = strtab(["_fx_main", "_fx_table", "_fx_helper", "_fx_open", "_fx_kit", "_fx_lookup", "fixture.c"])
    syms = [nlist(n["_fx_main"], 0x0F, 1, 0), nlist(n["_fx_table"], 0x0F, 2, 0), nlist(n["_fx_helper"], 0x0E, 1, 0),
            nlist(n["_fx_open"], 0x01, 0, 1 << 8), nlist(n["_fx_kit"], 0x01, 0, 2 << 8),
            nlist(n["_fx_lookup"], 0x01, 0, 0xFF << 8), nlist(n["fixture.c"], 0x64, 0, 0)]
    return b"".join(syms), names, len(syms)


def macho_commands(data_at: int, cmdsize: int | None) -> tuple[list[bytes], bytes]:
    layout = Layout(data_at)
    text_at, text_size = layout.put(b"\xc0\x03\x5f\xd6" * 4)
    cstr_at, cstr_size = layout.put(RODATA)
    syms, names, count = macho_symbols()
    sym_at, _ = layout.put(syms)
    str_at, str_size = layout.put(names)
    sections = macho_section(b"__text", text_at, text_size, 0x80000400) + macho_section(b"__cstring", cstr_at,
                                                                                         cstr_size, 2)
    segment = struct.pack("<II16sQQQQiiII", 0x19, 72 + len(sections), b"__TEXT", 0, 0, 0, 0, 5, 5, 2, 0) + sections
    commands = [segment, lc_dylib("/usr/lib/libfixture.dylib"), lc_dylib("@rpath/FixtureKit.framework/FixtureKit"),
                struct.pack("<II16s", 0x1B, 24, UUID), struct.pack("<IIIIII", 0x32, 24, 1, 0x000E0000, 0x000F0200, 0),
                struct.pack("<IIIIII", 0x2, 24 if cmdsize is None else cmdsize, sym_at, count, str_at, str_size)]
    return commands, layout.body


def macho64(cpu: int = ARM64, cmdsize: int | None = None) -> bytes:
    sizes = 72 + 160 + len(lc_dylib("/usr/lib/libfixture.dylib")) + len(lc_dylib("@rpath/FixtureKit.framework/"
                                                                                  "FixtureKit")) + 24 * 3
    commands, body = macho_commands(32 + sizes, cmdsize)
    header = struct.pack("<IiiIIIII", 0xFEEDFACF, cpu, 0, 2, len(commands), sizes, 0x80, 0)
    return header + b"".join(commands) + body


def fat(slices: list[tuple[int, bytes]], size_of_last: int | None = None, magic: int = 0xCAFEBABE) -> bytes:
    offset, entries, bodies = 4096, b"", b""
    for n, (cpu, body) in enumerate(slices):
        size = size_of_last if size_of_last is not None and n == len(slices) - 1 else len(body)
        entries += struct.pack(">iiIII", cpu, 0, offset, size, 12)
        bodies += body + b"\0" * (-len(body) % 4096)
        offset += len(body) + (-len(body) % 4096)
    head = struct.pack(">II", magic, len(slices)) + entries
    return head + b"\0" * (4096 - len(head)) + bodies


class Pe:
    TEXT_VA, RDATA_VA, TEXT_RAW, RDATA_RAW = 0x1000, 0x2000, 0x400, 0x600

    def __init__(self) -> None:
        self.rdata = b""

    def put(self, data: bytes) -> int:
        self.rdata = pad(self.rdata)
        rva = self.RDATA_VA + len(self.rdata)
        self.rdata += data
        return rva

    def imports(self, name_rva: int | None) -> tuple[int, int]:
        dll = self.put(b"FIXTURECORE.dll\0")
        hint = self.put(b"\0\0FxOpen\0")
        thunks = self.put(struct.pack("<QQQ", hint if name_rva is None else name_rva, (1 << 63) | 7, 0))
        table = struct.pack("<IIIII", thunks, 0, 0, dll, thunks) + b"\0" * 20
        return self.put(table), len(table)

    def exports(self) -> tuple[int, int]:
        names = [self.put(b"FxExport\0"), self.put(b"FxTable\0")]
        funcs = self.put(struct.pack("<II", self.TEXT_VA + 4, self.RDATA_VA))
        name_list = self.put(struct.pack("<II", *names))
        ordinals = self.put(struct.pack("<HH", 0, 1))
        table = struct.pack("<IIHHIIIIIII", 0, 0, 0, 0, names[0], 1, 2, 2, funcs, name_list, ordinals)
        return self.put(table), len(table)


def pe_optional(exports: tuple[int, int], imports: tuple[int, int]) -> bytes:
    opt = bytearray(240)
    struct.pack_into("<HBB", opt, 0, 0x20B, 14, 30)
    struct.pack_into("<HHHHHH", opt, 40, 6, 0, 1, 2, 6, 0)
    struct.pack_into("<H", opt, 68, 3)
    struct.pack_into("<I", opt, 108, 16)
    struct.pack_into("<IIII", opt, 112, *exports, *imports)
    return bytes(opt)


def pe_section(name: bytes, va: int, raw: int, flags: int) -> bytes:
    return struct.pack("<8sIIIIIIHHI", name, 0x200, va, 0x200, raw, 0, 0, 0, 0, flags)


def pe64(name_rva: int | None = None) -> bytes:
    pe = Pe()
    imports = pe.imports(name_rva)
    exports = pe.exports()
    dos = b"MZ" + b"\0" * 58 + struct.pack("<I", 64)
    coff = struct.pack("<HHIIIHH", 0x8664, 2, 1_694_498_816, 0, 0, 240, 0x2022)
    head = dos + b"PE\0\0" + coff + pe_optional(exports, imports)
    head += pe_section(b".text", Pe.TEXT_VA, Pe.TEXT_RAW, 0x60000020)
    head += pe_section(b".rdata", Pe.RDATA_VA, Pe.RDATA_RAW, 0x40000040)
    text = b"\xc3" * 0x200
    return head + b"\0" * (Pe.TEXT_RAW - len(head)) + text + pe.rdata + b"\0" * (0x200 - len(pe.rdata))


def java_class() -> bytes:
    return b"\xca\xfe\xba\xbe" + struct.pack(">HH", 0, 52) + b"\0" * 32


def records(root: Path, files: dict[str, bytes]) -> list[dict]:
    write_files(root, files)
    return [{"path": rel, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(), "language": "other",
             "role": "unknown"} for rel, data in sorted(files.items())]


class BinaryCommandTest(RecreateTestCase):
    def acquired(self, files: dict[str, bytes], *options: str) -> Path:
        app = write_files(self.tmp / "app", {"README.md": "fixture\n", **files})
        return Path(self.ok("acquire", str(app), *options)["task_dir"])

    def binary(self, c: Path) -> dict:
        r = self.run_recreate("binary", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "binary"), [])
        self.assertEqual(json.loads(authority.check(state.load(str(c)), c / "binary.json")), doc)
        return doc

    def only(self, files: dict[str, bytes]) -> dict:
        doc = self.binary(self.acquired(files))
        self.assertEqual(len(doc["binaries"]), 1)
        return doc["binaries"][0]

    def refused(self, c: Path, words: str) -> None:
        r = self.run_recreate("binary", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(words, r.stderr)
        self.assertFalse((c / "binary.json").exists())

    def test_an_elf_library_gives_its_sections_symbols_libraries_imports_and_exports(self):
        found = self.only({"lib/libfx.so": elf64()})
        self.assertEqual((found["path"], found["format"], found["problems"]), ("lib/libfx.so", "elf", []))
        part = found["slices"][0]
        self.assertEqual((part["arch"], part["bits"], part["endian"], part["kind"]),
                         ("x86_64", 64, "little", "shared-object"))
        self.assertEqual([s["name"] for s in part["sections"]][1:3], [".text", ".rodata"])
        self.assertEqual(part["symbols"]["functions"], ["fx_export", "fx_local_helper"])
        self.assertEqual(part["libraries"], ["libfixture.so.1"])
        self.assertEqual(part["imports"], [{"library": None, "name": "fx_open"}])
        self.assertEqual(part["exports"], [{"name": "fx_export", "kind": "function"},
                                           {"name": "fx_data", "kind": "data"}])
        self.assertIn({"kind": "build-id", "value": BUILD_ID.hex()}, part["notes"])

    def test_a_thin_mach_o_binds_each_import_to_its_library(self):
        part = self.only({"bin/fx": macho64()})["slices"][0]
        self.assertEqual((part["arch"], part["kind"]), ("arm64", "executable"))
        self.assertEqual(part["libraries"], ["/usr/lib/libfixture.dylib", "@rpath/FixtureKit.framework/FixtureKit"])
        self.assertEqual(part["imports"], [{"library": "/usr/lib/libfixture.dylib", "name": "_fx_open"},
                                           {"library": "@rpath/FixtureKit.framework/FixtureKit", "name": "_fx_kit"},
                                           {"library": None, "name": "_fx_lookup"}])
        self.assertEqual(part["exports"], [{"name": "_fx_main", "kind": "function"},
                                           {"name": "_fx_table", "kind": "data"}])
        self.assertEqual(part["symbols"]["functions"], ["_fx_helper", "_fx_main"])

    def test_a_thin_mach_o_gives_its_uuid_and_build_versions(self):
        part = self.only({"bin/fx": macho64()})["slices"][0]
        for note in ({"kind": "uuid", "value": "00112233-4455-6677-8899-aabbccddeeff"},
                     {"kind": "platform", "value": "macos"}, {"kind": "min-os", "value": "14.0.0"},
                     {"kind": "sdk", "value": "15.2.0"}):
            self.assertIn(note, part["notes"])
        self.assertEqual([s["name"] for s in part["segments"]], ["__TEXT"])

    def test_a_fat_mach_o_gives_1_slice_for_each_architecture(self):
        found = self.only({"bin/fx": fat([(X86_64, macho64(X86_64)), (ARM64, macho64())])})
        self.assertEqual(found["format"], "mach-o-fat")
        self.assertEqual([s["arch"] for s in found["slices"]], ["x86_64", "arm64"])
        self.assertEqual([s["problems"] for s in found["slices"]], [[], []])

    def test_a_pe_dll_gives_its_imports_by_library_and_its_exports(self):
        found = self.only({"bin/fx.dll": pe64()})
        part = found["slices"][0]
        self.assertEqual((found["format"], part["arch"], part["kind"]), ("pe", "x86_64", "shared-library"))
        self.assertEqual(part["libraries"], ["FIXTURECORE.dll"])
        self.assertEqual(part["imports"], [{"library": "FIXTURECORE.dll", "name": "FxOpen"},
                                           {"library": "FIXTURECORE.dll", "name": "#7"}])
        self.assertEqual(part["exports"], [{"name": "FxExport", "kind": "function"},
                                           {"name": "FxTable", "kind": "data"}])

    def test_a_pe_gives_its_linker_and_subsystem_notes(self):
        part = self.only({"bin/fx.dll": pe64()})["slices"][0]
        for note in ({"kind": "linker-version", "value": "14.30"}, {"kind": "subsystem", "value": "console"},
                     {"kind": "coff-timestamp", "value": "1694498816"}):
            self.assertIn(note, part["notes"])
        self.assertIsNone(part["symbols"])

    def test_the_surface_lists_exports_libraries_flags_and_usage_lines(self):
        doc = self.binary(self.acquired({"lib/libfx.so": elf64(), "bin/fx.dll": pe64()}))
        surface = doc["surface"]
        self.assertEqual(surface["libraries"], ["FIXTURECORE.dll", "libfixture.so.1"])
        self.assertEqual(surface["exports"], ["FxExport", "FxTable", "fx_data", "fx_export"])
        self.assertEqual(surface["flags"], ["--dry-run", "--verbose"])
        self.assertEqual(surface["usage_lines"], ["usage: fixture-tool [--verbose] sync <path>"])

    def test_the_summary_counts_and_the_unknowns_name_what_the_reader_cannot_give(self):
        doc = self.binary(self.acquired({"lib/libfx.so": elf64()}))
        self.assertEqual(doc["summary"]["binaries"], 1)
        self.assertEqual(doc["summary"]["with_problems"], 0)
        self.assertIn(native_binary.NO_DECOMPILER, doc["unknowns"])

    def test_a_java_class_file_and_a_text_file_are_not_binaries(self):
        doc = self.binary(self.acquired({"lib/Fx.class": java_class()}))
        self.assertEqual(doc["binaries"], [])

    def test_an_elf_without_section_headers_gives_null_parts_and_a_problem(self):
        part = self.only({"bin/fx": elf32_big_header_only()})["slices"][0]
        self.assertEqual((part["arch"], part["bits"], part["endian"], part["kind"]), ("ppc", 32, "big", "executable"))
        self.assertEqual(part["sections"], [])
        self.assertIsNone(part["symbols"])
        self.assertIsNone(part["imports"])
        self.assertTrue(any(p.startswith("symbols:") for p in part["problems"]))

    def test_a_section_table_past_the_end_of_the_file_is_a_problem_not_a_guess(self):
        found = self.only({"lib/libfx.so": elf64(shoff=1 << 20)})
        part = found["slices"][0]
        self.assertIsNone(part["sections"])
        self.assertIsNone(part["exports"])
        self.assertTrue(any("past the end" in p for p in part["problems"]))

    def test_a_truncated_header_gives_no_slice(self):
        found = self.only({"bin/fx": elf64()[:30]})
        self.assertEqual(found["slices"], [])
        self.assertEqual(len(found["problems"]), 1)

    def test_a_damaged_binary_is_counted_in_the_summary(self):
        doc = self.binary(self.acquired({"bin/fx": elf64()[:30]}))
        self.assertEqual(doc["summary"]["with_problems"], 1)

    def test_a_fat_slice_past_the_end_is_a_problem_and_the_other_slice_stays(self):
        found = self.only({"bin/fx": fat([(X86_64, macho64(X86_64)), (ARM64, macho64())], size_of_last=1 << 20)})
        self.assertEqual(found["slices"][0]["problems"], [])
        self.assertEqual(found["slices"][1]["arch"], "arm64")
        self.assertIsNone(found["slices"][1]["sections"])
        self.assertTrue(any("past the end" in p for p in found["slices"][1]["problems"]))

    def test_a_load_command_with_a_bad_size_is_a_problem(self):
        part = self.only({"bin/fx": macho64(cmdsize=4)})["slices"][0]
        self.assertIsNone(part["libraries"])
        self.assertTrue(any(p.startswith("load commands:") for p in part["problems"]))

    def test_a_pe_import_name_outside_every_section_is_a_problem(self):
        part = self.only({"bin/fx.dll": pe64(name_rva=0x9000)})["slices"][0]
        self.assertIsNone(part["imports"])
        self.assertEqual(part["exports"][0]["name"], "FxExport")
        self.assertTrue(any(p.startswith("imports:") for p in part["problems"]))

    def test_too_many_sections_is_a_problem(self):
        part = self.only({"lib/libfx.so": elf64(shnum=native_binary.MAX_TABLE + 1)})["slices"][0]
        self.assertIsNone(part["sections"])
        self.assertTrue(any("limit" in p for p in part["problems"]))

    def test_a_fat_file_with_too_many_slices_is_a_problem(self):
        data = struct.pack(">II", 0xCAFEBABF, native_binary.MAX_FAT_SLICES + 1) + b"\0" * 64
        found = self.only({"bin/fx": data})
        self.assertEqual(found["slices"], [])
        self.assertTrue(any("limit" in p for p in found["problems"]))

    def test_a_name_over_the_limit_is_cut_and_named_in_the_problems(self):
        part = self.only({"lib/libfx.so": elf64(local="f" * 600)})["slices"][0]
        self.assertIn("f" * native_binary.MAX_NAME, part["symbols"]["functions"])
        self.assertTrue(any("cut" in p for p in part["problems"]))

    def test_a_file_with_no_digest_is_not_opened_and_is_an_unknown(self):
        doc = self.binary(self.acquired({"bin/fx": elf64()}, "--max-read-bytes", "100"))
        self.assertEqual(doc["binaries"], [])
        self.assertTrue(any("no SHA-256" in u for u in doc["unknowns"]))

    def test_a_binary_changed_after_acquire_is_refused_and_no_record_is_written(self):
        c = self.acquired({"bin/fx": elf64()})
        target = c / "quarantine" / "src" / "bin" / "fx"
        target.chmod(0o600)
        target.write_bytes(elf64(local="fx_other_helper"))
        self.refused(c, "differs from its inventory record")

    def test_an_inventory_changed_after_its_authority_entry_is_refused(self):
        c = self.acquired({"bin/fx": elf64()})
        with open(c / "inventory.json", "a", encoding="utf-8") as f:
            f.write(" ")
        self.refused(c, "inventory.json")

    def test_a_binary_record_changed_after_its_authority_entry_is_refused(self):
        c = self.acquired({"bin/fx": elf64()})
        self.binary(c)
        doc = json.loads((c / "binary.json").read_text(encoding="utf-8"))
        doc["surface"]["exports"].append("fx_planted")
        (c / "binary.json").write_text(json.dumps(doc), encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.trusted(state.load(str(c)), c / "binary.json")

    def test_a_missing_task_is_a_caller_mistake(self):
        r = self.run_recreate("binary", "--task", str(self.tmp / "none"))
        self.assertEqual(r.returncode, 2, r.stderr)

    def test_the_summary_output_names_the_record(self):
        c = self.acquired({"bin/fx": elf64()})
        r = self.run_recreate("binary", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["artifact"], str(c / "binary.json"))
        self.assertIn("recreate binary: 1 binaries", r.stderr)


class BinaryLimitTest(RecreateTestCase):
    def analyzed(self, files: dict[str, bytes]) -> dict:
        root = self.tmp / "src"
        return native_binary.analyze(root, records(root, files))

    def test_a_binary_over_the_byte_limit_is_an_unknown(self):
        with mock.patch.object(native_binary, "MAX_BINARY_BYTES", 100):
            doc = self.analyzed({"bin/fx": elf64()})
        self.assertEqual(doc["binaries"], [])
        self.assertEqual(doc["summary"]["unread"], 1)
        self.assertTrue(any(u.startswith("bin/fx:") for u in doc["unknowns"]))

    def test_binaries_over_the_count_limit_are_an_unknown(self):
        with mock.patch.object(native_binary, "MAX_BINARIES", 1):
            doc = self.analyzed({"a/fx": elf64(), "b/fx": elf64()})
        self.assertEqual([b["path"] for b in doc["binaries"]], ["a/fx"])
        self.assertEqual(doc["summary"]["unread"], 1)

    def test_strings_stop_at_their_limit(self):
        with mock.patch.object(native_binary, "MAX_STRINGS", 3):
            doc = self.analyzed({"bin/fx": elf64()})
        strings = doc["binaries"][0]["strings"]
        self.assertEqual((len(strings["items"]), strings["truncated"]), (3, True))

    def test_a_long_string_is_cut_and_counted(self):
        data = elf64() + b"x" * (native_binary.MAX_STRING + 50)
        strings = self.analyzed({"bin/fx": data})["binaries"][0]["strings"]
        self.assertIn("x" * native_binary.MAX_STRING, strings["items"])
        self.assertEqual(strings["cut"], 1)

    def test_symbol_entries_over_the_limit_are_a_problem(self):
        with mock.patch.object(native_binary, "MAX_SYMBOL_ENTRIES", 1):
            part = self.analyzed({"bin/fx": elf64()})["binaries"][0]["slices"][0]
        self.assertIsNone(part["symbols"])
        self.assertTrue(any("limit" in p for p in part["problems"]))


if __name__ == "__main__":
    unittest.main()
