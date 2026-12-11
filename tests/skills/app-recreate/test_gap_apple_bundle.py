from __future__ import annotations

import json
import plistlib
import struct
import sys
import unittest
import zipfile
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from base import INTAKE_SCRIPTS, RecreateTestCase, write_files  # noqa: E402

sys.path.insert(0, str(INTAKE_SCRIPTS))

ARM64 = 0x0100000C
X86_64 = 0x01000007
LOAD = 0xC
WEAK = 0x80000018
SEGMENT_64 = 0x19
SECTION_64 = "<16s16sQQIIIIIIII"
SEGMENT = "<II16sQQQQIIII"


def pad8(raw: bytes) -> bytes:
    return raw + b"\0" * (-len(raw) % 8)


def dylib_command(name: str, kind: int = LOAD) -> bytes:
    body = pad8(name.encode() + b"\0")
    return struct.pack("<IIIIII", kind, 24 + len(body), 24, 2, 0x10000, 0x10000) + body


def objc_segment(offset: int, classes: bytes, selectors: bytes) -> bytes:
    size = struct.calcsize(SEGMENT) + 2 * struct.calcsize(SECTION_64)
    head = struct.pack(SEGMENT, SEGMENT_64, size, b"__TEXT", 0, 0, 0, 0, 5, 5, 2, 0)
    first = struct.pack(SECTION_64, b"__objc_classname", b"__TEXT", 0, len(classes), offset, 0, 0, 0, 0, 0, 0, 0)
    second = struct.pack(SECTION_64, b"__objc_methname", b"__TEXT", 0, len(selectors), offset + len(classes),
                         0, 0, 0, 0, 0, 0, 0)
    return head + first + second


def names(*items: str) -> bytes:
    return b"".join(i.encode() + b"\0" for i in items)


def macho(libraries=(), classes=(), selectors=(), cpu: int = ARM64, ncmds: int | None = None) -> bytes:
    libs = b"".join(dylib_command(name, kind) for name, kind in libraries)
    segment_size = struct.calcsize(SEGMENT) + 2 * struct.calcsize(SECTION_64)
    data_at = 32 + len(libs) + segment_size
    blob_c, blob_s = names(*classes), names(*selectors)
    cmds = libs + objc_segment(data_at, blob_c, blob_s)
    count = len(libraries) + 1 if ncmds is None else ncmds
    header = struct.pack("<IiiIIIII", 0xFEEDFACF, cpu, 0, 2, count, len(cmds), 0, 0)
    return header + cmds + blob_c + blob_s


def fat(*slices: tuple[int, bytes]) -> bytes:
    table, body, at = b"", b"", 4096
    for cpu, raw in slices:
        table += struct.pack(">IIIII", cpu, 0, at, len(raw), 12)
        chunk = raw + b"\0" * (-len(raw) % 4096)
        body += chunk
        at += len(chunk)
    head = struct.pack(">II", 0xCAFEBABE, len(slices)) + table
    return head + b"\0" * (4096 - len(head)) + body


def plist(doc: dict, binary: bool = True) -> bytes:
    return plistlib.dumps(doc, fmt=plistlib.FMT_BINARY if binary else plistlib.FMT_XML)


SHOP_INFO = {
    "CFBundleIdentifier": "invalid.example.shop", "CFBundleName": "Shop", "CFBundleDisplayName": "Corner Shop",
    "CFBundleExecutable": "Shop", "CFBundleShortVersionString": "1.4", "CFBundleVersion": "77",
    "MinimumOSVersion": "16.0", "CFBundlePackageType": "APPL", "CFBundleSupportedPlatforms": ["iPhoneOS"],
    "NSCameraUsageDescription": "Scan a coupon.",
    "CFBundleURLTypes": [{"CFBundleURLName": "invalid.example.shop.open", "CFBundleURLSchemes": ["cornershop"]}],
    "CFBundleDocumentTypes": [{"CFBundleTypeName": "Basket list", "CFBundleTypeRole": "Editor",
                               "LSItemContentTypes": ["invalid.example.basket"],
                               "CFBundleTypeExtensions": ["basket"]}],
}
TEXT_STRINGS = ('/* the "title" */\n"checkout.title" = "Pay now";\n'
                '// a line comment\n"cart.empty" = "Your basket is \\"empty\\"\\n";\n')
STORYBOARD_INFO = plist({"UIStoryboardDesignatedEntryPointIdentifier": "a"})
STORYBOARD_BYTES = len(STORYBOARD_INFO) + 32
SHOP_BINARY = macho(libraries=[("@rpath/Basket.framework/Basket", LOAD),
                               ("/usr/lib/libSystem.B.dylib", LOAD),
                               ("/System/Library/Frameworks/StoreKit.framework/StoreKit", WEAK)],
                    classes=["ShopCartController", "ShopReceipt"],
                    selectors=["addItem:", "checkoutWithCard:amount:"])


def ios_bundle(prefix: str = "Shop.app/", binary: bytes = SHOP_BINARY, info: bytes | None = None) -> dict:
    return {
        f"{prefix}Info.plist": plist(SHOP_INFO) if info is None else info,
        f"{prefix}Shop": binary,
        f"{prefix}en.lproj/Localizable.strings": TEXT_STRINGS,
        f"{prefix}fr.lproj/Localizable.strings": plist({"checkout.title": "Payer"}),
        f"{prefix}en.lproj/Plural.stringsdict": plist({"items": {"NSStringLocalizedFormatKey": "%#@n@"}}, False),
        f"{prefix}Base.lproj/Main.storyboardc/Info.plist": STORYBOARD_INFO,
        f"{prefix}Base.lproj/Main.storyboardc/Cart.nib": b"NIBArchive" + b"\0" * 22,
        f"{prefix}Assets.car": b"BOMStore" + b"\0" * 56,
        f"{prefix}Frameworks/Basket.framework/Basket": b"\xcf\xfa\xed\xfe" + b"\0" * 28,
        f"{prefix}Frameworks/Basket.framework/Info.plist": plist({"CFBundleIdentifier": "invalid.example.basket",
                                                                 "CFBundleShortVersionString": "2.0"}),
        f"{prefix}PlugIns/Glance.appex/Info.plist": plist({
            "CFBundleIdentifier": "invalid.example.shop.glance",
            "NSExtension": {"NSExtensionPointIdentifier": "com.apple.widgetkit-extension"}}),
        f"{prefix}archived-expanded-entitlements.xcent": plist({"application-identifier": "TEAM.invalid.example.shop",
                                                               "keychain-access-groups": ["TEAM.shared"]}, False),
        f"{prefix}logo.png": b"\x89PNG" + b"\0" * 12,
    }


def macos_bundle() -> dict:
    return {
        "Desk.app/Contents/Info.plist": plist({"CFBundleIdentifier": "invalid.example.desk", "CFBundleExecutable": "Desk",
                                               "LSMinimumSystemVersion": "13.0"}, False),
        "Desk.app/Contents/MacOS/Desk": fat((X86_64, macho([("@rpath/libledger.dylib", LOAD)], cpu=X86_64)),
                                            (ARM64, macho([("@rpath/libledger.dylib", LOAD)], classes=["DeskWindow"]))),
        "Desk.app/Contents/Frameworks/libledger.dylib": b"\xcf\xfa\xed\xfe" + b"\0" * 28,
        "Desk.app/Contents/Resources/Media.xcassets/Logo.imageset/logo.png": b"\x89PNG" + b"\0" * 20,
        "Desk.app/Contents/Resources/Media.xcassets/Logo.imageset/Contents.json": "{}",
        "Desk.app/Contents/Resources/Media.xcassets/Accent.colorset/Contents.json": "{}",
        "Desk.app/Contents/Resources/MainMenu.nib": b"NIBArchive" + b"\0" * 8,
    }


def ipa(path: Path, files: dict, unsafe: str | None = None, encrypted: bool = False) -> bytes:
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as zf:
        for name, body in files.items():
            info = zipfile.ZipInfo(f"Payload/{name}")
            info.compress_type = zipfile.ZIP_DEFLATED
            zf.writestr(info, body)
        if unsafe:
            zf.writestr(unsafe, b"x")
    raw = bytearray(path.read_bytes())
    if encrypted:
        raw[raw.index(b"PK\x01\x02") + 8] |= 1
    return bytes(raw)


def bundle_named(doc: dict, path: str) -> dict:
    return next(b for b in doc["bundles"] if b["path"] == path)


class AppleBundleTest(RecreateTestCase):
    def acquired(self, files: dict, *flags: str) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        return Path(self.ok("acquire", str(app), *flags)["task_dir"])

    def read(self, c: Path, *flags: str) -> dict:
        r = self.run_recreate("apple-bundle", "--task", str(c), "--json", *flags)
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "apple-bundle"), [])
        self.assertEqual(json.loads((c / "apple-bundle.json").read_text(encoding="utf-8")), doc)
        return doc

    def shop(self) -> dict:
        return bundle_named(self.read(self.acquired(ios_bundle())), "Shop.app")

    def refused(self, c: Path, code: int, words: str, *flags: str) -> None:
        r = self.run_recreate("apple-bundle", "--task", str(c), *flags)
        self.assertEqual(r.returncode, code, r.stderr)
        self.assertIn(words, r.stderr)
        self.assertFalse((c / "apple-bundle.json").exists())

    def ipa_task(self, **options) -> Path:
        self.tmp.joinpath("ipa").mkdir()
        raw = ipa(self.tmp / "ipa" / "shop.ipa", ios_bundle(), **options)
        return self.acquired({"shop.ipa": raw, "README.txt": "An archive.\n"})

    def test_info_property_list_gives_the_main_keys(self):
        info = self.shop()["info"]
        self.assertEqual(info["identifier"], "invalid.example.shop")
        self.assertEqual(info["display_name"], "Corner Shop")
        self.assertEqual((info["version"], info["build"], info["minimum_os"]), ("1.4", "77", "16.0"))
        self.assertEqual(info["platforms"], ["iPhoneOS"])
        self.assertIn("NSCameraUsageDescription", info["keys"])

    def test_url_schemes_and_document_types_come_from_the_info_property_list(self):
        b = self.shop()
        self.assertEqual(b["url_schemes"], [{"name": "invalid.example.shop.open", "schemes": ["cornershop"]}])
        self.assertEqual(b["document_types"], [{"name": "Basket list", "role": "Editor",
                                                "content_types": ["invalid.example.basket"],
                                                "extensions": ["basket"]}])

    def test_localized_strings_read_text_binary_and_xml_tables(self):
        tables = {(s["language"], s["table"]): s for s in self.shop()["strings"]}
        self.assertEqual(tables[("en", "Localizable")]["entries"],
                         {"checkout.title": "Pay now", "cart.empty": 'Your basket is "empty"\n'})
        self.assertEqual(tables[("en", "Localizable")]["format"], "text")
        self.assertEqual(tables[("fr", "Localizable")]["entries"], {"checkout.title": "Payer"})
        self.assertEqual(tables[("en", "Plural")]["entries"], {"items": None})

    def test_entitlements_property_list_is_read(self):
        self.assertEqual(self.shop()["entitlements"], [{
            "path": "archived-expanded-entitlements.xcent",
            "values": {"application-identifier": "TEAM.invalid.example.shop",
                       "keychain-access-groups": ["TEAM.shared"]}}])

    def test_interface_files_and_compiled_asset_catalog_are_listed_not_read(self):
        b = self.shop()
        self.assertEqual(b["interface_files"], [{"path": "Base.lproj/Main.storyboardc",
                                                 "kind": "compiled-storyboard", "bytes": STORYBOARD_BYTES}])
        self.assertEqual(b["asset_catalogs"], [{"path": "Assets.car", "kind": "compiled", "bytes": 64,
                                                "members": None}])
        self.assertTrue(any("Assets.car" in u for u in b["unknowns"]))

    def test_frameworks_and_plugins_are_listed_with_their_identifiers(self):
        b = self.shop()
        self.assertEqual(b["frameworks"], [{"path": "Frameworks/Basket.framework", "name": "Basket",
                                            "kind": "framework", "identifier": "invalid.example.basket",
                                            "version": "2.0"}])
        self.assertEqual(b["plugins"], [{"path": "PlugIns/Glance.appex", "name": "Glance",
                                         "identifier": "invalid.example.shop.glance",
                                         "extension_point": "com.apple.widgetkit-extension"}])

    def test_main_executable_gives_linked_libraries_and_objc_names(self):
        exe = self.shop()["executable"]
        self.assertEqual((exe["path"], exe["format"]), ("Shop", "mach-o"))
        (one,) = exe["slices"]
        self.assertEqual((one["cpu"], one["bits"]), ("arm64", 64))
        self.assertEqual(one["libraries"], [
            {"name": "@rpath/Basket.framework/Basket", "kind": "load", "embedded": "Frameworks/Basket.framework"},
            {"name": "/usr/lib/libSystem.B.dylib", "kind": "load", "embedded": None},
            {"name": "/System/Library/Frameworks/StoreKit.framework/StoreKit", "kind": "weak", "embedded": None}])
        self.assertEqual(one["objc_classes"], ["ShopCartController", "ShopReceipt"])
        self.assertEqual(one["objc_selectors"], ["addItem:", "checkoutWithCard:amount:"])

    def test_graph_links_the_executable_to_an_embedded_framework(self):
        edges = self.shop()["graph"]["edges"]
        self.assertIn({"from": "bundle", "to": "framework:Frameworks/Basket.framework", "kind": "contains"}, edges)
        self.assertIn({"from": "executable:Shop", "to": "framework:Frameworks/Basket.framework", "kind": "links"},
                      edges)
        self.assertIn({"from": "executable:Shop", "to": "library:/usr/lib/libSystem.B.dylib", "kind": "links"}, edges)

    def test_resources_count_each_suffix(self):
        self.assertEqual(self.shop()["resources"][".png"], {"files": 1, "bytes": 16})

    def test_macos_layout_reads_a_fat_executable_and_a_source_asset_catalog(self):
        b = bundle_named(self.read(self.acquired(macos_bundle())), "Desk.app")
        self.assertEqual((b["layout"], b["info"]["minimum_os"]), ("macos", "13.0"))
        self.assertEqual(b["executable"]["format"], "fat")
        self.assertEqual([s["cpu"] for s in b["executable"]["slices"]], ["x86_64", "arm64"])
        self.assertEqual(b["executable"]["slices"][1]["objc_classes"], ["DeskWindow"])
        self.assertEqual(b["frameworks"][0]["kind"], "library")
        self.assertEqual(b["executable"]["slices"][0]["libraries"][0]["embedded"],
                         "Contents/Frameworks/libledger.dylib")
        self.assertEqual(b["asset_catalogs"][0]["members"], [{"name": "Accent", "kind": "colorset", "bytes": 2},
                                                             {"name": "Logo", "kind": "imageset", "bytes": 26}])
        self.assertEqual(b["interface_files"][0]["kind"], "compiled-nib")

    def test_ipa_is_read_as_a_zip_of_its_payload(self):
        doc = self.read(self.ipa_task())
        b = bundle_named(doc, "shop.ipa!Payload/Shop.app")
        self.assertEqual((b["source"], b["status"]), ("ipa", "read"))
        self.assertEqual(b["info"]["identifier"], "invalid.example.shop")
        self.assertEqual(b["executable"]["slices"][0]["objc_classes"], ["ShopCartController", "ShopReceipt"])

    def test_bundle_option_picks_one_bundle(self):
        files = {**ios_bundle(), **macos_bundle()}
        doc = self.read(self.acquired(files), "--bundle", "Desk.app")
        self.assertEqual([b["path"] for b in doc["bundles"]], ["Desk.app"])

    def test_refuses_a_task_with_no_bundle(self):
        self.refused(self.acquired({"main.py": "print(1)\n"}), 2, "no .app folder or .ipa file")

    def test_refuses_an_unknown_bundle_option(self):
        self.refused(self.acquired(ios_bundle()), 2, "not a bundle of the inventory", "--bundle", "Other.app")

    def test_refuses_more_bundles_than_the_limit_without_a_choice(self):
        files = {}
        for n in range(17):
            files[f"App{n}.app/Info.plist"] = plist({"CFBundleIdentifier": f"invalid.example.a{n}"})
        self.refused(self.acquired(files), 2, "more than 16 bundles")

    def test_refuses_a_quarantine_file_that_changed_after_acquire(self):
        c = self.acquired(ios_bundle())
        target = c / "quarantine" / "src" / "Shop.app" / "Info.plist"
        target.chmod(0o600)
        target.write_bytes(plist({"CFBundleIdentifier": "invalid.example.other"}))
        self.refused(c, 2, "differs from its inventory record")

    def test_refuses_an_inventory_changed_after_its_authority_entry(self):
        c = self.acquired(ios_bundle())
        inventory = c / "inventory.json"
        inventory.chmod(0o600)
        inventory.write_text(inventory.read_text(encoding="utf-8").replace("Shop", "Shoq"), encoding="utf-8")
        self.refused(c, 2, "changed after the recreate step that recorded it")

    def test_record_changed_after_its_authority_entry_is_refused_by_the_gate(self):
        from intakelib.recreate import authority, state

        c = self.acquired(ios_bundle())
        self.read(c)
        record = c / "apple-bundle.json"
        record.chmod(0o600)
        record.write_text(record.read_text(encoding="utf-8").replace("Corner", "Other"), encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(state.load(str(c)), record)
        self.read(c)
        authority.check(state.load(str(c)), record)

    def test_refuses_an_ipa_with_an_unsafe_entry(self):
        self.refused(self.ipa_task(unsafe="../escape.txt"), 3, "ACQ-01")

    def test_refuses_an_ipa_with_an_encrypted_entry(self):
        self.refused(self.ipa_task(encrypted=True), 3, "ACQ-01")

    def test_damaged_info_property_list_is_an_unknown(self):
        b = bundle_named(self.read(self.acquired(ios_bundle(info=b"bplist00\xff\xff"))), "Shop.app")
        self.assertIsNone(b["info"])
        self.assertIsNone(b["executable"])
        self.assertTrue(any("Info.plist is not a readable property list" in u for u in b["unknowns"]))

    def test_deep_info_property_list_is_an_unknown(self):
        deep: dict = {"leaf": "x"}
        for _ in range(70):
            deep = {"k": deep}
        b = bundle_named(self.read(self.acquired(ios_bundle(info=plist({**SHOP_INFO, "Deep": deep})))), "Shop.app")
        self.assertIsNone(b["info"])

    def test_info_property_list_over_the_limit_is_an_unknown(self):
        big = plist({**SHOP_INFO, "Pad": "x" * (4 * 1024 * 1024)})
        b = bundle_named(self.read(self.acquired(ios_bundle(info=big))), "Shop.app")
        self.assertIsNone(b["info"])
        self.assertTrue(any("over 4194304 bytes" in u for u in b["unknowns"]))

    def test_executable_over_the_load_command_limit_is_an_unknown(self):
        b = bundle_named(self.read(self.acquired(ios_bundle(binary=macho(ncmds=9000)))), "Shop.app")
        self.assertEqual((b["executable"]["format"], b["executable"]["slices"]), ("over-limit", []))
        self.assertTrue(any("more than 4096 load commands" in u for u in b["unknowns"]))

    def test_load_command_outside_its_table_is_damage(self):
        b = bundle_named(self.read(self.acquired(ios_bundle(binary=macho(ncmds=40)))), "Shop.app")
        self.assertEqual(b["executable"]["format"], "damaged")

    def test_truncated_executable_is_an_unknown(self):
        b = bundle_named(self.read(self.acquired(ios_bundle(binary=SHOP_BINARY[:60]))), "Shop.app")
        self.assertEqual(b["executable"]["format"], "damaged")

    def test_executable_that_is_not_mach_o_is_named(self):
        b = bundle_named(self.read(self.acquired(ios_bundle(binary=b"#!/bin/sh\necho hi\n"))), "Shop.app")
        self.assertEqual((b["executable"]["format"], b["executable"]["slices"]), ("not-mach-o", []))

    def test_executable_over_the_acquire_read_limit_is_unread(self):
        c = self.acquired(ios_bundle(binary=SHOP_BINARY + b"\0" * 8192), "--max-read-bytes", "4096")
        b = bundle_named(self.read(c), "Shop.app")
        self.assertEqual(b["executable"]["format"], "unread")
        self.assertTrue(any("read limit of acquire" in u for u in b["unknowns"]))

    def test_objc_names_that_are_not_plain_text_are_omitted(self):
        binary = macho(classes=["Good", "Bad\x01Name", "x" * 1100], selectors=["ok"])
        one = bundle_named(self.read(self.acquired(ios_bundle(binary=binary))), "Shop.app")["executable"]["slices"][0]
        self.assertEqual((one["objc_classes"], one["omitted"]), (["Good"], 2))

    def test_damaged_text_strings_table_is_an_unknown(self):
        files = {**ios_bundle(), "Shop.app/de.lproj/Localizable.strings": '"a" = "b"\n"c" = ;\n'}
        b = bundle_named(self.read(self.acquired(files)), "Shop.app")
        self.assertNotIn("de", [s["language"] for s in b["strings"]])
        self.assertTrue(any("de.lproj/Localizable.strings" in u for u in b["unknowns"]))

    def test_summary_counts_bundles_and_unknowns(self):
        doc = self.read(self.acquired(ios_bundle()))
        self.assertEqual(doc["summary"]["bundles"], 1)
        self.assertEqual(doc["summary"]["unknowns"], len(doc["bundles"][0]["unknowns"]))


if __name__ == "__main__":
    unittest.main()
