from __future__ import annotations

import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
SCRIPT = "scripts/skill-evals/evals.py"
HORCH = REPO / "target/debug/horch"

SECTIONS = [
    "Context",
    "Expected sequence",
    "Scenarios",
    "Results",
    "Failures and causes",
    "Changes made",
    "Decision",
    "Next",
]


def load_evals():
    spec = importlib.util.spec_from_file_location("evals", REPO / SCRIPT)
    module = importlib.util.module_from_spec(spec)
    sys.modules["evals"] = module
    spec.loader.exec_module(module)
    return module


evals = load_evals()


def digest_of(skill_dir: Path) -> str:
    files = [p.relative_to(skill_dir).as_posix() for p in skill_dir.rglob("*") if p.is_file()]
    return evals.content_digest(skill_dir, files)


def record(**changes) -> str:
    fields = {
        "er": "ER-001",
        "skill": "alpha",
        "skill_digest": "sha256:" + "0" * 64,
        "date": "2026-12-27",
        "kind": "baseline",
        "harness": "claude",
        "model": "claude-opus-5-6",
        "spec": "eval-results/alpha/spec.yaml",
        "scores": "\n  supportive: 0.9\n  neutral: 0.7\n  competing: 0.5\n  overall: 0.7",
        "previous": "null",
        "delta": "null",
        "verdict": "baseline",
    } | changes
    front = "\n".join(f"{key}: {value}".replace(": \n", ":\n") for key, value in fields.items())
    body = "\n".join(f"## {name}\n\nText.\n" for name in SECTIONS)
    return f"---\n{front}\n---\n\n{body}"


def scores(overall: float) -> str:
    return f"{{supportive: 0.9, neutral: 0.7, competing: 0.5, overall: {overall}}}"


class EvalsRepo(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.repo = Path(temp.name).resolve() / "repo"
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")} | {
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@example.com",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@example.com",
        }
        self.write(SCRIPT, (REPO / SCRIPT).read_text())
        self.write(".gitignore", "__pycache__/\n")
        self.write("skills/copied.json", "[]\n")
        for skill in ("alpha", "beta"):
            self.write(f"skills/{skill}/SKILL.md", f"# {skill}\n")
            self.write(f"skills/{skill}/graph/logic.yaml", "nodes: []\n")
        self.git("init", "-q", "-b", "main")
        self.commit()
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")

    def write(self, path: str, text: str) -> None:
        target = self.repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)

    def git(self, *args: str) -> None:
        subprocess.run(["git", *args], cwd=self.repo, env=self.env, check=True, capture_output=True)

    def commit(self) -> None:
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "change")

    def add_record(self, number: int = 1, folder: str = "alpha", **changes) -> None:
        er = f"ER-{number:03d}"
        fields = {
            "er": er,
            "skill": folder,
            "spec": f"eval-results/{folder}/spec.yaml",
            "skill_digest": digest_of(self.repo / "skills" / folder),
        }
        self.write(f"eval-results/{folder}/spec.yaml", "steps: []\n")
        self.write(f"eval-results/{folder}/{er}.md", record(**(fields | changes)))

    def run_evals(self, *args: str, code: int = 0) -> str:
        done = subprocess.run(
            [sys.executable, "-B", SCRIPT, *args],
            cwd=self.repo, env=self.env, capture_output=True, text=True,
        )
        output = done.stdout + done.stderr
        self.assertEqual(done.returncode, code, output)
        return output


class CheckOfChangedSkills(EvalsRepo):
    def test_a_changed_skill_fails_until_a_record_has_its_new_digest(self):
        self.add_record()
        self.commit()
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")
        self.run_evals("check")

        self.write("skills/alpha/SKILL.md", "# alpha, reworded\n")
        self.commit()
        output = self.run_evals("check", code=1)
        self.assertIn("alpha", output)
        self.assertIn("python3 scripts/skill-evals/evals.py next alpha", output)
        self.assertIn(digest_of(self.repo / "skills/alpha"), output)
        self.assertNotIn("beta: its content", output)

        self.add_record(2, kind="change", previous="ER-001", delta="0", verdict="same")
        self.run_evals("check")

    def test_a_new_skill_that_git_does_not_track_yet_needs_a_record(self):
        self.write("skills/gamma/SKILL.md", "# gamma\n")
        self.assertIn("gamma", self.run_evals("check", code=1))
        self.add_record(folder="gamma")
        self.run_evals("check")

    def test_a_change_of_the_executable_bit_needs_a_record(self):
        (self.repo / "skills/alpha/SKILL.md").chmod(0o755)
        self.assertIn("alpha: its content", self.run_evals("check", code=1))

    def test_a_change_that_is_not_skill_content_needs_no_record(self):
        self.write("skills/alpha/graph/logic.yaml", "nodes: [changed]\n")
        self.write("skills/alpha/.hidden", "x\n")
        self.write("skills/alpha/__pycache__/x.pyc", "x\n")
        self.write("skills/copied.json", "[1]\n")
        shutil.rmtree(self.repo / "skills/beta")
        self.run_evals("check")

    def test_an_ignored_file_does_not_change_the_digest_that_a_record_must_have(self):
        self.write("skills/alpha/SKILL.md", "# alpha, reworded\n")
        self.add_record()
        self.write("skills/alpha/__pycache__/x.pyc", "x\n")
        self.run_evals("check")

    def test_a_skill_that_only_the_base_branch_changed_needs_no_record(self):
        self.git("switch", "-q", "-c", "work")
        self.git("switch", "-q", "main")
        self.write("skills/beta/SKILL.md", "# beta, reworded\n")
        self.commit()
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")
        self.git("switch", "-q", "work")
        self.run_evals("check")

    def test_base_names_the_commit_to_compare_with(self):
        self.write("skills/alpha/SKILL.md", "# alpha, reworded\n")
        self.commit()
        self.run_evals("check", "--base", "HEAD")
        self.run_evals("check", "--base", "HEAD^1", code=1)


class CheckOfPendingSkills(EvalsRepo):
    def test_a_skill_with_no_record_is_pending_and_fails_only_with_require_all(self):
        self.add_record()
        output = self.run_evals("check")
        self.assertRegex(output, r"(?m)^pending: beta$")
        self.assertNotRegex(output, r"(?m)^pending: alpha$")
        self.run_evals("check", "--require-all", code=1)
        self.add_record(folder="beta")
        self.run_evals("check", "--require-all")


class CheckOfTheBase(EvalsRepo):
    def test_a_base_that_the_checkout_lacks_is_an_error_that_names_the_fetch(self):
        self.git("update-ref", "-d", "refs/remotes/origin/main")
        output = self.run_evals("check", code=2)
        self.assertIn("origin/main", output)
        self.assertIn("git fetch", output)

    def test_a_shallow_clone_with_no_common_commit_is_an_error_that_names_the_fetch(self):
        self.git("checkout", "-q", "--orphan", "cut")
        self.write("other", "x\n")
        self.commit()
        output = self.run_evals("check", code=2)
        self.assertIn("no common commit", output)
        self.assertIn("git fetch", output)


class CheckOfRecords(EvalsRepo):
    def assert_rejected(self, expected: str, **changes) -> None:
        self.add_record(**changes)
        output = self.run_evals("check", code=1)
        self.assertIn("ER-001.md", output)
        self.assertIn(expected, output)

    def test_each_front_matter_rule_names_its_key(self):
        cases = {
            "er": "ER-002",
            "skill": "beta",
            "skill_digest": "sha256:abc",
            "date": "2026-13-01",
            "kind": "first",
            "harness": "",
            "model": "",
            "spec": "eval-results/beta/spec.yaml",
            "scores": "{supportive: 0.9, neutral: 0.7, overall: 0.7}",
            "previous": "ER-001",
            "delta": "much",
            "verdict": "better",
        }
        for key, value in cases.items():
            with self.subTest(key):
                self.assert_rejected(f"{key}:", **{key: value})

    def test_a_score_outside_0_to_1_fails(self):
        for overall in ("1.1", "-0.1", "nan", "high"):
            with self.subTest(overall):
                self.assert_rejected("scores:", scores=scores(overall))

    def test_keys_must_have_the_contract_order(self):
        self.add_record()
        path = self.repo / "eval-results/alpha/ER-001.md"
        text = path.read_text()
        path.write_text(text.replace("er: ER-001\nskill: alpha\n", "skill: alpha\ner: ER-001\n"))
        self.assertIn("keys", self.run_evals("check", code=1))

    def test_a_missing_section_fails_and_a_heading_in_a_code_block_is_not_a_section(self):
        self.add_record()
        path = self.repo / "eval-results/alpha/ER-001.md"
        text = path.read_text()
        path.write_text(text.replace("## Results\n\nText.", "## Results\n\n```\n## Output\n```"))
        self.run_evals("check")
        path.write_text(text.replace("## Decision\n", ""))
        self.assertIn("Decision", self.run_evals("check", code=1))

    def test_the_compliance_spec_must_exist(self):
        self.add_record()
        (self.repo / "eval-results/alpha/spec.yaml").unlink()
        self.assertIn("spec.yaml", self.run_evals("check", code=1))

    def test_a_gap_in_the_numbers_fails(self):
        self.add_record(1)
        self.add_record(3, kind="recheck", previous="ER-001", delta="0", verdict="same")
        self.assertIn("ER-002", self.run_evals("check", code=1))

    def test_delta_and_verdict_must_agree_with_the_scores(self):
        self.add_record(1, scores=scores(0.7))
        good = {"kind": "change", "previous": "ER-001", "scores": scores(0.8)}
        self.add_record(2, **good, delta="0.1", verdict="improved")
        self.run_evals("check")
        self.add_record(2, **good, delta="null", verdict="baseline")
        self.run_evals("check")
        for delta, verdict, expected in (
            ("0.3", "improved", "delta:"),
            ("0.1", "regressed", "verdict:"),
            ("null", "improved", "verdict:"),
            ("0.1", "baseline", "verdict:"),
        ):
            with self.subTest(delta=delta, verdict=verdict):
                self.add_record(2, **good, delta=delta, verdict=verdict)
                self.assertIn(expected, self.run_evals("check", code=1))

    def test_an_older_record_cannot_be_edited_or_deleted(self):
        self.add_record(1)
        self.add_record(2, kind="recheck", previous="ER-001", delta="0", verdict="same")
        self.commit()
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")
        self.add_record(1, model="another")
        self.assertIn("eval-results/alpha/ER-001.md", self.run_evals("check", code=1))
        self.git("checkout", "-q", "--", ".")
        (self.repo / "eval-results/alpha/ER-002.md").unlink()
        self.assertIn("eval-results/alpha/ER-002.md", self.run_evals("check", code=1))


class Next(EvalsRepo):
    def test_next_prints_the_path_after_the_newest_record(self):
        self.assertEqual(self.run_evals("next", "alpha"), "eval-results/alpha/ER-001.md\n")
        self.add_record()
        self.assertEqual(self.run_evals("next", "alpha"), "eval-results/alpha/ER-002.md\n")

    def test_next_refuses_a_name_that_is_not_a_skill(self):
        self.assertIn("alhpa", self.run_evals("next", "alhpa", code=2))


class Trend(EvalsRepo):
    def setUp(self):
        super().setUp()
        self.add_record(1, scores=scores(0.8))
        self.add_record(
            2, date="2026-12-28", kind="change", scores=scores(0.6),
            previous="ER-001", delta="-0.2", verdict="regressed",
        )
        self.add_record(1, folder="beta", scores=scores(0.4))

    def test_trend_of_a_skill_prints_each_record_oldest_first(self):
        lines = self.run_evals("trend", "alpha").splitlines()
        self.assertEqual([line.split()[0] for line in lines], ["ER-001", "ER-002"])
        for value in ("2026-12-28", "0.90", "0.70", "0.50", "0.60", "-0.20", "regressed"):
            self.assertIn(value, lines[1])

    def test_trend_of_all_skills_prints_the_lowest_newest_score_first_and_each_regression(self):
        output = self.run_evals("trend")
        newest, regressions = output.split("regressions:\n")
        self.assertEqual([line.split()[0] for line in newest.splitlines()], ["beta", "alpha"])
        self.assertIn("0.60", newest)
        self.assertNotIn("0.80", newest)
        self.assertEqual([line.split()[:2] for line in regressions.splitlines()], [["alpha", "ER-002"]])

    def test_trend_refuses_a_name_that_is_not_a_skill(self):
        self.assertIn("alhpa", self.run_evals("trend", "alhpa", code=2))


class ContentDigest(unittest.TestCase):
    FIXTURE = {
        "SKILL.md": "---\nname: zz-digest\ndescription: Use when a test needs a digest.\n---\n\n# Zz\n",
        "graph.md": "kept\n",
        "references/a.md": "a\n",
        "references/graph/b.md": "kept\n",
        "references/é.md": "é\n",
        "references-b.md": "sorts before references/\n",
        "scripts/run.sh": "#!/bin/sh\n",
        "graph/logic.yaml": "nodes: []\n",
        ".hidden": "x\n",
        "references/.hidden": "x\n",
    }
    HORCH_CONTENT_DIGEST = "sha256:d77f043daeb8d20f7888df847a9ac324088e60e72acf73181110a8fb4d3080f3"

    def test_the_digest_equals_the_value_that_horch_printed_for_the_same_files(self):
        with tempfile.TemporaryDirectory() as temp:
            for rel, text in self.FIXTURE.items():
                path = Path(temp, rel)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)
            Path(temp, "scripts/run.sh").chmod(0o755)
            self.assertEqual(digest_of(Path(temp)), self.HORCH_CONTENT_DIGEST)

    @unittest.skipUnless(HORCH.is_file(), "target/debug/horch is not built; the gate builds it first")
    def test_the_digest_equals_the_one_of_the_built_horch(self):
        with tempfile.TemporaryDirectory() as temp:
            env = os.environ | {"HORCH_STATE_DIR": temp, "HORCH_LEDGER_DB": f"{temp}/ledger.sqlite3"}

            def horch(*args: str) -> str:
                return subprocess.run(
                    [HORCH, "skills", *args], env=env, check=True, capture_output=True, text=True
                ).stdout

            for skill in ("tdd", "game-highlight-reel"):
                with self.subTest(skill):
                    shown = json.loads(horch("show", skill, "--json"))["content_digest"]
                    self.assertEqual(digest_of(Path(horch("path", skill).strip())), shown)


if __name__ == "__main__":
    unittest.main()
