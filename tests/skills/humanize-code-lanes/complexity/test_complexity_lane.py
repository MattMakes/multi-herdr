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
sys.path.insert(0, str(REPO / "skills/humanize-code/scripts"))

from report import complexity_evidence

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


METHODS_RUST = """struct Roster;

impl Roster {
    fn names(&self) -> u32 {
        1
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn checks() {
        run();
    }
}
"""

FLAT_RUST = """fn names(keys: &Keys) -> Vec<&str> {
    keys.iter().map(|s| s.as_str()).collect()
}

fn rules_of(base: Option<Base>) -> u32 {
    match base {
        Some(b) => b.rules,
        None => 0,
    }
}

fn listed(windows: &Windows) -> bool {
    let known = windows.get(|b| b.in_place);
    known.is_some_and(|l| l.iter().any(|h| h == 1 || h == 2));
    known
}
"""

NESTED_RUST = """fn dirs(home: Option<u32>, other: Option<u32>) -> Vec<u32> {
    let mut dirs = Vec::new();
    if let Some(home) = home {
        dirs.push(home);
    }
    if let Some(dir) = other {
        if dir > 1 {
            dirs.push(dir);
        }
    }
    dirs
}
fn loads(files: &[u32]) {
    for path in files {
        match read(path, |text| parse(text)) {
            Ok(base) => {
                keep(base);
            }
            Err(error) => {
                report(error);
            }
        }
    }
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


def violation(name, line, metric, value, threshold):
    return {"functionName": name, "line": line, "metric": metric, "value": value, "threshold": threshold, "severity": "error"}


def analyse_with_fake(repo, *files, violations=None, functions=()):
    if violations is not None:
        (repo / "fake-output.json").write_text(json.dumps({"violations": violations, "functions": list(functions)}))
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
                        "end_line": 5,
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
                        "end_line": 20,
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

    def test_a_method_and_a_test_function_have_an_integer_end_line(self):
        source = METHODS_RUST
        repo = make_repo(self.top, {"src/a.rs": source})
        done, out = analyse_with_fake(repo, "src/a.rs", violations=[
            violation("Roster::names", 4, "cyclomaticComplexity", 11, 10),
            violation("checks", 12, "cyclomaticComplexity", 11, 10),
        ])
        self.assertEqual(done.returncode, 0, done.stderr)
        found = {c["function"]: (c["end_line"], c["evidence"]["size"]) for c in json.loads(out.read_text())["candidates"]}
        self.assertEqual(found, {"Roster::names": (6, {"lines": 3, "rank": 1, "of": 1}), "checks": (14, None)})

    def suspects(self, source, *functions):
        repo = make_repo(self.top, {"src/a.rs": source})
        found = [violation(name, line, "scopeDepthRatio", value, 1.5) for name, line, value, _ in functions]
        rows = [{"name": name, "line": line, "metrics": {"scopeDepthWeightedLoc": weighted}} for name, line, _, weighted in functions]
        done, out = analyse_with_fake(repo, "src/a.rs", violations=found, functions=rows)
        self.assertEqual(done.returncode, 0, done.stderr)
        return {c["function"]: c for c in json.loads(out.read_text())["candidates"]}

    def test_a_flat_function_that_scores_only_by_closures_and_expression_arms_is_parser_suspect(self):
        found = self.suspects(FLAT_RUST, ("names", 1, 2, 2), ("rules_of", 5, 7 / 3, 7), ("listed", 12, 2, 6))
        flat = {name: c["evidence"]["parser_suspect"]["value_without_extra_levels"] for name, c in found.items()}
        self.assertEqual(flat, {"names": 1.0, "rules_of": 1.0, "listed": 1.0})
        self.assertTrue(found["names"]["proposed_outcome"].startswith("leave"))

    def test_nested_blocks_are_not_parser_suspect(self):
        found = self.suspects(NESTED_RUST, ("dirs", 1, 11 / 7, 11), ("loads", 13, 3.4, 17))
        self.assertEqual({name: "parser_suspect" in c["evidence"] for name, c in found.items()}, {"dirs": False, "loads": False})
        self.assertEqual(found["dirs"]["proposed_outcome"], "Early return / guard clause")

    def test_a_function_that_the_source_does_not_hold_at_that_line_ends_at_its_start_line_and_has_no_size(self):
        repo = make_repo(self.top, {"src/a.rs": "fn tangle() {}\n", "web/b.js": ""})
        done, out = analyse_with_fake(repo, "src/a.rs", "web/b.js")
        self.assertEqual(done.returncode, 0, done.stderr)
        found = [(c["path"], c["end_line"], c["evidence"]["size"]) for c in json.loads(out.read_text())["candidates"]]
        self.assertEqual(found, [("src/a.rs", 5, None), ("src/a.rs", 20, None), ("web/b.js", 5, None), ("web/b.js", 20, None)])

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


class ReportTests(unittest.TestCase):
    def test_the_report_marks_a_parser_suspect_value(self):
        suspect = {"value_without_extra_levels": 1.0}
        evidence = {"metric": "scopeDepthRatio", "value": 2, "threshold": 1.5, "severity": "error", "size": None, "parser_suspect": suspect}
        lines = complexity_evidence(evidence)
        self.assertEqual(len(lines), 2)
        self.assertTrue(lines[1].startswith("- parser-suspect: "))
        self.assertIn("1.0", lines[1])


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
