from __future__ import annotations

import argparse
import io
import json
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

from base import RecreateTestCase, bind, write_files

PIPELINE = (
    "const base = 10;\n"
    "function add(a, b) { return a + b; }\n"
    "function total(items) {\n"
    "  let sum = base;\n"
    "  for (const item of items) { sum = add(sum, item); }\n"
    "  return sum;\n"
    "}\n"
    "const twice = (x) => add(x, x);\n"
    "export function main() { const r = total([1, 2]); return twice(r); }\n"
)


def by_name(doc: dict, section: str, name: str) -> list[dict]:
    return [row for row in doc[section] if row["name"] == name]


def one(doc: dict, section: str, name: str) -> dict:
    rows = by_name(doc, section, name)
    if len(rows) != 1:
        raise AssertionError(f"{len(rows)} {section} named {name}")
    return rows[0]


def calls_of(doc: dict, callee: str) -> list[dict]:
    return [c for c in doc["calls"] if c["callee"] == callee]


class FlowTest(RecreateTestCase):
    def acquired(self, files: dict[str, str]) -> Path:
        app = write_files(self.tmp / f"app-{len(list(self.tmp.glob('app-*')))}", files)
        return Path(self.ok("acquire", str(app))["task_dir"])

    def flow(self, c: Path, *extra: str) -> dict:
        r = self.run_recreate("flow", "--task", str(c), "--json", *extra)
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "flow"), [])
        self.assertEqual(json.loads((c / "flow.json").read_text(encoding="utf-8")), doc)
        return doc

    def traced(self, text: str, path: str = "web/app.mjs") -> dict:
        return self.flow(self.acquired({path: text}))

    def refused(self, c: Path, *extra: str) -> str:
        r = self.run_recreate("flow", "--task", str(c), *extra)
        self.assertEqual(r.returncode, 2, r.stderr)
        return r.stderr

    def in_process(self, c: Path) -> int:
        from intakelib.recreate import cmd_flow

        args = argparse.Namespace(task=str(c), file=None, name=None, json=False)
        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            return cmd_flow.run(args)


class NormalCaseTest(FlowTest):
    def test_calls_resolve_to_their_functions_and_list_the_callers(self):
        doc = self.traced(PIPELINE)
        add = one(doc, "functions", "add")
        self.assertEqual(sorted(add["callers"]), sorted(c["id"] for c in calls_of(doc, "add")))
        self.assertEqual(len(add["callers"]), 2)
        self.assertTrue(add["callers_complete"])
        self.assertTrue(all(c["target"] == add["id"] and c["reason"] is None for c in calls_of(doc, "add")))
        self.assertEqual(one(doc, "functions", "twice")["kind"], "arrow")
        self.assertEqual(calls_of(doc, "twice")[0]["target"], one(doc, "functions", "twice")["id"])

    def test_a_parameter_gets_its_values_from_each_known_caller(self):
        doc = self.traced(PIPELINE)
        a = one(doc, "bindings", "a")
        self.assertEqual(a["kind"], "param")
        self.assertEqual({s["via"] for s in a["sources"]}, {"argument"})
        self.assertEqual(sorted(s["ref"] for s in a["sources"]),
                         sorted([one(doc, "bindings", "sum")["id"], one(doc, "bindings", "x")["id"]]))
        self.assertEqual(a["gaps"], [])

    def test_a_variable_lists_where_its_value_comes_from_and_where_it_goes(self):
        doc = self.traced(PIPELINE)
        total, add = one(doc, "functions", "total"), calls_of(doc, "add")
        loop_call = next(c for c in add if c["in"] == total["id"])
        s = one(doc, "bindings", "sum")
        self.assertEqual([(x["via"], x["kind"]) for x in s["sources"]], [("init", "binding"), ("assign", "call")])
        self.assertEqual(s["sources"][0]["ref"], one(doc, "bindings", "base")["id"])
        self.assertEqual(s["sources"][1]["ref"], loop_call["id"])
        kinds = [(u["kind"], u.get("ref"), u.get("index")) for u in s["uses"]]
        self.assertIn(("argument", loop_call["id"], 0), kinds)
        self.assertIn(("returned", total["id"], None), kinds)
        self.assertEqual(one(doc, "bindings", "item")["sources"][0]["via"], "iteration")

    def test_returns_and_captures_of_each_function(self):
        doc = self.traced(PIPELINE)
        self.assertEqual(one(doc, "functions", "add")["returns"][0]["kind"], "expression")
        self.assertEqual(sorted(one(doc, "functions", "add")["returns"][0]["reads"]),
                         sorted([one(doc, "bindings", "a")["id"], one(doc, "bindings", "b")["id"]]))
        self.assertEqual(one(doc, "functions", "twice")["returns"][0]["kind"], "call")
        self.assertEqual(one(doc, "functions", "total")["captures"],
                         sorted([one(doc, "bindings", "base")["id"], one(doc, "bindings", "add")["id"]]))

    def test_an_exported_function_has_unknown_callers(self):
        doc = self.traced(PIPELINE)
        self.assertTrue(one(doc, "bindings", "main")["exported"])
        self.assertFalse(one(doc, "functions", "main")["callers_complete"])
        self.assertEqual(doc["files"], [{"path": "web/app.mjs", "mode": "esm"}])

    def test_a_closure_that_writes_an_outer_variable_is_a_source_of_it(self):
        doc = self.traced("export function counter() {\n  let count = 0;\n"
                          "  return () => { count += 1; return count; };\n}\n")
        count = one(doc, "bindings", "count")
        inner = next(f for f in doc["functions"] if f["kind"] == "arrow")
        self.assertEqual(inner["captures"], [count["id"]])
        self.assertEqual([s["via"] for s in count["sources"]], ["init", "compound"])
        self.assertEqual(one(doc, "functions", "counter")["returns"][0], {"kind": "function", "line": 3, "ref": inner["id"]})

    def test_a_shadowing_name_never_links_to_the_outer_binding(self):
        doc = self.traced("export function outer() {\n  let x = 1;\n  { let x = 2; use(x); }\n  return x;\n}\n")
        inner, outer = sorted(by_name(doc, "bindings", "x"), key=lambda b: b["line"], reverse=True)
        self.assertEqual([u["kind"] for u in inner["uses"]], ["argument"])
        self.assertEqual([u["kind"] for u in outer["uses"]], ["returned"])
        self.assertEqual(calls_of(doc, "use")[0]["reason"], "global")
        self.assertEqual(doc["globals"], [{"file": "web/app.mjs", "name": "use", "uses": 1}])

    def test_a_name_with_several_values_or_a_parameter_gives_no_target(self):
        doc = self.traced("let f = function () { return 1; };\nf = () => 2;\nf();\n"
                          "export function run(cb) { cb(); return obj.method(); }\n")
        self.assertEqual((calls_of(doc, "f")[0]["target"], calls_of(doc, "f")[0]["reason"]), (None, "several-values"))
        self.assertEqual(calls_of(doc, "cb")[0]["reason"], "parameter")
        self.assertEqual(calls_of(doc, "obj.method")[0]["reason"], "member")
        self.assertIn("unknown-callers", one(doc, "bindings", "cb")["gaps"])

    def test_an_alias_and_an_immediate_call_resolve(self):
        doc = self.traced("const f = () => 1;\nconst g = f;\ng();\n(function () { return 2; })();\n")
        self.assertEqual(calls_of(doc, "g")[0]["target"], one(doc, "functions", "f")["id"])
        iife = next(c for c in doc["calls"] if c["kind"] == "iife")
        fn = next(f for f in doc["functions"] if f["id"] == iife["target"])
        self.assertTrue(fn["callers_complete"])
        self.assertFalse(one(doc, "functions", "f")["callers_complete"])

    def test_a_return_before_a_line_break_returns_nothing(self):
        doc = self.traced("export function early() {\n  return\n  base;\n}\n")
        self.assertEqual(one(doc, "functions", "early")["returns"], [{"kind": "none", "line": 2}])

    def test_imports_patterns_labels_and_keys_are_not_references(self):
        doc = self.traced('import def, { a as b } from "./lib.mjs";\n'
                          "const { p: [q], ...rest } = def;\n"
                          "const o = { b: q, k() { return rest; } };\n"
                          "loop: for (const v of b) { if (v) break loop; }\n")
        self.assertEqual(one(doc, "bindings", "b")["sources"][0],
                         {"kind": "import", "line": 1, "module": "./lib.mjs", "name": "a", "via": "import"})
        self.assertEqual([s["via"] for s in one(doc, "bindings", "q")["sources"]], ["destructure"])
        self.assertEqual(one(doc, "functions", "k")["kind"], "method")
        self.assertEqual(doc["globals"], [])
        self.assertEqual([u["kind"] for u in one(doc, "bindings", "b")["uses"]], ["iterated"])

    def test_keyword_names_as_keys_and_imported_names_are_read(self):
        doc = self.traced('import { from, to } from "./range.mjs";\n'
                          "export const box = { class: from, function: to };\n")
        self.assertEqual(doc["unread"], [])
        self.assertEqual([s["module"] for s in one(doc, "bindings", "from")["sources"]], ["./range.mjs"])
        self.assertEqual(doc["functions"], [])

    def test_a_script_file_marks_its_top_level_names(self):
        doc = self.traced("function f() { return 1; }\nf();\n", path="web/page.js")
        self.assertEqual(doc["files"][0]["mode"], "script")
        self.assertEqual(one(doc, "bindings", "f")["gaps"], ["shared-top-level"])
        call = calls_of(doc, "f")[0]
        self.assertEqual((call["target"], call["reason"]), (one(doc, "functions", "f")["id"], "shared-top-level"))

    def test_name_prints_the_bindings_and_functions_of_that_name(self):
        c = self.acquired({"web/app.mjs": PIPELINE})
        r = self.run_recreate("flow", "--task", str(c), "--name", "add")
        self.assertEqual(r.returncode, 0, r.stderr)
        answer = json.loads(r.stdout)
        self.assertEqual([b["kind"] for b in answer["bindings"]], ["function"])
        self.assertEqual(len(answer["functions"][0]["callers"]), 2)
        self.assertIn("recreate flow: 1 files", r.stderr)

    def test_the_summary_names_the_record(self):
        c = self.acquired({"web/app.mjs": PIPELINE, "docs/readme.md": "text\n"})
        r = self.run_recreate("flow", "--task", str(c))
        self.assertEqual(r.returncode, 0, r.stderr)
        brief = json.loads(r.stdout)
        self.assertEqual((brief["artifact"], brief["files"], brief["unknowns"]), (str(c / "flow.json"), 1, 0))


class UnknownTest(FlowTest):
    def test_each_dynamic_form_is_an_unknown_at_its_place(self):
        doc = self.traced("export function run(obj, key, name) {\n  obj[key](1);\n"
                          "  import(name);\n  new Function(name);\n  setTimeout(\"tick()\", 1);\n"
                          "  return `a${key}`;\n}\n"
                          "export function ev(code) { eval(code); }\n"
                          "function args() { return arguments[0]; }\nwith (scope) { args(); }\n")
        forms = {(u["form"], u["line"]) for u in doc["unknowns"]}
        self.assertEqual(forms, {("computed-call", 2), ("dynamic-import", 3), ("function-constructor", 4),
                                 ("string-timer", 5), ("template", 6), ("eval", 8), ("arguments", 9),
                                 ("with", 10)})
        run = one(doc, "functions", "run")["id"]
        self.assertTrue(all(u["in"] == run for u in doc["unknowns"] if u["line"] < 8))

    def test_names_after_a_direct_eval_in_the_same_function_are_dynamic(self):
        doc = self.traced("export function run(code) {\n  eval(code);\n  return helper();\n}\n"
                          "function helper() { return 1; }\n")
        self.assertEqual(calls_of(doc, "helper")[0]["reason"], "dynamic")
        self.assertEqual(one(doc, "functions", "helper")["callers"], [])

    def test_eval_and_with_make_the_visible_names_incomplete(self):
        doc = self.traced("let outside = 1;\nexport function f(v) {\n  eval(v);\n  return outside;\n}\n"
                          "export function g() {\n  let x = 1;\n  with (o) { x = 2; }\n  return x;\n}\n")
        self.assertIn("eval", one(doc, "bindings", "outside")["gaps"])
        self.assertIn("eval", one(doc, "bindings", "v")["gaps"])
        x = one(doc, "bindings", "x")
        self.assertIn("with", x["gaps"])
        self.assertEqual([u["kind"] for u in x["uses"]], ["returned"])
        self.assertEqual([s["via"] for s in x["sources"]], ["init"])

    def test_arguments_makes_the_parameters_incomplete(self):
        doc = self.traced("function f(a) { return arguments[0]; }\nf(1);\n")
        self.assertIn("arguments", one(doc, "bindings", "a")["gaps"])

    def test_a_literal_dynamic_import_is_a_call_and_not_an_unknown(self):
        doc = self.traced('const m = import("./m.mjs");\n')
        self.assertEqual(doc["unknowns"], [])
        self.assertEqual(calls_of(doc, "import")[0]["reason"], "import")


class UnreadTest(FlowTest):
    def test_typescript_and_jsx_files_are_unread_with_a_reason(self):
        c = self.acquired({"web/a.ts": "export const a = 1;\n", "web/b.jsx": "export const v = () =>\n  <div>x</div>;\n",
                           "web/c.mjs": "export const c = 1;\n"})
        doc = self.flow(c)
        self.assertEqual(doc["unread"], [{"path": "web/a.ts", "reason": "typescript", "line": None},
                                         {"path": "web/b.jsx", "reason": "jsx", "line": 2}])
        self.assertEqual([f["path"] for f in doc["files"]], ["web/c.mjs"])

    def test_a_bracket_that_does_not_close_is_unread(self):
        doc = self.traced("export function f() {\n  return (1;\n}\n")
        self.assertEqual(doc["unread"][0]["reason"], "unbalanced")
        self.assertEqual(doc["functions"], [])

    def test_nesting_deeper_than_the_limit_is_unread(self):
        doc = self.traced("export const x = " + "[" * 65 + "]" * 65 + ";\n")
        self.assertEqual(doc["unread"][0]["reason"], "nesting")

    def test_a_pattern_the_analysis_cannot_read_is_unread(self):
        doc = self.traced("export function f() {\n  const [a.b] = c;\n}\n")
        self.assertEqual((doc["unread"][0]["reason"], doc["unread"][0]["line"]), ("unsupported", 2))
        self.assertEqual(doc["bindings"], [])

    def test_a_file_over_the_size_limit_is_unread(self):
        from intakelib.recreate import flow

        c = self.acquired({"web/big.mjs": "export const big = 1;\n" * 20})
        with mock.patch.object(flow, "MAX_FILE_BYTES", 64):
            self.assertEqual(self.in_process(c), 0)
        doc = json.loads((c / "flow.json").read_text(encoding="utf-8"))
        self.assertEqual(doc["unread"], [{"path": "web/big.mjs", "reason": "too-large", "line": None}])

    def test_a_file_over_the_work_budget_is_unread(self):
        from intakelib.recreate import flow

        c = self.acquired({"web/a.mjs": PIPELINE})
        with mock.patch.object(flow, "WORK_PER_TOKEN", 0), mock.patch.object(flow, "WORK_FLOOR", 10):
            self.assertEqual(self.in_process(c), 0)
        doc = json.loads((c / "flow.json").read_text(encoding="utf-8"))
        self.assertEqual(doc["unread"][0]["reason"], "work-limit")

    def test_a_linked_quarantine_folder_is_not_read(self):
        import os

        c = self.acquired({"web/a.mjs": PIPELINE})
        moved = self.tmp / "moved-quarantine"
        (c / "quarantine").rename(moved)
        os.symlink(moved, c / "quarantine")
        doc = self.flow(c)
        self.assertEqual(doc["unread"], [{"path": "web/a.mjs", "reason": "not-readable", "line": None}])


class RefusalTest(FlowTest):
    def test_a_folder_that_is_not_a_task_is_refused(self):
        self.refused(self.tmp)

    def test_a_path_that_is_not_a_javascript_file_of_the_inventory_is_refused(self):
        c = self.acquired({"web/a.mjs": PIPELINE, "tool/b.py": "X = 1\n"})
        self.assertIn("tool/b.py is not a JavaScript file", self.refused(c, "--file", "tool/b.py"))
        self.assertIn("web/none.mjs is not a JavaScript file", self.refused(c, "--file", "web/none.mjs"))
        self.assertFalse((c / "flow.json").exists())

    def test_file_limits_the_run_to_the_named_paths(self):
        c = self.acquired({"web/a.mjs": PIPELINE, "web/b.mjs": "export const b = 1;\n"})
        doc = self.flow(c, "--file", "web/b.mjs")
        self.assertEqual([f["path"] for f in doc["files"]], ["web/b.mjs"])

    def test_a_source_that_changed_after_acquire_is_refused(self):
        c = self.acquired({"web/a.mjs": PIPELINE})
        target = c / "quarantine" / "src" / "web" / "a.mjs"
        target.chmod(0o600)
        target.write_text("export const changed = 1;\n", encoding="utf-8")
        self.assertIn("web/a.mjs in the quarantine differs from its inventory record", self.refused(c))
        self.assertFalse((c / "flow.json").exists())

    def test_an_inventory_changed_after_its_authority_entry_is_refused(self):
        c = self.acquired({"web/a.mjs": PIPELINE})
        inventory = c / "inventory.json"
        inventory.chmod(0o600)
        inventory.write_text(inventory.read_text(encoding="utf-8").replace("web/a.mjs", "web/z.mjs"), encoding="utf-8")
        self.assertIn("inventory.json", self.refused(c))
        self.assertFalse((c / "flow.json").exists())

    def test_a_damaged_inventory_is_refused(self):
        c = self.acquired({"web/a.mjs": PIPELINE})
        bind(c, c / "inventory.json", b"{\"files\": [")
        self.assertIn("is not a valid inventory", self.refused(c))
        bind(c, c / "inventory.json", {"files": "none"})
        self.assertIn("is not a valid inventory", self.refused(c))

    def test_a_record_over_the_row_limit_is_refused(self):
        from intakelib.recreate import flow
        from intakelib.task import TaskError

        c = self.acquired({"web/a.mjs": PIPELINE})
        with mock.patch.object(flow, "MAX_ROWS", 5), self.assertRaisesRegex(TaskError, "over the limit of 5"):
            self.in_process(c)
        self.assertFalse((c / "flow.json").exists())

    def test_a_flow_record_changed_after_its_authority_entry_is_refused_by_a_reader(self):
        from intakelib.recreate import authority, state

        c = self.acquired({"web/a.mjs": PIPELINE})
        self.flow(c)
        t = state.load(str(c))
        authority.check(t, c / "flow.json")
        record = c / "flow.json"
        record.chmod(0o600)
        record.write_text(record.read_text(encoding="utf-8").replace("add", "sub"), encoding="utf-8")
        with self.assertRaisesRegex(authority.AuthorityRefused, "flow.json"):
            authority.check(t, record)

    def test_a_record_that_fails_its_schema_is_an_internal_error_and_is_not_written(self):
        from intakelib.recreate import cmd_flow, flow

        c = self.acquired({"web/a.mjs": PIPELINE})
        real = flow.analyze
        with mock.patch.object(cmd_flow.flow, "analyze", lambda *a: {**real(*a), "extra": 1}):
            self.assertEqual(self.in_process(c), 1)
        self.assertFalse((c / "flow.json").exists())


if __name__ == "__main__":
    unittest.main()
