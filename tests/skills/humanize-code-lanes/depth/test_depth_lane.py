import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from depth_repo import build_depth_repo, commit_files, git

LANE = Path(__file__).resolve().parents[4] / "skills/humanize-code/lanes/depth/depth_lane.py"


def run_lane(*args, cwd):
    return subprocess.run([sys.executable, "-I", str(LANE), *args], cwd=cwd, capture_output=True, text=True)


def analyze(root, target, scope, out="a.json"):
    done = run_lane("analyze", "--file", target, "--scope", scope, "--repo", ".", "--out", out, cwd=root)
    if done.returncode != 0:
        raise AssertionError(done.stderr)
    return json.loads(Path(root, out).read_text())


def candidates_of(result, kind):
    return [candidate for candidate in result["candidates"] if candidate["type"] == kind]


class DepthRepo(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.root = build_depth_repo(Path(cls.temp.name, "repo"))
        cls.core = analyze(cls.root, "src/core.rs", "src", "core.json")

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()


class InterfaceSizeTest(DepthRepo):
    def test_a1_counts_pub_items_params_fields_and_variants(self):
        self.assertEqual(self.core["numbers"]["A1"], {"pub_fields_and_variants": 4, "pub_fn_params": 3, "pub_items": 5})


class BodySizeTest(DepthRepo):
    def test_a2_and_depth_ratio_carry_the_rank_in_scope(self):
        mid = analyze(self.root, "ranked/mid.rs", "ranked", "mid.json")["numbers"]["A2"]
        self.assertEqual(mid, {
            "body_tokens": 5, "depth_rank": 2, "depth_ratio": 0.5, "files_ranked": 3,
            "lines": 1, "pub_signature_tokens": 10,
        })

    def test_the_shallowest_file_in_scope_is_a_shallow_candidate(self):
        thin = analyze(self.root, "ranked/thin.rs", "ranked", "thin.json")
        self.assertEqual(thin["numbers"]["A2"]["depth_rank"], 1)
        self.assertEqual(len(candidates_of(thin, "shallow")), 1)

    def test_a_deeper_file_is_no_shallow_candidate(self):
        mid = analyze(self.root, "ranked/mid.rs", "ranked", "mid.json")
        self.assertEqual(candidates_of(mid, "shallow"), [])


class ForwarderTest(DepthRepo):
    def test_a3_is_the_share_of_pub_functions_that_forward(self):
        relay = analyze(self.root, "src/relay.rs", "src", "relay.json")
        self.assertEqual(relay["numbers"]["A3"], {"forwarders": ["relay_one", "relay_two"], "pub_functions": 3, "share": 0.667})

    def test_a_file_of_forwarders_is_a_shallow_candidate(self):
        relay = analyze(self.root, "src/relay.rs", "src", "relay.json")
        self.assertEqual(candidates_of(relay, "shallow")[0]["evidence"]["A3"], 0.667)


class OutsideUseTest(DepthRepo):
    def test_a4_ignores_uses_inside_tests(self):
        self.assertEqual(self.core["numbers"]["A4"]["unused"], ["LIMIT", "unused_api"])
        self.assertEqual(self.core["numbers"]["A4"]["share_used"], 0.6)

    def test_each_unused_pub_item_is_an_unused_surface_candidate(self):
        found = [(c["evidence"]["item"], c["start_line"]) for c in candidates_of(self.core, "unused-surface")]
        self.assertEqual(found, [("LIMIT", 12), ("unused_api", 19)])


OTHER_CRATE = {
    "one/src/lib.rs": """pub struct Store {
    pub(crate) rows: Vec<u32>,
    pub(crate) names: Vec<u32>,
}

pub fn used_by_app() -> u32 { 1 }

pub fn used_by_tests() -> u32 { 2 }

pub fn used_by_nothing() -> u32 { 3 }

pub fn collects(names: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    names.iter().for_each(|name| found.push(name.clone()));
    found
}
""",
    "one/src/stack.rs": """impl Stack {
    pub fn push(&mut self, value: u32) { self.len = value; }
    pub fn new() -> Stack { Stack { len: 0 } }
    pub fn iter(&self) -> u32 { 1 }
}
""",
    "two/src/main.rs": "fn main() { one::used_by_app(); }\n",
    "two/tests/api.rs": "fn check() { one::used_by_tests(); }\n",
}


class WorkspaceUseTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.temp.name)
        git(cls.root, "init", "-q", "-b", "main")
        commit_files(cls.root, OTHER_CRATE, 1)
        cls.result = analyze(cls.root, "one/src/lib.rs", "one/src")
        cls.unused = {c["evidence"]["item"]: c for c in candidates_of(cls.result, "unused-surface")}

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def test_an_item_that_another_crate_uses_is_not_unused(self):
        self.assertNotIn("used_by_app", self.unused)
        self.assertIn("used_by_nothing", self.unused)

    def test_an_item_that_only_test_code_uses_says_so(self):
        found = self.unused["used_by_tests"]
        self.assertEqual(found["evidence"]["test_files"], ["two/tests/api.rs"])
        self.assertIn("only test code", found["reading"])
        self.assertNotIn("private", found["proposed_outcome"])
        self.assertIn("workspace", self.unused["used_by_nothing"]["reading"])

    def test_a_method_call_on_an_unknown_receiver_is_not_a_bounce(self):
        row = self.result["numbers"]["A5"]["collects"]
        self.assertEqual((row["files"], row["not_followed"]), ([], ["iter", "push"]))

    def test_hiding_a_field_does_not_make_the_module_shallower(self):
        before = self.result["numbers"]["A2"]["depth_ratio"]
        hidden = OTHER_CRATE["one/src/lib.rs"].replace("pub(crate) ", "")
        Path(self.root, "one/src/lib.rs").write_text(hidden)
        self.addCleanup(Path(self.root, "one/src/lib.rs").write_text, OTHER_CRATE["one/src/lib.rs"])
        self.assertEqual(analyze(self.root, "one/src/lib.rs", "one/src", "hidden.json")["numbers"]["A2"]["depth_ratio"], before)


class AccessorOutcomeTest(DepthRepo):
    def test_the_shallow_outcome_keeps_an_accessor_of_a_private_field(self):
        relay = analyze(self.root, "src/relay.rs", "src", "relay.json")
        self.assertIn("keep a forwarder that reads a private field", candidates_of(relay, "shallow")[0]["proposed_outcome"])


class BounceTest(DepthRepo):
    def test_a5_follows_calls_over_3_files_to_depth_2(self):
        self.assertEqual(self.core["numbers"]["A5"]["run"]["files"], ["src/core.rs", "src/route.rs", "src/sink.rs"])

    def test_the_highest_bounce_in_scope_is_a_bouncing_candidate(self):
        bouncing = candidates_of(self.core, "bouncing")
        self.assertEqual([(c["function"], c["evidence"]["A5"], c["evidence"]["rank"]) for c in bouncing], [("run", 3, 1)])


class ClusterTest(DepthRepo):
    def test_a6_keeps_co_changed_files_that_call_or_are_called(self):
        self.assertEqual(self.core["numbers"]["A6"]["cluster"], [
            {"confidence": 0.8, "path": "src/route.rs", "relation": "calls", "shared": 4},
        ])

    def test_a6_skips_commits_over_30_files(self):
        self.assertEqual(self.core["numbers"]["A6"]["commits_read"], 6)
        self.assertEqual(self.core["numbers"]["A6"]["commits_skipped"], 1)

    def test_a_cluster_candidate_names_the_files(self):
        cluster = candidates_of(self.core, "cluster")
        self.assertEqual([c["evidence"]["files"] for c in cluster], [["src/route.rs"]])


class CategoryTest(DepthRepo):
    def test_a_file_without_effects_is_in_process(self):
        self.assertEqual(self.core["numbers"]["A7"]["category"], "in-process")

    def test_a_file_that_reads_files_is_local_substitutable(self):
        local = analyze(self.root, "src/io_local.rs", "src", "local.json")
        self.assertEqual(local["numbers"]["A7"], {"category": "local-substitutable", "effects": ["fs"]})

    def test_a_file_that_starts_a_process_is_external(self):
        remote = analyze(self.root, "src/io_remote.rs", "src", "remote.json")
        self.assertEqual(remote["numbers"]["A7"]["category"], "external")


class OutputTest(DepthRepo):
    def test_each_candidate_has_the_envelope_fields_of_the_ab_contract(self):
        fields = {"lane", "id", "type", "path", "start_line", "end_line", "function", "evidence", "reading", "proposed_outcome"}
        self.assertTrue(self.core["candidates"])
        for found in self.core["candidates"]:
            self.assertEqual(set(found), fields)
            self.assertEqual(found["lane"], "A")
            self.assertIsInstance(found["evidence"], dict)

    def test_two_runs_write_the_same_bytes(self):
        analyze(self.root, "src/core.rs", "src", "one.json")
        analyze(self.root, "src/core.rs", "src", "two.json")
        self.assertEqual(Path(self.root, "one.json").read_bytes(), Path(self.root, "two.json").read_bytes())

    def test_each_scope_flag_adds_to_the_scope(self):
        done = run_lane("analyze", "--file", "ranked/mid.rs", "--scope", "src", "--scope", "ranked", "--repo", ".", "--out", "both.json", cwd=self.root)
        self.assertEqual(done.returncode, 0, done.stderr)
        both = json.loads(Path(self.root, "both.json").read_text())
        self.assertEqual((both["scope"], both["numbers"]["A2"]["files_ranked"]), (["ranked", "src"], 12))

    def test_candidates_use_the_lane_envelope(self):
        first = self.core["candidates"][0]
        self.assertEqual(sorted(first), [
            "end_line", "evidence", "function", "id", "lane", "path", "proposed_outcome", "reading", "start_line", "type",
        ])
        self.assertEqual((first["lane"], first["id"], first["path"]), ("A", "A-001", "src/core.rs"))


class UsageErrorTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        Path(self.root, "src").mkdir()
        Path(self.root, "src/lib.rs").write_text("pub fn lib_entry() {}\n")
        Path(self.root, "notes.txt").write_text("text\n")

    def tearDown(self):
        self.temp.cleanup()

    def assert_usage_error(self, *args):
        done = run_lane(*args, cwd=self.root)
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertEqual(len(done.stderr.strip().splitlines()), 1, done.stderr)

    def test_no_subcommand(self):
        self.assert_usage_error()

    def test_missing_out_flag(self):
        self.assert_usage_error("analyze", "--file", "src/lib.rs", "--scope", "src", "--repo", ".")

    def test_a_file_that_is_not_rust(self):
        self.assert_usage_error("analyze", "--file", "notes.txt", "--scope", "src", "--repo", ".", "--out", "a.json")

    def test_a_folder_that_is_not_a_git_repository(self):
        self.assert_usage_error("analyze", "--file", "src/lib.rs", "--scope", "src", "--repo", ".", "--out", "a.json")


if __name__ == "__main__":
    unittest.main()
