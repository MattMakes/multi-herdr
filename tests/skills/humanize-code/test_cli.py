import json
from pathlib import Path
import shutil
import tempfile
import unittest

from support import FIXTURES, read_json, run_tool


def workspace_with(*names):
    temp = tempfile.TemporaryDirectory()
    root = Path(temp.name)
    (root / "src").mkdir()
    for name in names:
        shutil.copy(FIXTURES / name, root / "src" / name)
    return temp, root


class UsageErrorTest(unittest.TestCase):
    def assert_usage_error(self, *args):
        done = run_tool(*args, cwd=FIXTURES)
        self.assertEqual(done.returncode, 2)
        self.assertEqual(len(done.stderr.strip().splitlines()), 1, done.stderr)

    def test_no_subcommand(self):
        self.assert_usage_error()

    def test_unknown_subcommand(self):
        self.assert_usage_error("polish")

    def test_missing_required_flag(self):
        self.assert_usage_error("sweep1", "--file", "similar.rs")

    def test_missing_input_file(self):
        self.assert_usage_error("report", "--input", "absent.json", "--out", "x.md")

    def test_input_that_is_not_json(self):
        self.assert_usage_error("sweep2", "--sweep1", "similar.rs", "--repo", ".", "--out", "x.json")


class SweepOneTest(unittest.TestCase):
    def setUp(self):
        self.temp, self.root = workspace_with("similar.rs", "flags.rs", "fanin.rs")

    def tearDown(self):
        self.temp.cleanup()

    def sweep(self, out):
        done = run_tool("sweep1", "--file", "src/similar.rs", "--scope", "src", "--out", out, cwd=self.root)
        self.assertEqual(done.returncode, 0, done.stderr)
        return read_json(self.root / out)

    def test_unify_candidate_carries_shape_evidence(self):
        result = self.sweep("one.json")
        unify = [c for c in result["candidates"] if c["type"] == "unify"]
        self.assertEqual([c["key"] for c in unify], ["unify:src/similar.rs::total_price|src/similar.rs::total_weight"])
        self.assertEqual(unify[0]["evidence"]["m1"]["band"], "same")
        self.assertIn("structural_holes", unify[0]["evidence"]["m2"])

    def test_signature_buckets_list_the_scope_functions_of_each_signature(self):
        buckets = self.sweep("one.json")["signature_buckets"]
        self.assertEqual(buckets["(&[Item], f64) -> f64"], ["src/similar.rs::total_price"])
        self.assertEqual(buckets["(&[Parcel], f64) -> f64"], ["src/similar.rs::total_weight"])
        listed = [function_id for ids in buckets.values() for function_id in ids]
        self.assertTrue(any(function_id.startswith("src/fanin.rs::") for function_id in listed))

    def test_output_paths_are_relative(self):
        result = self.sweep("one.json")
        self.assertEqual(result["target"], "src/similar.rs")
        self.assertNotIn(str(self.root), (self.root / "one.json").read_text())

    def test_similar_pair_without_a_shared_template_is_not_a_candidate(self):
        shutil.copy(FIXTURES / "template.rs", self.root / "src/template.rs")
        done = run_tool("sweep1", "--file", "src/template.rs", "--scope", "src", "--out", "t.json", cwd=self.root)
        self.assertEqual(done.returncode, 0, done.stderr)
        result = read_json(self.root / "t.json")
        twins = [p for p in result["similar_pairs"] if p["a"].endswith("doubled_count") and p["b"].endswith("doubled_sum")]
        self.assertEqual([p["band"] for p in twins], ["same"])
        self.assertEqual([c for c in result["candidates"] if c["type"] == "unify"], [])

    def test_a_close_pair_that_is_no_candidate_says_why(self):
        shutil.copy(FIXTURES / "template.rs", self.root / "src/template.rs")
        run_tool("sweep1", "--file", "src/template.rs", "--scope", "src", "--out", "t.json", cwd=self.root)
        pairs = read_json(self.root / "t.json")["similar_pairs"]
        reasons = [p["no_candidate"] for p in pairs if p["a"].endswith("doubled_count") and p["b"].endswith("doubled_sum")]
        self.assertEqual(len(reasons), 1)
        self.assertRegex(reasons[0], r"^M2 template ratio 0\.\d+ is under 0\.5$")
        self.assertNotIn("no_candidate", self.sweep("one.json")["similar_pairs"][0])

    def test_trait_impls_that_differ_only_in_type_names_are_a_per_type_copy(self):
        shutil.copy(FIXTURES / "per_type.rs", self.root / "src/per_type.rs")
        done = run_tool("sweep1", "--file", "src/per_type.rs", "--scope", "src", "--out", "p.json", cwd=self.root)
        self.assertEqual(done.returncode, 0, done.stderr)
        copies = [c for c in read_json(self.root / "p.json")["candidates"] if c["type"] == "per-type-copy"]
        self.assertEqual(
            [(c["function"], c["evidence"]["per_type"]["copies"]) for c in copies],
            [("Circle::describe", ["src/per_type.rs::Square::describe"]), ("Square::describe", ["src/per_type.rs::Circle::describe"])],
        )
        self.assertEqual(copies[0]["evidence"]["per_type"]["trait"], "Describe")

    def test_sweep_one_is_deterministic(self):
        self.sweep("one.json")
        self.sweep("two.json")
        self.assertEqual((self.root / "one.json").read_bytes(), (self.root / "two.json").read_bytes())


class ScanTest(unittest.TestCase):
    def test_scan_ranks_files_by_candidate_count(self):
        temp, root = workspace_with("similar.rs", "flags.rs", "fanin.rs", "components.rs")
        with temp:
            done = run_tool("scan", "--scope", "src", "--json", cwd=root)
            self.assertEqual(done.returncode, 0, done.stderr)
            rows = json.loads(done.stdout)["files"]
            self.assertEqual(rows[0]["path"], "src/fanin.rs")
            expected = {"entangled": 1, "flag": 0, "pass_through": 2, "per-type-copy": 0, "split": 0, "unify": 0}
            self.assertEqual(rows[0]["counts"], expected)

    def test_scan_says_when_it_cuts_the_list(self):
        temp, root = workspace_with("similar.rs", "flags.rs", "fanin.rs", "components.rs")
        with temp:
            cut = json.loads(run_tool("scan", "--scope", "src", "--top", "3", "--json", cwd=root).stdout)
            self.assertEqual((len(cut["files"]), cut["listed"]), (3, {"files": 3, "of": 4}))
            text = run_tool("scan", "--scope", "src", "--top", "3", cwd=root).stdout
            self.assertIn("note: 3 of 4 files are listed. --top 4 lists all.", text.splitlines())
            whole = run_tool("scan", "--scope", "src", cwd=root).stdout
            self.assertNotIn("files are listed", whole)

    def test_scan_gives_the_rank_by_line_count_beside_each_row(self):
        temp, root = workspace_with("similar.rs", "flags.rs", "fanin.rs", "components.rs")
        with temp:
            rows = json.loads(run_tool("scan", "--scope", "src", "--json", cwd=root).stdout)["files"]
            by_lines = sorted(rows, key=lambda row: (-row["lines"], row["path"]))
            self.assertEqual([row["lines_rank"] for row in by_lines], list(range(1, len(rows) + 1)))


class GuardTest(unittest.TestCase):
    def guard(self, before, after):
        return run_tool("guard", "--before", before, "--after", after, "--out", str(self.out), cwd=FIXTURES)

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.out = Path(self.temp.name) / "guard.json"

    def tearDown(self):
        self.temp.cleanup()

    def test_new_bool_parameter_is_worse(self):
        done = self.guard("guard_before.rs", "guard_after.rs")
        self.assertEqual(done.returncode, 1, done.stderr)
        worse = [r for r in read_json(self.out)["rows"] if r["direction"] == "worse"]
        self.assertIn(
            {"metric": "bool_params", "scope": "format_name", "before": 0, "after": 1, "direction": "worse", "worse": True},
            worse,
        )
        self.assertIn("bool_params format_name", done.stdout)

    def guard_texts(self, before, after):
        paths = [Path(self.temp.name) / name for name in ("before.rs", "after.rs")]
        for path, text in zip(paths, (before, after)):
            path.write_text(text)
        done = self.guard(str(paths[0]), str(paths[1]))
        return done, [r for r in read_json(self.out)["rows"] if r["worse"]]

    def test_a_body_that_became_todo_is_worse(self):
        body = "pub fn total(items: &[u32]) -> u32 {\n    items.iter().sum()\n}\n"
        done, worse = self.guard_texts(body, body.replace("items.iter().sum()", "todo!()"))
        self.assertEqual(done.returncode, 1)
        self.assertEqual([(r["metric"], r["scope"], r["before"], r["after"]) for r in worse], [("stub_body", "total", 0, 1)])

    def test_a_body_that_became_default_is_worse(self):
        body = "fn empty() -> Vec<u32> {\n    vec![1, 2]\n}\n"
        _, worse = self.guard_texts(body, body.replace("vec![1, 2]", "Default::default()"))
        self.assertIn("stub_body", [r["metric"] for r in worse])

    def test_a_body_that_was_already_a_stub_is_not_worse(self):
        body = "fn later() -> u32 {\n    unimplemented!()\n}\n"
        done, worse = self.guard_texts(body, body)
        self.assertEqual((done.returncode, worse), (0, []))

    def test_diff_shape_is_reported_and_never_worse(self):
        before = "".join(f"const C{n}: u32 = {n};\n" for n in range(7))
        after = before.replace("C1: u32 = 1", "C1: u32 = 10").replace("C5: u32 = 5", "C5: u32 = 50")
        done, _ = self.guard_texts(before, after)
        rows = {r["metric"]: r for r in read_json(self.out)["rows"] if r["scope"] == "diff"}
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual({m: (r["after"], r["worse"], r["direction"]) for m, r in rows.items()},
                         {"hunks": (2, False, "reported"), "mean_gap_lines": (3.0, False, "reported")})

    def test_each_row_has_the_fields_of_the_ab_contract(self):
        self.guard("guard_before.rs", "guard_after.rs")
        rows = read_json(self.out)["rows"]
        self.assertTrue(rows)
        for found in rows:
            self.assertLessEqual({"metric", "scope", "before", "after", "worse"}, set(found))
            self.assertIsInstance(found["worse"], bool)

    def test_a_caller_count_that_is_unknown_on_1_side_makes_no_row(self):
        before = "impl Map {\n    pub fn get(&self) -> u32 {\n        1\n    }\n}\n"
        after = before + "fn reads(map: &Map) -> u32 {\n    map.get()\n}\n"
        self.guard_texts(before, after)
        rows = read_json(self.out)["rows"]
        self.assertEqual([r for r in rows if r["metric"] == "callers"], [])

    def test_a_private_method_with_2_name_matches_is_still_a_shared_function(self):
        before = "impl Map {\n    fn put(&self) -> u32 {\n        1\n    }\n}\nfn a(m: Map) { m.put(); }\nfn b(m: Map) { m.put(); }\n"
        _, worse = self.guard_texts(before, before.replace("fn put(&self)", "fn put(&self, loud: bool)"))
        self.assertIn(("bool_params", "Map::put"), [(r["metric"], r["scope"]) for r in worse])

    def test_unchanged_file_passes(self):
        done = self.guard("guard_before.rs", "guard_before.rs")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual([r for r in read_json(self.out)["rows"] if r["direction"] == "worse"], [])


if __name__ == "__main__":
    unittest.main()
