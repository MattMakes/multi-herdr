from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
LINT = "scripts/check-changelog-fragments.sh"
PREPARE = "scripts/release-prepare.sh"

CHANGELOG = """# Changelog

## Unreleased

## v1.2.3 - 2026-01-02

- Old entry.
"""

CARGO_TOML = """[workspace]
members = ["demo"]
resolver = "2"

[workspace.package]
version = "1.2.3"
edition = "2021"
"""

MEMBER_TOML = """[package]
name = "demo"
version.workspace = true
edition.workspace = true
"""


def workflow_step(workflow: str, name: str, **values: str) -> str:
    text = (ROOT / ".github/workflows" / workflow).read_text()
    step = re.search(rf"- name: {re.escape(name)}\n(.*?)(?=\n      - |\n  \S|\Z)", text, re.S)
    block = re.search(r"^ +run: \|\n(.*)", step[1], re.S | re.M)
    script = textwrap.dedent(block[1])
    for expression, value in values.items():
        script = re.sub(r"\$\{\{ \S*" + expression + r" \}\}", value, script)
    return script


class ScratchRepo(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = Path(temp.name).resolve()
        self.repo = self.temp / "repo"
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")} | {
            "GIT_CONFIG_GLOBAL": os.devnull,
            "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "t",
            "GIT_AUTHOR_EMAIL": "t@example.com",
            "GIT_COMMITTER_NAME": "t",
            "GIT_COMMITTER_EMAIL": "t@example.com",
            "GITHUB_OUTPUT": str(self.temp / "output"),
            "GITHUB_STEP_SUMMARY": str(self.temp / "summary"),
            "LC_ALL": "en_US.UTF-8",
        }
        self.write("CHANGELOG.md", CHANGELOG)
        self.write("changelog.d/README.md", "# Fragments\n\nNot a bullet.\n")

    def write(self, path: str, text: str) -> None:
        target = self.repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text)

    def read(self, path: str) -> str:
        return (self.repo / path).read_text()

    def run_in_repo(self, *argv: str) -> subprocess.CompletedProcess:
        return subprocess.run(argv, cwd=self.repo, env=self.env, capture_output=True, text=True)

    def succeed(self, *argv: str) -> str:
        done = self.run_in_repo(*argv)
        self.assertEqual(done.returncode, 0, f"{argv}\n{done.stdout}{done.stderr}")
        return done.stdout


class Lint(ScratchRepo):
    def lint(self) -> subprocess.CompletedProcess:
        return self.run_in_repo(str(ROOT / LINT), str(self.repo))

    def assert_passes(self):
        done = self.lint()
        self.assertEqual(done.returncode, 0, done.stderr)

    def assert_rejects(self, path: str, rule: str):
        done = self.lint()
        self.assertEqual(done.returncode, 1, done.stderr)
        self.assertIn(path, done.stderr)
        self.assertIn(rule, done.stderr)

    def test_a_folder_with_only_the_readme_passes(self):
        self.assert_passes()

    def test_valid_fragments_pass(self):
        for name, text in {
            "single line": "- One change.\n",
            "2-space continuation": "- One change\n  that goes on.\n",
            "multiple bullets": "- One change.\n- Fix: another\n  change.\n\n- Third.\n",
        }.items():
            with self.subTest(name):
                self.write("changelog.d/0-good-name.md", text)
                self.assert_passes()

    def test_an_invalid_file_name_is_rejected(self):
        for name in ["Upper.md", "two words.md", "note.txt", "-dash.md", "under_score.md", ".hidden.md"]:
            with self.subTest(name):
                self.write(f"changelog.d/{name}", "- A change.\n")
                self.assert_rejects(f"changelog.d/{name}", "file name")
                (self.repo / "changelog.d" / name).unlink()

    def test_a_subdirectory_is_rejected(self):
        self.write("changelog.d/nested/a.md", "- A change.\n")
        self.assert_rejects("changelog.d/nested", "subdirectory")

    def test_malformed_content_is_rejected(self):
        for text, rule in {
            "": "empty",
            " \n\n": "empty",
            "## Added\n- A change.\n": "heading",
            "A change.\n": "bullet",
            "* A change.\n": "bullet",
            "- A change\nthat goes on.\n": "bullet",
            "- A change\n that goes on.\n": "bullet",
            "  No bullet before this.\n": "bullet",
            "- A change.": "newline",
        }.items():
            with self.subTest(text):
                self.write("changelog.d/bad.md", text)
                self.assert_rejects("changelog.d/bad.md", rule)

    def test_every_malformed_fragment_is_named_in_1_run(self):
        self.write("changelog.d/first.md", "")
        self.write("changelog.d/second.md", "text\n")
        self.assert_rejects("changelog.d/first.md", "empty")
        self.assert_rejects("changelog.d/second.md", "bullet")

    def test_an_entry_under_unreleased_is_rejected(self):
        self.write("CHANGELOG.md", CHANGELOG.replace("## Unreleased\n", "## Unreleased\n\n- Direct.\n"))
        self.assert_rejects("CHANGELOG.md", "changelog.d/<slug>.md")

    def test_a_changelog_without_the_unreleased_heading_is_rejected(self):
        self.write("CHANGELOG.md", CHANGELOG.replace("## Unreleased\n", ""))
        self.assert_rejects("CHANGELOG.md", "## Unreleased")


class Release(ScratchRepo):
    def setUp(self):
        super().setUp()
        self.write("Cargo.toml", CARGO_TOML)
        self.write("demo/Cargo.toml", MEMBER_TOML)
        self.write("demo/src/lib.rs", "")
        for script in [LINT, PREPARE]:
            (self.repo / script).parent.mkdir(exist_ok=True)
            shutil.copy(ROOT / script, self.repo / script)
        self.succeed("cargo", "generate-lockfile", "--offline")
        self.succeed("git", "init", "-q", "-b", "main")
        self.commit("start")

    def commit(self, message: str) -> None:
        self.succeed("git", "add", "-A")
        self.succeed("git", "commit", "-qm", message)

    def land_parallel_fragments(self) -> None:
        for slug in ["ab", "a-z"]:
            self.succeed("git", "checkout", "-q", "-b", f"task-{slug}", "main")
            self.write(f"changelog.d/{slug}.md", f"- Change {slug}\n  goes on.\n")
            self.commit(slug)
            self.succeed("git", "checkout", "-q", "main")
        for slug in ["ab", "a-z"]:
            self.succeed("git", "rebase", "-q", "main", f"task-{slug}")
            self.succeed("git", "checkout", "-q", "main")
            self.succeed("git", "merge", "-q", "--ff-only", f"task-{slug}")

    def fragments(self) -> list[str]:
        return sorted(p.name for p in (self.repo / "changelog.d").iterdir())

    def test_parallel_fragments_land_without_conflict_and_join_in_sorted_order(self):
        self.land_parallel_fragments()
        for bump, version in {"patch": "1.2.4", "minor": "1.3.0", "major": "2.0.0"}.items():
            with self.subTest(bump):
                self.succeed("git", "reset", "-q", "--hard", "main")
                self.assertEqual(self.succeed(PREPARE, bump), f"{version}\n")
                self.assertRegex(
                    self.read("CHANGELOG.md"),
                    rf"\A# Changelog\n\n## Unreleased\n\n## v{re.escape(version)} - \d{{4}}-\d\d-\d\d\n\n"
                    r"- Change a-z\n  goes on\.\n- Change ab\n  goes on\.\n\n"
                    r"## v1\.2\.3 - 2026-01-02\n\n- Old entry\.\n\Z",
                )
                self.assertEqual(self.fragments(), ["README.md"])
                self.assertIn(f'version = "{version}"', self.read("Cargo.toml"))
                self.assertIn(f'name = "demo"\nversion = "{version}"', self.read("Cargo.lock"))
                self.succeed(LINT)
                self.assertEqual(self.succeed(PREPARE, "patch"), "")

    def test_the_workflows_publish_the_notes_and_remove_the_fragments(self):
        self.land_parallel_fragments()
        origin = self.temp / "origin.git"
        self.succeed("git", "clone", "-q", "--bare", str(self.repo), str(origin))
        self.succeed("git", "remote", "add", "origin", str(origin))
        self.succeed(PREPARE, "patch")
        publish = workflow_step("auto-release.yml", "Commit, tag and push", version="1.2.4", bump="patch")
        self.succeed("bash", "-ec", publish)
        self.assertEqual(self.succeed("git", "status", "--porcelain"), "")
        released = self.succeed("git", "--git-dir", str(origin), "ls-tree", "--name-only", "v1.2.4", "changelog.d/")
        self.assertEqual(released, "changelog.d/README.md\n")
        self.succeed("bash", "-ec", workflow_step("release.yml", "Release notes", version="1.2.4"))
        self.assertEqual(
            self.read("notes.md").strip(), "- Change a-z\n  goes on.\n- Change ab\n  goes on."
        )

    def test_a_stray_unreleased_entry_goes_before_the_fragments(self):
        self.write("CHANGELOG.md", CHANGELOG.replace("## Unreleased\n", "## Unreleased\n\n\n- Stray.\n\n\n"))
        self.write("changelog.d/a.md", "\n- Fragment.\n\n\n- Second.\n\n")
        self.succeed(PREPARE, "patch")
        section = self.read("CHANGELOG.md").split("## ")[2]
        self.assertEqual(section.split("\n", 1)[1], "\n- Stray.\n\n- Fragment.\n\n- Second.\n\n")

    def test_no_fragment_and_no_entry_changes_nothing(self):
        self.assertEqual(self.succeed(PREPARE, "patch"), "")
        self.assertEqual(self.succeed("git", "status", "--porcelain"), "")

    def test_a_malformed_fragment_stops_the_release_step_before_any_change(self):
        self.write("changelog.d/good.md", "- Good.\n")
        self.write("changelog.d/bad.md", "## Bad\n")
        self.commit("fragments")
        prepare = workflow_step("auto-release.yml", "Bump version and roll the changelog", bump="patch")
        done = self.run_in_repo("bash", "-ec", prepare)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("changelog.d/bad.md", done.stderr)
        self.assertEqual(self.succeed("git", "status", "--porcelain"), "")


if __name__ == "__main__":
    unittest.main()
