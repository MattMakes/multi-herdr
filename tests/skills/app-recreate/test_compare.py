from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
import time
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))

from base import RECREATE, RecreateTestCase, write_files  # noqa: E402


def clean(cid: str) -> str:
    return "u-" + hashlib.sha256(cid.encode()).hexdigest()[:12]


def capability(cid: str, behaviors: list[str], unknowns: list[str] | None = None, title: str | None = None) -> dict:
    return {
        "capability_id": cid,
        "clean_id": clean(cid),
        "title": title or cid.replace("-", " ").title(),
        "summary": f"The {cid} capability.",
        "behaviors": behaviors,
        "acceptance_criteria": [f"{cid} works"],
        "depends_on": [],
        "evidence_files": ["src/main.py"],
        "unknowns": unknowns or [],
        "asset_slots": [],
        "decision": "pending",
    }


def capabilities(count: int) -> list[dict]:
    return [capability(f"c-{n}", []) for n in range(count)]


def cpu_seconds(work) -> float:
    runs = []
    for _ in range(3):
        start = time.process_time()
        work()
        runs.append(time.process_time() - start)
    return min(runs)


def capability_list(kind: str, name: str, caps: list[dict], commit: str | None = None) -> dict:
    target = {"kind": kind, "name": name}
    if commit:
        target["source"] = {"kind": "git", "commit": commit}
    return {"schema_version": 1, "target": target, "unknowns": [], "capabilities": caps}


OUTSIDE = capability_list("repo", "outside-app", [
    capability("export-csv", ["Writes one row per record.", "Quotes fields that hold a comma."]),
    capability("login", ["Rejects an empty password.", "Locks the account after 5 failures."]),
    capability("search", ["Matches titles case-insensitively."]),
    capability("sync", ["Retries 3 times."], unknowns=["The retry delay is not observed."]),
    capability("themes", ["Offers a dark theme."]),
], commit="a" * 40)

INSIDE = capability_list("internal", "inside-app", [
    capability("audit-log", ["Records each login."]),
    capability("login", ["  locks the ACCOUNT after 5 failures. ", "Rejects an empty password."]),
    capability("search", ["Matches titles exactly."]),
    capability("sync", ["Retries 3 times."]),
    capability("themes", ["Offers a dark theme."]),
])


APP_A = {
    "billing/invoice.py": "def total(items):\n    return sum(items) + 0\n",
    "billing/tax.py": "RATE = 2\n",
    "cli/main.py": "from billing import invoice\n",
}
APP_B = {
    "search/index.py": "def find(term):\n    return [term]\n",
    "search/rank.py": "WEIGHT = 3\n",
    "web/server.py": "from search import index\n",
}


class CompareTest(RecreateTestCase):
    def write(self, name: str, data) -> Path:
        path = self.tmp / name
        text = data if isinstance(data, str) else json.dumps(data)
        path.write_text(text, encoding="utf-8")
        return path

    def compare(self, *extra: str, outside=OUTSIDE, inside=INSIDE):
        return self.run_recreate("compare", str(self.write("outside.json", outside)),
                                 str(self.write("inside.json", inside)), *extra)

    def test_groups_are_exact_and_sorted(self) -> None:
        r = self.compare()
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(self.schema_errors(doc, "capability-compare"), [])
        self.assertEqual([c["capability_id"] for c in doc["only_outside"]], ["export-csv"])
        self.assertEqual([c["capability_id"] for c in doc["only_inside"]], ["audit-log"])
        self.assertEqual([(c["outside_id"], c["inside_id"], c["status"]) for c in doc["in_both"]], [
            ("login", "login", "unchanged"),
            ("search", "search", "unknown_coverage"),
            ("sync", "sync", "unknown_coverage"),
            ("themes", "themes", "unchanged"),
        ])
        self.assertEqual(doc["counts"], {"only_outside": 1, "only_inside": 1, "in_both": 4,
                                         "unchanged": 2, "changed": 0, "unknown_coverage": 2})
        self.assertEqual(doc["outside"], {"kind": "repo", "name": "outside-app", "commit": "a" * 40})
        self.assertEqual(doc["inside"], {"kind": "internal", "name": "inside-app", "commit": None})

    def test_matched_item_names_the_rules_that_differ(self) -> None:
        doc = json.loads(self.compare().stdout)
        search = next(c for c in doc["in_both"] if c["outside_id"] == "search")
        self.assertEqual(search["behaviors_added"], ["Matches titles case-insensitively."])
        self.assertEqual(search["behaviors_removed"], ["Matches titles exactly."])
        login = next(c for c in doc["in_both"] if c["outside_id"] == "login")
        self.assertEqual((login["behaviors_added"], login["behaviors_removed"]), ([], []))

    def test_output_is_deterministic_and_summary_goes_to_stderr(self) -> None:
        shuffled = dict(OUTSIDE, capabilities=list(reversed(OUTSIDE["capabilities"])))
        first = self.compare()
        second = self.compare(outside=shuffled)
        self.assertEqual((first.returncode, second.returncode), (0, 0))
        self.assertEqual(first.stdout, second.stdout)
        self.assertIn("1 only outside, 1 only inside, 4 in both", first.stderr)
        self.assertIn("2 unchanged, 0 changed, 2 unknown coverage", first.stderr)

    def test_empty_behaviors_on_one_side_is_unknown_coverage(self) -> None:
        inside = capability_list("internal", "inside-app", [capability("search", [])])
        outside = capability_list("repo", "outside-app", [capability("search", ["Matches titles."])])
        doc = json.loads(self.compare(outside=outside, inside=inside).stdout)
        self.assertEqual(doc["in_both"][0]["status"], "unknown_coverage")

    def test_map_matches_outside_ids_to_internal_ids(self) -> None:
        inside = capability_list("internal", "inside-app", [
            capability("csv-out", ["Writes one row per record.", "Quotes fields that hold a comma."]),
            capability("login", ["Rejects an empty password.", "Locks the account after 5 failures."]),
        ])
        mapping = self.write("map.json", {"export-csv": "csv-out", "retired": "gone"})
        r = self.compare("--map", str(mapping), inside=inside)
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(doc["only_inside"], [])
        self.assertEqual(sorted(c["capability_id"] for c in doc["only_outside"]), ["search", "sync", "themes"])
        self.assertIn({"outside_id": "export-csv", "inside_id": "csv-out", "title": "Export Csv",
                       "status": "unchanged", "behaviors_added": [], "behaviors_removed": []}, doc["in_both"])
        self.assertEqual(doc["unused_mappings"], [{"outside_id": "retired", "inside_id": "gone"}])

    def test_map_that_joins_two_outside_ids_to_one_internal_id_is_refused(self) -> None:
        mapping = self.write("map.json", {"export-csv": "login"})
        r = self.compare("--map", str(mapping))
        self.assertEqual(r.returncode, 2)
        self.assertIn("login", r.stderr)
        self.assertEqual(r.stdout, "")

    def test_bad_map_file_is_refused(self) -> None:
        for bad in ('["export-csv"]', '{"export-csv": 3}', '{"Export CSV": "x"}', "{nope"):
            with self.subTest(bad=bad):
                r = self.compare("--map", str(self.write("map.json", bad)))
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("map.json", r.stderr)

    def test_invalid_capability_list_is_refused_with_exit_2(self) -> None:
        missing_field = capability_list("repo", "outside-app", [{"capability_id": "login"}])
        duplicate = capability_list("repo", "outside-app", [capability("login", []), capability("login", [])])
        cases = {"schema": missing_field, "duplicate": duplicate, "json": "{not json", "array": "[]"}
        for name, bad in cases.items():
            with self.subTest(case=name):
                r = self.compare(outside=bad)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("outside.json", r.stderr)
                self.assertEqual(r.stdout, "")
        r = self.run_recreate("compare", str(self.tmp / "absent.json"), str(self.write("inside.json", INSIDE)))
        self.assertEqual(r.returncode, 2)
        self.assertIn("absent.json", r.stderr)

    def test_out_selection_is_not_an_option(self) -> None:
        packet_path = self.tmp / "gate1" / "selection.json"
        r = self.compare("--out-selection", str(packet_path))
        self.assertEqual(r.returncode, 2)
        self.assertIn("--out-selection", r.stderr)
        self.assertEqual(r.stdout, "")
        self.assertFalse(packet_path.exists())
        self.assertFalse(packet_path.parent.exists())

    def test_summary_names_the_capabilities_that_are_only_outside(self) -> None:
        r = self.compare()
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("only outside: export-csv", r.stderr)

    def test_revisions_of_the_outside_app_report_changed_rules(self) -> None:
        old = capability_list("repo", "outside-app", [capability("search", ["Matches titles exactly."])], "b" * 40)
        new = capability_list("repo", "outside-app", [capability("search", ["Matches titles case-insensitively."])],
                              "a" * 40)
        r = self.compare(outside=new, inside=old)
        self.assertEqual(r.returncode, 0, r.stderr)
        search = json.loads(r.stdout)["in_both"][0]
        self.assertEqual(search["status"], "changed")
        self.assertEqual(search["behaviors_added"], ["Matches titles case-insensitively."])

    def test_unauthored_rules_on_either_side_are_unknown_coverage(self) -> None:
        unauthored = ["The behavior rules are not authored."]
        for old_unknowns, new_unknowns, new_text in (
            (unauthored, [], "Matches titles case-insensitively."),
            ([], unauthored, "Matches titles case-insensitively."),
            (unauthored, unauthored, "Matches titles exactly."),
        ):
            with self.subTest(old=old_unknowns, new=new_unknowns, text=new_text):
                old = capability_list("repo", "outside-app", [
                    capability("search", ["Matches titles exactly."], unknowns=old_unknowns)], "b" * 40)
                new = capability_list("repo", "outside-app", [
                    capability("search", [new_text], unknowns=new_unknowns)], "a" * 40)
                r = self.compare(outside=new, inside=old)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(json.loads(r.stdout)["in_both"][0]["status"], "unknown_coverage")
                self.assertIn("0 unchanged, 0 changed, 1 unknown coverage", r.stderr)

    def test_outside_and_exported_behaviors_that_differ_are_unknown_coverage(self) -> None:
        outside = capability_list("repo", "outside-app", [
            capability("cart", ["`src/cart.py` defines Cart, add_item."])], "a" * 40)
        exported = capability_list("internal", "inside-app", [
            capability("cart", ["Given an empty cart, when the user adds 1 item, then the cart holds 1 item."])])
        r = self.compare(outside=outside, inside=exported)
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual(doc["in_both"][0]["status"], "unknown_coverage")
        self.assertEqual(doc["counts"]["changed"], 0)

    def test_quoted_values_keep_their_case_and_spaces(self) -> None:
        for old_text, new_text, status in (
            ('Writes "YES".', 'Writes "yes".', "changed"),
            ("Prints `a  b`.", "Prints `a b`.", "changed"),
            ('WRITES   "YES".', 'writes "YES".', "unchanged"),
        ):
            with self.subTest(old=old_text, new=new_text):
                old = capability_list("repo", "outside-app", [capability("reply", [old_text])], "b" * 40)
                new = capability_list("repo", "outside-app", [capability("reply", [new_text])], "a" * 40)
                r = self.compare(outside=new, inside=old)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(json.loads(r.stdout)["in_both"][0]["status"], status)

    def test_map_to_a_missing_internal_id_is_refused(self) -> None:
        inside = capability_list("internal", "inside-app", [capability("mode", ["Offers a dark mode."])])
        outside = capability_list("repo", "outside-app", [capability("mode", ["Offers a dark mode."])], "a" * 40)
        mapping = self.write("map.json", {"mode": "retired"})
        r = self.compare("--map", str(mapping), outside=outside, inside=inside)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("retired", r.stderr)
        self.assertEqual(r.stdout, "")

    def test_malformed_json_input_is_refused_with_exit_2(self) -> None:
        good = json.dumps(OUTSIDE)
        cases = {
            "big-number": good[:-1] + ', "extra": ' + "9" * 5000 + "}",
            "duplicate-key": good[:-1] + ', "unknowns": []}',
            "lone-surrogate": good.replace('"outside-app"', '"\\ud800"', 1),
            "deep": "[" * 100000 + "]" * 100000,
            "version-true": good.replace('"schema_version": 1', '"schema_version": true', 1),
        }
        for name, text in cases.items():
            for side in ("outside", "map"):
                with self.subTest(case=name, side=side):
                    if side == "outside":
                        r = self.compare(outside=text)
                    else:
                        r = self.compare("--map", str(self.write("map.json", text)))
                    self.assertEqual(r.returncode, 2, r.stderr)
                    self.assertNotIn("Traceback", r.stderr)
                    self.assertEqual(r.stdout, "")
                    if name != "version-true":
                        self.assertIn("is not valid JSON", r.stderr)

    def test_compare_schema_wants_an_integer_version(self) -> None:
        doc = json.loads(self.compare().stdout)
        self.assertEqual(self.schema_errors(doc, "capability-compare"), [])
        self.assertNotEqual(self.schema_errors(dict(doc, schema_version=True), "capability-compare"), [])
        newline = dict(doc, unused_mappings=[{"outside_id": "retired\n", "inside_id": "gone"}])
        self.assertNotEqual(self.schema_errors(newline, "capability-compare"), [])

    def test_input_over_the_read_cap_is_refused(self) -> None:
        from intakelib.recreate import compare

        big = json.dumps(dict(OUTSIDE, padding="x" * compare.MAX_INPUT_BYTES))
        r = self.compare(outside=big)
        self.assertEqual(r.returncode, 2)
        self.assertIn("outside.json", r.stderr)
        self.assertIn(str(compare.MAX_INPUT_BYTES), r.stderr)
        r = self.compare("--map", str(self.write("map.json", big)))
        self.assertEqual(r.returncode, 2)
        self.assertIn("map.json", r.stderr)
        self.assertIn(str(compare.MAX_INPUT_BYTES), r.stderr)

    def discovered(self, name: str, files: dict[str, str]) -> Path:
        app = write_files(self.tmp / name, files)
        c = Path(self.ok("acquire", str(app))["task_dir"])
        self.ok("capabilities", "--task", str(c))
        return c / "capabilities.json"

    def test_2_revisions_of_1_app_in_1_state_base_match_by_clean_id(self) -> None:
        old = self.discovered("rev-1", APP_A)
        new = self.discovered("rev-2", {**APP_A, "billing/invoice.py": "def total(items):\n    return sum(items)\n"})
        r = self.run_recreate("compare", str(new), str(old))
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertGreater(doc["counts"]["in_both"], 0)
        self.assertEqual((doc["only_outside"], doc["only_inside"]), ([], []))
        self.assertNotIn("0 rows matched by clean_id", r.stderr)

    def test_2_different_apps_match_only_through_the_map(self) -> None:
        first = self.discovered("app-a", APP_A)
        second = self.discovered("app-b", APP_B)
        r = self.run_recreate("compare", str(first), str(second))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["counts"]["in_both"], 0)
        self.assertIn("0 rows matched by clean_id", r.stderr)
        self.assertIn("--map FILE gives the pairs", r.stderr)
        pair = {json.loads(first.read_text())["capabilities"][0]["capability_id"]:
                json.loads(second.read_text())["capabilities"][0]["capability_id"]}
        r = self.run_recreate("compare", str(first), str(second), "--map", str(self.write("map.json", pair)))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["counts"]["in_both"], 1)

    def test_2_unrelated_apps_with_1_capability_id_say_that_the_pair_is_not_proven(self) -> None:
        shop = self.discovered("shop", {"api/shop.py": "def buy():\n    return 1\n"})
        library = self.discovered("library", {"api/library.py": "def lend():\n    return 2\n"})
        r = self.run_recreate("compare", str(shop), str(library))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual([m["outside_id"] for m in json.loads(r.stdout)["in_both"]], ["api"])
        self.assertIn("1 rows matched by clean_id across 2 tasks", r.stderr)
        self.assertIn("--map FILE", r.stderr)

    def test_a_list_and_its_own_export_pair_without_a_lineage_note(self) -> None:
        cart = capability("cart", ["Adds 1 item."])
        outside = dict(capability_list("repo", "outside-app", [cart]), task_id="t-1")
        inside = dict(capability_list("internal", "inside-app", [dict(cart, capability_id=cart["clean_id"])]),
                      task_id="t-1")
        r = self.compare(outside=outside, inside=inside)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertNotIn("across 2 tasks", r.stderr)

    def test_an_escaped_quote_in_prose_does_not_open_a_literal(self) -> None:
        old_text = 'Escapes a \\" in prose, then prints "YES".'
        new_text = 'Escapes a \\" in prose, then prints "yes".'
        old = capability_list("repo", "outside-app", [capability("reply", [old_text])], "b" * 40)
        new = capability_list("repo", "outside-app", [capability("reply", [new_text])], "a" * 40)
        r = self.compare(outside=new, inside=old)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["in_both"][0]["status"], "changed")

    def test_an_outside_list_matches_its_export_by_clean_id(self) -> None:
        cart = capability("cart", ["Adds 1 item."])
        exported = dict(cart, capability_id=cart["clean_id"], title="Cart")
        outside = capability_list("repo", "outside-app", [cart, capability("wishlist", ["Saves 1 item."])], "a" * 40)
        r = self.compare(outside=outside, inside=capability_list("internal", "inside-app", [exported]))
        self.assertEqual(r.returncode, 0, r.stderr)
        doc = json.loads(r.stdout)
        self.assertEqual([(m["outside_id"], m["inside_id"], m["title"]) for m in doc["in_both"]],
                         [("cart", cart["clean_id"], "Cart")])
        self.assertEqual([c["capability_id"] for c in doc["only_outside"]], ["wishlist"])
        self.assertEqual(doc["only_inside"], [])
        self.assertIn("only outside: wishlist", r.stderr)

    def test_the_same_capability_id_with_another_clean_id_does_not_match(self) -> None:
        moved = dict(capability("cart", ["Adds 1 item."]), clean_id="u-0123456789ab")
        r = self.compare(outside=capability_list("repo", "a", [capability("cart", ["Adds 1 item."])]),
                         inside=capability_list("internal", "b", [moved]))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["counts"]["in_both"], 0)

    def test_a_row_without_a_clean_id_is_refused(self) -> None:
        bare = {k: v for k, v in capability("cart", ["Adds 1 item."]).items() if k != "clean_id"}
        for side in ("outside", "inside"):
            with self.subTest(side=side):
                lists = {"outside": OUTSIDE, "inside": INSIDE, side: capability_list("repo", "app", [bare])}
                r = self.compare(**lists)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn(f"{side}.json", r.stderr)
                self.assertIn("'cart' has no clean_id", r.stderr)
                self.assertEqual(r.stdout, "")

    def test_two_rows_with_one_clean_id_are_refused(self) -> None:
        twin = dict(capability("basket", ["Adds 1 item."]), clean_id=clean("cart"))
        r = self.compare(outside=capability_list("repo", "a", [capability("cart", []), twin]))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn(clean("cart"), r.stderr)

    def test_escaped_quotes_stay_inside_the_literal(self) -> None:
        for old_text, new_text in (
            ('Writes "say \\"YES\\" now".', 'Writes "say \\"yes\\" now".'),
            ('Writes "say \\"a  b\\" now".', 'Writes "say \\"a b\\" now".'),
            ("Prints `a \\` B`.", "Prints `a \\` b`."),
        ):
            with self.subTest(old=old_text, new=new_text):
                old = capability_list("repo", "outside-app", [capability("reply", [old_text])], "b" * 40)
                new = capability_list("repo", "outside-app", [capability("reply", [new_text])], "a" * 40)
                r = self.compare(outside=new, inside=old)
                self.assertEqual(r.returncode, 0, r.stderr)
                self.assertEqual(json.loads(r.stdout)["in_both"][0]["status"], "changed")

    def test_many_escaped_quotes_split_in_linear_time(self) -> None:
        from intakelib.recreate import compare

        def split(n: int) -> None:
            compare._rule('"' + '\\"' * n)
            compare._rule("`" * n + '"' * n)

        small = cpu_seconds(lambda: split(200000))
        large = cpu_seconds(lambda: split(800000))
        self.assertLess(large, 8 * small)

    def test_a_large_list_with_unique_ids_loads_in_linear_time(self) -> None:
        from intakelib.recreate import compare

        small_path = self.write("small.json", capability_list("repo", "outside-app", capabilities(10000)))
        large_path = self.write("large.json", capability_list("repo", "outside-app", capabilities(40000)))
        self.assertEqual(len(compare.load_list(large_path)["capabilities"]), 40000)
        small = cpu_seconds(lambda: compare.load_list(small_path))
        large = cpu_seconds(lambda: compare.load_list(large_path))
        self.assertLess(large, 8 * small)

    def test_a_named_pipe_input_is_refused_without_a_wait(self) -> None:
        fifo = self.tmp / "pipe.json"
        os.mkfifo(fifo)
        for args in ((str(fifo), str(self.write("inside.json", INSIDE))),
                     (str(self.write("outside.json", OUTSIDE)), str(self.write("inside.json", INSIDE)),
                      "--map", str(fifo))):
            with self.subTest(args=args):
                r = subprocess.run([sys.executable, "-I", "-B", str(RECREATE), "compare", *args],
                                   capture_output=True, text=True, env=self.child_env(), timeout=30)
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("not a regular file", r.stderr)

    def test_an_id_with_a_final_newline_is_refused(self) -> None:
        r = self.compare("--map", str(self.write("map.json", {"retired\n": "gone"})))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("map.json", r.stderr)
        newline = capability_list("repo", "outside-app", [dict(capability("cart", []), capability_id="cart\n")])
        r = self.compare(outside=newline)
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("outside.json", r.stderr)

    def test_map_input_errors_are_refused_by_the_decoder(self) -> None:
        for name, text in {"duplicate-key": '{"a": "b", "a": "c"}', "lone-surrogate": '{"a": "\\ud800"}',
                           "deep": '{"a": ' + "[" * 100000 + "]" * 100000 + "}"}.items():
            with self.subTest(case=name):
                r = self.compare("--map", str(self.write("map.json", text)))
                self.assertEqual(r.returncode, 2, r.stderr)
                self.assertIn("is not valid JSON", r.stderr)
                self.assertNotIn("Traceback", r.stderr)
        (self.tmp / "bad.json").write_bytes(b'{"a": "\xff"}')
        r = self.compare("--map", str(self.tmp / "bad.json"))
        self.assertEqual(r.returncode, 2, r.stderr)
        self.assertIn("is not valid JSON", r.stderr)


if __name__ == "__main__":
    unittest.main()
