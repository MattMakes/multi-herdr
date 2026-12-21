from pathlib import Path
import tempfile
import unittest

from history_repo import build_history_repo
from support import read_json, run_tool


class SweepTwoTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.root = build_history_repo(Path(cls.temp.name) / "repo")
        cls.sweep1 = cls.root / "sweep1.json"
        cls.sweep2 = cls.root / "sweep2.json"
        first = run_tool("sweep1", "--file", "src/lib.rs", "--scope", "src", "--out", "sweep1.json", cwd=cls.root)
        assert first.returncode == 0, first.stderr
        second = run_tool("sweep2", "--sweep1", "sweep1.json", "--repo", ".", "--out", "sweep2.json", cwd=cls.root)
        assert second.returncode == 0, second.stderr
        cls.result = read_json(cls.sweep2)
        cls.by_id = {c["key"]: c for c in cls.result["candidates"]}

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def candidate(self, candidate_id):
        self.assertIn(candidate_id, sorted(self.by_id))
        return self.by_id[candidate_id]

    def test_pair_co_change_counts(self):
        h2 = self.candidate("unify:src/lib.rs::alpha|src/lib.rs::beta2")["evidence"]["h2"]
        self.assertEqual((h2["shared"], h2["only_a"], h2["only_b"]), (3, 1, 1))
        self.assertEqual((h2["confidence_a"], h2["confidence_b"]), (0.75, 0.75))

    def test_renamed_function_keeps_its_history(self):
        h1 = self.candidate("unify:src/lib.rs::alpha|src/lib.rs::beta2")["evidence"]["h1"]
        self.assertEqual(h1["src/lib.rs::beta2"]["changes"], 4)
        self.assertEqual(h1["src/lib.rs::beta2"]["first_seen"], h1["src/lib.rs::alpha"]["first_seen"])

    def test_effect_relation_and_callee_overlap(self):
        twins = self.candidate("unify:src/lib.rs::alpha|src/lib.rs::beta2")["evidence"]
        self.assertEqual(twins["h4"]["relation"], "equal")
        self.assertEqual(twins["h5"]["callee_overlap"], 1.0)
        loaders = self.candidate("unify:src/lib.rs::load_a|src/lib.rs::load_b")["evidence"]
        self.assertEqual(loaders["h4"]["relation"], "subset")
        self.assertEqual((loaders["h4"]["more_effects"], loaders["h4"]["differ"]), ("a", ["stdio"]))

    def test_exclusive_commits_per_component(self):
        h3 = self.candidate("split:src/lib.rs::gamma")["evidence"]["h3"]
        self.assertEqual([c["exclusive_commits"] for c in h3["components"]], [3, 3])
        self.assertTrue(h3["confirmed"])
        self.assertEqual(h3["components"][0]["other_files"], ["src/other.rs"])

    def test_hidden_partner_reports_support_and_confidence(self):
        h6 = self.candidate("hidden_partner:src/lib.rs::delta|src/other.rs::partner")["evidence"]["h6"]
        self.assertEqual((h6["support"], h6["confidence"]), (3, {"a_to_b": 1.0, "b_to_a": 1.0}))
        self.assertLess(h6["similarity"], 0.5)

    def test_14_commits_by_1_author_make_history_weak(self):
        self.assertTrue(self.result["history_weak"])
        self.assertIn("history evidence weak", " ".join(self.result["notes"]))
        self.assertNotIn("history", {c["tier"] for c in self.result["candidates"]})

    def test_history_limits_are_stated_in_the_notes(self):
        notes = " ".join(self.result["notes"])
        self.assertIn("follows 1 path only", notes)
        self.assertIn("on 14 Divergent Change instances", notes)

    def test_purity_note(self):
        self.assertTrue(self.candidate("unify:src/lib.rs::alpha|src/lib.rs::beta2")["evidence"]["h7"]["pure"])
        self.assertFalse(self.candidate("unify:src/lib.rs::load_a|src/lib.rs::load_b")["evidence"]["h7"]["pure"])

    def test_readings(self):
        expected = {
            "unify:src/lib.rs::alpha|src/lib.rs::beta2": "same-duck",
            "unify:src/lib.rs::load_a|src/lib.rs::load_b": "battery-duck",
            "unify:src/lib.rs::young_a|src/lib.rs::young_b": "young-twin",
            "split:src/lib.rs::gamma": "two-jobs",
            "split:src/lib.rs::gamma2": "two-shapes",
            "flag:src/lib.rs::render:loud": "flag-switch",
            "hidden_partner:src/lib.rs::delta|src/other.rs::partner": "hidden-duplicate",
            "entangled:src/lib.rs::entry": "entangled",
            "pass_through:src/lib.rs::forward": "forwarder",
        }
        actual = {cid: self.candidate(cid)["reading"] for cid in expected}
        self.assertEqual(actual, expected)

    def test_entangled_outcome_is_a_question(self):
        outcome = self.candidate("entangled:src/lib.rs::entry")["proposed_outcome"]
        self.assertEqual(outcome, "read the helpers with their caller; inline those you cannot understand alone")

    def test_size_is_the_line_count_and_rank_in_the_target_file(self):
        rows = [row for row in read_json(self.sweep1)["functions"] if not row["is_test"]]
        lines = [row["end_line"] - row["start_line"] + 1 for row in rows]
        size = self.candidate("entangled:src/lib.rs::entry")["evidence"]["size"]
        self.assertEqual(size, {"lines": 5, "rank": 1 + sum(count > 5 for count in lines), "of": len(rows)})

    def test_history_limit_is_reported(self):
        expected = {"commits_read": 14, "truncated": False, "wide_skipped": 0, "authors": 1}
        self.assertEqual(self.result["history"]["src/lib.rs"], expected)

    def test_max_commits_cuts_history(self):
        cut = run_tool(
            "sweep2", "--sweep1", "sweep1.json", "--repo", ".", "--out", "cut.json", "--max-commits", "3",
            cwd=self.root,
        )
        self.assertEqual(cut.returncode, 0, cut.stderr)
        row = read_json(self.root / "cut.json")["history"]["src/lib.rs"]
        self.assertEqual((row["commits_read"], row["truncated"]), (3, True))

    def test_each_candidate_has_the_envelope_fields_of_the_ab_contract(self):
        fields = {"lane", "id", "type", "path", "start_line", "end_line", "function", "evidence", "reading", "proposed_outcome"}
        found = self.result["candidates"]
        self.assertEqual(self.result["lane"], "S")
        self.assertEqual([c["id"] for c in found], [f"S-{n:03d}" for n in range(1, len(found) + 1)])
        for item in found:
            self.assertLessEqual(fields, set(item))
            self.assertIsInstance(item["evidence"], dict)

    def test_no_score_is_written(self):
        self.assertFalse(any("score" in c for c in self.result["candidates"]))

    def test_sweep_two_is_deterministic(self):
        again = run_tool("sweep2", "--sweep1", "sweep1.json", "--repo", ".", "--out", "again.json", cwd=self.root)
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertEqual((self.root / "again.json").read_bytes(), self.sweep2.read_bytes())

    def test_report_orders_history_confirmed_first(self):
        done = run_tool("report", "--input", "sweep2.json", "--out", "report.md", cwd=self.root)
        self.assertEqual(done.returncode, 0, done.stderr)
        text = (self.root / "report.md").read_text()
        self.assertLess(text.index("same-duck"), text.index("young-twin"))
        self.assertLess(text.index("two-jobs"), text.index("forwarder"))


if __name__ == "__main__":
    unittest.main()
