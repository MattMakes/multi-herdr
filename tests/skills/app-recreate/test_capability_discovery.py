from __future__ import annotations

import json
import unittest
from pathlib import Path

from base import RecreateTestCase, write_files

from intakelib.recreate import capabilities as capabilities_mod
from intakelib.recreate import tokenizer

MANIFEST = {"name": "tool", "bin": {"tool": "src/cli.ts"}, "main": "src/index.ts", "scripts": {"build": "tsc -p ."}}
LAYERED = {
    "package.json": json.dumps(MANIFEST),
    "vitest.config.ts": "export const config = { test: {} };\nexport default config;\n",
    "src/cli.ts": "import { connect } from './application/adb/connect';\n"
                  "program.command('sync').action(connect);\nprogram.command(\"push\");\n"
                  "export const main = () => program.parse();\n",
    "src/index.ts": "export { start } from './adb/server';\n",
    "src/adb/server.ts": "export const start = async (port) => port;\n",
    "src/domain/adb/session.ts": "export const openSession = (id) => id;\nexport const SESSION_LIMIT = 4;\n",
    "src/application/adb/connect.ts": "import { openSession } from '../../domain/adb/session';\n"
                                      "export function connect() { return openSession(1); }\n",
    "src/domain/kuna/address.ts": "export const parseAddress = (s: string) => s.trim();\n",
    "src/application/kuna/send.ts": "import { parseAddress } from '../../domain/kuna/address';\n"
                                    "export const send = (a) => parseAddress(a);\n",
    "src/domain/shared/ids.ts": "export function newId() { return 1; }\n",
    "docs/guide.js": "export const guide = 1;\n",
    "scripts/release.js": "export const release = () => 0;\n",
    "tests/adb.test.ts": "import { parseAddress } from '../src/domain/kuna/address';\n",
    "tests/kuna.test.ts": "import { start } from '../src/adb/server';\n",
}
EMPTY_DEPENDS = "depends_on is empty: no import graph has run for this task."


def by_id(doc: dict) -> dict[str, dict]:
    return {c["capability_id"]: c for c in doc["capabilities"]}


def placed(cap: dict) -> dict[str, str]:
    return {p["path"]: p["rule"] for p in cap["placements"]}


class CapabilityDiscoveryTest(RecreateTestCase):
    def acquired(self, files: dict[str, str] = LAYERED) -> Path:
        app = write_files(self.tmp / "app", files)
        return Path(self.ok("acquire", str(app))["task_dir"])

    def listed(self, c: Path) -> dict:
        r = self.run_recreate("capabilities", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "capability-list"), [])
        return doc

    def test_a_layered_subfolder_goes_to_the_feature_of_its_name(self):
        caps = by_id(self.listed(self.acquired()))
        adb = caps["adb"]
        self.assertEqual(placed(adb), {"src/adb/server.ts": "folder", "src/application/adb/connect.ts": "layer",
                                       "src/domain/adb/session.ts": "layer"})
        self.assertEqual(placed(caps["kuna"]), {"src/application/kuna/send.ts": "layer",
                                                "src/domain/kuna/address.ts": "layer"})
        self.assertEqual(placed(caps["domain"]), {"src/domain/shared/ids.ts": "folder"})
        self.assertNotIn("application", caps)

    def test_each_capability_has_a_kind_and_a_default_decision(self):
        caps = by_id(self.listed(self.acquired()))
        kinds = {cid: cap["kind"] for cid, cap in caps.items()}
        self.assertEqual(kinds, {"adb": "feature", "kuna": "feature", "entry-points": "entry", "domain": "support",
                                 "docs": "docs", "scripts": "tooling", "vitest-config": "tooling"})
        for cap in caps.values():
            offered = cap["kind"] in ("feature", "entry")
            self.assertEqual(cap["decision"], "pending" if offered else "later", cap["capability_id"])
            self.assertEqual(cap["decision_source"], "default")

    def test_the_entry_capability_lists_declared_entries_and_subcommands(self):
        entry = by_id(self.listed(self.acquired()))["entry-points"]
        self.assertEqual(placed(entry), {"src/cli.ts": "entry", "src/index.ts": "entry"})
        text = "\n".join(entry["behaviors"])
        for needle in ("`tool`", "`tool sync`", "`tool push`", "`src/index.ts`", "`build`"):
            self.assertIn(needle, text)

    def test_exported_arrow_functions_and_constants_are_named(self):
        doc = self.listed(self.acquired())
        behaviors = [b for cap in doc["capabilities"] for b in cap["behaviors"]]
        self.assertEqual([b for b in behaviors if "no named definition" in b], [])
        session = next(b for b in by_id(doc)["adb"]["behaviors"] if "session.ts" in b)
        self.assertIn("SESSION_LIMIT", session)
        self.assertIn("openSession", session)

    def test_tokenizer_exports_skip_strings_and_comments(self):
        text = ("export const a = () => 1;\nexport let b = 2;\nexport async function c() {}\n"
                "// export const hidden = 1\nconst s = 'export const quoted = 1';\nexport default class D {}\n")
        self.assertEqual(tokenizer.exports("typescript", text), ["D", "a", "b", "c"])
        self.assertEqual(tokenizer.exports("python", "X = 1\n"), [])

    def test_tokenizer_finds_subcommands(self):
        js = "program.command('sync');\nswitch (cmd) { case \"status\": break; }\n// .command('gone')\n"
        self.assertEqual(tokenizer.subcommands("javascript", js), ["status", "sync"])
        py = "sub = p.add_subparsers()\nsub.add_parser('init')\n"
        self.assertEqual(tokenizer.subcommands("python", py), ["init"])

    def test_test_only_edges_make_no_dependency_and_no_cycle(self):
        c = self.acquired()
        self.listed(c)
        r = self.run_recreate("graph", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "import-graph"), [])
        self.assertEqual(doc["units"]["cycles"], [])
        test_only = {(e["from"], e["to"]) for e in doc["units"]["test_only_edges"]}
        self.assertEqual(test_only, {("adb", "kuna"), ("kuna", "adb")})
        edges = {(e["from"], e["to"]) for e in doc["units"]["edges"]}
        self.assertIn(("entry-points", "adb"), edges)
        self.assertFalse(edges & test_only)
        caps = by_id(json.loads((c / "capabilities.json").read_text(encoding="utf-8")))
        self.assertEqual(caps["adb"]["depends_on"], [])
        self.assertEqual(caps["entry-points"]["depends_on"], ["adb"])

    def test_graph_removes_the_stale_empty_depends_unknown(self):
        c = self.acquired()
        self.assertIn(EMPTY_DEPENDS, self.listed(c)["unknowns"])
        self.assertEqual(self.run_recreate("graph", "--task", str(c)).returncode, 0)
        doc = json.loads((c / "capabilities.json").read_text(encoding="utf-8"))
        self.assertNotIn(EMPTY_DEPENDS, doc["unknowns"])

    def test_stdout_is_a_short_summary_and_json_is_the_artifact(self):
        c = self.acquired()
        for command, artifact in (("capabilities", "capabilities.json"), ("graph", "graph.json")):
            r = self.run_recreate(command, "--task", str(c))
            self.assertEqual(r.returncode, 0, r.stderr)
            self.assertLessEqual(len(r.stdout.splitlines()), 40)
            self.assertEqual(json.loads(r.stdout)["artifact"], str(c / artifact))
            full = self.run_recreate(command, "--task", str(c), "--json")
            self.assertEqual(json.loads(full.stdout), json.loads((c / artifact).read_text(encoding="utf-8")))

    def test_capabilities_summary_stays_short_for_many_capabilities(self):
        files = {f"src/f{i:03d}/m.py": f"def f{i}():\n    return {i}\n" for i in range(120)}
        c = self.acquired(files)
        r = self.run_recreate("capabilities", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertLessEqual(len(r.stdout.splitlines()), 40)
        self.assertEqual(json.loads(r.stdout)["capabilities"], 120)


class SubmoduleUnknownTest(unittest.TestCase):
    def inventory(self, coverage: dict) -> dict:
        return {"coverage": {"unread": [], "skipped": [], **coverage}, "roles": {}}

    def test_empty_submodule_folders_become_a_global_unknown(self):
        out = capabilities_mod.global_unknowns(self.inventory({"submodules": ["third_party/a", "third_party/b"]}),
                                               ["x.py"])
        self.assertEqual([u for u in out if "submodule" in u],
                         ["2 empty submodule folder(s) hold no code, so their code is not analysed."])

    def test_an_absent_or_empty_submodule_list_adds_nothing(self):
        for coverage in ({}, {"submodules": []}):
            out = capabilities_mod.global_unknowns(self.inventory(coverage), ["x.py"])
            self.assertEqual([u for u in out if "submodule" in u], [], coverage)


class CurateTest(RecreateTestCase):
    def listed_task(self) -> Path:
        app = write_files(self.tmp / "app", LAYERED)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.assertEqual(self.run_recreate("capabilities", "--task", str(c)).returncode, 0)
        return c

    def curate(self, c: Path, edits: dict) -> tuple[int, str]:
        path = self.tmp / "edits.json"
        path.write_text(json.dumps(edits), encoding="utf-8")
        r = self.run_recreate("curate", "--task", str(c), "--edits", str(path))
        return r.returncode, r.stderr

    def caps(self, c: Path) -> dict:
        return json.loads((c / "capabilities.json").read_text(encoding="utf-8"))

    def test_curate_merges_splits_renames_drops_and_sets(self):
        c = self.listed_task()
        edits = {"schema_version": 1, "author": "intake-analyst", "edits": [
            {"op": "merge", "capability_id": "adb", "from": ["kuna"]},
            {"op": "split", "capability_id": "adb", "parts": [
                {"capability_id": "adb-session", "files": ["src/domain/adb/session.ts"], "title": "Sessions"}]},
            {"op": "rename", "capability_id": "domain", "to": "shared-ids"},
            {"op": "drop", "capability_id": "scripts", "by": "operator-review"},
            {"op": "set", "capability_id": "docs", "kind": "feature", "summary": "The user guide."},
        ]}
        code, err = self.curate(c, edits)
        self.assertEqual(code, 0, err)
        doc = self.caps(c)
        self.assertEqual(self.schema_errors(doc, "capability-list"), [])
        caps = by_id(doc)
        self.assertEqual(sorted(caps), ["adb", "adb-session", "docs", "entry-points", "shared-ids", "vitest-config"])
        self.assertIn("src/domain/kuna/address.ts", caps["adb"]["evidence_files"])
        self.assertNotIn("src/domain/adb/session.ts", caps["adb"]["evidence_files"])
        self.assertEqual(placed(caps["adb-session"]), {"src/domain/adb/session.ts": "curate"})
        self.assertEqual(caps["adb-session"]["title"], "Sessions")
        self.assertEqual((caps["docs"]["kind"], caps["docs"]["decision"]), ("feature", "pending"))
        self.assertEqual(caps["docs"]["summary"], "The user guide.")
        self.assertEqual(caps["shared-ids"]["kind"], "support")
        who = [(e["op"], e["capability_id"], e["by"]) for e in doc["curation"]]
        self.assertEqual(who, [("merge", "adb", "intake-analyst"), ("split", "adb", "intake-analyst"),
                               ("rename", "domain", "intake-analyst"), ("drop", "scripts", "operator-review"),
                               ("set", "docs", "intake-analyst")])
        self.assertIn(EMPTY_DEPENDS, doc["unknowns"])

    def test_curate_refuses_a_bad_edit_and_changes_nothing(self):
        c = self.listed_task()
        before = (c / "capabilities.json").read_bytes()
        bad = [
            {"op": "drop", "capability_id": "nope"},
            {"op": "rename", "capability_id": "adb", "to": "kuna"},
            {"op": "merge", "capability_id": "adb", "from": ["adb"]},
            {"op": "split", "capability_id": "adb", "parts": [{"capability_id": "x", "files": ["src/cli.ts"]}]},
            {"op": "set", "capability_id": "adb"},
            {"op": "set", "capability_id": "adb", "kind": "library"},
        ]
        for edit in bad:
            code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst", "edits": [edit]})
            self.assertEqual(code, 2, edit)
            self.assertIn("recreate curate: refused", err)
            self.assertEqual((c / "capabilities.json").read_bytes(), before, edit)

    def test_curate_refuses_after_gate1_is_approved(self):
        c = self.listed_task()
        manifest = json.loads((c / "task.json").read_text(encoding="utf-8"))
        manifest["gate1"] = "approved"
        (c / "task.json").write_text(json.dumps(manifest), encoding="utf-8")
        before = (c / "capabilities.json").read_bytes()
        code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst",
                                    "edits": [{"op": "drop", "capability_id": "docs"}]})
        self.assertEqual(code, 2)
        self.assertIn("GATE 1", err)
        self.assertEqual((c / "capabilities.json").read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
