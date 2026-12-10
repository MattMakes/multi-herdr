from __future__ import annotations

import argparse
import contextlib
import io
import json
import os
import struct
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, bind, write_files

SECTION_RVA = 0x2000
SECTION_FILE = 0x200
FILE_ALIGN = 0x200
LFANEW = 0x80
CLI_BYTES = 72
WIDTHS = {
    0x00: (2, 2, 2, 2, 2), 0x01: (2, 2, 2), 0x02: (4, 2, 2, 2, 2, 2), 0x04: (2, 2, 2), 0x06: (4, 2, 2, 2, 2, 2),
    0x0A: (2, 2, 2), 0x15: (2, 2), 0x17: (2, 2, 2), 0x1A: (2,), 0x1B: (2,), 0x1C: (2, 2, 2, 2),
    0x20: (4, 2, 2, 2, 2, 4, 2, 2, 2), 0x23: (2, 2, 2, 2, 4, 2, 2, 2, 2), 0x28: (4, 4, 2, 2), 0x29: (2, 2),
    0x2B: (2, 2),
}


def tok(table: int, rid: int) -> bytes:
    return struct.pack("<I", (table << 24) | rid)


def tiny(code: bytes) -> bytes:
    return bytes([(len(code) << 2) | 2]) + code


def fat(code: bytes) -> bytes:
    return struct.pack("<HHII", 0x3013, 8, len(code), 0) + code


class Strings:
    def __init__(self) -> None:
        self.heap = bytearray(b"\0")
        self.seen: dict[str, int] = {}

    def __call__(self, text: str) -> int:
        if text == "":
            return 0
        if text not in self.seen:
            self.seen[text] = len(self.heap)
            self.heap += text.encode("utf-8") + b"\0"
        return self.seen[text]


def pad4(data: bytes) -> bytes:
    return data + b"\0" * (-len(data) % 4)


def table_stream(tables: dict[int, list[tuple]]) -> bytes:
    valid = sum(1 << n for n in tables)
    out = struct.pack("<IBBBBQQ", 0, 2, 0, 0, 1, valid, 0)
    out += b"".join(struct.pack("<I", len(tables[n])) for n in sorted(tables))
    for n in sorted(tables):
        for row in tables[n]:
            out += b"".join(struct.pack("<H" if w == 2 else "<I", v) for w, v in zip(WIDTHS.get(n, (2,)), row))
    return pad4(out)


def metadata_root(streams: list[tuple[str, bytes]], version: str = "v4.0.30319") -> bytes:
    ver = pad4(version.encode("ascii") + b"\0")
    head = b"BSJB" + struct.pack("<HHII", 1, 1, 0, len(ver)) + ver + struct.pack("<HH", 0, len(streams))
    headers_len = sum(8 + len(pad4(name.encode("ascii") + b"\0")) for name, _ in streams)
    offset, headers, bodies = len(head) + headers_len, b"", b""
    for name, body in streams:
        headers += struct.pack("<II", offset, len(body)) + pad4(name.encode("ascii") + b"\0")
        bodies += body
        offset += len(body)
    return head + headers + bodies


def pe(section: bytes, cli_rva: int | None, plus: bool = False, sections: int = 1) -> bytes:
    opt_size = 240 if plus else 224
    dirs = 112 if plus else 96
    dos = bytearray(LFANEW)
    dos[0:2] = b"MZ"
    dos[0x3C:0x40] = struct.pack("<I", LFANEW)
    opt = bytearray(opt_size)
    opt[0:2] = struct.pack("<H", 0x20B if plus else 0x10B)
    opt[dirs - 4:dirs] = struct.pack("<I", 16)
    if cli_rva is not None:
        opt[dirs + 14 * 8:dirs + 15 * 8] = struct.pack("<II", cli_rva, CLI_BYTES)
    raw = section + b"\0" * (-len(section) % FILE_ALIGN)
    head = bytes(dos) + b"PE\0\0" + struct.pack("<HHIIIHH", 0x14C, sections, 0, 0, 0, opt_size, 0x2102) + bytes(opt)
    head += b".text\0\0\0" + struct.pack("<IIIIIIHHI", len(section), SECTION_RVA, len(raw), SECTION_FILE, 0, 0, 0, 0,
                                         0x60000020)
    return head + b"\0" * (SECTION_FILE - len(head)) + raw


class Shop:
    def __init__(self) -> None:
        self.s = Strings()
        self.bodies = {1: tiny(b"\x02\x28" + tok(0x0A, 3) + b"\x2a"), 2: fat(self.total_code()), 4: tiny(b"\x24\x2a")}
        self.version = "v4.0.30319"
        self.stream_names = ("#~", "#Strings", "#US", "#GUID", "#Blob")
        self.extra_tables: dict[int, list[tuple]] = {}
        self.method_rva: dict[int, int] = {}

    @staticmethod
    def total_code() -> bytes:
        return (b"\x72" + tok(0x70, 1) + b"\x28" + tok(0x0A, 1) + b"\x73" + tok(0x06, 1) + b"\x26"
                + b"\x6f" + tok(0x2B, 1) + b"\x28" + tok(0x0A, 1) + b"\x28" + tok(0x0A, 0xFF)
                + b"\x45" + struct.pack("<III", 2, 0, 0) + b"\xfe\x06" + tok(0x06, 4) + b"\x26\x2a")

    def tables(self) -> dict[int, list[tuple]]:
        s = self.s
        rva = self.method_rva
        tables = {
            0x00: [(0, s("Shop.dll"), 1, 0, 0)],
            0x01: [((1 << 2) | 2, s("Object"), s("System")), ((1 << 2) | 2, s("Console"), s("System")),
                   ((2 << 2) | 3, s("Entry"), 0)],
            0x02: [(0, s("<Module>"), 0, 0, 1, 1),
                   (0x1, s("Cart"), s("Shop"), (1 << 2) | 1, 1, 1),
                   (0x102, s("Line"), 0, (1 << 2) | 1, 3, 4)],
            0x04: [(0x1, s("items"), 1), (0x16, s("Count"), 1), (0x1, s("qty"), 1)],
            0x06: [(rva.get(1, 0), 0, 0x1886, s(".ctor"), 1, 1), (rva.get(2, 0), 0, 0x86, s("Total"), 1, 1),
                   (0, 0, 0x2016, s("Beep"), 1, 1), (rva.get(4, 0), 0, 0x86, s("Add"), 1, 1)],
            0x0A: [((2 << 3) | 1, s("WriteLine"), 1), ((1 << 3) | 4, s("Get"), 1), ((1 << 3) | 1, s(".ctor"), 1)],
            0x15: [(2, 1)],
            0x17: [(0, s("Total"), 1)],
            0x1A: [(s("libc"),)],
            0x1B: [(1,)],
            0x1C: [(0x100, (3 << 1) | 1, s("beep"), 1)],
            0x20: [(0x8004, 1, 2, 3, 4, 0, 0, s("Shop"), 0)],
            0x23: [(8, 0, 0, 0, 0, 0, s("System.Runtime"), 0, 0)],
            0x28: [(0, 1, s("Shop.Views.cart.html"), 0), (0, 1, s("Other.res"), (1 << 2) | 1)],
            0x29: [(3, 2)],
            0x2B: [((2 << 1) | 1, 1)],
        }
        tables.update(self.extra_tables)
        return tables

    def section(self) -> tuple[bytes, int]:
        body = bytearray(CLI_BYTES)
        for n, code in sorted(self.bodies.items()):
            body += b"\0" * (-len(body) % 4)
            self.method_rva[n] = SECTION_RVA + len(body)
            body += code
        body += b"\0" * (-len(body) % 4)
        meta_rva = SECTION_RVA + len(body)
        meta = self.metadata()
        body[0:CLI_BYTES] = struct.pack("<IHHIII", CLI_BYTES, 2, 5, meta_rva, len(meta), 1) + bytes(CLI_BYTES - 20)
        return bytes(body + meta), SECTION_RVA

    def metadata(self) -> bytes:
        stream = table_stream(self.tables())
        bodies = {"#~": stream, "#-": stream, "#Strings": pad4(bytes(self.s.heap)), "#US": pad4(b"\0"),
                  "#GUID": bytes(range(16)), "#Blob": pad4(b"\0\x01\x00")}
        return metadata_root([(name, bodies[name]) for name in self.stream_names], self.version)

    def build(self, plus: bool = False) -> bytes:
        section, cli = self.section()
        return pe(section, cli, plus=plus)


def shop_bytes(**changes) -> bytes:
    fixture = Shop()
    for key, value in changes.items():
        setattr(fixture, key, value)
    return fixture.build()


def shop_with(edit) -> bytes:
    fixture = Shop()
    real = fixture.tables

    def edited() -> dict[int, list[tuple]]:
        rows = real()
        edit(fixture.s, rows)
        return rows
    fixture.tables = edited
    return fixture.build()


def reader():
    from intakelib.recreate import dotnet_assembly

    return dotnet_assembly


class AssemblyReaderTest(RecreateTestCase):
    def read(self, data: bytes) -> dict:
        return reader().read(data)

    def metadata(self, data: bytes) -> dict:
        entry = self.read(data)
        self.assertEqual(entry["status"], "managed", entry["reason"])
        return entry["metadata"]

    def type_named(self, meta: dict, name: str) -> dict:
        return next(t for t in meta["types"] if t["name"] == name)

    def test_identity_references_and_native_modules(self):
        meta = self.metadata(shop_bytes())
        self.assertEqual(meta["runtime"], "v4.0.30319")
        self.assertEqual(meta["assembly"], {"name": "Shop", "version": "1.2.3.4", "culture": None})
        self.assertEqual(meta["module"], "Shop.dll")
        self.assertEqual(meta["references"], [{"name": "System.Runtime", "version": "8.0.0.0", "culture": None}])
        self.assertEqual(meta["module_refs"], ["libc"])

    def test_types_members_nesting_and_base_types(self):
        meta = self.metadata(shop_bytes())
        self.assertEqual([t["name"] for t in meta["types"]], ["<Module>", "Shop.Cart", "Shop.Cart/Line"])
        cart = self.type_named(meta, "Shop.Cart")
        self.assertEqual(cart["extends"], "System.Object")
        self.assertEqual(cart["flags"], ["public"])
        self.assertEqual(cart["fields"], [{"name": "items", "flags": []}, {"name": "Count", "flags": ["static"]}])
        self.assertEqual([m["name"] for m in cart["methods"]], [".ctor", "Total", "Beep"])
        self.assertEqual(cart["properties"], ["Total"])
        line = self.type_named(meta, "Shop.Cart/Line")
        self.assertEqual(line["flags"], ["nested", "public", "sealed"])
        self.assertEqual([m["name"] for m in line["methods"]], ["Add"])
        self.assertEqual(self.type_named(meta, "<Module>")["methods"], [])

    def test_pinvoke_declarations_are_the_native_boundary(self):
        meta = self.metadata(shop_bytes())
        self.assertEqual(meta["pinvoke"], [{"member": "Shop.Cart::Beep", "module": "libc", "entry": "beep"}])
        beep = next(m for m in self.type_named(meta, "Shop.Cart")["methods"] if m["name"] == "Beep")
        self.assertEqual(beep["flags"], ["static", "pinvoke"])
        self.assertIsNone(beep["cil"])

    def test_embedded_and_linked_resources(self):
        meta = self.metadata(shop_bytes())
        self.assertEqual(meta["resources"], [{"name": "Shop.Views.cart.html", "location": "embedded"},
                                             {"name": "Other.res", "location": "assembly"}])

    def test_cil_bodies_list_size_and_resolved_calls(self):
        methods = self.type_named(self.metadata(shop_bytes()), "Shop.Cart")["methods"]
        ctor, total = methods[0]["cil"], methods[1]["cil"]
        self.assertEqual(ctor, {"bytes": 7, "calls": [{"owner": "System.Object", "name": ".ctor"}],
                                "more_calls": 0, "unresolved": 0, "unknown": None})
        self.assertEqual(total["bytes"], len(Shop.total_code()))
        self.assertEqual(total["calls"], [{"owner": None, "name": "Get"},
                                          {"owner": "Shop.Cart", "name": ".ctor"},
                                          {"owner": "Shop.Cart/Line", "name": "Add"},
                                          {"owner": "System.Console", "name": "WriteLine"}])
        self.assertEqual(total["unresolved"], 1)
        self.assertIsNone(total["unknown"])

    def test_an_opcode_that_does_not_decode_is_an_unknown_not_a_guess(self):
        add = self.type_named(self.metadata(shop_bytes()), "Shop.Cart/Line")["methods"][0]["cil"]
        self.assertEqual(add["bytes"], 2)
        self.assertIsNone(add["calls"])
        self.assertIn("opcode", add["unknown"])

    def test_a_body_outside_the_section_is_an_unknown(self):
        def far(s, rows):
            rows[0x06][1] = (SECTION_RVA + 0x100000, 0, 0x86, s("Total"), 1, 1)
        total = self.type_named(self.metadata(shop_with(far)), "Shop.Cart")["methods"][1]["cil"]
        self.assertIsNone(total["bytes"])
        self.assertIsNone(total["calls"])
        self.assertIn("outside", total["unknown"])

    def test_pe32_plus_reads_the_same_metadata(self):
        self.assertEqual(self.metadata(Shop().build(plus=True)), self.metadata(Shop().build()))

    def test_managed_entries_name_what_stays_unknown(self):
        unknowns = self.metadata(shop_bytes())["unknowns"]
        self.assertTrue(any("signature" in u for u in unknowns))
        self.assertTrue(any("attribute" in u for u in unknowns))
        self.assertTrue(any("resource" in u for u in unknowns))

    def test_not_a_pe_file(self):
        entry = self.read(b"plain text, not a program\n")
        self.assertEqual((entry["status"], entry["metadata"]), ("not_pe", None))

    def test_a_pe_file_with_no_cli_header_is_not_managed(self):
        entry = self.read(pe(b"\0" * 64, None))
        self.assertEqual((entry["status"], entry["metadata"]), ("not_managed", None))

    def assert_damaged(self, data: bytes, words: str) -> None:
        entry = self.read(data)
        self.assertEqual(entry["status"], "damaged", entry)
        self.assertIsNone(entry["metadata"])
        self.assertIn(words, entry["reason"])

    def test_a_truncated_file_is_damaged(self):
        data = shop_bytes()
        for cut in (2, 0x40, LFANEW + 10, 0x190, SECTION_FILE + 40, len(data) - 300):
            with self.subTest(cut=cut):
                entry = self.read(data[:cut])
                self.assertIn(entry["status"], ("damaged", "not_pe"))
                self.assertIsNone(entry["metadata"])

    def test_a_bad_metadata_signature_is_damaged(self):
        self.assert_damaged(shop_bytes().replace(b"BSJB", b"XSJB"), "signature")

    def test_a_cli_header_outside_every_section_is_damaged(self):
        section, _ = Shop().section()
        self.assert_damaged(pe(section, 0x90000), "section")

    def test_an_e_lfanew_past_the_end_is_damaged(self):
        data = bytearray(shop_bytes())
        data[0x3C:0x40] = struct.pack("<I", len(data) + 8)
        self.assert_damaged(bytes(data), "past the end")

    def test_a_method_list_out_of_range_is_damaged(self):
        def broken(s, rows):
            rows[0x02][2] = (0x102, s("Line"), 0, (1 << 2) | 1, 3, 9)
        self.assert_damaged(shop_with(broken), "list")

    def test_rows_that_overrun_the_table_stream_are_damaged(self):
        data = bytearray(shop_bytes())
        offset = struct.unpack_from("<I", data, data.index(b"#~\0\0") - 8)[0]
        rows_at = data.index(b"BSJB") + offset + 24 + 3 * 4
        data[rows_at:rows_at + 4] = struct.pack("<I", 60000)
        self.assert_damaged(bytes(data), "stream")

    def test_a_string_index_past_the_heap_is_damaged(self):
        def far(s, rows):
            rows[0x1A] = [(0xFFF0,)]
        self.assert_damaged(shop_with(far), "string")

    def test_a_type_ref_cycle_is_damaged(self):
        def cycle(s, rows):
            rows[0x01][2] = ((3 << 2) | 3, s("Entry"), 0)
            rows[0x02][1] = (0x1, s("Cart"), s("Shop"), (3 << 2) | 1, 1, 1)
        self.assert_damaged(shop_with(cycle), "nest")

    def test_the_uncompressed_table_stream_is_unsupported(self):
        entry = self.read(shop_bytes(stream_names=("#-", "#Strings", "#US", "#GUID", "#Blob")))
        self.assertEqual((entry["status"], entry["metadata"]), ("unsupported", None))
        self.assertIn("#-", entry["reason"])

    def test_a_table_number_above_the_known_tables_is_unsupported(self):
        entry = self.read(shop_bytes(extra_tables={0x2D: [(0,)]}))
        self.assertEqual(entry["status"], "unsupported")
        self.assertIn("0x2d", entry["reason"])

    def test_pointer_tables_are_unsupported(self):
        entry = self.read(shop_bytes(extra_tables={0x05: [(1,)]}))
        self.assertEqual(entry["status"], "unsupported")
        self.assertIn("pointer", entry["reason"])

    def test_a_name_over_the_limit_is_damaged(self):
        with mock.patch.object(reader(), "MAX_NAME", 4):
            self.assert_damaged(shop_bytes(), "string")

    def test_a_table_over_the_row_limit_is_over_the_limit(self):
        with mock.patch.object(reader(), "MAX_ROWS", 2):
            entry = self.read(shop_bytes())
        self.assertEqual((entry["status"], entry["metadata"]), ("over_limit", None))

    def test_a_file_over_the_byte_limit_is_over_the_limit(self):
        with mock.patch.object(reader(), "MAX_ASSEMBLY_BYTES", 100):
            entry = self.read(shop_bytes())
        self.assertEqual((entry["status"], entry["metadata"]), ("over_limit", None))

    def test_calls_over_the_limit_are_counted_not_listed(self):
        with mock.patch.object(reader(), "MAX_CALLS", 2):
            total = self.type_named(self.metadata(shop_bytes()), "Shop.Cart")["methods"][1]["cil"]
        self.assertEqual(len(total["calls"]), 2)
        self.assertEqual(total["more_calls"], 2)

    def test_too_many_streams_is_damaged(self):
        with mock.patch.object(reader(), "MAX_STREAMS", 3):
            self.assert_damaged(shop_bytes(), "streams")


def raw_tables(heaps: int, counts: dict[int, int], rows: bytes) -> bytes:
    valid = sum(1 << n for n in counts)
    head = struct.pack("<IBBBBQQ", 0, 2, 0, heaps, 1, valid, 0)
    return head + b"".join(struct.pack("<I", counts[n]) for n in sorted(counts)) + rows


class IndexWidthTest(RecreateTestCase):
    def test_heap_flags_make_heap_indexes_four_bytes(self):
        row = struct.pack("<HIIII", 0, 0x10002, 0x20003, 0x30004, 0x40005)
        tables = reader().Tables(raw_tables(0x07, {0x00: 1}, row))
        self.assertEqual([tables.cell(0x00, 1, c) for c in range(5)], [0, 0x10002, 0x20003, 0x30004, 0x40005])

    def test_a_table_over_65535_rows_makes_its_indexes_four_bytes(self):
        modules = b"\0\0" * 70000
        implmap = struct.pack("<HHHI", 0, 3, 0, 69999)
        tables = reader().Tables(raw_tables(0, {0x1A: 70000, 0x1C: 1}, modules + implmap))
        self.assertEqual(tables.cell(0x1C, 1, 3), 69999)

    def test_a_coded_index_widens_when_a_target_table_is_large(self):
        modules = b"\0\0" * 70000
        member_ref = struct.pack("<IHH", (69999 << 3) | 2, 7, 0)
        tables = reader().Tables(raw_tables(0, {0x0A: 1, 0x1A: 70000}, member_ref + modules))
        self.assertEqual([tables.cell(0x0A, 1, c) for c in range(2)], [(69999 << 3) | 2, 7])


class DotnetCommandTest(RecreateTestCase):
    def acquired(self, files: dict) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        return Path(self.ok("acquire", str(app))["task_dir"])

    def app(self) -> dict:
        return {"bin/Shop.dll": shop_bytes(), "bin/notes.txt": "plain\n", "bin/fake.dll": "not a program\n",
                "bin/native.exe": pe(b"\0" * 64, None), "src/main.py": "X = 1\n"}

    def test_the_command_writes_a_recorded_record_on_c(self):
        c = self.acquired(self.app())
        doc = self.ok("dotnet", "--task", str(c), "--json")
        self.assertEqual(self.schema_errors(doc, "dotnet"), [])
        self.assertEqual(json.loads((c / "dotnet.json").read_text(encoding="utf-8")), doc)
        self.assertEqual([(a["path"], a["status"]) for a in doc["assemblies"]],
                         [("bin/Shop.dll", "managed"), ("bin/fake.dll", "not_pe"), ("bin/native.exe", "not_managed")])
        self.assertEqual(doc["summary"]["managed"], 1)
        self.assertEqual(doc["summary"]["pinvoke"], 1)
        self.assertEqual(doc["summary"]["types"], 3)
        self.assertEqual(doc["summary"]["methods"], 4)
        from intakelib.recreate import authority, state

        self.assertEqual(json.loads(authority.check(state.load(str(c)), c / "dotnet.json")), doc)

    def test_the_default_output_is_a_summary(self):
        c = self.acquired(self.app())
        r = self.run_recreate("dotnet", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        brief = json.loads(r.stdout)
        self.assertEqual(brief["artifact"], str(c / "dotnet.json"))
        self.assertNotIn("assemblies", brief)
        self.assertIn("recreate dotnet: 3 candidates, 1 managed", r.stderr)

    def test_a_task_with_no_candidate_writes_an_empty_record(self):
        c = self.acquired({"src/main.py": "X = 1\n"})
        doc = self.ok("dotnet", "--task", str(c), "--json")
        self.assertEqual(doc["assemblies"], [])
        self.assertEqual(self.schema_errors(doc, "dotnet"), [])

    def refused(self, c: Path, words: str) -> None:
        r = self.run_recreate("dotnet", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(words, r.stderr)
        self.assertFalse((c / "dotnet.json").exists())

    def test_a_folder_that_is_not_a_task_is_refused(self):
        r = self.run_recreate("dotnet", "--task", str(self.tmp))
        self.assertEqual(r.returncode, 2)

    def test_an_inventory_changed_after_its_record_is_refused(self):
        c = self.acquired(self.app())
        inventory = c / "inventory.json"
        inventory.write_text(inventory.read_text(encoding="utf-8").replace("bin/Shop.dll", "bin/Shoq.dll"),
                             encoding="utf-8")
        self.refused(c, "inventory.json")

    def test_a_record_changed_after_its_authority_entry_is_refused_by_the_reader(self):
        c = self.acquired(self.app())
        self.ok("dotnet", "--task", str(c))
        path = c / "dotnet.json"
        path.write_text(path.read_text(encoding="utf-8").replace('"managed"', '"damaged"', 1), encoding="utf-8")
        from intakelib.recreate import authority, state

        with self.assertRaises(authority.AuthorityRefused):
            authority.check(state.load(str(c)), path)

    def test_a_quarantine_file_changed_after_acquire_is_refused(self):
        c = self.acquired(self.app())
        target = c / "quarantine" / "src" / "bin" / "Shop.dll"
        target.chmod(0o600)
        target.write_bytes(target.read_bytes() + b"\0")
        self.refused(c, "differs from its inventory record")

    def test_a_missing_quarantine_file_is_refused(self):
        c = self.acquired(self.app())
        folder = c / "quarantine" / "src" / "bin"
        folder.chmod(0o700)
        (folder / "Shop.dll").unlink()
        self.refused(c, "cannot read")

    def test_a_linked_quarantine_folder_is_refused(self):
        c = self.acquired(self.app())
        src = c / "quarantine" / "src"
        src.parent.chmod(0o700)
        src.chmod(0o700)
        outside = self.tmp / "elsewhere"
        src.rename(outside)
        os.symlink(outside, src)
        self.refused(c, "cannot read")

    def test_a_deep_inventory_is_refused(self):
        c = self.acquired(self.app())
        inventory = json.loads((c / "inventory.json").read_text(encoding="utf-8"))
        deep: list = []
        for _ in range(80):
            deep = [deep]
        inventory["dependencies"] = deep
        bind(c, c / "inventory.json", inventory)
        self.refused(c, "nests deeper")

    def run_in_process(self, c: Path) -> int:
        from intakelib.recreate import cmd_dotnet

        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return cmd_dotnet.run(argparse.Namespace(task=str(c), json=False))

    def test_candidates_over_the_count_limit_are_skipped(self):
        from intakelib.recreate import cmd_dotnet

        c = self.acquired(self.app())
        with mock.patch.object(cmd_dotnet, "MAX_ASSEMBLIES", 1):
            self.assertEqual(self.run_in_process(c), 0)
        doc = json.loads((c / "dotnet.json").read_text(encoding="utf-8"))
        self.assertEqual([a["status"] for a in doc["assemblies"]], ["managed", "skipped", "skipped"])
        self.assertEqual(doc["summary"]["skipped"], 2)

    def test_a_file_with_no_inventory_digest_is_unread(self):
        app = write_files(self.tmp / "big", self.app())
        c = Path(self.ok("acquire", str(app), "--max-read-bytes", "1000")["task_dir"])
        doc = self.ok("dotnet", "--task", str(c), "--json")
        shop = doc["assemblies"][0]
        self.assertEqual((shop["path"], shop["status"], shop["sha256"], shop["metadata"]),
                         ("bin/Shop.dll", "unread", None, None))

    def test_a_record_that_fails_its_schema_is_not_written(self):
        from intakelib.recreate import cmd_dotnet

        c = self.acquired(self.app())
        with mock.patch.object(cmd_dotnet, "SCHEMA", "capability-list"):
            self.assertEqual(self.run_in_process(c), 1)
        self.assertFalse((c / "dotnet.json").exists())
