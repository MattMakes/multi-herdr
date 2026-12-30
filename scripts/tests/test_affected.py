from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SCRIPT = ROOT / "scripts/affected.py"
sys.path.insert(0, str(SCRIPT.parent))
sys.dont_write_bytecode = True

import affected  # noqa: E402

FAKE_GH = """#!/usr/bin/env python3
import json, pathlib, subprocess, sys

answers = json.loads(pathlib.Path(__file__).with_name("answers.json").read_text())
address, query = sys.argv[2], sys.argv[4]
answer = next((value for part, value in answers.items() if part in address), None)
if answer is None:
    sys.exit("HTTP 404")
sys.exit(subprocess.run(["jq", "-r", query], input=json.dumps(answer), text=True).returncode)
"""


class ChoiceTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.repo = affected.Repository(ROOT)
        cls.head = cls.repo.git("rev-parse", "HEAD").strip()

    def choose(self, *changed: str) -> affected.Choice:
        self.repo.add_files(list(changed))
        return affected.choose(self.repo, self.head, list(changed))

    def named(self, choice: affected.Choice) -> str:
        return "\n".join(affected.read_tests(choice))


class RustTest(ChoiceTest):
    def test_a_crate_brings_every_crate_that_uses_it(self) -> None:
        choice = self.choose("crates/horch-marketplace/src/git.rs")
        self.assertEqual({"horch-marketplace", "horch-core", "horch", "horch-e2e"}, set(choice.crates))

    def test_a_crate_that_nothing_uses_brings_no_other_crate(self) -> None:
        choice = self.choose("crates/herdr-docs-sync/src/main.rs")
        self.assertEqual({"herdr-docs-sync"}, set(choice.crates))

    def test_the_horch_program_brings_the_end_to_end_tests_that_start_it(self) -> None:
        choice = self.choose("crates/horch/src/main.rs")
        self.assertEqual({"horch", "horch-e2e"}, set(choice.crates))
        self.assertIn("telemetry", choice.reasons)

    def test_a_source_file_that_another_crate_builds_in_brings_that_crate(self) -> None:
        choice = self.choose("crates/herdr-install/src/net.rs")
        self.assertLessEqual({"herdr-install", "herdr-docs-sync", "horch", "horch-e2e"}, set(choice.crates))

    def test_every_source_file_brings_the_scan_of_the_architecture_rules(self) -> None:
        self.assertIn("-p horch-core --test arch_scan", self.named(self.choose("crates/ui-prop-tester/src/lib.rs")))

    def test_a_test_file_runs_its_own_tests_and_no_other_crate(self) -> None:
        choice = self.choose("crates/horch-e2e/tests/lifecycle.rs")
        self.assertEqual({}, choice.crates)
        self.assertRegex(self.named(choice), r"-p horch-e2e --test all -- .*\blifecycle::")
        self.assertNotIn("docs", choice.reasons)

    def test_a_test_file_brings_the_check_that_a_target_builds_it(self) -> None:
        named = self.named(self.choose("crates/horch-core/tests/routing.rs"))
        self.assertIn("every_test_file_is_built", named)

    def test_a_helper_of_the_tests_runs_the_whole_target(self) -> None:
        self.assertIn("-p horch-core --test all\n", self.named(self.choose("crates/horch-core/tests/common/mod.rs")) + "\n")

    def test_a_deleted_test_file_runs_the_whole_target(self) -> None:
        self.assertIn("-p horch-core --test all\n", self.named(self.choose("crates/horch-core/tests/gone.rs")) + "\n")


class TextTest(ChoiceTest):
    def test_text_that_the_build_embeds_brings_the_crates_that_hold_it(self) -> None:
        for path in ("skills/grill/SKILL.md", "teammates/opus.md", "workflows/_final.yaml"):
            choice = self.choose(path)
            self.assertLessEqual({"horch-core", "horch"}, set(choice.crates), path)
            self.assertIn("roster", choice.reasons)
            self.assertNotIn("clippy", choice.reasons)

    def test_a_teammate_file_brings_every_end_to_end_test(self) -> None:
        self.assertIn("horch-e2e", self.choose("teammates/opus.md").crates)

    def test_text_of_a_skill_brings_the_end_to_end_tests_that_name_skills_or_workflows(self) -> None:
        for path in ("skills/grill/SKILL.md", "workflows/_final.yaml"):
            choice = self.choose(path)
            self.assertNotIn("horch-e2e", choice.crates)
            self.assertIn("workflow_e2e::", self.named(choice))
            self.assertIn("skills_exposure::", self.named(choice))
            self.assertNotIn("lifecycle::", self.named(choice))

    def test_text_beside_code_does_not_hide_the_users_of_the_code(self) -> None:
        for change in (["skills/grill/SKILL.md", "crates/horch-core/src/lib.rs"],
                       ["crates/horch-core/src/lib.rs", "skills/grill/SKILL.md"]):
            self.assertIn("horch-e2e", self.choose(*change).crates)

    def test_a_document_that_a_test_reads_runs_that_test_only(self) -> None:
        for path, tests in {
            "docs/architecture.md": "-p horch-core --test all -- architecture_doc::",
            "docs/adr/0001-new.md": "-p horch-core --test all -- architecture_doc::",
            "docs/specs/ticket-format.md": "-p horch-core --test all -- trf_02_ticket_template::",
            "docs/specs/task-ledger.md": "-p horch-core --lib --bins -- notes::",
            "docs/recipes/video-pipeline.md": "-p horch-core --test all -- video_pipeline_wave::",
        }.items():
            choice = self.choose(path)
            self.assertEqual(tests, self.named(choice), path)
            self.assertEqual({}, choice.crates, path)

    def test_a_document_that_no_test_reads_runs_the_text_checks_only(self) -> None:
        self.assertEqual({"text"}, set(self.choose("docs/fleet-workflow.md", "changelog.d/x.md").reasons))

    def test_a_specification_brings_the_check_of_its_requirements(self) -> None:
        self.assertIn("requirements", self.choose("docs/specs/telemetry.md").reasons)

    def test_the_page_brings_its_node_tests_and_the_program_that_embeds_it(self) -> None:
        choice = self.choose("crates/horch/ui/runs.css")
        self.assertIn("other", choice.reasons)
        self.assertEqual({"horch"}, set(choice.crates))
        self.assertIn("telemetry_ui_security::", self.named(choice))


class ScriptTest(ChoiceTest):
    def test_a_slow_script_suite_uses_the_file_list_of_the_runner(self) -> None:
        self.assertIn("skill-intake", self.choose("docs/skills-and-teams.md").reasons)
        self.assertNotIn("app-recreate", self.choose("docs/skills-and-teams.md").reasons)
        self.assertIn("app-recreate", self.choose("skills/app-recreate/SKILL.md").reasons)

    def test_a_godot_skill_brings_the_godot_checks_and_another_skill_does_not(self) -> None:
        self.assertIn("godot", self.choose("skills/godot-ui/SKILL.md").reasons)
        self.assertIn("godot", self.choose("scripts/godot/api_check.py").reasons)
        self.assertNotIn("godot", self.choose("crates/horch/src/main.rs").reasons)

    def test_a_script_brings_the_rust_test_that_reads_it(self) -> None:
        self.assertIn("nfr::", self.named(self.choose("scripts/check-deps.sh")))
        self.assertIn("context_cli::", self.named(self.choose("scripts/live/context.sh")))


class EverythingTest(ChoiceTest):
    def test_a_file_that_can_change_every_result_runs_every_suite_and_says_so(self) -> None:
        for path in ("Cargo.lock", "rust-toolchain.toml", ".github/workflows/ci.yml", "scripts/affected.py",
                     "scripts/phase-gate.sh", ".cargo/git-template/info/exclude"):
            choice = self.choose("docs/fleet-workflow.md", path)
            self.assertTrue(choice.everything, path)
            self.assertIn(path, choice.reasons["tests"])

    def test_a_file_that_no_rule_knows_runs_every_suite_and_says_so(self) -> None:
        choice = self.choose("new-folder/file.bin")
        self.assertTrue(choice.everything)
        self.assertEqual("no rule knows new-folder/file.bin", choice.reasons["godot"])
        self.assertEqual(set(affected.SUITES) - {"read-tests"}, set(choice.reasons))

    def test_no_change_runs_nothing(self) -> None:
        self.assertEqual({}, self.choose().reasons)


class RulesTest(ChoiceTest):
    def test_every_program_that_the_end_to_end_tests_start_has_a_rule(self) -> None:
        started = re.compile(r'horch_bin\(\)\s*\.with_file_name\("([\w-]+)"\)')
        found = {
            (name, path)
            for path in self.repo.files if path.startswith("crates/horch-e2e/") and path.endswith(".rs")
            for name in started.findall(self.repo.read(path))
        }
        self.assertTrue(found)
        for name, path in found:
            self.assertEqual(path, affected.STARTED_BINARIES.get(name))

    def test_every_gate_step_has_a_suite_of_the_choice(self) -> None:
        gate = (ROOT / "scripts/phase-gate.sh").read_text()
        suites = set(re.findall(r"echo ([a-z-]+) ;;", gate)) | {"other", "skill-intake", "app-recreate"}
        self.assertEqual(set(affected.SUITES) - {"windows", "deny"}, suites)

    def test_every_job_of_ci_reads_an_output_that_the_choice_has(self) -> None:
        ci = (ROOT / ".github/workflows/ci.yml").read_text()
        read = set(re.findall(r"fromJSON\(needs\.choose\.outputs\.choice\)\.(\w+)", ci))
        outputs = affected.outputs_of(self.repo, affected.every_suite("test"))
        self.assertEqual(set(), read - set(outputs))
        self.assertIn(f"name: {affected.COMPLETE} ${{{{ needs.choose.outputs.tree }}}}", ci)


class SmallRepository(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve() / "repo"
        self.write("scripts/affected.py", SCRIPT.read_text())
        self.write("scripts/script-tests.sh", (ROOT / "scripts/script-tests.sh").read_text())
        self.write("Cargo.toml", '[workspace]\nresolver = "2"\nmembers = ["crates/tool"]\n')
        self.write("crates/tool/Cargo.toml", '[package]\nname = "tool"\nversion = "0.1.0"\nedition = "2021"\n')
        self.write("crates/tool/src/main.rs", "fn main() {}\n#[test]\nfn abc_01_works() {}\n")
        self.write("docs/a.md", "a\n")
        self.git("init", "--quiet", "--initial-branch=main")
        self.commit()

    def write(self, name: str, text: str) -> None:
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def environment(self) -> dict[str, str]:
        kept = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}
        return kept | {"GIT_CONFIG_GLOBAL": os.devnull, "PATH": f"{self.root.parent}:{os.environ['PATH']}"}

    def run_here(self, *command: str) -> str:
        done = subprocess.run(command, cwd=self.root, env=self.environment(), capture_output=True, text=True)
        self.assertEqual(0, done.returncode, done.stderr)
        return done.stdout

    def git(self, *args: str) -> str:
        return self.run_here("git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", *args)

    def commit(self) -> None:
        self.git("add", ".")
        self.git("commit", "--quiet", "-m", "c")

    def choice(self, *args: str) -> dict[str, tuple[str, str, str]]:
        lines = self.run_here(sys.executable, "-B", "scripts/affected.py", *args).splitlines()
        rows = [line.split("\t") for line in lines]
        return {row[1] if row[0] != "base" else "base": tuple(row) for row in rows}


class ChangedFilesTest(SmallRepository):
    def suites(self, *args: str) -> set[str]:
        return {suite for suite, row in self.choice(*args).items() if row[0] == "run"}

    def test_a_committed_an_uncommitted_and_a_new_file_count(self) -> None:
        self.git("switch", "--quiet", "-c", "topic")
        self.assertEqual(set(), self.suites())
        self.write("docs/a.md", "b\n")
        self.assertEqual({"text"}, self.suites())
        self.commit()
        self.assertEqual({"text"}, self.suites())
        self.write("crates/tool/src/new.rs", "")
        self.assertEqual("-p tool", self.choice()["tests"][2])

    def test_a_worktree_of_a_run_compares_with_the_run_branch(self) -> None:
        self.git("switch", "--quiet", "-c", "fleet/big-run")
        self.write("crates/tool/src/main.rs", "fn main() {}\n")
        self.commit()
        self.git("switch", "--quiet", "-c", "fleet/big-run-T12-small-task")
        self.write("docs/a.md", "b\n")
        self.commit()
        self.assertEqual({"text"}, self.suites())
        self.assertIn("tests", self.suites("main"))

    def test_a_base_that_git_cannot_read_runs_every_suite(self) -> None:
        self.assertEqual("--workspace", self.choice("no-such-commit")["tests"][2])

    def test_a_removed_requirement_test_brings_the_check_of_the_requirements(self) -> None:
        self.write("crates/tool/src/main.rs", "fn main() {}\n#[test]\nfn abc_01_works() {}\n\n")
        self.assertNotIn("requirements", self.suites("HEAD"))
        self.write("crates/tool/src/main.rs", "fn main() {}\n")
        self.assertIn("requirements", self.suites("HEAD"))

    def test_all_runs_every_suite_and_compares_the_script_suites_with_the_empty_tree(self) -> None:
        choice = self.choice("--all")
        self.assertEqual(affected.EMPTY_TREE, choice["base"][1])
        self.assertEqual(set(affected.SUITES) - {"read-tests"}, self.suites("--all"))


class GateTest(SmallRepository):
    STUBS = (
        "comments/comment_lint.py", "deadcode/dead_lint.py", "skill-evals/evals.py", "godot/xref_check.py",
        "godot/api_check.py", "godot/gdscript_blocks_check.py", "godot/csharp_blocks_check.py",
    )
    SHELL_STUBS = (
        "check-changelog-fragments.sh", "check-req-coverage.sh", "check-deps.sh", "verify-telemetry-e2e.sh",
        "script-tests.sh",
    )

    def setUp(self) -> None:
        super().setUp()
        self.write("scripts/phase-gate.sh", (ROOT / "scripts/phase-gate.sh").read_text())
        self.write("rust-toolchain.toml", 'channel = "1.0.0"\n')
        self.write("skills/godot-a/SKILL.md", "a\n")
        for name in self.STUBS:
            self.write(f"scripts/{name}", "")
        for name in self.SHELL_STUBS:
            text = (self.root / "scripts" / name).read_text() if name == "script-tests.sh" else ""
            self.write(f"scripts/{name}", f'#!/bin/sh\necho "RAN {name} $* $SCRIPT_TESTS_BASE"\nexit 0\n{text}')
            (self.root / "scripts" / name).chmod(0o755)
        self.commit()
        cargo = self.root.parent / "cargo"
        real = self.run_here("sh", "-c", "command -v cargo").strip()
        cargo.write_text(f'#!/bin/sh\n[ "$1" = metadata ] && exec "{real}" "$@"\necho "RAN cargo $*"\n')
        cargo.chmod(0o755)

    def ran(self, *args: str) -> list[str]:
        output = self.run_here("bash", "scripts/phase-gate.sh", *args)
        self.assertTrue(output.endswith("GATE GREEN\n"), output)
        return [line.removeprefix("RAN ") for line in output.splitlines() if line.startswith("RAN ")]

    def test_a_document_starts_no_cargo_command_and_no_script_suite(self) -> None:
        self.write("docs/a.md", "b\n")
        self.assertEqual(["check-changelog-fragments.sh"], [line.split()[0] for line in self.ran("HEAD")])

    def test_a_crate_replaces_the_workspace_in_each_cargo_command(self) -> None:
        self.write("crates/tool/src/main.rs", "fn main() { }\n#[test]\nfn abc_01_works() {}\n")
        ran = self.ran("HEAD")
        self.assertIn("cargo test -p tool --no-fail-fast", ran)
        self.assertIn("cargo clippy -p tool --all-targets -- -D warnings", ran)
        self.assertNotIn("--workspace", "\n".join(ran))

    def test_all_runs_each_step_on_the_workspace(self) -> None:
        ran = self.ran("--all")
        self.assertIn("cargo test --workspace --no-fail-fast", ran)
        self.assertIn(f"script-tests.sh app-recreate {affected.EMPTY_TREE}", ran)
        self.assertIn("check-deps.sh", " ".join(ran))
        self.assertIn("cargo run --quiet --bin horch -- teammates --check", ran)


class PushTest(SmallRepository):
    def setUp(self) -> None:
        super().setUp()
        self.tree = self.git("rev-parse", "HEAD^{tree}").strip()
        self.pulls = [{"merged_at": "2026-12-30", "base": {"ref": "main"}, "head": {"sha": "abc"}}]
        self.jobs = [{"name": f"{affected.COMPLETE} {self.tree}", "conclusion": "success"}]

    def suites(self) -> set[str]:
        gh = self.root.parent / "gh"
        gh.write_text(FAKE_GH)
        gh.chmod(0o755)
        answers = {"/pulls": self.pulls, "head_sha=abc": {"workflow_runs": [{"id": 7}]}, "/runs/7/jobs": {"jobs": self.jobs}}
        gh.with_name("answers.json").write_text(json.dumps(answers))
        return {suite for suite, row in self.choice("--push").items() if row[0] == "run"}

    def assert_every_suite_runs(self) -> None:
        self.assertEqual(set(affected.SUITES) - {"read-tests"}, self.suites())

    def test_a_tree_that_passed_every_suite_in_its_pull_request_runs_nothing(self) -> None:
        self.assertEqual(set(), self.suites())

    def test_another_tree_runs_every_suite(self) -> None:
        self.jobs[0]["name"] = f"{affected.COMPLETE} {'0' * 40}"
        self.assert_every_suite_runs()

    def test_a_pull_request_that_left_out_a_suite_does_not_count(self) -> None:
        self.jobs[0]["conclusion"] = "skipped"
        self.assert_every_suite_runs()

    def test_a_pull_request_that_is_not_merged_does_not_count(self) -> None:
        self.pulls[0]["merged_at"] = None
        self.assert_every_suite_runs()

    def test_a_push_without_an_answer_of_github_runs_every_suite(self) -> None:
        self.pulls = None
        self.assert_every_suite_runs()


if __name__ == "__main__":
    unittest.main()
