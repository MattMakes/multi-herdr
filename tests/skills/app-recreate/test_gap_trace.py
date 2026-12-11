from __future__ import annotations

import json
from pathlib import Path

from base import RecreateTestCase, bind, write_files

DESK = {
    "package.json": '{"name": "desk", "main": "src/main.ts"}\n',
    "src/main.ts": ('import { ipcMain } from "electron";\nimport { load } from "./store";\n'
                    'ipcMain.handle("notes:save", async () => load());\n'),
    "src/store.ts": ('import { read } from "./disk";\nimport { gone } from "./missing";\n'
                     'export const TABLE = "NOTES_TABLE";\nexport const load = () => read(TABLE);\n'),
    "src/disk.ts": "export const read = (t) => t;\n",
    "src/preload.ts": ('import { contextBridge, ipcRenderer } from "electron";\n'
                       'contextBridge.exposeInMainWorld("notes", { save: () => ipcRenderer.invoke("notes:save") });\n'),
    "src/view.ts": 'import { list } from "./api";\nlist();\n',
    "src/api.ts": 'export const list = () => fetch("/api/notes");\n',
    "src/server.ts": ('import express from "express";\nconst app = express();\n'
                      'app.get("/notes", (req, res) => res.send("ok"));\n'),
}
FOLDER = {
    "src/notes/save.ts": 'import { put } from "./store";\nput();\n',
    "src/notes/store.ts": 'import { write } from "./disk";\nexport const put = () => write();\n',
    "src/notes/disk.ts": "export const write = () => 0;\n",
    "src/notes/list.ts": "export const list = () => [];\n",
}


def mod(path: str) -> str:
    return f"module:tree:{path}"


def ids(rows: list[dict]) -> list[str]:
    return sorted(n["id"] for n in rows)


class TraceTest(RecreateTestCase):
    def task(self, files: dict[str, str | bytes]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        r = self.run_recreate("app-graph", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        return c

    def desk(self) -> Path:
        return self.task(DESK)

    def prepared(self, c: Path, *commands: str) -> Path:
        for name in commands:
            r = self.run_recreate(name, "--task", str(c))
            self.assertEqual(r.returncode, 0, r.stderr)
        return c

    def trace(self, c: Path, kind: str, seed: str, *extra: str) -> dict:
        self.ok("trace", "--task", str(c), "--kind", kind, "--seed", seed, *extra)
        doc = json.loads((c / "trace.json").read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(doc, "trace"), [])
        return doc

    def page(self, c: Path, kind: str, seed: str, *extra: str) -> dict:
        return self.ok("trace", "--task", str(c), "--kind", kind, "--seed", seed, "--json", *extra)

    def refused(self, c: Path, text: str, *args: str) -> None:
        r = self.run_recreate("trace", "--task", str(c), *args)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(text, r.stderr)
        self.assertFalse((c / "trace.json").exists())

    @staticmethod
    def node(doc: dict, nid: str) -> dict | None:
        return next((n for n in doc["nodes"] if n["id"] == nid), None)

    @staticmethod
    def path_to(doc: dict, direction: str, nid: str) -> list[str] | None:
        return next((p["nodes"] for p in doc["paths"] if (p["direction"], p["to"]) == (direction, nid)), None)

    @staticmethod
    def unknown_kinds(doc: dict) -> list[str]:
        return sorted({u["kind"] for u in doc["unknowns"]})

    def test_an_outgoing_module_trace_reaches_each_import_with_its_shortest_path(self):
        doc = self.trace(self.desk(), "module", "src/main.ts")
        self.assertEqual(doc["seed"]["nodes"], [mod("src/main.ts")])
        self.assertEqual(self.path_to(doc, "outgoing", mod("src/disk.ts")),
                         [mod("src/main.ts"), mod("src/store.ts"), mod("src/disk.ts")])
        self.assertIsNone(self.node(doc, mod("src/view.ts")))
        self.assertEqual(doc["files"], ["src/disk.ts", "src/main.ts", "src/store.ts"])

    def test_an_edge_keeps_its_evidence_line(self):
        doc = self.trace(self.desk(), "module", "src/main.ts")
        edge = next(e for e in doc["edges"] if (e["from"], e["to"]) == (mod("src/main.ts"), mod("src/store.ts")))
        self.assertEqual((edge["kind"], edge["derived"]), ("import", False))
        self.assertEqual(edge["evidence"], [{"origin": "tree", "path": "src/main.ts", "line": 2}])

    def test_an_incoming_trace_reaches_each_importer_and_no_import(self):
        doc = self.trace(self.desk(), "module", "src/disk.ts", "--direction", "incoming", "--depth", "2")
        self.assertEqual(ids(doc["nodes"]), [mod("src/disk.ts"), mod("src/main.ts"), mod("src/store.ts")])

    def test_an_incoming_trace_reaches_the_sender_of_a_channel_that_an_importer_handles(self):
        doc = self.trace(self.desk(), "module", "src/store.ts", "--direction", "incoming")
        self.assertEqual(self.path_to(doc, "incoming", mod("src/preload.ts")),
                         [mod("src/store.ts"), mod("src/main.ts"), "ipc:notes:save", mod("src/preload.ts")])

    def test_both_is_the_union_of_the_two_directed_walks(self):
        doc = self.trace(self.desk(), "module", "src/store.ts", "--direction", "both")
        self.assertEqual(self.node(doc, mod("src/disk.ts"))["reached"], [{"direction": "outgoing", "hops": 1}])
        self.assertEqual(self.node(doc, mod("src/main.ts"))["reached"], [{"direction": "incoming", "hops": 1}])
        self.assertEqual(self.node(doc, mod("src/store.ts"))["reached"],
                         [{"direction": "incoming", "hops": 0}, {"direction": "outgoing", "hops": 0}])
        self.assertIsNone(self.node(doc, mod("src/view.ts")))

    def test_a_sender_reaches_the_handler_through_a_derived_channel_edge(self):
        doc = self.trace(self.desk(), "module", "src/preload.ts")
        self.assertEqual(self.path_to(doc, "outgoing", mod("src/store.ts")),
                         [mod("src/preload.ts"), "ipc:notes:save", mod("src/main.ts"), mod("src/store.ts")])
        served = next(e for e in doc["edges"] if e["kind"] == "ipc-served-by")
        self.assertEqual((served["from"], served["to"], served["derived"]), ("ipc:notes:save", mod("src/main.ts"), True))

    def test_an_incoming_channel_trace_names_the_sender_and_the_handler(self):
        doc = self.trace(self.desk(), "channel", "notes:save", "--direction", "incoming")
        self.assertEqual(doc["files"], ["src/main.ts", "src/preload.ts"])

    def test_a_module_seed_names_a_package_by_its_name(self):
        doc = self.trace(self.desk(), "module", "electron", "--direction", "incoming")
        self.assertEqual(doc["seed"]["nodes"], ["package:electron"])
        self.assertEqual(doc["files"], ["src/main.ts", "src/preload.ts"])

    def test_a_route_seed_names_the_module_of_its_route_row(self):
        c = self.prepared(self.desk(), "capabilities", "routes")
        doc = self.trace(c, "route", "/notes")
        self.assertEqual(doc["seed"]["nodes"], [mod("src/server.ts")])
        self.assertIsNotNone(doc["inputs"]["routes_sha256"])

    def test_an_api_seed_names_the_module_of_each_call_site(self):
        c = self.prepared(self.desk(), "endpoints")
        doc = self.trace(c, "api", "/api/notes", "--direction", "incoming")
        self.assertEqual(doc["seed"]["nodes"], [mod("src/api.ts")])
        self.assertEqual(doc["files"], ["src/api.ts", "src/view.ts"])

    def test_a_string_seed_names_each_module_whose_text_holds_it(self):
        doc = self.trace(self.desk(), "string", "NOTES_TABLE", "--direction", "incoming")
        self.assertEqual(doc["seed"]["nodes"], [mod("src/store.ts")])
        self.assertIsNotNone(doc["inputs"]["inventory_sha256"])

    def test_a_module_text_over_the_limit_is_an_unread_unknown(self):
        big = "export const pad = '" + "x" * (4 * 1024 * 1024) + "';\n"
        doc = self.trace(self.task({**DESK, "src/big.ts": big}), "string", "NOTES_TABLE")
        unread = [u for u in doc["unknowns"] if u["kind"] == "unread" and u["path"]]
        self.assertEqual([u["path"] for u in unread], ["src/big.ts"])

    def test_an_unresolved_import_of_a_reached_module_is_an_unknown(self):
        doc = self.trace(self.desk(), "module", "src/main.ts")
        rows = [u for u in doc["unknowns"] if u["kind"] == "unresolved"]
        self.assertEqual([(u["path"], u["line"]) for u in rows], [("src/store.ts", 2)])

    def test_an_incoming_trace_names_the_unresolved_imports_of_the_graph(self):
        doc = self.trace(self.desk(), "module", "src/disk.ts", "--direction", "incoming")
        self.assertIn("unresolved", self.unknown_kinds(doc))

    def test_the_depth_limit_stops_the_walk(self):
        doc = self.trace(self.desk(), "module", "src/main.ts", "--depth", "1")
        self.assertIsNotNone(self.node(doc, mod("src/store.ts")))
        self.assertIsNone(self.node(doc, mod("src/disk.ts")))

    def test_the_node_limit_stops_the_walk_and_says_so(self):
        doc = self.trace(self.desk(), "module", "src/main.ts", "--max-nodes", "2")
        self.assertEqual(len(doc["nodes"]), 2)
        self.assertTrue(doc["summary"]["truncated"])
        self.assertIn("truncated", self.unknown_kinds(doc))

    def test_pages_split_each_list_by_the_page_size(self):
        c = self.desk()
        first = self.page(c, "module", "src/main.ts", "--page-size", "2")
        second = self.page(c, "module", "src/main.ts", "--page-size", "2", "--page", "2")
        record = json.loads((c / "trace.json").read_text(encoding="utf-8"))
        self.assertEqual(first["nodes"] + second["nodes"], record["nodes"][:4])
        self.assertEqual(first["pages"], (len(record["edges"]) + 1) // 2)
        self.assertEqual(second["totals"]["nodes"], len(record["nodes"]))

    def test_a_page_after_the_last_page_is_refused(self):
        self.refused(self.desk(), "after the last page", "--kind", "module", "--seed", "src/disk.ts", "--page", "9")

    def test_a_second_run_writes_the_same_record(self):
        c = self.desk()
        self.assertEqual(self.trace(c, "module", "src/main.ts"), self.trace(c, "module", "src/main.ts"))

    def test_a_seed_that_names_no_node_is_refused(self):
        self.refused(self.desk(), "names no node", "--kind", "channel", "--seed", "notes:load")

    def test_an_empty_seed_is_refused(self):
        self.refused(self.desk(), "--seed", "--kind", "module", "--seed", "")

    def test_a_seed_with_a_line_break_is_refused(self):
        self.refused(self.desk(), "--seed", "--kind", "string", "--seed", "a\nb")

    def test_a_seed_over_the_length_limit_is_refused(self):
        self.refused(self.desk(), "--seed", "--kind", "string", "--seed", "x" * 513)

    def test_a_depth_out_of_range_is_refused(self):
        self.refused(self.desk(), "--depth", "--kind", "module", "--seed", "src/main.ts", "--depth", "0")

    def test_a_page_size_over_the_limit_is_refused(self):
        self.refused(self.desk(), "--page-size", "--kind", "module", "--seed", "src/main.ts", "--page-size", "1001")

    def test_a_task_without_an_app_graph_is_refused(self):
        app = write_files(self.tmp / "bare", DESK)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.refused(c, "recreate app-graph", "--kind", "module", "--seed", "src/main.ts")

    def test_an_app_graph_changed_after_its_record_is_refused(self):
        c = self.desk()
        path = c / "app-graph.json"
        path.write_text(path.read_text(encoding="utf-8").replace("src/disk.ts", "src/disc.ts"), encoding="utf-8")
        self.refused(c, "changed after", "--kind", "module", "--seed", "src/main.ts")

    def test_a_damaged_app_graph_is_refused(self):
        c = self.desk()
        bind(c, c / "app-graph.json", {"schema_version": 1, "nodes": "none"})
        self.refused(c, "damaged", "--kind", "module", "--seed", "src/main.ts")

    def test_a_route_seed_without_a_route_record_is_refused(self):
        self.refused(self.desk(), "recreate routes", "--kind", "route", "--seed", "/notes")

    def test_a_string_seed_over_a_changed_source_file_is_refused(self):
        c = self.desk()
        target = c / "quarantine" / "src" / "src" / "disk.ts"
        target.chmod(0o600)
        target.write_text("export const read = 2;\n", encoding="utf-8")
        self.refused(c, "differs from its inventory", "--kind", "string", "--seed", "NOTES_TABLE")

    def test_edits_split_the_trace_files_out_of_their_capability(self):
        c = self.prepared(self.task(FOLDER), "capabilities")
        doc = self.trace(c, "module", "src/notes/save.ts", "--edits")
        edits = json.loads((c / "trace-edits.json").read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(edits, "capability-edits"), [])
        self.assertEqual(doc["edits"]["count"], 1)
        part = edits["edits"][0]["parts"][0]
        self.assertEqual(part["files"], ["src/notes/disk.ts", "src/notes/save.ts", "src/notes/store.ts"])
        r = self.run_recreate("curate", "--task", str(c), "--edits", str(c / "trace-edits.json"))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_a_run_without_edits_deletes_the_earlier_edits_file(self):
        c = self.prepared(self.task(FOLDER), "capabilities")
        self.trace(c, "module", "src/notes/save.ts", "--edits")
        doc = self.trace(c, "module", "src/notes/save.ts")
        self.assertIsNone(doc["edits"])
        self.assertFalse((c / "trace-edits.json").exists())

    def test_a_capability_that_the_trace_holds_whole_gets_no_edit(self):
        c = self.prepared(self.desk(), "capabilities")
        doc = self.trace(c, "module", "src/disk.ts", "--edits")
        self.assertIsNone(doc["edits"])
        self.assertFalse((c / "trace-edits.json").exists())

    def test_edits_without_a_capability_list_are_refused(self):
        self.refused(self.desk(), "recreate capabilities", "--kind", "module", "--seed", "src/main.ts", "--edits")

    def test_the_summary_names_the_record(self):
        c = self.desk()
        r = self.run_recreate("trace", "--task", str(c), "--kind", "module", "--seed", "src/main.ts")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["artifact"], str(c / "trace.json"))
        self.assertIn("recreate trace:", r.stderr)
