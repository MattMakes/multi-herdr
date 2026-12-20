from __future__ import annotations

import argparse
import hashlib
import io
import json
import struct
import unittest
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, write_files

SENTINEL = b"dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX"

MAIN_JS = """const { app, BrowserWindow, ipcMain } = require('electron');
const path = require('path');
// ipcMain.on('ghost-comment', () => {});
/* ipcMain.handle('ghost-block') */
const note = "ipcMain.on('ghost-string')";
function open() {
  const win = new BrowserWindow({ webPreferences: { preload: path.join(__dirname, 'preload.js') } });
  win.loadFile('index.html');
  win.webContents.send('tick', 1);
}
ipcMain.handle('get-items', async () => []);
ipcMain.on('save', (e, v) => {});
ipcMain.on(`plain-template`, () => {});
ipcMain.on(`dyn-${note}`, () => {});
app.whenReady().then(open);
"""

PRELOAD_JS = """const { contextBridge, ipcRenderer } = require('electron');
const name = 'computed';
contextBridge.exposeInMainWorld('api', {
  items: () => ipcRenderer.invoke('get-items'),
  save: (v) => ipcRenderer.send('save', v),
  onTick: (f) => ipcRenderer.on('tick', f),
  lonely: () => ipcRenderer.send('orphan'),
  other: () => ipcRenderer.send(name),
});
"""

PACKAGE = {"name": "fixture-shell", "version": "0.1.0", "main": "main.js",
           "scripts": {"start": "touch SCRIPT-RAN", "build": "true"}}

WIRE = SENTINEL + bytes([1, 9]) + b"01r1010" + b"\x90" + b"0"


def asar(members: dict[str, bytes], unpacked: tuple[str, ...] = (), links: dict[str, str] | None = None,
         offsets: dict[str, int] | None = None) -> bytes:
    tree: dict = {}
    data = b""
    for name, body in members.items():
        node = _folder(tree, name)
        entry: dict = {"size": len(body)}
        if name in unpacked:
            entry["unpacked"] = True
        else:
            entry["offset"] = str((offsets or {}).get(name, len(data)))
            data += body
        node[name.rsplit("/", 1)[-1]] = entry
    for name, target in (links or {}).items():
        _folder(tree, name)[name.rsplit("/", 1)[-1]] = {"link": target}
    return frame(json.dumps({"files": tree}).encode("utf-8")) + data


def _folder(tree: dict, name: str) -> dict:
    node = tree
    for part in name.split("/")[:-1]:
        node = node.setdefault(part, {"files": {}})["files"]
    return node


def frame(header: bytes) -> bytes:
    padded = header + b"\0" * (-len(header) % 4)
    pickle = struct.pack("<II", 4 + len(padded), len(header)) + padded
    return struct.pack("<II", 4, len(pickle)) + pickle


def app_members(**extra: bytes) -> dict[str, bytes]:
    members = {
        "package.json": json.dumps(PACKAGE).encode(), "main.js": MAIN_JS.encode(),
        "preload.js": PRELOAD_JS.encode(), "index.html": b"<html><body>fixture</body></html>",
        "node_modules/dep/index.js": b"ipcMain.on('from-dependency', () => {});",
    }
    members.update(extra)
    return members


def channel(doc: dict, name: str) -> dict | None:
    return next((c for c in doc["apps"][0]["ipc"]["channels"] if c["name"] == name), None)


class ElectronTest(RecreateTestCase):
    def acquired(self, files: dict[str, str | bytes], *flags: str) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        return Path(self.ok("acquire", str(app), *flags)["task_dir"])

    def electron(self, c: Path) -> dict:
        r = self.run_recreate("electron", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "electron"), [])
        self.assertEqual(json.loads((c / "electron.json").read_text(encoding="utf-8")), doc)
        return doc

    def packaged(self) -> Path:
        return self.acquired({"resources/app.asar": asar(app_members()),
                              "Frameworks/Electron Framework": b"\x7fELF" + b"\0" * 64 + WIRE + b"\0" * 32})

    def test_a_packaged_app_lists_its_entry_preload_pages_and_paired_channels(self):
        doc = self.electron(self.packaged())
        app = doc["apps"][0]
        self.assertEqual((app["root"], app["kind"], app["archive"]["status"]), ("resources/app.asar", "archive", "read"))
        self.assertEqual(app["main_entry"], {"path": "main.js", "declared": True, "found": True})
        self.assertEqual(app["preloads"], [{"file": "main.js", "literal": "preload.js", "path": "preload.js"}])
        self.assertEqual(app["pages"]["files"], ["index.html"])
        self.assertEqual(app["pages"]["loads"], [{"file": "main.js", "method": "loadFile", "target": "index.html"}])
        self.assertEqual(channel(doc, "get-items"), {
            "name": "get-items", "paired": True, "main": [{"file": "main.js", "method": "ipcMain.handle"}],
            "renderer": [{"file": "preload.js", "method": "ipcRenderer.invoke"}]})
        self.assertTrue(channel(doc, "tick")["paired"])
        self.assertTrue(channel(doc, "save")["paired"])
        self.assertFalse(channel(doc, "orphan")["paired"])
        self.assertFalse(channel(doc, "plain-template")["paired"])
        self.assertEqual(app["package"]["scripts"], [{"name": "build", "command": "true"},
                                                     {"name": "start", "command": "touch SCRIPT-RAN"}])
        self.assertEqual(app["scanned"]["skipped_dependencies"], 1)

    def test_calls_in_comments_strings_and_dependencies_make_no_channel(self):
        doc = self.electron(self.packaged())
        names = {c["name"] for c in doc["apps"][0]["ipc"]["channels"]}
        self.assertFalse(names & {"ghost-comment", "ghost-block", "ghost-string", "from-dependency"})
        self.assertEqual(sorted((d["file"], d["side"], d["method"]) for d in doc["apps"][0]["ipc"]["dynamic"]),
                         [("main.js", "main", "ipcMain.on"), ("preload.js", "renderer", "ipcRenderer.send")])

    def test_the_fuse_wire_is_read_with_each_state(self):
        doc = self.electron(self.packaged())
        wire = doc["fuses"]["wires"][0]
        self.assertEqual((wire["file"], wire["status"], wire["version"]), ("Frameworks/Electron Framework", "read", 1))
        states = [(f["index"], f["name"], f["state"]) for f in wire["fuses"]]
        self.assertEqual(states[0], (0, "RunAsNode", "disabled"))
        self.assertEqual(states[1], (1, "EnableCookieEncryption", "enabled"))
        self.assertEqual(states[2], (2, "EnableNodeOptionsEnvironmentVariable", "removed"))
        self.assertEqual(states[7], (7, "GrantFileProtocolExtraPrivileges", "unknown"))
        self.assertEqual(states[8], (8, None, "disabled"))

    def test_scripts_are_listed_and_never_run(self):
        c = self.packaged()
        self.electron(c)
        self.assertEqual(list(c.parent.parent.rglob("SCRIPT-RAN")), [])
        self.assertEqual(list(self.tmp.rglob("SCRIPT-RAN")), [])

    def test_the_record_is_trusted_and_a_later_change_is_refused(self):
        from intakelib.recreate import authority, state

        c = self.packaged()
        self.electron(c)
        t = state.load(str(c))
        self.assertTrue(authority.check(t, c / "electron.json"))
        (c / "electron.json").write_text("{}", encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(t, c / "electron.json")

    def test_a_folder_app_resolves_its_main_without_an_extension(self):
        package = {"name": "src-shell", "main": "src/main", "devDependencies": {"electron": "^30.0.0"}}
        c = self.acquired({"package.json": json.dumps(package), "src/main.js": MAIN_JS,
                           "src/preload.js": PRELOAD_JS, "src/index.html": "<html></html>"})
        app = self.electron(c)["apps"][0]
        self.assertEqual((app["root"], app["kind"], app["archive"]), ("", "folder", None))
        self.assertEqual(app["main_entry"], {"path": "src/main.js", "declared": True, "found": True})
        self.assertEqual(app["preloads"][0]["path"], "src/preload.js")
        self.assertEqual(doc_names(app), {"get-items", "save", "tick", "orphan", "plain-template"})

    def test_a_package_without_main_names_the_default_entry_as_not_declared(self):
        package = {"name": "x", "dependencies": {"electron": "30.0.0"}}
        app = self.electron(self.acquired({"package.json": json.dumps(package)}))["apps"][0]
        self.assertEqual(app["main_entry"], {"path": "index.js", "declared": False, "found": False})

    def test_a_quarantine_without_electron_writes_no_record(self):
        c = self.acquired({"package.json": json.dumps({"name": "plain", "main": "a.js"}), "a.js": "x = 1\n"})
        r = self.run_recreate("electron", "--task", str(c))
        self.assertEqual(r.returncode, 3, r.stderr)
        self.assertFalse((c / "electron.json").exists())

    def test_a_quarantine_file_changed_after_acquire_is_refused(self):
        c = self.packaged()
        target = c / "quarantine" / "src" / "resources" / "app.asar"
        target.chmod(0o600)
        target.write_bytes(asar(app_members(extra=b"1")))
        r = self.run_recreate("electron", "--task", str(c))
        self.assertEqual(r.returncode, 2)
        self.assertIn("differs from its inventory record", r.stderr)
        self.assertFalse((c / "electron.json").exists())

    def test_an_inventory_changed_after_its_record_is_refused(self):
        c = self.packaged()
        inventory = c / "inventory.json"
        inventory.write_bytes(inventory.read_bytes() + b" ")
        r = self.run_recreate("electron", "--task", str(c))
        self.assertEqual(r.returncode, 2)
        self.assertIn("inventory.json", r.stderr)

    def test_an_archive_over_the_read_cap_of_acquire_is_unread(self):
        c = self.acquired({"app.asar": asar(app_members())}, "--max-read-bytes", "64")
        doc = self.electron(c)
        self.assertEqual(doc["apps"][0]["archive"]["status"], "unread")
        self.assertIsNone(doc["apps"][0]["package"])
        self.assertTrue(any("app.asar" in u for u in doc["unknowns"]))
        self.assertIn("app.asar", doc["fuses"]["unread"])

    def test_a_damaged_archive_lists_no_member(self):
        good = asar(app_members())
        cases = {"truncated": good[:20], "bad-size-pickle": b"\x05" + good[1:],
                 "not-json": frame(b"{nope") + b"x",
                 "out-of-range": asar({"package.json": b"{}"}, offsets={"package.json": 999}),
                 "dot-dot": frame(json.dumps({"files": {"..": {"size": 0, "offset": "0"}}}).encode())}
        for label, body in cases.items():
            with self.subTest(label):
                doc = self.electron(self.acquired({"app.asar": body}))
                archive = doc["apps"][0]["archive"]
                self.assertEqual((archive["status"], archive["members"]), ("damaged", 0))
                self.assertTrue(archive["reason"])
                self.assertIsNone(doc["apps"][0]["package"])

    def test_unpacked_and_linked_members_are_listed_and_not_read(self):
        body = asar(app_members(**{"native/addon.node": b"\0\1"}), unpacked=("native/addon.node",),
                    links={"bin/tool": "../main.js"})
        archive = self.electron(self.acquired({"app.asar": body}))["apps"][0]["archive"]
        self.assertEqual((archive["unpacked"], archive["links"]), (["native/addon.node"], ["bin/tool"]))

    def test_a_deep_package_json_is_an_unknown(self):
        deep: dict = {}
        node = deep
        for _ in range(80):
            node["a"] = {}
            node = node["a"]
        body = asar({"package.json": json.dumps({"main": "main.js", "x": deep}).encode(), "main.js": b""})
        doc = self.electron(self.acquired({"app.asar": body}))
        self.assertIsNone(doc["apps"][0]["package"])
        self.assertTrue(any("package.json" in u for u in doc["unknowns"]))


def doc_names(app: dict) -> set[str]:
    return {c["name"] for c in app["ipc"]["channels"]}


class ElectronLimitTest(RecreateTestCase):
    def acquired(self, files: dict[str, str | bytes]) -> Path:
        app = write_files(self.tmp / "app", files)
        return Path(self.ok("acquire", str(app))["task_dir"])

    def run_in_process(self, c: Path) -> dict:
        from intakelib.recreate import cmd_electron

        with mock.patch("sys.stdout", new_callable=io.StringIO) as out:
            self.assertEqual(cmd_electron.run(argparse.Namespace(task=str(c), json=True)), 0)
        doc = json.loads(out.getvalue())
        self.assertEqual(self.schema_errors(doc, "electron"), [])
        return doc

    def test_an_archive_with_too_many_members_is_over_the_limit(self):
        from intakelib.recreate import electron_app

        c = self.acquired({"app.asar": asar(app_members())})
        with mock.patch.object(electron_app, "MAX_MEMBERS", 2):
            archive = self.run_in_process(c)["apps"][0]["archive"]
        self.assertEqual((archive["status"], archive["members"]), ("over-limit", 0))

    def test_an_archive_header_over_the_limit_is_over_the_limit(self):
        from intakelib.recreate import electron_app

        c = self.acquired({"app.asar": asar(app_members())})
        with mock.patch.object(electron_app, "MAX_HEADER_BYTES", 16):
            self.assertEqual(self.run_in_process(c)["apps"][0]["archive"]["status"], "over-limit")

    def test_a_script_over_the_text_limit_is_unread(self):
        from intakelib.recreate import electron_app

        c = self.acquired({"app.asar": asar(app_members())})
        with mock.patch.object(electron_app, "MAX_TEXT_BYTES", 400):
            app = self.run_in_process(c)["apps"][0]
        self.assertIn("main.js", app["scanned"]["unread"])
        self.assertNotIn("preload.js", app["scanned"]["unread"])

    def test_the_scan_budget_of_an_app_stops_the_scan(self):
        from intakelib.recreate import electron_app

        c = self.acquired({"app.asar": asar(app_members())})
        with mock.patch.object(electron_app, "MAX_SCAN_BYTES", len(MAIN_JS) + 10):
            app = self.run_in_process(c)["apps"][0]
        self.assertEqual(app["scanned"]["unread"], ["preload.js"])

    def test_an_archive_over_the_size_limit_is_unread(self):
        from intakelib.recreate import electron_app

        c = self.acquired({"app.asar": asar(app_members())})
        with mock.patch.object(electron_app, "MAX_ARCHIVE_BYTES", 64):
            self.assertEqual(self.run_in_process(c)["apps"][0]["archive"]["status"], "unread")

    def test_wires_over_the_limit_are_an_unknown(self):
        from intakelib.recreate import electron_app

        c = self.acquired({"bin": WIRE * 3, "package.json": json.dumps({"dependencies": {"electron": "1"}})})
        with mock.patch.object(electron_app, "MAX_WIRES", 2):
            doc = self.run_in_process(c)
        self.assertEqual(len(doc["fuses"]["wires"]), 2)
        self.assertTrue(any("fuse wire" in u for u in doc["unknowns"]))


class FuseWireTest(unittest.TestCase):
    def wires(self, body: bytes, chunk: int = 1 << 20) -> tuple[str, list[dict], bool]:
        from intakelib.recreate import electron_app

        with mock.patch.object(electron_app, "CHUNK", chunk):
            return electron_app.fuse_wires(io.BytesIO(body), "f")

    def test_a_wire_across_a_chunk_boundary_is_read_once_with_its_offset(self):
        body = b"x" * 37 + WIRE + b"y" * 50 + WIRE
        for chunk in (1, 7, 40, 4096):
            with self.subTest(chunk):
                digest, wires, more = self.wires(body, chunk)
                self.assertEqual(digest, hashlib.sha256(body).hexdigest())
                self.assertEqual([w["offset"] for w in wires], [37, 37 + len(WIRE) + 50])
                self.assertFalse(more)

    def test_a_truncated_or_foreign_wire_is_invalid(self):
        _, wires, _ = self.wires(SENTINEL + bytes([1, 9]) + b"01")
        self.assertEqual((wires[0]["status"], wires[0]["fuses"]), ("invalid", []))
        _, wires, _ = self.wires(SENTINEL + b"\"; const x = 1;")
        self.assertEqual(wires[0]["status"], "invalid")
        self.assertIsNone(wires[0]["version"])

    def test_an_unknown_schema_version_keeps_the_states_without_names(self):
        _, wires, _ = self.wires(SENTINEL + bytes([2, 2]) + b"10")
        self.assertEqual(wires[0]["status"], "read")
        self.assertEqual([(f["name"], f["state"]) for f in wires[0]["fuses"]], [(None, "enabled"), (None, "disabled")])


if __name__ == "__main__":
    unittest.main()
