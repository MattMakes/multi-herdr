import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
LANE = REPO / "skills/humanize-code/lanes/complexity/complexity_lane.py"
FAKE_ANALYSER = HERE / "fixtures/fake-analyser"
NODE = shutil.which("node")

TANGLED_RUST = """pub fn tangle(a: u32, b: u32, c: u32) -> u32 {
    let mut total = 0;
    for i in 0..a {
        if i % 2 == 0 && b > 1 {
            total += 1;
        } else if i % 3 == 0 || c > 2 {
            total += 2;
        } else if i % 5 == 0 {
            total += 3;
        } else if i % 7 == 0 {
            total += 4;
        } else if i % 11 == 0 {
            total += 5;
        } else if i % 13 == 0 {
            total += 6;
        }
    }
    total
}
"""


SIZED_RUST = """fn first() {
    work();
}

fn tangle(a: u32) -> u32 {
    let b = a + 1;
    let c = b + 1;
    let d = c + 1;
    let e = d + 1;
    let f = e + 1;
    let g = f + 1;
    let h = g + 1;
    h
}




#[inline]
fn tidy() {
    work();
}
"""


def run_lane(repo, *args):
    return subprocess.run(
        [sys.executable, "-I", str(LANE), *args],
        cwd=repo,
        capture_output=True,
        text=True,
    )


def make_repo(top, files):
    repo = Path(top) / "repo"
    (repo / ".git").mkdir(parents=True)
    for name, text in files.items():
        (repo / name).parent.mkdir(parents=True, exist_ok=True)
        (repo / name).write_text(text)
    return repo


def analyse_with_fake(repo, *files):
    done = run_lane(repo, "analyze", "--analyser", str(FAKE_ANALYSER), "--out", "c.json", *[a for f in files for a in ("--file", f)])
    return done, (repo / "c.json")


@unittest.skipIf(NODE is None, "node is not on PATH, and the fake analyser runs under node")
class FakeAnalyserTests(unittest.TestCase):
    def setUp(self):
        self.top = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.top)

    def test_an_error_and_a_warning_become_two_complex_candidates(self):
        repo = make_repo(self.top, {"src/a.rs": "fn a() {}\n"})
        done, out = analyse_with_fake(repo, "src/a.rs")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(
            json.loads(out.read_text()),
            {
                "lane": "C",
                "candidates": [
                    {
                        "lane": "C",
                        "id": "C-001",
                        "type": "complex",
                        "path": "src/a.rs",
                        "start_line": 5,
                        "end_line": None,
                        "function": "tangle",
                        "evidence": {"metric": "cyclomaticComplexity", "value": 14, "threshold": 10, "severity": "error", "size": None},
                        "reading": "cyclomaticComplexity",
                        "proposed_outcome": "Extract method",
                    },
                    {
                        "lane": "C",
                        "id": "C-002",
                        "type": "complex",
                        "path": "src/a.rs",
                        "start_line": 20,
                        "end_line": None,
                        "function": "tidy",
                        "evidence": {"metric": "maintainabilityIndex", "value": 55.5, "threshold": 60, "severity": "warn", "size": None},
                        "reading": "maintainabilityIndex",
                        "proposed_outcome": "Reduce Halstead Volume",
                    },
                ],
            },
        )

    def test_candidates_are_sorted_by_path_then_line_whatever_the_analyser_order(self):
        repo = make_repo(self.top, {"b.rs": "", "a.rs": ""})
        done, out = analyse_with_fake(repo, "b.rs", "a.rs")
        self.assertEqual(done.returncode, 0, done.stderr)
        order = [(c["id"], c["path"], c["start_line"]) for c in json.loads(out.read_text())["candidates"]]
        self.assertEqual(order, [("C-001", "a.rs", 5), ("C-002", "a.rs", 20), ("C-003", "b.rs", 5), ("C-004", "b.rs", 20)])

    def test_two_runs_write_the_same_bytes(self):
        repo = make_repo(self.top, {"b.rs": "", "a.rs": ""})
        analyse_with_fake(repo, "b.rs", "a.rs")
        first = (repo / "c.json").read_bytes()
        analyse_with_fake(repo, "a.rs", "b.rs")
        self.assertEqual((repo / "c.json").read_bytes(), first)

    def test_each_value_carries_the_size_and_rank_of_its_rust_function(self):
        repo = make_repo(self.top, {"src/a.rs": SIZED_RUST})
        done, out = analyse_with_fake(repo, "src/a.rs")
        self.assertEqual(done.returncode, 0, done.stderr)
        found = {c["function"]: (c["end_line"], c["evidence"]["size"]) for c in json.loads(out.read_text())["candidates"]}
        self.assertEqual(found, {
            "tangle": (14, {"lines": 10, "rank": 1, "of": 3}),
            "tidy": (22, {"lines": 3, "rank": 2, "of": 3}),
        })

    def test_a_function_that_the_source_does_not_hold_at_that_line_has_no_size(self):
        repo = make_repo(self.top, {"src/a.rs": "fn tangle() {}\n"})
        done, out = analyse_with_fake(repo, "src/a.rs")
        self.assertEqual(done.returncode, 0, done.stderr)
        sizes = [c["evidence"]["size"] for c in json.loads(out.read_text())["candidates"]]
        self.assertEqual(sizes, [None, None])

    def test_the_nearest_config_sets_the_threshold_of_the_files_below_it(self):
        config = json.dumps({"thresholds": {"cyclomaticComplexity": {"error": 7}}})
        repo = make_repo(self.top, {"top.rs": "", "deep/.static-analysisrc.json": config, "deep/x/inner.rs": ""})
        done, out = analyse_with_fake(repo, "top.rs", "deep/x/inner.rs")
        self.assertEqual(done.returncode, 0, done.stderr)
        thresholds = {c["path"]: c["evidence"]["threshold"] for c in json.loads(out.read_text())["candidates"] if c["reading"] == "cyclomaticComplexity"}
        self.assertEqual(thresholds, {"top.rs": 10, "deep/x/inner.rs": 7})

    def test_an_analyser_failure_exits_1_with_its_first_stderr_line(self):
        repo = make_repo(self.top, {"crash.rs": ""})
        done, out = analyse_with_fake(repo, "crash.rs")
        self.assertEqual(done.returncode, 1)
        self.assertIn("fake analyser: cannot parse crash.rs", done.stderr)
        self.assertNotIn("second line", done.stderr)
        self.assertFalse(out.exists())


class CommandLineTests(unittest.TestCase):
    def setUp(self):
        self.top = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.top)

    def test_doctor_exits_3_and_names_the_absent_analyser_folder(self):
        repo = make_repo(self.top, {})
        done = run_lane(repo, "doctor", "--analyser", str(Path(self.top) / "absent"))
        self.assertEqual(done.returncode, 3)
        self.assertEqual(len(done.stderr.splitlines()), 1)
        self.assertIn("absent", done.stderr)

    def test_analyze_without_out_is_a_usage_error(self):
        repo = make_repo(self.top, {"a.rs": ""})
        done = run_lane(repo, "analyze", "--file", "a.rs", "--analyser", str(FAKE_ANALYSER))
        self.assertEqual(done.returncode, 2)
        self.assertIn("--out", done.stderr)


def real_analyser():
    folder = os.environ.get("HUMANIZE_CODE_ANALYSER")
    horch = shutil.which("horch")
    if folder is None and horch is not None:
        folder = str(Path(horch).parent / "complexity-sweep")
    if folder is not None and (Path(folder) / "code/cli/dist/index.js").is_file():
        return folder
    return None


@unittest.skipIf(NODE is None or real_analyser() is None, "node or the complexity analyser that ships with horch is absent")
class RealAnalyserTests(unittest.TestCase):
    def test_the_shipped_analyser_flags_a_tangled_rust_function(self):
        top = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, top)
        repo = make_repo(top, {"src/tangle.rs": TANGLED_RUST})
        done = run_lane(repo, "analyze", "--analyser", real_analyser(), "--file", "src/tangle.rs", "--out", "c.json")
        self.assertEqual(done.returncode, 0, done.stderr)
        candidates = json.loads((repo / "c.json").read_text())["candidates"]
        readings = {(c["function"], c["path"], c["start_line"], c["reading"]) for c in candidates}
        self.assertIn(("tangle", "src/tangle.rs", 1, "cyclomaticComplexity"), readings)


if __name__ == "__main__":
    unittest.main()
