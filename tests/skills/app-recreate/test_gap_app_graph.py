from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, bind, write_files

CAPTURE_ID = "w-" + "a" * 16
MAIN_TS = (
    'import { app, BrowserWindow, ipcMain } from "electron";\n'
    'import { load } from "./store.js";\n'
    "app.whenReady().then(() => {\n"
    '  const win = new BrowserWindow({ webPreferences: { preload: join(__dirname, "preload.js") } });\n'
    '  ipcMain.handle("notes:save", async () => load());\n'
    "});\n"
)
PRELOAD_TS = (
    'import { contextBridge, ipcRenderer } from "electron";\n'
    'contextBridge.exposeInMainWorld("notes", { save: () => ipcRenderer.invoke("notes:save") });\n'
)
ELECTRON = {
    "package.json": '{"name": "desk", "main": "dist/main.js"}\n',
    "src/main.ts": MAIN_TS,
    "src/store.ts": "export const load = () => 1;\n",
    "src/preload.ts": PRELOAD_TS,
    "index.html": '<html>\n<body>\n<script type="module" src="/src/view.ts"></script>\n</body>\n</html>\n',
    "src/view.ts": 'import { draw } from "./paint";\n',
    "src/paint/index.ts": "export const draw = () => 0;\n",
}


def mod(path: str) -> str:
    return f"module:tree:{path}"


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class AppGraphTest(RecreateTestCase):
    def acquired(self, files: dict[str, str | bytes]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        return Path(self.ok("acquire", str(app))["task_dir"])

    def app_graph(self, c: Path) -> dict:
        r = self.run_recreate("app-graph", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "app-graph"), [])
        self.assertEqual(json.loads((c / "app-graph.json").read_text(encoding="utf-8")), doc)
        return doc

    def built(self, files: dict[str, str | bytes]) -> dict:
        return self.app_graph(self.acquired(files))

    def refused(self, c: Path) -> str:
        r = self.run_recreate("app-graph", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertFalse((c / "app-graph.json").exists())
        return r.stderr

    @staticmethod
    def edge(doc: dict, src: str, dst: str, kind: str) -> dict | None:
        return next((e for e in doc["edges"] if (e["from"], e["to"], e["kind"]) == (src, dst, kind)), None)

    @staticmethod
    def node(doc: dict, nid: str) -> dict | None:
        return next((n for n in doc["nodes"] if n["id"] == nid), None)

    @staticmethod
    def unresolved(doc: dict, cls: str) -> list[str | None]:
        return [u["specifier"] for u in doc["unresolved"] if u["class"] == cls]

    @staticmethod
    def unknown_kinds(doc: dict) -> list[str]:
        return sorted({u["kind"] for u in doc["unknowns"]})

    def captured(self, files: dict[str, str], original_name: str, original: str) -> Path:
        c = self.acquired({"notes.txt": "fixture\n", **files})
        body, text = b"console.log(1);\n", original.encode("utf-8")
        scripts = c / "runs" / CAPTURE_ID / "scripts"
        scripts.mkdir(parents=True)
        (scripts / f"{sha(body)}.js").write_bytes(body)
        (scripts / f"{sha(text)}.src").write_bytes(text)
        row = {"url": "https://app.example.invalid/main.js", "path": f"runs/{CAPTURE_ID}/scripts/{sha(body)}.js",
               "sha256": sha(body), "bytes": len(body), "source_map": {"status": "decoded"},
               "originals": [{"name": original_name, "path": f"runs/{CAPTURE_ID}/scripts/{sha(text)}.src",
                              "sha256": sha(text), "bytes": len(text), "verified": True}]}
        bind(c, c / "runs" / CAPTURE_ID / "capture.json", {"capture_id": CAPTURE_ID, "scripts": [row]})
        return c

    def run_in_process(self, c: Path):
        from intakelib.recreate import cmd_app_graph

        return cmd_app_graph.run(argparse.Namespace(task=str(c), json=False))

    def test_a_js_suffix_names_the_typescript_file_with_its_line(self):
        doc = self.built({"src/a.ts": '\nimport { b } from "./b.js";\n', "src/b.ts": "export const b = 1;\n"})
        found = self.edge(doc, mod("src/a.ts"), mod("src/b.ts"), "import")
        self.assertEqual(found["evidence"], [{"origin": "tree", "path": "src/a.ts", "line": 2}])
        self.assertEqual(found["resolution"], "relative")

    def test_a_folder_import_resolves_to_its_index_file(self):
        doc = self.built({"src/a.ts": 'import x from "./lib";\n', "src/lib/index.tsx": "export default 1;\n"})
        self.assertIsNotNone(self.edge(doc, mod("src/a.ts"), mod("src/lib/index.tsx"), "import"))

    def test_tsconfig_paths_resolve_with_comments_and_trailing_commas(self):
        doc = self.built({
            "tsconfig.json": '{\n  // aliases\n  "compilerOptions": {"paths": {"@app/*": ["src/*",],},},\n}\n',
            "src/a.ts": 'import { c } from "@app/core/c";\n', "src/core/c.ts": "export const c = 1;\n"})
        found = self.edge(doc, mod("src/a.ts"), mod("src/core/c.ts"), "import")
        self.assertEqual(found["resolution"], "tsconfig-paths")
        self.assertIn("tsconfig.json", doc["sources"]["configs"])

    def test_tsconfig_paths_come_from_the_config_that_it_extends(self):
        doc = self.built({
            "tsconfig.base.json": '{"compilerOptions": {"baseUrl": ".", "paths": {"~lib": ["lib/main.ts"]}}}\n',
            "app/tsconfig.json": '{"extends": "../tsconfig.base.json"}\n',
            "app/a.ts": 'import m from "~lib";\n', "lib/main.ts": "export default 1;\n"})
        self.assertIsNotNone(self.edge(doc, mod("app/a.ts"), mod("lib/main.ts"), "import"))

    def test_base_url_resolves_a_bare_import_inside_the_tree(self):
        doc = self.built({"tsconfig.json": '{"compilerOptions": {"baseUrl": "src"}}\n',
                          "src/a.ts": 'import u from "util/u";\n', "src/util/u.ts": "export default 1;\n"})
        self.assertEqual(self.edge(doc, mod("src/a.ts"), mod("src/util/u.ts"), "import")["resolution"], "base-url")

    def test_a_workspace_package_resolves_through_its_exports(self):
        doc = self.built({
            "packages/core/package.json": json.dumps({"name": "@acme/core", "exports": {
                ".": {"types": "./src/index.ts", "import": "./dist/index.js"}, "./util/*": "./src/util/*.js"}}),
            "packages/core/src/index.ts": "export const x = 1;\n", "packages/core/src/util/fmt.ts": "export {};\n",
            "apps/web/a.ts": 'import { x } from "@acme/core";\nimport f from "@acme/core/util/fmt";\n'})
        root = self.edge(doc, mod("apps/web/a.ts"), mod("packages/core/src/index.ts"), "import")
        self.assertEqual(root["resolution"], "workspace")
        self.assertIsNotNone(self.edge(doc, mod("apps/web/a.ts"), mod("packages/core/src/util/fmt.ts"), "import"))
        self.assertEqual(doc["sources"]["workspaces"], [{"name": "@acme/core", "path": "packages/core"}])

    def test_unresolved_imports_are_counted_as_package_local_or_dynamic(self):
        doc = self.built({"src/a.ts": 'import React from "react";\nimport g from "./gone";\n'
                                      'const m = await import(name);\nconst r = require(`./x/${y}`);\n'})
        self.assertEqual(self.unresolved(doc, "package"), ["react"])
        self.assertEqual(self.unresolved(doc, "missing-local"), ["./gone"])
        self.assertEqual(self.unresolved(doc, "dynamic"), [None, None])
        coverage = doc["coverage"]
        self.assertEqual((coverage["unresolved_package"], coverage["unresolved_local"],
                          coverage["unresolved_dynamic"]), (1, 1, 2))
        self.assertIsNotNone(self.edge(doc, mod("src/a.ts"), "package:react", "import"))

    def test_a_node_builtin_is_a_builtin_package(self):
        doc = self.built({"src/a.js": 'const fs = require("node:fs");\nconst p = require("path");\n'})
        self.assertTrue(self.node(doc, "package:node:fs")["builtin"])
        self.assertTrue(self.node(doc, "package:path")["builtin"])

    def test_imports_inside_comments_strings_and_regexes_make_no_edges(self):
        doc = self.built({"src/a.ts": '// import "./b"\n/* require("./b") */\nconst s = "import x from \'./b\'";\n'
                                      'const r = /import "\\.\\/b"/;\nconst t = `require("./b")`;\n',
                          "src/b.ts": "export {};\n"})
        self.assertEqual(doc["coverage"]["imports"], 0)
        self.assertEqual([e for e in doc["edges"] if e["kind"] == "import"], [])

    def test_a_reexport_and_a_dynamic_import_are_edges_of_their_own_kind(self):
        doc = self.built({"src/a.ts": 'export * from "./b";\nconst c = () => import("./c");\n',
                          "src/b.ts": "export {};\n", "src/c.ts": "export {};\n"})
        self.assertIsNotNone(self.edge(doc, mod("src/a.ts"), mod("src/b.ts"), "import"))
        self.assertIsNotNone(self.edge(doc, mod("src/a.ts"), mod("src/c.ts"), "dynamic-import"))

    def test_electron_processes_come_from_signals_and_imports(self):
        doc = self.built(ELECTRON)
        self.assertIsNotNone(self.edge(doc, mod("src/main.ts"), "process:main", "runs-in"))
        self.assertIsNotNone(self.edge(doc, mod("src/store.ts"), "process:main", "runs-in"))
        self.assertIsNotNone(self.edge(doc, mod("src/preload.ts"), "process:preload", "runs-in"))
        self.assertIsNotNone(self.edge(doc, mod("src/view.ts"), "process:renderer", "runs-in"))
        self.assertIsNotNone(self.edge(doc, mod("src/paint/index.ts"), "process:renderer", "runs-in"))
        self.assertIsNotNone(self.edge(doc, mod("src/main.ts"), mod("src/preload.ts"), "preload"))

    def test_an_ipc_channel_links_its_handler_and_its_sender(self):
        doc = self.built(ELECTRON)
        handle = self.edge(doc, mod("src/main.ts"), "ipc:notes:save", "ipc-handle")
        self.assertEqual(handle["evidence"], [{"origin": "tree", "path": "src/main.ts", "line": 5}])
        self.assertIsNotNone(self.edge(doc, mod("src/preload.ts"), "ipc:notes:save", "ipc-send"))

    def test_a_channel_that_is_not_a_literal_is_an_unknown(self):
        doc = self.built({"src/main.ts": 'import { ipcMain } from "electron";\nipcMain.on(CHANNEL, f);\n'})
        self.assertEqual([n for n in doc["nodes"] if n["kind"] == "ipc-channel"], [])
        self.assertIn("ipc", self.unknown_kinds(doc))

    def test_an_html_script_is_an_entry_of_the_renderer(self):
        doc = self.built(ELECTRON)
        self.assertIsNotNone(self.edge(doc, "entry:index.html#1", mod("src/view.ts"), "entry"))

    def test_a_package_main_that_is_not_in_the_tree_is_an_unknown(self):
        doc = self.built(ELECTRON)
        self.assertIn("entry", self.unknown_kinds(doc))

    def test_a_package_bin_is_an_entry(self):
        doc = self.built({"package.json": '{"name": "tool",\n "bin": {"tool": "./cli.js"}}\n',
                          "cli.js": "console.log(1);\n"})
        found = self.edge(doc, "entry:package.json#bin:tool", mod("cli.js"), "entry")
        self.assertEqual(found["evidence"][0]["line"], 2)

    def test_a_worker_target_runs_in_a_worker(self):
        doc = self.built({"src/a.ts": 'const w = new Worker(new URL("./job.ts", import.meta.url));\n',
                          "src/job.ts": "self.onmessage = () => 0;\n"})
        self.assertIsNotNone(self.edge(doc, mod("src/a.ts"), mod("src/job.ts"), "spawns"))
        self.assertIsNotNone(self.edge(doc, mod("src/job.ts"), "process:worker", "runs-in"))

    def test_a_module_with_no_process_signal_is_counted(self):
        doc = self.built({"src/a.ts": "export const a = 1;\n"})
        self.assertEqual(doc["coverage"]["modules_without_process"], 1)
        self.assertIn("process", self.unknown_kinds(doc))

    def test_native_bindings_come_from_node_files_bindings_and_gyp(self):
        doc = self.built({"src/a.js": 'const a = require("../build/Release/addon.node");\n'
                                      'const b = require("bindings")("fast");\n',
                          "binding.gyp": "{'targets': [{'target_name': 'fast'}]}\n"})
        self.assertIsNotNone(self.edge(doc, mod("src/a.js"), "native:build/Release/addon.node", "loads-native"))
        self.assertIsNotNone(self.edge(doc, mod("src/a.js"), "native:fast", "loads-native"))
        self.assertEqual(self.node(doc, "native:fast")["path"], "binding.gyp")

    def test_a_capture_original_maps_to_its_tree_module(self):
        c = self.captured({"src/a.ts": "export {};\n"}, "webpack://app/./src/a.ts", "export {};\n")
        doc = self.app_graph(c)
        chunk = next(n["id"] for n in doc["nodes"] if n["kind"] == "chunk")
        self.assertIsNotNone(self.edge(doc, chunk, mod("src/a.ts"), "contains"))
        self.assertEqual(doc["sources"]["captures"], [CAPTURE_ID])
        self.assertEqual(doc["coverage"]["originals_mapped"], 1)

    def test_an_unmapped_original_is_a_capture_module_with_its_imports(self):
        c = self.captured({}, "webpack://app/./lib/b.js", 'import x from "lodash";\n')
        doc = self.app_graph(c)
        self.assertIsNotNone(self.node(doc, f"module:{CAPTURE_ID}:lib/b.js"))
        self.assertIsNotNone(self.edge(doc, f"module:{CAPTURE_ID}:lib/b.js", "package:lodash", "import"))

    def test_a_task_without_an_inventory_is_refused(self):
        c = self.acquired({"a.ts": "export {};\n"})
        (c / "inventory.json").unlink()
        self.assertIn("inventory.json", self.refused(c))

    def test_an_inventory_changed_after_its_record_is_refused(self):
        c = self.acquired({"a.ts": "export {};\n"})
        inventory = c / "inventory.json"
        inventory.chmod(0o600)
        inventory.write_text(inventory.read_text(encoding="utf-8").replace("a.ts", "b.ts"), encoding="utf-8")
        self.assertIn("inventory.json", self.refused(c))

    def test_a_quarantine_file_changed_after_acquire_is_refused(self):
        c = self.acquired({"a.ts": "export {};\n"})
        target = c / "quarantine" / "src" / "a.ts"
        target.chmod(0o600)
        target.write_text('import "./x";\n', encoding="utf-8")
        self.assertIn("a.ts in the quarantine differs from its inventory record", self.refused(c))

    def test_a_capture_script_changed_after_its_record_is_refused(self):
        c = self.captured({}, "lib/b.js", "export {};\n")
        script = next((c / "runs" / CAPTURE_ID / "scripts").glob("*.js"))
        script.write_text("changed();\n", encoding="utf-8")
        self.assertIn("differs from its capture record", self.refused(c))

    def test_a_capture_changed_after_its_record_is_refused(self):
        c = self.captured({}, "lib/b.js", "export {};\n")
        record = c / "runs" / CAPTURE_ID / "capture.json"
        record.chmod(0o600)
        record.write_text('{"capture_id": "%s", "scripts": []}' % CAPTURE_ID, encoding="utf-8")
        self.assertIn("capture.json", self.refused(c))

    def test_a_damaged_capture_is_refused(self):
        c = self.acquired({"a.ts": "export {};\n"})
        bind(c, c / "runs" / CAPTURE_ID / "capture.json", {"capture_id": CAPTURE_ID, "scripts": [{"path": 3}]})
        self.assertIn("is damaged", self.refused(c))

    def test_an_inventory_nested_too_deep_is_refused(self):
        c = self.acquired({"a.ts": "export {};\n"})
        deep: list = []
        for _ in range(70):
            deep = [deep]
        doc = json.loads((c / "inventory.json").read_text(encoding="utf-8"))
        bind(c, c / "inventory.json", {**doc, "extra": deep})
        self.assertIn("nests deeper", self.refused(c))

    def test_the_record_changed_after_its_entry_fails_the_authority_check(self):
        from intakelib.recreate import authority, state

        c = self.acquired({"a.ts": "export {};\n"})
        self.app_graph(c)
        record = c / "app-graph.json"
        record.chmod(0o600)
        record.write_text("{}\n", encoding="utf-8")
        with self.assertRaises(authority.AuthorityRefused):
            authority.check(state.load(str(c)), record)

    def test_a_damaged_tsconfig_is_an_unknown_and_the_run_goes_on(self):
        doc = self.built({"tsconfig.json": "{ not json", "src/a.ts": 'import b from "./b";\n',
                          "src/b.ts": "export default 1;\n"})
        self.assertIn("config", self.unknown_kinds(doc))
        self.assertIsNotNone(self.edge(doc, mod("src/a.ts"), mod("src/b.ts"), "import"))

    def test_a_package_extends_is_an_unknown(self):
        doc = self.built({"tsconfig.json": '{"extends": "@tsconfig/node20/tsconfig.json"}\n',
                          "src/a.ts": "export {};\n"})
        self.assertIn("config", self.unknown_kinds(doc))

    def test_an_extends_chain_over_the_limit_is_an_unknown(self):
        from intakelib.recreate import app_graph

        c = self.acquired({"tsconfig.json": '{"extends": "./one.json"}\n', "one.json": '{"extends": "./two.json"}\n',
                           "two.json": "{}\n", "a.ts": "export {};\n"})
        with mock.patch.object(app_graph, "MAX_EXTENDS", 1):
            self.assertEqual(self.run_in_process(c), 0)
        doc = json.loads((c / "app-graph.json").read_text(encoding="utf-8"))
        self.assertIn("config", self.unknown_kinds(doc))

    def test_a_module_over_the_size_limit_is_unread(self):
        from intakelib.recreate import app_graph

        c = self.acquired({"src/a.ts": 'import "./b";\n' * 8, "src/b.ts": "export {};\n"})
        with mock.patch.object(app_graph, "MAX_MODULE_BYTES", 16):
            self.assertEqual(self.run_in_process(c), 0)
        doc = json.loads((c / "app-graph.json").read_text(encoding="utf-8"))
        self.assertEqual(doc["coverage"]["unread"], 1)
        self.assertIn("unread", self.unknown_kinds(doc))

    def test_more_modules_than_the_limit_is_refused(self):
        from intakelib.recreate import app_graph
        from intakelib.task import TaskError

        c = self.acquired({"a.ts": "export {};\n", "b.ts": "export {};\n"})
        with mock.patch.object(app_graph, "MAX_MODULES", 1), self.assertRaisesRegex(TaskError, "more than 1"):
            self.run_in_process(c)
        self.assertFalse((c / "app-graph.json").exists())

    def test_a_linked_quarantine_folder_is_not_read(self):
        c = self.acquired({"src/a.ts": 'import "./b";\n', "src/b.ts": "export {};\n"})
        moved = self.tmp / "moved-quarantine"
        (c / "quarantine").rename(moved)
        os.symlink(moved, c / "quarantine")
        doc = self.app_graph(c)
        self.assertEqual(doc["coverage"]["unread"], 2)
        self.assertEqual(doc["coverage"]["imports"], 0)

    def test_two_runs_write_the_same_record(self):
        c = self.acquired(ELECTRON)
        first = (self.app_graph(c), (c / "app-graph.json").read_bytes())
        self.assertEqual((self.app_graph(c), (c / "app-graph.json").read_bytes()), first)

    def test_the_summary_names_the_record_and_the_unresolved_split(self):
        c = self.acquired({"src/a.ts": 'import "react";\nimport "./gone";\n'})
        r = self.run_recreate("app-graph", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["artifact"], str(c / "app-graph.json"))
        self.assertIn("2 unresolved (1 package, 1 local, 0 dynamic)", r.stderr)
