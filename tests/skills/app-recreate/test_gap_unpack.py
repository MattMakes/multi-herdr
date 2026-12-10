from __future__ import annotations

import base64
import hashlib
import io
import json
import os
import stat
import struct
import tarfile
import unittest
import zipfile
from pathlib import Path

from base import RecreateTestCase, write_files


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def zip_bytes(files: dict[str, bytes], method: int = zipfile.ZIP_DEFLATED) -> bytes:
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", method) as zf:
        for name, data in files.items():
            zf.writestr(name, data)
    return buf.getvalue()


def tar_bytes(files: dict[str, bytes], mode: str = "w:gz", link: str | None = None) -> bytes:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode=mode) as tf:
        for name, data in files.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tf.addfile(info, io.BytesIO(data))
        if link:
            info = tarfile.TarInfo(link)
            info.type = tarfile.SYMTYPE
            info.linkname = "/etc/hosts"
            tf.addfile(info)
    return buf.getvalue()


def asar_bytes(files: dict[str, bytes], integrity: dict[str, str] | None = None,
               unpacked: tuple[str, ...] = (), link: str | None = None) -> bytes:
    tree, data = {}, b""
    for name, body in files.items():
        node = tree
        *folders, leaf = name.split("/")
        for folder in folders:
            node = node.setdefault(folder, {"files": {}})["files"]
        entry = {"size": len(body), "offset": str(len(data))}
        if (integrity or {}).get(name):
            entry["integrity"] = {"algorithm": "SHA256", "hash": integrity[name], "blockSize": 4194304, "blocks": []}
        node[leaf] = entry
        data += body
    for name in unpacked:
        tree[name] = {"size": 3, "unpacked": True}
    if link:
        tree[link] = {"link": "../../outside"}
    text = json.dumps({"files": tree}).encode()
    pad = (4 - len(text) % 4) % 4
    pickle = struct.pack("<II", 4 + len(text) + pad, len(text)) + text + b"\0" * pad
    return struct.pack("<II", 4, len(pickle)) + pickle + data


def wheel(record_digest: dict[str, bytes]) -> bytes:
    files = {"tool/__init__.py": b"VALUE = 1\n", "tool/core.py": b"def run():\n    return 2\n"}
    lines = []
    for name, data in files.items():
        digest = record_digest.get(name, data)
        b64 = base64.urlsafe_b64encode(hashlib.sha256(digest).digest()).rstrip(b"=").decode()
        lines.append(f"{name},sha256={b64},{len(data)}")
    lines.append("tool-1.0.dist-info/RECORD,,")
    return zip_bytes({**files, "tool-1.0.dist-info/RECORD": ("\n".join(lines) + "\n").encode()})


class UnpackCase(RecreateTestCase):
    def acquire(self, files: dict[str, bytes]) -> Path:
        app = write_files(self.tmp / "app", {"README.md": "fixture\n", **files})
        return Path(self.ok("acquire", str(app))["task_dir"])

    def unpack(self, c: Path, *args: str, code: int = 0) -> dict:
        r = self.run_recreate("unpack", "--task", str(c), *args)
        self.assertEqual(r.returncode, code, r.stderr)
        return self.record(c) if code in (0, 3) else {"stderr": r.stderr}

    def record(self, c: Path) -> dict:
        from intakelib.recreate import authority, state

        doc = json.loads(authority.check(state.load(str(c)), c / "unpack.json"))
        self.assertEqual(self.schema_errors(doc, "unpack"), [])
        return doc

    @staticmethod
    def container(doc: dict, path: str) -> dict:
        return next(c for c in doc["containers"] if c["path"] == path)

    @staticmethod
    def members(doc: dict, cid: str) -> dict[str, dict]:
        return {m["path"]: m for m in doc["members"] if m["container"] == cid}


class NormalCaseTest(UnpackCase):
    def test_nested_zip_and_tar_members_are_listed_with_their_digests(self) -> None:
        inner = tar_bytes({"deep/data.txt": b"deep text\n"})
        outer = zip_bytes({"lib/a.txt": b"alpha\n", "lib/inner.tar.gz": inner})
        c = self.acquire({"dist/bundle.jar": outer})
        doc = self.unpack(c)
        jar = self.container(doc, "dist/bundle.jar")
        self.assertEqual((jar["kind"], jar["status"], jar["depth"], jar["parent"]), ("zip", "read", 1, None))
        self.assertEqual(jar["sha256"], sha(outer))
        found = self.members(doc, jar["id"])
        self.assertEqual(found["lib/a.txt"], {"container": jar["id"], "path": "lib/a.txt", "bytes": 6,
                                              "sha256": sha(b"alpha\n"), "kind": "file"})
        self.assertEqual(found["lib/inner.tar.gz"]["kind"], "tar")
        tar = self.container(doc, "lib/inner.tar.gz")
        self.assertEqual((tar["parent"], tar["depth"], tar["sha256"]), (jar["id"], 2, sha(inner)))
        self.assertEqual(self.members(doc, tar["id"])["deep/data.txt"]["sha256"], sha(b"deep text\n"))
        self.assertEqual(doc["summary"]["refused"], 0)

    def test_a_single_gzip_stream_gives_1_member(self) -> None:
        import gzip

        c = self.acquire({"data/table.csv.gz": gzip.compress(b"a,b\n1,2\n")})
        doc = self.unpack(c)
        gz = self.container(doc, "data/table.csv.gz")
        self.assertEqual((gz["kind"], gz["status"]), ("gzip", "read"))
        self.assertEqual(self.members(doc, gz["id"])["table.csv"]["sha256"], sha(b"a,b\n1,2\n"))

    def test_an_asar_archive_lists_its_entries_and_an_unpacked_entry_has_no_digest(self) -> None:
        body = {"main.js": b"start()\n", "pages/index.html": b"<p>hi</p>\n"}
        c = self.acquire({"resources/app.asar": asar_bytes(body, unpacked=("native.node",))})
        doc = self.unpack(c)
        asar = self.container(doc, "resources/app.asar")
        self.assertEqual((asar["kind"], asar["status"]), ("asar", "read"))
        found = self.members(doc, asar["id"])
        self.assertEqual(found["pages/index.html"]["sha256"], sha(b"<p>hi</p>\n"))
        self.assertEqual((found["native.node"]["kind"], found["native.node"]["sha256"]), ("unpacked", None))
        self.assertTrue(any("outside the archive" in u for u in doc["unknowns"]))

    def test_a_source_with_no_package_writes_an_empty_record(self) -> None:
        doc = self.unpack(self.acquire({"src/main.py": b"print(1)\n"}))
        self.assertEqual((doc["containers"], doc["members"]), ([], []))

    def test_extract_keeps_read_only_members_under_the_quarantine(self) -> None:
        c = self.acquire({"pkg/tool.whl": wheel({})})
        doc = self.unpack(c, "--extract")
        whl = self.container(doc, "pkg/tool.whl")
        self.assertEqual(whl["folder"], f"quarantine/unpack/{whl['id']}")
        target = c / whl["folder"] / "tool" / "core.py"
        self.assertEqual(target.read_bytes(), b"def run():\n    return 2\n")
        self.assertEqual(stat.S_IMODE(target.stat().st_mode) & 0o222, 0)
        again = self.unpack(c)
        self.assertIsNone(self.container(again, "pkg/tool.whl")["folder"])
        self.assertFalse((c / "quarantine" / "unpack" / whl["id"]).exists())


class ManifestTest(UnpackCase):
    def test_a_wheel_record_that_contradicts_a_member_is_listed_and_the_run_continues(self) -> None:
        c = self.acquire({"pkg/tool.whl": wheel({"tool/core.py": b"other bytes\n"}),
                          "pkg/next.zip": zip_bytes({"n.txt": b"n\n"})})
        doc = self.unpack(c)
        manifest = self.container(doc, "pkg/tool.whl")["manifest"]
        self.assertEqual(manifest["kind"], "wheel-record")
        self.assertEqual(manifest["checked"], 2)
        self.assertEqual(manifest["contradictions"], [{
            "path": "tool/core.py", "declared": sha(b"other bytes\n"), "sha256": sha(b"def run():\n    return 2\n")}])
        self.assertEqual(self.container(doc, "pkg/next.zip")["status"], "read")
        self.assertEqual(doc["summary"]["contradictions"], 1)

    def test_an_asar_integrity_hash_that_contradicts_its_entry_is_listed(self) -> None:
        body = {"a.js": b"a\n", "b.js": b"b\n"}
        c = self.acquire({"app.asar": asar_bytes(body, integrity={"a.js": sha(b"a\n"), "b.js": sha(b"x\n")})})
        manifest = self.container(self.unpack(c), "app.asar")["manifest"]
        self.assertEqual((manifest["kind"], manifest["checked"]), ("asar-integrity", 2))
        self.assertEqual([x["path"] for x in manifest["contradictions"]], ["b.js"])

    def test_a_package_with_no_manifest_has_none(self) -> None:
        c = self.acquire({"a.zip": zip_bytes({"x.txt": b"x\n"})})
        self.assertEqual(self.container(self.unpack(c), "a.zip")["manifest"],
                         {"kind": None, "checked": 0, "contradictions": []})


class RefusalTest(UnpackCase):
    def test_a_damaged_zip_is_refused_and_the_others_are_read(self) -> None:
        c = self.acquire({"bad.zip": b"PK\x03\x04 this is not a zip archive", "good.zip": zip_bytes({"g": b"g"})})
        doc = self.unpack(c, code=3)
        bad = self.container(doc, "bad.zip")
        self.assertEqual((bad["status"], bad["rule"]), ("refused", "ACQ-01"))
        self.assertEqual(self.members(doc, bad["id"]), {})
        self.assertEqual(self.container(doc, "good.zip")["status"], "read")

    def test_a_path_traversal_entry_refuses_the_container(self) -> None:
        c = self.acquire({"evil.zip": zip_bytes({"../escape.txt": b"x"})})
        bad = self.container(self.unpack(c, code=3), "evil.zip")
        self.assertEqual((bad["status"], bad["rule"]), ("refused", "ACQ-01"))
        self.assertFalse((c / "quarantine" / "escape.txt").exists())

    def test_a_link_entry_refuses_a_tar_and_an_asar(self) -> None:
        c = self.acquire({"l.tgz": tar_bytes({"ok.txt": b"ok"}, link="hosts"),
                          "l.asar": asar_bytes({"ok.js": b"ok"}, link="up")})
        doc = self.unpack(c, code=3)
        for path in ("l.tgz", "l.asar"):
            self.assertEqual(self.container(doc, path)["rule"], "ACQ-01", path)

    def test_a_compression_bomb_is_refused(self) -> None:
        c = self.acquire({"bomb.zip": zip_bytes({"zeros.bin": b"\0" * (3 * 1024 * 1024)})})
        bad = self.container(self.unpack(c, code=3), "bomb.zip")
        self.assertEqual(bad["rule"], "ACQ-01")
        self.assertIn("ratio", bad["reason"])

    def test_an_asar_entry_outside_the_archive_is_refused(self) -> None:
        raw = asar_bytes({"a.js": b"abc"})
        c = self.acquire({"cut.asar": raw[:-2]})
        bad = self.container(self.unpack(c, code=3), "cut.asar")
        self.assertEqual((bad["rule"], bad["status"]), ("ACQ-01", "refused"))

    def test_an_asar_header_that_is_not_json_is_refused(self) -> None:
        text = b"{not json"
        pickle = struct.pack("<II", 4 + len(text), len(text)) + text
        c = self.acquire({"x.asar": struct.pack("<II", 4, len(pickle)) + pickle})
        self.assertEqual(self.container(self.unpack(c, code=3), "x.asar")["rule"], "ACQ-01")

    def test_a_disk_image_is_listed_as_not_read(self) -> None:
        c = self.acquire({"setup.dmg": b"koly image bytes", "setup.msi": b"installer"})
        doc = self.unpack(c)
        for path in ("setup.dmg", "setup.msi"):
            image = self.container(doc, path)
            self.assertEqual((image["kind"], image["status"]), ("image", "not-read"))
        self.assertEqual(doc["summary"]["not_read"], 2)
        self.assertTrue(any("third-party tool" in u for u in doc["unknowns"]))


class LimitTest(UnpackCase):
    def test_a_container_deeper_than_max_depth_is_listed_and_not_opened(self) -> None:
        inner = zip_bytes({"in.txt": b"in"})
        c = self.acquire({"outer.zip": zip_bytes({"inner.zip": inner})})
        doc = self.unpack(c, "--max-depth", "1")
        deep = self.container(doc, "inner.zip")
        self.assertEqual((deep["status"], deep["depth"], deep["sha256"]), ("depth-limit", 2, sha(inner)))
        self.assertEqual(self.members(doc, deep["id"]), {})

    def test_the_file_budget_is_shared_by_every_container(self) -> None:
        c = self.acquire({"a.zip": zip_bytes({"1": b"1", "2": b"2"}), "b.zip": zip_bytes({"3": b"3", "4": b"4"})})
        doc = self.unpack(c, "--max-files", "3", code=3)
        self.assertEqual(self.container(doc, "a.zip")["status"], "read")
        self.assertEqual((self.container(doc, "b.zip")["rule"]), "ACQ-04")

    def test_the_byte_budget_refuses_a_container(self) -> None:
        c = self.acquire({"a.zip": zip_bytes({"big.txt": b"y" * 5000}, zipfile.ZIP_STORED)})
        bad = self.container(self.unpack(c, "--max-total-bytes", "4000", code=3), "a.zip")
        self.assertEqual(bad["status"], "refused")
        self.assertIn("over 4000 bytes", bad["reason"])

    def test_a_max_depth_out_of_range_is_a_caller_mistake(self) -> None:
        c = self.acquire({"a.zip": zip_bytes({"x": b"x"})})
        for value in ("0", "9"):
            self.unpack(c, "--max-depth", value, code=2)
        self.assertFalse((c / "unpack.json").exists())


class TrustTest(UnpackCase):
    def test_a_task_with_no_inventory_is_refused(self) -> None:
        from intakelib.recreate import state

        t = state.create(self.state / "app-recreate")
        self.assertIn("acquire", self.unpack(t.c, code=2)["stderr"])

    def test_an_inventory_changed_after_its_authority_entry_is_refused(self) -> None:
        c = self.acquire({"a.zip": zip_bytes({"x": b"x"})})
        inventory = c / "inventory.json"
        inventory.write_text(inventory.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.assertIn("inventory.json", self.unpack(c, code=2)["stderr"])
        self.assertFalse((c / "unpack.json").exists())

    def test_a_package_changed_after_acquire_is_refused(self) -> None:
        c = self.acquire({"a.zip": zip_bytes({"x": b"x"})})
        target = c / "quarantine" / "src" / "a.zip"
        os.chmod(target.parent, 0o755)
        os.chmod(target, 0o644)
        target.write_bytes(zip_bytes({"x": b"changed"}))
        self.assertIn("differs from its inventory", self.unpack(c, code=2)["stderr"])

    def test_a_record_changed_after_its_authority_entry_is_refused_by_a_reader(self) -> None:
        from intakelib.recreate import authority, state

        c = self.acquire({"a.zip": zip_bytes({"x": b"x"})})
        self.unpack(c)
        record = c / "unpack.json"
        record.write_text(record.read_text(encoding="utf-8").replace('"read"', '"refused"'), encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(state.load(str(c)), record)

    def test_a_package_with_no_inventory_digest_is_not_read(self) -> None:
        c = self.acquire({"a.zip": zip_bytes({"x": b"x" * 64}, zipfile.ZIP_STORED)})
        from intakelib.recreate import authority, state

        t = state.load(str(c))
        inventory = json.loads(authority.check(t, c / "inventory.json"))
        for row in inventory["files"]:
            row["sha256"] = None if row["path"] == "a.zip" else row["sha256"]
        authority.record(t, c / "inventory.json", inventory)
        doc = self.unpack(c)
        self.assertEqual((self.container(doc, "a.zip")["status"], self.container(doc, "a.zip")["sha256"]),
                         ("not-read", None))


if __name__ == "__main__":
    unittest.main()
