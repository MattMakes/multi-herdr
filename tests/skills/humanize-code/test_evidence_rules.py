from pathlib import Path
import tempfile
import unittest

from history_repo import git
from support import read_json, run_tool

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


def commit_files(root, files, step):
    for path, text in files.items():
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", f"c{step}", step=step)


def build_repo(root, commits):
    git(root, "init", "-q", "-b", "main")
    for step, files in enumerate(commits, start=1):
        commit_files(root, files, step)
    return root


def sweeps(root):
    first = run_tool("sweep1", "--file", "src/lib.rs", "--scope", "src", "--out", "s1.json", cwd=root)
    assert first.returncode == 0, first.stderr
    second = run_tool("sweep2", "--sweep1", "s1.json", "--repo", ".", "--out", "s2.json", cwd=root)
    assert second.returncode == 0, second.stderr
    return read_json(root / "s2.json")


class EvidenceRepo(unittest.TestCase):
    commits = []

    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.result = sweeps(build_repo(Path(cls.temp.name), cls.commits))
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


if __name__ == "__main__":
    unittest.main()
