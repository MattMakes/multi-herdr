from __future__ import annotations

import argparse
import contextlib
import hashlib
import io
import json
import struct
import unittest
import zipfile
import zlib
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, write_files

ANDROID = "http://schemas.android.com/apk/res/android"
NONE = 0xFFFFFFFF
CART = "Lfixture/shop/Cart;"
MAIN = "Lfixture/shop/Main;"
OBJECT = "Ljava/lang/Object;"
LOG = "Lfixture/ext/Log;"


def u16(*values: int) -> bytes:
    return struct.pack(f"<{len(values)}H", *values)


def u32(*values: int) -> bytes:
    return struct.pack(f"<{len(values)}I", *values)


def uleb(value: int) -> bytes:
    out = bytearray()
    while True:
        byte, value = value & 0x7F, value >> 7
        out.append(byte | (0x80 if value else 0))
        if not value:
            return bytes(out)


def pool(strings: list[str], utf8: bool = False) -> bytes:
    body, offsets = b"", []
    for s in strings:
        offsets.append(len(body))
        raw = s.encode("utf-8") if utf8 else s.encode("utf-16-le")
        body += bytes([len(s), len(raw)]) + raw + b"\0" if utf8 else u16(len(s)) + raw + b"\0\0"
    body += b"\0" * (-len(body) % 4)
    start = 28 + 4 * len(strings)
    return u16(1, 28) + u32(start + len(body), len(strings), 0, 0x100 if utf8 else 0, start, 0) + u32(*offsets) + body


class Axml:
    def __init__(self) -> None:
        self.strings = [ANDROID]

    def idx(self, s: str) -> int:
        if s not in self.strings:
            self.strings.append(s)
        return self.strings.index(s)

    def attr(self, key: str, value) -> bytes:
        ns, name = (0, key[8:]) if key.startswith("android:") else (NONE, key)
        if isinstance(value, bool):
            return u32(ns, self.idx(name), NONE) + u16(8) + bytes([0, 0x12]) + u32(NONE if value else 0)
        if isinstance(value, int):
            return u32(ns, self.idx(name), NONE) + u16(8) + bytes([0, 0x10]) + u32(value)
        return u32(ns, self.idx(name), self.idx(value)) + u16(8) + bytes([0, 0x03]) + u32(self.idx(value))

    def element(self, node) -> bytes:
        tag, attrs, kids = node
        body = b"".join(self.attr(k, v) for k, v in attrs.items())
        start = u16(0x0102, 16) + u32(36 + len(body), 1, NONE, NONE, self.idx(tag)) + u16(20, 20, len(attrs), 0, 0, 0)
        inner = b"".join(self.element(k) for k in kids)
        return start + body + inner + u16(0x0103, 16) + u32(24, 1, NONE, NONE, self.idx(tag))

    def document(self, root, utf8: bool = False) -> bytes:
        events = self.element(root)
        strings = pool(self.strings, utf8)
        return u16(3, 8) + u32(8 + len(strings) + len(events)) + strings + events


def manifest(utf8: bool = False, extra_attrs: dict | None = None) -> bytes:
    filters = ("intent-filter", {}, [
        ("action", {"android:name": "android.intent.action.MAIN"}, []),
        ("category", {"android:name": "android.intent.category.LAUNCHER"}, []),
        ("data", {"android:scheme": "fixture", "android:host": "shop.example.invalid"}, []),
    ])
    app = ("application", {"android:label": "Shop"}, [
        ("activity", {"android:name": ".Main", "android:exported": True, **(extra_attrs or {})}, [filters]),
        ("activity-alias", {"android:name": ".Alias"}, []),
        ("service", {"android:name": "fixture.shop.Sync", "android:exported": False}, []),
        ("receiver", {"android:name": ".Boot"}, []),
        ("provider", {"android:name": ".Files", "android:authorities": "fixture.shop.files"}, []),
    ])
    root = ("manifest", {"package": "fixture.shop", "android:versionCode": 7, "android:versionName": "1.2"}, [
        ("uses-sdk", {"android:minSdkVersion": 21, "android:targetSdkVersion": 34}, []),
        ("uses-permission", {"android:name": "android.permission.INTERNET"}, []),
        ("uses-permission-sdk-23", {"android:name": "android.permission.CAMERA"}, []),
        ("permission", {"android:name": "fixture.shop.READ"}, []),
        app,
    ])
    return Axml().document(root, utf8)


def method(name: str, calls=(), payload: bool = False, ret: str = "V", params=()) -> dict:
    return {"name": name, "ret": ret, "params": tuple(params), "calls": list(calls), "payload": payload}


def shorty(ret: str, params) -> str:
    return "".join("L" if t[0] in "L[" else t for t in (ret, *params))


class Dex:
    def __init__(self, classes: list[tuple[str, str | None, list[dict]]]) -> None:
        self.classes = classes
        protos = {(m["ret"], m["params"]) for _, _, ms in classes for m in ms}
        protos |= {(c[2], tuple(c[3])) for _, _, ms in classes for m in ms for c in m["calls"]}
        self.protos = sorted(protos)
        own = {(cls, m["name"], m["ret"], m["params"]) for cls, _, ms in classes for m in ms}
        calls = {(c[0], c[1], c[2], tuple(c[3])) for _, _, ms in classes for m in ms for c in m["calls"]}
        types = {t for p in self.protos for t in (p[0], *p[1])} | {c[0] for c in own | calls}
        types |= {s for _, s, _ in classes if s}
        self.types = sorted(types)
        names = {c[1] for c in own | calls} | {shorty(*p) for p in self.protos}
        self.strings = sorted(set(self.types) | names)
        self.methods = sorted(own | calls, key=lambda m: (self.type(m[0]), m[1], self.proto(m[2], m[3])))

    def string(self, s: str) -> int:
        return self.strings.index(s)

    def type(self, t: str) -> int:
        return self.types.index(t)

    def proto(self, ret: str, params) -> int:
        return self.protos.index((ret, tuple(params)))

    def mid(self, cls: str, name: str, ret: str, params) -> int:
        return self.methods.index((cls, name, ret, tuple(params)))

    def code(self, m: dict) -> bytes:
        insns = []
        for c in m["calls"]:
            insns += [0x0071, self.mid(c[0], c[1], c[2], c[3]), 0]
        insns.append(0x000E)
        if m["payload"]:
            insns += [0x0100, 1, 0x006E, 0, 0, 0]
        return u16(1, 0, 0, 0) + u32(0, len(insns)) + u16(*insns)

    def build(self, checksum: bool = True) -> bytes:
        ns, nt, np_, nm, nc = (len(self.strings), len(self.types), len(self.protos), len(self.methods),
                               len(self.classes))
        data_off = 0x70 + 4 * ns + 4 * nt + 12 * np_ + 8 * nm + 32 * nc
        data = bytearray()

        def put(chunk: bytes, align: int = 1) -> int:
            data.extend(b"\0" * (-(data_off + len(data)) % align))
            at = data_off + len(data)
            data.extend(chunk)
            return at

        string_offs = [put(uleb(len(s)) + s.encode("utf-8") + b"\0") for s in self.strings]
        param_offs = [put(u32(len(p[1])) + u16(*[self.type(t) for t in p[1]]), 4) if p[1] else 0
                      for p in self.protos]
        class_rows = []
        for cls, sup, ms in self.classes:
            ordered = sorted(ms, key=lambda m: self.mid(cls, m["name"], m["ret"], m["params"]))
            codes = [put(self.code(m), 4) for m in ordered]
            body, last = uleb(0) + uleb(0) + uleb(len(ordered)) + uleb(0), 0
            for m, code in zip(ordered, codes):
                idx = self.mid(cls, m["name"], m["ret"], m["params"])
                body += uleb(idx - last) + uleb(0x9) + uleb(code)
                last = idx
            class_rows.append(u32(self.type(cls), 1, self.type(sup) if sup else NONE, 0, NONE, 0, put(body), 0))
        ids = (b"".join(u32(o) for o in string_offs) + b"".join(u32(self.string(t)) for t in self.types)
               + b"".join(u32(self.string(shorty(*p)), self.type(p[0]), param_offs[i])
                          for i, p in enumerate(self.protos))
               + b"".join(u16(self.type(m[0]), self.proto(m[2], m[3])) + u32(self.string(m[1]))
                          for m in self.methods)
               + b"".join(class_rows))
        size = data_off + len(data)
        offs = 0x70
        head = (u32(size, 0x70, 0x12345678, 0, 0, 0)
                + u32(ns, offs) + u32(nt, offs + 4 * ns) + u32(np_, offs + 4 * (ns + nt))
                + u32(0, 0) + u32(nm, offs + 4 * (ns + nt) + 12 * np_)
                + u32(nc, offs + 4 * (ns + nt) + 12 * np_ + 8 * nm) + u32(len(data), data_off))
        rest = bytes(20) + head + ids + bytes(data)
        total = rest if checksum else rest[:-1] + bytes([rest[-1] ^ 0xFF])
        return b"dex\n035\0" + u32(zlib.adler32(rest)) + total


def shop_dex() -> bytes:
    return Dex([
        (MAIN, OBJECT, [method("onCreate", [(CART, "add", "V", ()), (CART, "add", "V", ()), (LOG, "say", "V", ())],
                               payload=True)]),
        (CART, OBJECT, [method("add"), method("total", ret="I", params=("I", CART))]),
    ]).build()


def arsc(package: str, types: list[tuple[str, int]]) -> bytes:
    type_pool, key_pool = pool([t for t, _ in types]), pool([], utf8=True)
    specs = b"".join(u16(0x0202, 16) + u32(16 + 4 * n) + bytes([i + 1, 0]) + u16(0) + u32(n) + bytes(4 * n)
                     for i, (_, n) in enumerate(types))
    name = package.encode("utf-16-le").ljust(256, b"\0")
    body = type_pool + key_pool + specs
    pkg = u16(0x0200, 288) + u32(288 + len(body), 0x7F) + name + u32(288, len(types), 288 + len(type_pool), 0, 0) + body
    strings = pool([])
    return u16(2, 12) + u32(12 + len(strings) + len(pkg), 1) + strings + pkg


def der(tag: int, body: bytes) -> bytes:
    n = len(body)
    size = bytes([n]) if n < 0x80 else bytes([0x80 | 2]) + n.to_bytes(2, "big")
    return bytes([tag]) + size + body


def cert(text: str) -> bytes:
    return der(0x30, der(0x0C, text.encode("ascii")))


def pkcs7(certs: list[bytes]) -> bytes:
    signed = der(0x30, der(0x02, b"\x01") + der(0x31, b"") + der(0x30, bytes.fromhex("06092a864886f70d010701"))
                 + der(0xA0, b"".join(certs)) + der(0x31, b""))
    return der(0x30, bytes.fromhex("06092a864886f70d010702") + der(0xA0, signed))


def lp(b: bytes) -> bytes:
    return u32(len(b)) + b


def scheme_value(certs: list[bytes]) -> bytes:
    signed = lp(b"") + lp(b"".join(lp(c) for c in certs)) + lp(b"")
    return lp(lp(lp(signed) + lp(b"") + lp(b"")))


def with_block(archive: bytes, pairs: list[tuple[int, bytes]]) -> bytes:
    body = b"".join(struct.pack("<QI", 4 + len(v), i) + v for i, v in pairs)
    size = len(body) + 24
    block = struct.pack("<Q", size) + body + struct.pack("<Q", size) + b"APK Sig Block 42"
    end = archive.rfind(b"PK\x05\x06")
    cd = struct.unpack_from("<I", archive, end + 16)[0]
    return archive[:cd] + block + archive[cd:end + 16] + u32(cd + len(block)) + archive[end + 20:]


def zipped(entries: dict[str, bytes]) -> bytes:
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as zf:
        for name, data in entries.items():
            zf.writestr(name, data, compress_type=zipfile.ZIP_DEFLATED if name.endswith(".dex") else zipfile.ZIP_STORED)
    return out.getvalue()


ONE, TWO = cert("fixture signer one"), cert("fixture signer two")


def shop_entries() -> dict[str, bytes]:
    return {
        "AndroidManifest.xml": manifest(),
        "classes.dex": shop_dex(),
        "resources.arsc": arsc("fixture.shop", [("layout", 2), ("string", 5)]),
        "res/layout/main.xml": b"fixture layout",
        "assets/readme.txt": b"fixture asset",
        "META-INF/CERT.RSA": pkcs7([ONE]),
    }


def shop_apk(**changes: bytes) -> bytes:
    return with_block(zipped({**shop_entries(), **changes}), [(0x7109871A, scheme_value([ONE, TWO]))])


def package(doc: dict, path: str = "app/shop.apk") -> dict:
    return next(p for p in doc["packages"] if p["path"] == path)


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class ApkTestCase(RecreateTestCase):
    def acquired(self, files: dict[str, bytes | str]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        return Path(self.ok("acquire", str(app))["task_dir"])

    def apk(self, c: Path, code: int = 0) -> dict:
        r = self.run_recreate("apk", "--task", str(c), "--json")
        self.assertEqual(r.returncode, code, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "apk"), [])
        self.assertEqual(json.loads((c / "apk.json").read_text(encoding="utf-8")), doc)
        return doc

    def read(self, data: bytes) -> dict:
        from intakelib.recreate import android_package

        return android_package.read(io.BytesIO(data))


class ManifestTest(ApkTestCase):
    def test_the_manifest_gives_the_package_permissions_and_components(self):
        doc = self.apk(self.acquired({"app/shop.apk": shop_apk(), "README.md": "fixture\n"}))
        m = package(doc)["manifest"]
        self.assertEqual((m["package"], m["version_code"], m["version_name"]), ("fixture.shop", 7, "1.2"))
        self.assertEqual((m["min_sdk"], m["target_sdk"]), (21, 34))
        self.assertEqual(m["uses_permissions"], ["android.permission.CAMERA", "android.permission.INTERNET"])
        self.assertEqual(m["permissions"], ["fixture.shop.READ"])
        kinds = [(c["kind"], c["name"], c["exported"]) for c in m["components"]]
        self.assertEqual(kinds, [("activity", ".Main", True), ("activity-alias", ".Alias", None),
                                 ("service", "fixture.shop.Sync", False), ("receiver", ".Boot", None),
                                 ("provider", ".Files", None)])
        f = m["components"][0]["intent_filters"]
        self.assertEqual(f, [{"actions": ["android.intent.action.MAIN"],
                              "categories": ["android.intent.category.LAUNCHER"],
                              "data": [{"host": "shop.example.invalid", "scheme": "fixture"}]}])

    def test_a_utf8_string_pool_reads_the_same_manifest(self):
        self.assertEqual(self.read(zipped({"AndroidManifest.xml": manifest(utf8=True)}))["manifest"],
                         self.read(zipped({"AndroidManifest.xml": manifest()}))["manifest"])

    def test_an_attribute_with_no_name_string_is_an_unknown_not_a_guess(self):
        found = self.read(zipped({"AndroidManifest.xml": manifest(extra_attrs={"android:": "x"})}))
        self.assertIn("the manifest has 1 attributes with no name string", found["unknowns"])
        self.assertEqual(found["manifest"]["components"][0]["name"], ".Main")

    def test_a_damaged_manifest_is_null_with_an_unknown(self):
        found = self.read(zipped({"AndroidManifest.xml": manifest()[:60]}))
        self.assertIsNone(found["manifest"])
        self.assertTrue(any(u.startswith("the manifest is damaged") for u in found["unknowns"]))

    def test_a_package_with_no_manifest_says_so(self):
        found = self.read(zipped({"classes.dex": shop_dex()}))
        self.assertIsNone(found["manifest"])
        self.assertIn("the package has no AndroidManifest.xml", found["unknowns"])

    def test_a_manifest_deeper_than_the_limit_is_damaged(self):
        from intakelib.recreate import android_package

        with mock.patch.object(android_package, "MAX_XML_DEPTH", 2):
            found = self.read(zipped({"AndroidManifest.xml": manifest()}))
        self.assertIsNone(found["manifest"])


class DexTest(ApkTestCase):
    def test_classes_methods_and_references_of_a_dex_file(self):
        found = self.read(zipped({"classes.dex": shop_dex()}))
        self.assertEqual(found["dex"], [{"entry": "classes.dex", "version": "035", "status": "read", "classes": 2,
                                         "methods": 3, "reason": None}])
        names = {c["name"]: c for c in found["classes"]}
        self.assertEqual(sorted(names), [CART, MAIN])
        self.assertEqual(names[MAIN]["superclass"], OBJECT)
        self.assertEqual([(m["name"], m["descriptor"]) for m in names[CART]["methods"]],
                         [("add", "()V"), ("total", "(ILfixture/shop/Cart;)I")])
        self.assertEqual(found["references"], [
            {"from": MAIN, "to": LOG, "count": 1, "to_defined": False},
            {"from": MAIN, "to": CART, "count": 2, "to_defined": True},
        ])

    def test_a_reference_into_a_second_dex_file_is_defined(self):
        second = Dex([("Lfixture/shop/Two;", OBJECT, [method("go", [(CART, "add", "V", ())])])]).build()
        found = self.read(zipped({"classes.dex": shop_dex(), "classes2.dex": second}))
        self.assertIn({"from": "Lfixture/shop/Two;", "to": CART, "count": 1, "to_defined": True},
                      found["references"])
        self.assertEqual([d["entry"] for d in found["dex"]], ["classes.dex", "classes2.dex"])

    def test_a_dex_file_outside_the_root_is_not_read(self):
        found = self.read(zipped({"assets/classes.dex": shop_dex()}))
        self.assertEqual(found["dex"], [])

    def test_a_dex_file_with_a_wrong_checksum_is_damaged(self):
        found = self.read(zipped({"classes.dex": Dex([(MAIN, None, [method("a")])]).build(checksum=False)}))
        self.assertEqual(found["dex"][0]["status"], "damaged")
        self.assertEqual(found["classes"], [])
        self.assertIn("classes.dex is damaged: the checksum differs", found["unknowns"])

    def test_a_truncated_dex_file_is_damaged(self):
        raw = shop_dex()[:200]
        raw = raw[:8] + u32(zlib.adler32(raw[12:])) + raw[12:]
        found = self.read(zipped({"classes.dex": raw}))
        self.assertEqual(found["dex"][0]["status"], "damaged")

    def test_the_method_limit_cuts_the_list_with_an_unknown(self):
        from intakelib.recreate import android_package

        with mock.patch.object(android_package, "MAX_METHODS", 2):
            found = self.read(zipped({"classes.dex": shop_dex()}))
        self.assertEqual(sum(len(c["methods"]) for c in found["classes"]), 2)
        self.assertIn("the classes are cut at the limit of 2 methods", found["unknowns"])

    def test_the_reference_limit_cuts_the_list_with_an_unknown(self):
        from intakelib.recreate import android_package

        with mock.patch.object(android_package, "MAX_REFERENCES", 1):
            found = self.read(zipped({"classes.dex": shop_dex()}))
        self.assertEqual(len(found["references"]), 1)
        self.assertIn("the references are cut at the limit of 1 rows", found["unknowns"])


class ResourcesSigningFlutterTest(ApkTestCase):
    def test_resources_list_the_table_types_and_the_files(self):
        found = self.read(zipped(shop_entries()))
        r = found["resources"]
        self.assertTrue(r["table"])
        self.assertEqual(r["packages"], [{"id": 0x7F, "name": "fixture.shop",
                                          "types": [{"name": "layout", "entries": 2}, {"name": "string", "entries": 5}]}])
        self.assertEqual(r["files"], [{"path": "assets/readme.txt", "bytes": 13}, {"path": "res/layout/main.xml", "bytes": 14}])

    def test_a_damaged_resource_table_is_an_unknown(self):
        found = self.read(zipped({"resources.arsc": b"\x02\x00\x0c\x00broken"}))
        self.assertEqual(found["resources"]["packages"], [])
        self.assertTrue(any(u.startswith("resources.arsc is damaged") for u in found["unknowns"]))

    def test_signing_gives_the_digest_of_each_certificate_per_scheme(self):
        found = self.read(shop_apk())
        s = found["signing"]
        self.assertEqual(s["schemes"], ["v1", "v2"])
        self.assertEqual(s["certificates"], [{"scheme": "v1", "entry": "META-INF/CERT.RSA", "sha256": sha(ONE)},
                                             {"scheme": "v2", "entry": None, "sha256": sha(ONE)},
                                             {"scheme": "v2", "entry": None, "sha256": sha(TWO)}])
        self.assertFalse(s["verified"])

    def test_an_unsigned_package_has_no_scheme(self):
        found = self.read(zipped({"classes.dex": shop_dex()}))
        self.assertEqual(found["signing"]["schemes"], [])
        self.assertIn("the package has no signature", found["unknowns"])

    def test_a_damaged_signature_file_is_an_unknown(self):
        found = self.read(zipped({"META-INF/CERT.RSA": b"\x30\x05\x06"}))
        self.assertEqual(found["signing"]["certificates"], [])
        self.assertIn("META-INF/CERT.RSA is damaged", found["unknowns"])

    def test_flutter_is_detected_by_its_files(self):
        found = self.read(zipped({"lib/arm64-v8a/libflutter.so": b"x", "lib/arm64-v8a/libapp.so": b"y",
                                  "assets/flutter_assets/AssetManifest.json": b"{}"}))
        self.assertEqual(found["flutter"], {"detected": True, "evidence": [
            "assets/flutter_assets/AssetManifest.json", "lib/arm64-v8a/libapp.so", "lib/arm64-v8a/libflutter.so"]})

    def test_a_package_without_flutter_files_is_not_flutter(self):
        self.assertEqual(self.read(zipped(shop_entries()))["flutter"], {"detected": False, "evidence": []})


class ArchiveLimitTest(ApkTestCase):
    def refused(self, data: bytes) -> str:
        from intakelib.recreate import android_package

        with self.assertRaises(android_package.PackageRefused) as e:
            self.read(data)
        return str(e.exception)

    def test_bytes_that_are_not_a_zip_are_refused(self):
        self.assertIn("not a readable zip archive", self.refused(b"not a zip at all" * 10))

    def test_an_encrypted_entry_is_refused(self):
        data = bytearray(zipped({"classes.dex": shop_dex()}))
        at = data.find(b"PK\x01\x02")
        data[at + 8] |= 1
        self.assertIn("an encrypted entry", self.refused(bytes(data)))

    def test_an_unsupported_compression_method_is_refused(self):
        out = io.BytesIO()
        with zipfile.ZipFile(out, "w") as zf:
            zf.writestr("classes.dex", b"abc", compress_type=zipfile.ZIP_BZIP2)
        self.assertIn("compression method 12", self.refused(out.getvalue()))

    def test_more_entries_than_the_limit_are_refused(self):
        from intakelib.recreate import android_package

        with mock.patch.object(android_package, "MAX_ENTRIES", 2):
            self.assertIn("more than 2 entries", self.refused(zipped(shop_entries())))

    def test_an_entry_that_decodes_over_the_limit_is_refused(self):
        from intakelib.recreate import android_package

        with mock.patch.object(android_package, "MAX_ENTRY_BYTES", 100):
            self.assertIn("classes.dex decodes to more than 100 bytes", self.refused(zipped({"classes.dex": shop_dex()})))

    def test_the_decoded_total_of_a_package_has_a_limit(self):
        from intakelib.recreate import android_package

        with mock.patch.object(android_package, "MAX_READ_BYTES", 600):
            self.assertIn("more than 600 decoded bytes", self.refused(zipped(shop_entries())))

    def test_the_resource_file_list_is_cut_at_its_limit(self):
        from intakelib.recreate import android_package

        with mock.patch.object(android_package, "MAX_RESOURCE_FILES", 1):
            found = self.read(zipped(shop_entries()))
        self.assertEqual(len(found["resources"]["files"]), 1)
        self.assertIn("the resource files are cut at the limit of 1 files", found["unknowns"])


class CommandTest(ApkTestCase):
    def test_the_command_writes_a_trusted_record_and_a_summary(self):
        data = shop_apk()
        c = self.acquired({"app/shop.apk": data})
        r = self.run_recreate("apk", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        brief = json.loads(r.stdout)
        self.assertEqual((brief["packages"], brief["classes"], brief["methods"], brief["references"]), (1, 2, 3, 2))
        self.assertIn("recreate apk: 1 packages, 2 classes, 3 methods, 2 references", r.stderr)
        doc = json.loads((c / "apk.json").read_text(encoding="utf-8"))
        p = package(doc)
        self.assertEqual((p["status"], p["sha256"], p["bytes"]), ("read", sha(data), len(data)))
        from intakelib.recreate import authority, state

        self.assertEqual(authority.check(state.load(str(c)), c / "apk.json"), (c / "apk.json").read_bytes())

    def test_a_task_with_no_apk_is_refused(self):
        c = self.acquired({"README.md": "fixture\n"})
        r = self.run_recreate("apk", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("the inventory holds no .apk file", r.stderr)
        self.assertFalse((c / "apk.json").exists())

    def test_a_package_that_is_refused_is_written_with_exit_3(self):
        c = self.acquired({"app/shop.apk": shop_apk(), "app/broken.APK": b"not a zip at all" * 10})
        doc = self.apk(c, code=3)
        bad = package(doc, "app/broken.APK")
        self.assertEqual(bad["status"], "refused")
        self.assertIn("not a readable zip archive", bad["reason"])
        self.assertIsNone(bad["manifest"])
        self.assertEqual(package(doc)["status"], "read")
        self.assertEqual(doc["summary"]["refused"], 1)

    def test_a_quarantine_apk_that_changed_after_acquire_is_refused(self):
        c = self.acquired({"app/shop.apk": shop_apk()})
        target = c / "quarantine" / "src" / "app" / "shop.apk"
        target.chmod(0o600)
        target.write_bytes(shop_apk(**{"res/layout/main.xml": b"changed"}))
        r = self.run_recreate("apk", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("app/shop.apk in the quarantine differs from its inventory record", r.stderr)
        self.assertFalse((c / "apk.json").exists())

    def test_a_linked_apk_is_not_read(self):
        c = self.acquired({"app/shop.apk": shop_apk()})
        target = c / "quarantine" / "src" / "app" / "shop.apk"
        other = self.tmp / "other.apk"
        other.write_bytes(target.read_bytes())
        target.parent.chmod(0o700)
        target.unlink()
        target.symlink_to(other)
        r = self.run_recreate("apk", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("app/shop.apk in the quarantine is not a readable regular file", r.stderr)

    def test_a_changed_inventory_is_refused(self):
        c = self.acquired({"app/shop.apk": shop_apk()})
        inventory = c / "inventory.json"
        inventory.chmod(0o600)
        inventory.write_text(inventory.read_text(encoding="utf-8") + " ", encoding="utf-8")
        r = self.run_recreate("apk", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("inventory.json", r.stderr)
        self.assertFalse((c / "apk.json").exists())

    def test_a_record_changed_after_its_authority_entry_is_refused(self):
        c = self.acquired({"app/shop.apk": shop_apk()})
        self.apk(c)
        record = c / "apk.json"
        record.chmod(0o600)
        doc = json.loads(record.read_text(encoding="utf-8"))
        package(doc)["manifest"]["package"] = "fixture.other"
        record.write_text(json.dumps(doc), encoding="utf-8")
        from intakelib.recreate import authority, state

        with self.assertRaises(authority.AuthorityRefused) as e:
            authority.check(state.load(str(c)), record)
        self.assertIn("apk.json", str(e.exception))

    def test_more_apk_files_than_the_limit_are_refused(self):
        from intakelib.recreate import cmd_apk
        from intakelib.task import TaskError

        c = self.acquired({"app/a.apk": shop_apk(), "app/b.apk": shop_apk()})
        with mock.patch.object(cmd_apk, "MAX_APKS", 1), contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(TaskError) as e:
                cmd_apk.run(argparse.Namespace(task=str(c), json=False))
        self.assertIn("more than 1 .apk files", str(e.exception))
        self.assertFalse((c / "apk.json").exists())

    def test_an_apk_over_the_byte_limit_is_refused_in_the_record(self):
        from intakelib.recreate import cmd_apk

        c = self.acquired({"app/shop.apk": shop_apk()})
        out = io.StringIO()
        with mock.patch.object(cmd_apk, "MAX_APK_BYTES", 100), contextlib.redirect_stdout(out), \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(cmd_apk.run(argparse.Namespace(task=str(c), json=True)), 3)
        self.assertIn("over 100 bytes", package(json.loads(out.getvalue()))["reason"])

    def test_the_schema_refuses_an_unknown_status(self):
        c = self.acquired({"app/shop.apk": shop_apk()})
        doc = self.apk(c)
        package(doc)["status"] = "guessed"
        self.assertNotEqual(self.schema_errors(doc, "apk"), [])


if __name__ == "__main__":
    unittest.main()
