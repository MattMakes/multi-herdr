from collections import namedtuple
from pathlib import Path
import tempfile
import unittest

from history_repo import delta, git, partner
from support import read_json, run_tool, script_module

report_order = script_module("sweep_two").report_order
sameness = script_module("sweep_two").sameness
is_confirmed = script_module("sweep_two").is_confirmed
dropped_lines = script_module("report").dropped_lines

STEPS = """
fn parse(text: &str) -> u32 { text.len() as u32 }
fn check(value: u32) -> u32 { value + 1 }
fn render(value: u32) -> String { value.to_string() }
"""

BUILD = """
pub fn build(text: &str) -> String {
    let parsed = parse(text);
    let checked = check(parsed);
    render(checked)
}
"""

REBUILD = """
pub fn rebuild(lines: &[&str]) -> Vec<String> {
    let mut shown = Vec::new();
    let mut skipped = 0;
    for line in lines {
        if line.is_empty() || line.starts_with('#') {
            skipped += 1;
            continue;
        }
        let value = check(parse(line));
        shown.push(render(value));
    }
    shown.sort();
    shown.dedup();
    if skipped > lines.len() / 2 {
        shown.clear();
    }
    shown
}
"""

WRAPPER = """
pub fn wrapper(text: &str, extra: bool) -> String {
    if extra {
        let checked = check(parse(text));
        return render(checked);
    }
    build(text)
}
"""


def commit_files(root, files, step, author):
    for path, text in files.items():
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", f"c{step}", f"--author={author}", step=step)


def build_repo(root, commits, authors):
    git(root, "init", "-q", "-b", "main")
    for step, files in enumerate(commits, start=1):
        commit_files(root, files, step, authors[step % len(authors)])
    return root


def sweeps(root):
    first = run_tool("sweep1", "--file", "src/lib.rs", "--scope", "src", "--out", "s1.json", cwd=root)
    assert first.returncode == 0, first.stderr
    second = run_tool("sweep2", "--sweep1", "s1.json", "--repo", ".", "--out", "s2.json", cwd=root)
    assert second.returncode == 0, second.stderr
    return read_json(root / "s2.json")


FIXTURE_AUTHOR = "Fixture <fixture@example.invalid>"
OTHER_AUTHOR = "Other <other@example.invalid>"


class EvidenceRepo(unittest.TestCase):
    commits = []
    authors = [FIXTURE_AUTHOR]

    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.result = sweeps(build_repo(Path(cls.temp.name), cls.commits, cls.authors))
        cls.by_key = {c["key"]: c for c in cls.result["candidates"]}

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()


class ReimplementationTest(EvidenceRepo):
    commits = [{"src/lib.rs": STEPS + BUILD, "src/other.rs": REBUILD + WRAPPER}]

    def test_a_function_that_calls_the_same_helpers_is_a_hidden_partner(self):
        found = self.by_key["hidden_partner:src/lib.rs::build|src/other.rs::rebuild"]
        self.assertTrue(found["evidence"]["h6"]["reimplementation"])
        self.assertEqual(found["reading"], "hidden-duplicate")

    def test_a_function_that_also_calls_the_original_is_no_reimplementation(self):
        self.assertNotIn("hidden_partner:src/lib.rs::build|src/other.rs::wrapper", self.by_key)


METHOD_NAMES = """
impl Stack {
    pub fn push(&mut self, value: u32) { self.items.extend([value]); }
    pub fn insert(&mut self, value: u32) { self.items.extend([value]); }
    pub fn is_empty(&self) -> bool { self.items.len() == 0 }
    pub fn new() -> Stack { Stack { items: vec![] } }
}
"""

COLLECT = """
pub fn collect(names: &[String]) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut order = Vec::new();
    for name in names {
        if !name.is_empty() {
            seen.insert(name.clone());
            order.push(name.clone());
        }
    }
    seen
}
"""

RECORD = """
pub fn record(rows: &mut Rows, line: &str) {
    if line.is_empty() || line.starts_with('#') {
        return;
    }
    let width = line.len() + 2;
    let height = rows.height * 3 - width;
    let area = width * height / 4;
    rows.index.insert(area, Row::new());
    match area % 7 {
        0 => rows.first = area,
        1 | 2 => rows.second = area + 1,
        _ => rows.lines.push(line.to_string()),
    }
}
"""


class StandardMethodNameTest(EvidenceRepo):
    commits = [{"src/lib.rs": COLLECT, "src/other.rs": RECORD, "src/stack.rs": METHOD_NAMES}]

    def test_functions_that_share_only_method_names_of_unknown_receivers_are_no_hidden_partners(self):
        self.assertEqual([key for key in self.by_key if key.startswith("hidden_partner")], [])


class StrongHistoryReimplementationTest(EvidenceRepo):
    commits = [{"src/lib.rs": STEPS + BUILD + f"const V: u32 = {n};\n", "src/other.rs": REBUILD} for n in range(20)]
    authors = ["Fixture <fixture@example.invalid>", "Other <other@example.invalid>"]

    def test_a_hidden_duplicate_under_3_shared_commits_is_static_evidence(self):
        found = self.by_key["hidden_partner:src/lib.rs::build|src/other.rs::rebuild"]
        self.assertFalse(self.result["history_weak"])
        self.assertEqual((found["evidence"]["h6"]["support"], found["tier"]), (1, "static"))


def twin(name, extra=""):
    return f"""
pub fn {name}(items: &[u32], limit: u32) -> u32 {{
    let mut total = 0;
    for item in items {{
        if *item > limit {{
            total += item * 2;
        }}
    }}{extra}
    let shown = total + 10;
    shown
}}
"""


FIX = """
    if total > 1000 {
        total = 1000;
    }"""


class DivergedTwinTest(EvidenceRepo):
    commits = [
        {"src/lib.rs": twin("first") + twin("second")},
        {"src/lib.rs": twin("first", FIX) + twin("second")},
    ]

    def test_a_pair_where_1_copy_changed_alone_and_drifted_is_a_diverged_twin(self):
        found = self.by_key["unify:src/lib.rs::first|src/lib.rs::second"]
        self.assertEqual(found["reading"], "diverged-twin")
        diverged = found["evidence"]["h2"]["diverged"]
        self.assertEqual([row["changed"] for row in diverged], ["a"])
        self.assertLess(diverged[0]["ratio_after"], diverged[0]["ratio_before"])


def bump(number):
    return f"\n    total += {number};"


def twins_at(number):
    return {"src/lib.rs": twin("first", bump(number)) + twin("second", bump(number))}


WIDE_FILES = {f"src/wide{number}.rs": f"pub fn wide{number}() -> u32 {{ {number} }}\n" for number in range(31)}
TWINS = "unify:src/lib.rs::first|src/lib.rs::second"


class WideCommitTest(EvidenceRepo):
    commits = [twins_at(0), twins_at(1), {**twins_at(2), **WIDE_FILES}]

    def test_a_commit_over_the_file_limit_does_not_count_as_co_change(self):
        self.assertEqual(self.by_key[TWINS]["evidence"]["h2"]["shared"], 2)

    def test_the_limit_and_the_skipped_count_are_reported(self):
        self.assertEqual(self.result["config"]["wide_commit_files"], 30)
        self.assertEqual(self.result["history"]["src/lib.rs"]["wide_skipped"], 1)


class StrongHistoryTest(EvidenceRepo):
    commits = [twins_at(number) for number in range(20)]
    authors = [FIXTURE_AUTHOR, OTHER_AUTHOR]

    def test_20_commits_by_2_authors_keep_the_history_tier(self):
        self.assertFalse(self.result["history_weak"])
        self.assertEqual((self.by_key[TWINS]["reading"], self.by_key[TWINS]["tier"]), ("same-duck", "history"))


CODES = [f"code{number}" for number in range(3)]
PAIR = "hidden_partner:src/lib.rs::delta|src/other.rs::partner"


def codes_commit(lib_codes, other_codes):
    return {"src/lib.rs": delta(lib_codes), "src/other.rs": partner(other_codes)}


class LowConfidencePartnerTest(EvidenceRepo):
    commits = [
        *(codes_commit(CODES[:size], CODES[:size]) for size in range(1, 4)),
        *(codes_commit(CODES + [f"x{number}"], CODES) for number in range(8)),
        *(codes_commit(CODES + ["x7"], CODES + [f"y{number}"]) for number in range(8)),
    ]

    def test_3_shared_commits_under_confidence_0_3_both_ways_are_no_hidden_partner(self):
        self.assertNotIn(PAIR, self.by_key)


class PartnersInOneFileTest(EvidenceRepo):
    commits = [{"src/lib.rs": delta(CODES[:size]) + partner(CODES[:size])} for size in range(1, 4)]

    def test_a_pair_inside_the_target_file_is_reported_once(self):
        pairs = [sorted(c["functions"]) for c in self.result["candidates"] if c["type"] == "hidden_partner"]
        self.assertEqual(pairs, [["src/lib.rs::delta", "src/lib.rs::partner"]])


class StrongHistoryPartnerTest(EvidenceRepo):
    commits = [codes_commit(CODES + [f"z{number}"], CODES + [f"z{number}"]) for number in range(20)]
    authors = [FIXTURE_AUTHOR, OTHER_AUTHOR]

    def test_a_hidden_duplicate_with_shared_commits_keeps_the_history_tier(self):
        self.assertEqual(self.by_key[PAIR]["tier"], "history")


class TestFilePartnerTest(EvidenceRepo):
    commits = [{"src/lib.rs": delta(CODES[:size]), "src/codes_test.rs": partner(CODES[:size])} for size in range(1, 4)]

    def test_a_function_in_a_test_file_is_no_co_change_partner(self):
        self.assertNotIn("hidden_partner:src/lib.rs::delta|src/codes_test.rs::partner", self.by_key)


Span = namedtuple("Span", "path start_line end_line")
SPANS = {
    "a.rs::big": Span("a.rs", 1, 40),
    "a.rs::small": Span("a.rs", 50, 55),
    "b.rs::small": Span("b.rs", 1, 6),
}


class SpanContext:
    def record(self, function_id):
        return SPANS[function_id]


def pass_through(key, *functions):
    path = SPANS[functions[0]].path
    evidence = {"m7": {"callers": 1}}
    return {"key": key, "type": "pass_through", "tier": "static", "functions": list(functions), "path": path, "start_line": 1, "evidence": evidence}


def ladder_evidence(same_bucket, alpha_equal, relation, pure):
    return {"m3": {"same_bucket": same_bucket}, "m1": {"alpha_equal": alpha_equal}, "h4": {"relation": relation}, "h7": {"pure": pure}}


class SamenessLadderTest(unittest.TestCase):
    def test_every_rung_held_reaches_testable_as_pure(self):
        self.assertEqual(sameness(ladder_evidence(True, True, "equal", True)), {"rung": 4, "of": 4, "name": "testable as pure"})

    def test_the_ladder_stops_at_the_first_rung_that_fails(self):
        self.assertEqual(sameness(ladder_evidence(True, False, "equal", True))["name"], "signature bucket")

    def test_a_different_signature_reaches_no_rung(self):
        self.assertEqual(sameness(ladder_evidence(False, True, "equal", True))["rung"], 0)


class SplitConfirmTest(unittest.TestCase):
    def test_2_exclusive_commits_per_component_do_not_confirm_a_split(self):
        self.assertFalse(is_confirmed([["a", "b"], ["c", "d"]]))

    def test_3_exclusive_commits_in_2_components_confirm_a_split(self):
        self.assertTrue(is_confirmed([["a", "b", "c"], ["d", "e", "f"]]))


class TieBreakTest(unittest.TestCase):
    def test_equal_evidence_puts_same_file_before_other_files_then_smaller_functions(self):
        found = [
            pass_through("cross", "a.rs::small", "b.rs::small"),
            pass_through("big", "a.rs::big"),
            pass_through("small", "a.rs::small"),
        ]
        ordered = sorted(found, key=lambda item: report_order(item, SpanContext()))
        self.assertEqual([item["key"] for item in ordered], ["small", "big", "cross"])


def dropped_pair(name, band, ratio):
    return {"a": f"a.rs::{name}", "b": "a.rs::other", "band": band, "ratio": ratio, "no_candidate": "M2 template ratio 0.0 is under 0.5"}


class DroppedPairTest(unittest.TestCase):
    def test_the_report_lists_the_same_band_and_counts_the_other_pairs(self):
        lines = "\n".join(dropped_lines([dropped_pair("far", "gap", 0.7), dropped_pair("near", "same", 0.95)]))
        self.assertIn("`near` and `other`: similarity 0.95", lines)
        self.assertNotIn("`far`", lines)
        self.assertIn("1 more pairs under the band same are in dropped_pairs of the sweep2 output", lines)

    def test_no_pair_gives_no_section(self):
        self.assertEqual(dropped_lines([]), [])


if __name__ == "__main__":
    unittest.main()
