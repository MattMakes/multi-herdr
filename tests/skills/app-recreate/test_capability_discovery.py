from __future__ import annotations

import json
import re
import shutil
import subprocess
import sys
import unittest
from pathlib import Path

from base import RECREATE, RecreateTestCase, bind, operator_decision, write_files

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
        self.assertLessEqual(len(r.stdout), 2000)
        out = json.loads(r.stdout)
        self.assertEqual(out["capabilities"], 120)
        self.assertEqual(len(out["offered_for_build"]), 31)
        self.assertEqual(out["offered_for_build"][-1], "and 90 more")

    def test_a_broken_manifest_is_a_global_unknown_of_the_list(self):
        c = self.acquired({"src/app/main.py": "def main():\n    return 0\n", "composer.json": "{ not json",
                           "pom.xml": "<project><dependencies>"})
        doc = self.listed(c)
        for manifest in ("composer.json", "pom.xml"):
            named = [u for u in doc["unknowns"] if f"`{manifest}`" in u]
            self.assertEqual(len(named), 1, doc["unknowns"])
            self.assertIn("licence", named[0])


RULES_UNKNOWN = "The behavior rules are not authored: the behaviors list static evidence only."
CLEAN_ID = re.compile(r"^u-[0-9a-f]{12}$")


class CapabilityIdentityTest(RecreateTestCase):
    def ids(self, files: dict, name: str = "app") -> dict:
        app = write_files(self.tmp / name, files)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        r = self.run_recreate("capabilities", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "capability-list"), [])
        return by_id(doc)

    def test_ids_do_not_change_when_an_unrelated_folder_appears(self):
        billing = {"src/billing/invoice.py": "def total():\n    return 1\n",
                   "src/billing/pay.py": "def pay():\n    return 2\n"}
        before = self.ids(billing, "one")
        after = self.ids({**billing, "src/auth/login.py": "def login():\n    return 3\n"}, "two")
        self.assertEqual(sorted(before), ["billing"])
        self.assertEqual(sorted(after), ["auth", "billing"])

    def test_clashing_folder_names_get_distinct_ids(self):
        caps = self.ids({"src/foo_bar/a.py": "def a():\n    return 1\n", "src/foo-bar/b.py": "def b():\n    return 2\n"})
        self.assertEqual(len(caps), 2)
        for cap in caps.values():
            self.assertEqual(len(cap["placements"]), 1, cap["capability_id"])
            self.assertTrue(cap["capability_id"].startswith("foo-bar-"), cap["capability_id"])

    def test_a_folder_named_like_a_generated_id_keeps_its_own_capability(self):
        third = capabilities_mod.id_map({"foo_bar", "foo-bar"})["foo_bar"]
        caps = self.ids({"src/foo_bar/a.py": "def a():\n    return 1\n", "src/foo-bar/b.py": "def b():\n    return 2\n",
                         f"src/{third}/c.py": "def c():\n    return 3\n"})
        self.assertEqual(len(caps), 3, sorted(caps))
        held = sorted(p["path"] for cap in caps.values() for p in cap["placements"])
        self.assertEqual(held, sorted(["src/foo-bar/b.py", f"src/{third}/c.py", "src/foo_bar/a.py"]))
        for cap in caps.values():
            self.assertEqual(len(cap["placements"]), 1, cap["capability_id"])

    def test_generated_ids_are_unique_for_names_that_chain_collisions(self):
        first = capabilities_mod.id_map({"foo_bar", "foo-bar"})
        names = {"foo_bar", "foo-bar", *first.values()}
        ids = capabilities_mod.id_map(names)
        self.assertEqual(len(set(ids.values())), len(names), ids)

    def test_a_new_folder_that_collides_changes_the_id_and_the_list_says_so(self):
        old = {"src/foo_bar/a.py": "def a():\n    return 1\n"}
        self.assertEqual(sorted(self.ids(old, "one")), ["foo-bar"])
        app = write_files(self.tmp / "two", {**old, "src/foo-bar/b.py": "def b():\n    return 2\n"})
        c = Path(self.ok("acquire", str(app))["task_dir"])
        r = self.run_recreate("capabilities", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertNotIn("foo-bar", by_id(doc))
        named = [u for u in doc["unknowns"] if "foo_bar" in u and "foo-bar" in u]
        self.assertEqual(len(named), 1, doc["unknowns"])
        for cid in by_id(doc):
            self.assertIn(cid, named[0])
        self.assertIn("--map", named[0])

    def test_reserved_ids_are_never_generated(self):
        from intakelib.recreate import capabilities
        self.assertEqual(capabilities.RESERVED_IDS, {"scaffold", "standin"})
        files = {"src/scaffold/a.py": "def a():\n    return 1\n", "src/standin/b.py": "def b():\n    return 2\n",
                 "src/entry-points/dispatch.py": "def dispatch():\n    return 3\n"}
        caps = self.ids(files, "plain")
        self.assertEqual(sorted(caps), ["entry-points-module", "scaffold-module", "standin-module"])
        declared = {**files, "package.json": json.dumps({"name": "x", "bin": {"x": "bin/x.js"}}),
                    "bin/x.js": "export const run = () => 1;\n"}
        caps = self.ids(declared, "declared")
        self.assertEqual(placed(caps["entry-points"]), {"bin/x.js": "entry"})
        self.assertEqual(placed(caps["entry-points-module"]), {"src/entry-points/dispatch.py": "folder"})

    def test_python_and_cargo_entries_resolve_to_their_files(self):
        caps = self.ids({
            "pyproject.toml": "[project]\nname = \"myapp\"\n[project.scripts]\nmyapp = \"myapp.cli:main\"\n"
                              "ghost = \"myapp.ghost:main\"\n",
            "src/myapp/cli.py": "def main():\n    return 0\n",
            "src/myapp/core.py": "def work():\n    return 1\n",
            "tool/Cargo.toml": "[package]\nname = \"tool\"\n[[bin]]\nname = \"tool\"\n",
            "tool/src/main.rs": "fn main() {}\n",
        })
        entry = caps["entry-points"]
        self.assertEqual(placed(entry), {"src/myapp/cli.py": "entry", "tool/src/main.rs": "entry"})
        r = self.run_recreate("capabilities", "--task", str(next((self.state / "app-recreate" / "contaminated")
                                                                   .iterdir())), "--json")
        unknowns = json.loads(r.stdout)["unknowns"]
        self.assertTrue([u for u in unknowns if "`ghost`" in u and "no file" in u], unknowns)

    def test_an_entry_file_that_is_not_source_is_named_as_unplaced(self):
        manifest = {"name": "tool", "bin": {"tool": "bin/tool"}, "main": "dist/index.js"}
        app = write_files(self.tmp / "npm", {"package.json": json.dumps(manifest),
                                             "bin/tool": "#!/usr/bin/env node\nrequire('../dist/index.js');\n",
                                             "dist/index.js": "module.exports = function run() {};\n",
                                             "src/app/run.js": "export const run = () => 1;\n"})
        c = Path(self.ok("acquire", str(app))["task_dir"])
        r = self.run_recreate("capabilities", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(placed(by_id(doc)["entry-points"]), {})
        for target, role in (("bin/tool", "unknown"), ("dist/index.js", "generated")):
            rows = [u for u in doc["unknowns"] if f"`{target}`" in u]
            self.assertEqual(len(rows), 1, doc["unknowns"])
            self.assertIn(role, rows[0])

    def test_a_name_match_is_only_candidate_test_evidence(self):
        caps = self.ids(LAYERED)
        for cid in ("adb", "kuna"):
            self.assertTrue([u for u in caps[cid]["unknowns"] if "by name only" in u], caps[cid]["unknowns"])
            self.assertFalse([c for c in caps[cid]["acceptance_criteria"] if "outside test" in c])

    def test_static_behaviors_carry_the_unauthored_rules_unknown(self):
        caps = self.ids(LAYERED)
        for cap in caps.values():
            self.assertIn(RULES_UNKNOWN, cap["unknowns"], cap["capability_id"])

    def test_each_capability_has_a_clean_id_and_the_map_is_in_the_authority_root(self):
        from intakelib.recreate import capabilities, state

        caps = self.ids(LAYERED)
        clean = {cid: cap["clean_id"] for cid, cap in caps.items()}
        base = self.state / "app-recreate"
        task_id = next((base / "contaminated").iterdir()).name
        namer = capabilities.clean_namer(state.id_secret(state.load(str(base / "contaminated" / task_id))))
        for cid, value in clean.items():
            self.assertRegex(value, CLEAN_ID)
            self.assertEqual(value, namer(cid))
        self.assertEqual(len(set(clean.values())), len(clean))
        mapping = json.loads((base / "authority" / task_id / "capability-ids.json").read_text(encoding="utf-8"))
        self.assertEqual(mapping["ids"], {v: k for k, v in clean.items()})
        for side in ("contaminated", "drafts", "clean"):
            self.assertFalse(list((base / side / task_id).rglob("capability-ids.json")), side)
        c = base / "contaminated" / task_id
        again = by_id(json.loads(self.run_recreate("capabilities", "--task", str(c), "--json").stdout))
        self.assertEqual({cid: cap["clean_id"] for cid, cap in again.items()}, clean)

    def test_the_summary_counts_each_decision(self):
        app = write_files(self.tmp / "app", LAYERED)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        r = self.run_recreate("capabilities", "--task", str(c))
        self.assertNotIn("every decision pending", r.stderr)
        self.assertIn("3 pending", r.stderr)
        self.assertIn("4 later", r.stderr)


class SubmoduleUnknownTest(unittest.TestCase):
    def inventory(self, coverage: dict) -> dict:
        return {"source": {"kind": "local"}, "coverage": {"unread": [], "skipped": [], **coverage}, "roles": {}}

    def test_empty_submodule_folders_become_a_global_unknown(self):
        out = capabilities_mod.global_unknowns(self.inventory({"submodules": ["third_party/a", "third_party/b"]}),
                                               ["x.py"])
        self.assertEqual([u for u in out if "submodule" in u],
                         ["2 empty submodule folder(s) hold no code, so their code is not analysed."])

    def test_an_absent_or_empty_submodule_list_adds_nothing(self):
        for coverage in ({}, {"submodules": []}):
            out = capabilities_mod.global_unknowns(self.inventory(coverage), ["x.py"])
            self.assertEqual([u for u in out if "submodule" in u], [], coverage)


class CurateCase(RecreateTestCase):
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

    def approve(self, c: Path) -> subprocess.CompletedProcess:
        self.assertEqual(self.run_recreate("graph", "--task", str(c)).returncode, 0)
        out = self.ok("triage", "--task", str(c))
        packet = json.loads((c / "gate1-packet.json").read_text(encoding="utf-8"))
        decision = {"proceed": True, "destination_path": str(self.tmp / "internal"),
                    "dependency_policy": "stdlib-only", "packet_sha256": out["packet_sha256"],
                    "acknowledged_findings": packet["security"]["acknowledge"],
                    "capabilities": {x["capability_id"]: "build" for x in packet["capabilities"]}}
        path = self.tmp / "decision.json"
        path.write_text(json.dumps(decision), encoding="utf-8")
        return self.run_recreate("gate1", "--task", str(c), "--decision", str(path))


class CurateTest(CurateCase):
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
        r = self.approve(c)
        self.assertEqual(r.returncode, 0, r.stderr)
        before = (c / "capabilities.json").read_bytes()
        code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst",
                                    "edits": [{"op": "drop", "capability_id": "docs"}]})
        self.assertEqual(code, 2)
        self.assertIn("GATE 1", err)
        self.assertEqual((c / "capabilities.json").read_bytes(), before)

    def test_curate_trusts_the_operator_decision_and_not_a_changed_task_file(self):
        c = self.listed_task()
        self.assertEqual(self.approve(c).returncode, 0)
        manifest = json.loads((c / "task.json").read_text(encoding="utf-8"))
        manifest.update(phase="capabilities", gate1=None)
        (c / "task.json").write_text(json.dumps(manifest), encoding="utf-8")
        before = (c / "capabilities.json").read_bytes()
        code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst",
                                    "edits": [{"op": "drop", "capability_id": "docs"}]})
        self.assertEqual(code, 2, err)
        self.assertEqual((c / "capabilities.json").read_bytes(), before)

    def test_curate_refuses_while_the_operator_root_holds_a_decision(self):
        c = self.listed_task()
        operator_decision(c, {"proceed": False})
        before = (c / "capabilities.json").read_bytes()
        code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst",
                                    "edits": [{"op": "drop", "capability_id": "docs"}]})
        self.assertEqual(code, 2, err)
        self.assertIn("GATE 1", err)
        self.assertEqual((c / "capabilities.json").read_bytes(), before)

    def test_capabilities_refuses_a_changed_task_file_and_does_not_record_it(self):
        app = write_files(self.tmp / "app", LAYERED)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        manifest = json.loads((c / "task.json").read_text(encoding="utf-8"))
        manifest["web"] = {"origin": "https://changed.example.invalid", "allowed_origins": []}
        (c / "task.json").write_text(json.dumps(manifest), encoding="utf-8")
        r = self.run_recreate("capabilities", "--task", str(c))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertFalse((c / "capabilities.json").exists())

    def interrupted(self, c: Path) -> None:
        from unittest import mock
        from intakelib.recreate import authority, state

        t = state.load(str(c))
        path = c / "capabilities.json"
        doc = authority.trusted(t, path).doc
        doc["capabilities"][0]["title"] = "Interrupted title"
        real = authority._replace
        calls = []

        def stop_second(place, body):
            calls.append(place)
            if len(calls) == 2:
                raise OSError("interrupted")
            real(place, body)

        with mock.patch.object(authority, "_replace", stop_second), self.assertRaises(OSError):
            authority.record(t, path, doc)
        with self.assertRaises(authority.AuthorityRefused) as caught:
            authority.check(t, path)
        self.assertIn("interrupted", str(caught.exception))

    def assert_recorded(self, c: Path) -> None:
        from intakelib.recreate import authority, state

        authority.check(state.load(str(c)), c / "capabilities.json")

    def test_curate_and_capabilities_complete_an_interrupted_record(self):
        rename = {"schema_version": 1, "author": "intake-analyst",
                  "edits": [{"op": "rename", "capability_id": "kuna", "to": "wallet"}]}
        for step in ("curate", "capabilities"):
            with self.subTest(step=step):
                c = self.listed_task()
                code, err = self.curate(c, rename)
                self.assertEqual(code, 0, err)
                self.interrupted(c)
                if step == "curate":
                    code, err = self.curate(c, {**rename, "edits": [
                        {"op": "set", "capability_id": "wallet", "title": "Wallet"}]})
                    self.assertEqual(code, 0, err)
                else:
                    r = self.run_recreate("capabilities", "--task", str(c))
                    self.assertEqual(r.returncode, 0, r.stderr)
                self.assert_recorded(c)
                self.assertIn("wallet", by_id(self.caps(c)))
                shutil.rmtree(self.tmp / "app")

    def test_capabilities_again_keeps_the_curated_list(self):
        c = self.listed_task()
        code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst",
                                    "edits": [{"op": "set", "capability_id": "adb", "title": "Device bridge"}]})
        self.assertEqual(code, 0, err)
        before = (c / "capabilities.json").read_bytes()
        r = self.run_recreate("capabilities", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual((c / "capabilities.json").read_bytes(), before)
        self.assertEqual(by_id(json.loads(r.stdout))["adb"]["title"], "Device bridge")
        self.assertIn("curat", r.stderr)


RECEIPTS = {
    "src/billing/invoice.py": "def total(lines):\n    return sum(lines)\n",
    "src/billing/receipt.py": "def render(total):\n    return '<img src=\"logo.png\">' + str(total)\n",
    "assets/logo.png": b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\x0dIHDR" + (4).to_bytes(4, "big") + (4).to_bytes(4, "big"),
    "tests/test_billing.py": "from src.billing.invoice import total\n\ndef test_total():\n    assert total([1]) == 1\n",
}
GWT = "Given a cart with 2 lines, when the total runs, then it returns the sum of the lines."


class CurateRulesTest(CurateCase):
    def edits(self, *edits: dict) -> dict:
        return {"schema_version": 1, "author": "intake-analyst", "edits": list(edits)}

    def receipts_task(self) -> Path:
        app = write_files(self.tmp / "receipts", RECEIPTS)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.assertEqual(self.run_recreate("capabilities", "--task", str(c)).returncode, 0)
        return c

    def test_a_split_moves_the_asset_need_and_keeps_test_evidence(self):
        c = self.receipts_task()
        self.assertEqual(by_id(self.caps(c))["billing"]["asset_slots"], ["image/assets/logo.png"])
        code, err = self.curate(c, self.edits({"op": "split", "capability_id": "billing", "parts": [
            {"capability_id": "receipts", "files": ["src/billing/receipt.py"]}]}))
        self.assertEqual(code, 0, err)
        caps = by_id(self.caps(c))
        self.assertEqual(caps["receipts"]["asset_slots"], ["image/assets/logo.png"])
        self.assertEqual(caps["billing"]["asset_slots"], [])
        self.assertIn("tests/test_billing.py", caps["receipts"]["evidence_files"])
        self.assertTrue([u for u in caps["receipts"]["unknowns"] if "by name only" in u])
        self.assertRegex(caps["receipts"]["clean_id"], CLEAN_ID)
        self.assertNotEqual(caps["receipts"]["clean_id"], caps["billing"]["clean_id"])

    def test_an_id_that_a_renamed_capability_held_is_not_given_again(self):
        c = self.receipts_task()
        rename = {"op": "rename", "capability_id": "billing", "to": "invoices"}
        reuse = {"op": "split", "capability_id": "invoices", "parts": [
            {"capability_id": "billing", "files": ["src/billing/receipt.py"]}]}
        before = (c / "capabilities.json").read_bytes()
        code, err = self.curate(c, self.edits(rename, reuse))
        self.assertEqual(code, 2, err)
        self.assertIn("clean id", err)
        self.assertEqual((c / "capabilities.json").read_bytes(), before)
        code, err = self.curate(c, self.edits(rename))
        self.assertEqual(code, 0, err)
        code, err = self.curate(c, self.edits(reuse))
        self.assertEqual(code, 2, err)
        self.assertIn("clean id", err)
        ids = [cap["clean_id"] for cap in self.caps(c)["capabilities"]]
        self.assertEqual(len(ids), len(set(ids)))

    def test_a_split_after_rules_asks_for_new_rules_and_updates_the_summary(self):
        c = self.receipts_task()
        rules = {"op": "rules", "capability_id": "billing", "behaviors": [GWT],
                 "acceptance_criteria": ["The total of an empty cart is 0."]}
        split = {"op": "split", "capability_id": "billing", "parts": [
            {"capability_id": "receipts", "files": ["src/billing/receipt.py"]}]}
        code, err = self.curate(c, self.edits(rules, split))
        self.assertEqual(code, 0, err)
        caps = by_id(self.caps(c))
        for cid in ("billing", "receipts"):
            self.assertIn(RULES_UNKNOWN, caps[cid]["unknowns"], cid)
        self.assertIn("receipts", caps["billing"]["summary"])
        self.assertIn("1 of its", caps["billing"]["summary"])
        self.assertNotIn(GWT, caps["billing"]["behaviors"])
        self.assertNotIn("The total of an empty cart is 0.", caps["billing"]["acceptance_criteria"])
        self.assertEqual(caps["billing"]["acceptance_criteria"], capabilities_mod.criteria(caps["billing"]["title"]))
        code, err = self.curate(c, self.edits({**split, "parts": [
            {"capability_id": "totals", "files": ["src/billing/invoice.py"]}]}))
        self.assertEqual(code, 2, err)

    def test_a_split_that_empties_its_source_is_refused(self):
        c = self.receipts_task()
        code, err = self.curate(c, self.edits({"op": "split", "capability_id": "billing", "parts": [
            {"capability_id": "a", "files": ["src/billing/invoice.py"]},
            {"capability_id": "b", "files": ["src/billing/receipt.py"]}]}))
        self.assertEqual(code, 2)
        self.assertIn("every file", err)

    def test_rules_replace_static_behaviors_and_clear_the_unknown(self):
        c = self.receipts_task()
        edit = {"op": "rules", "capability_id": "billing", "behaviors": [GWT],
                "acceptance_criteria": ["The total of an empty cart is 0."]}
        code, err = self.curate(c, self.edits(edit))
        self.assertEqual(code, 0, err)
        billing = by_id(self.caps(c))["billing"]
        self.assertEqual(billing["behaviors"], [GWT])
        self.assertEqual(billing["acceptance_criteria"], ["The total of an empty cart is 0."])
        self.assertNotIn(RULES_UNKNOWN, billing["unknowns"])
        self.assertEqual(billing["unknowns"], [])
        bad = {**edit, "behaviors": ["The total is the sum."]}
        code, err = self.curate(c, self.edits(bad))
        self.assertEqual(code, 2)
        self.assertIn("Given", err)

    def test_reserved_ids_cannot_be_given_by_an_edit(self):
        c = self.listed_task()
        for cid in ("scaffold", "standin", "entry-points"):
            code, err = self.curate(c, self.edits({"op": "rename", "capability_id": "adb", "to": cid}))
            self.assertEqual(code, 2, cid)
            self.assertIn("reserved", err)

    def test_an_edit_field_of_another_operation_is_refused(self):
        c = self.listed_task()
        before = (c / "capabilities.json").read_bytes()
        code, err = self.curate(c, self.edits({"op": "rename", "capability_id": "adb", "to": "adb2", "title": "X"}))
        self.assertEqual(code, 2)
        self.assertIn("title", err)
        self.assertEqual((c / "capabilities.json").read_bytes(), before)

    def test_ambiguous_edit_files_are_refused(self):
        c = self.listed_task()
        path = self.tmp / "raw.json"
        raws = [b'{"schema_version": 1, "author": "a", "author": "b", "edits": [{"op": "drop", "capability_id": "docs"}]}',
                b'{"schema_version": 1, "author": "\xff", "edits": [{"op": "drop", "capability_id": "docs"}]}',
                b'{"schema_version": true, "author": "a", "edits": [{"op": "drop", "capability_id": "docs"}]}',
                b'{"schema_version": 1.0, "author": "a", "edits": [{"op": "drop", "capability_id": "docs"}]}']
        for raw in raws:
            path.write_bytes(raw)
            r = self.run_recreate("curate", "--task", str(c), "--edits", str(path))
            self.assertEqual(r.returncode, 2, raw)

    def test_a_batch_with_a_bad_edit_changes_nothing(self):
        c = self.listed_task()
        before = (c / "capabilities.json").read_bytes()
        code, _ = self.curate(c, self.edits({"op": "drop", "capability_id": "docs"},
                                            {"op": "drop", "capability_id": "nope"}))
        self.assertEqual(code, 2)
        self.assertEqual((c / "capabilities.json").read_bytes(), before)

    def test_curate_clears_the_dependencies_that_a_graph_wrote(self):
        c = self.listed_task()
        self.assertEqual(self.run_recreate("graph", "--task", str(c)).returncode, 0)
        self.assertEqual(by_id(self.caps(c))["entry-points"]["depends_on"], ["adb"])
        code, err = self.curate(c, self.edits({"op": "set", "capability_id": "docs", "title": "Guide"}))
        self.assertEqual(code, 0, err)
        doc = self.caps(c)
        self.assertEqual(by_id(doc)["entry-points"]["depends_on"], [])
        self.assertIn(EMPTY_DEPENDS, doc["unknowns"])

    def test_parallel_curations_keep_every_edit(self):
        c = self.listed_task()
        targets = ["adb", "kuna", "domain", "docs", "scripts", "vitest-config"]
        procs = []
        for i, cid in enumerate(targets):
            path = self.tmp / f"edit-{i}.json"
            path.write_text(json.dumps(self.edits({"op": "set", "capability_id": cid, "summary": f"Summary {i}."})),
                            encoding="utf-8")
            procs.append(subprocess.Popen([sys.executable, "-I", "-B", str(RECREATE), "curate", "--task", str(c),
                                           "--edits", str(path)], env=self.child_env(),
                                          stdout=subprocess.PIPE, stderr=subprocess.PIPE))
        for p in procs:
            p.communicate(timeout=120)
            self.assertEqual(p.returncode, 0)
        caps = by_id(self.caps(c))
        self.assertEqual({cid: caps[cid]["summary"] for cid in targets},
                         {cid: f"Summary {i}." for i, cid in enumerate(targets)})
        self.assertEqual(len(self.caps(c)["curation"]), len(targets))

    def test_a_curation_after_triage_makes_gate1_refuse_the_packet(self):
        c = self.listed_task()
        r = self.run_recreate("triage", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr + r.stdout)
        code, err = self.curate(c, self.edits({"op": "set", "capability_id": "adb", "title": "Changed"}))
        self.assertEqual(code, 0, err)
        decision = {"proceed": True, "destination_path": str(self.tmp / "internal"),
                    "dependency_policy": "stdlib-only",
                    "capabilities": {cid: "build" for cid in by_id(self.caps(c))}}
        path = self.tmp / "decision.json"
        path.write_text(json.dumps(decision), encoding="utf-8")
        r = self.run_recreate("gate1", "--task", str(c), "--decision", str(path))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("triage again", r.stderr)


class WebTaskTest(CurateCase):
    ORIGIN = "https://shop.example.invalid"

    def web_task(self) -> Path:
        r = self.run_recreate("acquire", self.ORIGIN, "--web", "--allow-origin", self.ORIGIN)
        self.assertEqual(r.returncode, 0, r.stderr)
        return Path(json.loads(r.stdout)["task_dir"])

    def test_a_web_origin_starts_a_task_with_no_source(self):
        c = self.web_task()
        manifest = json.loads((c / "task.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["web"], {"origin": self.ORIGIN, "allowed_origins": [self.ORIGIN]})
        inv = json.loads((c / "inventory.json").read_text(encoding="utf-8"))
        self.assertEqual(self.schema_errors(inv, "app-inventory"), [])
        self.assertEqual((inv["source"]["kind"], inv["files"]), ("web", []))
        doc = self.listed(c)
        self.assertEqual(doc["capabilities"], [])
        self.assertEqual(doc["target"]["kind"], "web")
        self.assertTrue([u for u in doc["unknowns"] if "no source" in u], doc["unknowns"])

    def listed(self, c: Path) -> dict:
        r = self.run_recreate("capabilities", "--task", str(c), "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "capability-list"), [])
        return doc

    def test_the_origin_must_be_in_the_allowlist(self):
        for args in (["--web"], ["--web", "--allow-origin", "https://other.example.invalid"],
                     ["--web", "--allow-origin", "ftp://shop.example.invalid"]):
            r = self.run_recreate("acquire", self.ORIGIN, *args)
            self.assertEqual(r.returncode, 2, args)

    def capture(self, c: Path, run: str, recorded: bool = True, **over) -> Path:
        doc = {"capture_id": run, "task_id": c.name, "created": "2026-01-01T00:00:00Z", "source": "live",
               "origins": [], "redaction": {"redacted": True, "count": 0, "kinds": {}}, "navigations": [],
               "dom": [], "console": [], "storage": {"seeded": None, "snapshots": []}, "http": [],
               "websocket": [], "screenshots": [], "scripts": [], "routes": {"discovered": [], "reached": []},
               "coverage_unknowns": [], "excluded": 0, "dropped": 0, **over}
        path = c / "runs" / run / "capture.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(doc), encoding="utf-8")
        return bind(c, path, path.read_bytes()) if recorded else path

    def test_a_capture_that_is_not_a_valid_record_of_this_task_is_refused(self):
        c = self.web_task()
        self.listed(c)
        bad = {"w-1000000000000000": "{}", "w-2000000000000000": None, "w-3000000000000000": None,
               "w-4000000000000000": '{"capture_id": 1, "capture_id": 2}', "w-5000000000000000": None,
               "w-6000000000000000": None}
        self.capture(c, "w-2000000000000000", task_id="20260101-000000-aaaaaa")
        self.capture(c, "w-3000000000000000", capture_id="w-ffffffffffffffff")
        self.capture(c, "w-5000000000000000", recorded=False)
        changed = self.capture(c, "w-6000000000000000")
        changed.write_text(changed.read_text(encoding="utf-8").replace('"excluded": 0', '"excluded": 1'),
                           encoding="utf-8")
        for cid, text in bad.items():
            path = c / "runs" / cid / "capture.json"
            path.parent.mkdir(parents=True, exist_ok=True)
            if text is not None:
                path.write_text(text, encoding="utf-8")
        before = (c / "capabilities.json").read_bytes()
        for cid in bad:
            with self.subTest(capture=cid):
                add = {"op": "add", "capability_id": "checkout", "captures": [cid]}
                code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst", "edits": [add]})
                self.assertEqual(code, 2, err)
                self.assertIn("capture", err)
                self.assertEqual((c / "capabilities.json").read_bytes(), before)

    def test_an_analyst_adds_a_capability_from_a_capture(self):
        c = self.web_task()
        self.listed(c)
        self.capture(c, "w-0123456789abcdef")
        add = {"op": "add", "capability_id": "checkout", "title": "Checkout", "summary": "Pays for a cart.",
               "captures": ["w-0123456789abcdef"]}
        code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst", "edits": [add]})
        self.assertEqual(code, 0, err)
        cap = by_id(self.caps(c))["checkout"]
        self.assertEqual(cap["evidence_files"], ["runs/w-0123456789abcdef/capture.json"])
        self.assertEqual(cap["decision"], "pending")
        self.assertIn(RULES_UNKNOWN, cap["unknowns"])
        missing = {**add, "capability_id": "other", "captures": ["w-ffffffffffffffff"]}
        code, err = self.curate(c, {"schema_version": 1, "author": "intake-analyst", "edits": [missing]})
        self.assertEqual(code, 2)
        self.assertIn("capture", err)


if __name__ == "__main__":
    unittest.main()
