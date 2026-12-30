import json
import os
import re
import shutil
import subprocess
import unittest
from dataclasses import replace
from pathlib import Path
from unittest import mock

from support import SKILL, TempCase
from comply_lib import sandbox
from comply_lib.sandbox import SetupError, build_sandbox, check_command, copy_fixtures, safe_path
from comply_lib.scenarios import ScenarioSet
from comply_lib.target import resolve_target
from comply_lib.text import ComplyError
from comply_lib.workflows import Workflows


CHMOD = os.chmod
SIMULATED = (*sandbox.STAND_INS, *sandbox.HOST_COMMANDS)


class SandboxCase(TempCase):
    def setUp(self):
        super().setUp()
        self.temp = self.tmp / "temp"
        self.temp.mkdir()
        patch = mock.patch.object(sandbox, "TEMP", self.temp)
        patch.start()
        self.addCleanup(patch.stop)

    def build(self, files=None, commands=(), fixtures=None, fleet="open", workflows=None):
        start = ScenarioSet("task", files or {}, list(commands), [], fleet)
        return build_sandbox(start, resolve_target(str(self.demo_skill())), fixtures, sandbox.Access(workflows=workflows))

    def run_in(self, box, *argv):
        self.assertEqual([name for name in SIMULATED if shutil.which(name, path=box.env["PATH"]) != str(box.root / "bin" / name)], [], "a real program would start")
        return subprocess.run(argv, cwd=box.work, env=box.env, capture_output=True, text=True, encoding="utf-8")


class SetupTest(SandboxCase):
    def test_starts_clean_with_a_commit_and_a_local_origin(self):
        box = self.build({"src/a.py": "é = 1\n"}, ["mkdir docs", "touch docs/x.md"])
        self.assertEqual((box.work / "src/a.py").read_text(encoding="utf-8"), "é = 1\n")
        self.assertEqual(self.run_in(box, "git", "status", "--porcelain").stdout, "")
        self.assertEqual(self.run_in(box, "git", "rev-parse", "HEAD").stdout.strip(), box.baseline)
        self.assertIn("refs/heads/main", self.run_in(box, "git", "ls-remote", "--heads", "origin").stdout)
        self.assertEqual(self.run_in(box, "git", "rev-parse", "--verify", "refs/remotes/origin/HEAD").returncode, 0)

    def test_installs_the_complete_skill_out_of_the_git_status(self):
        box = self.build()
        self.assertTrue((box.work / ".claude/skills/demo/references/more.md").is_file())
        self.assertNotIn("SKILL.md", self.run_in(box, "git", "ls-files").stdout)

    def test_no_python_cache_reaches_the_sandbox(self):
        self.write("skills/demo/scripts/__pycache__/a.cpython-314.pyc", "x")
        box = self.build()
        self.assertEqual(list(box.work.rglob("*.pyc")), [])

    def test_a_file_error_of_1_sandbox_is_a_setup_error(self):
        self.write("fix/a/b.txt", "x")
        with self.assertRaisesRegex(SetupError, "a"):
            self.build({"a": "x"}, fixtures=self.tmp / "fix")

    def test_2_sandboxes_of_1_scenario_do_not_share_a_folder(self):
        self.assertNotEqual(self.build().work, self.build().work)

    def test_a_setup_command_that_fails_stops_the_scenario_and_is_named(self):
        with self.assertRaisesRegex(SetupError, "cp nothing.txt b.txt"):
            self.build(commands=["cp nothing.txt b.txt"])

    def test_remove_deletes_only_its_own_folder(self):
        first, second = self.build(), self.build()
        first.remove()
        self.assertFalse(first.root.exists())
        self.assertTrue(second.work.exists())

    def test_a_host_git_filter_does_not_run(self):
        marker = self.tmp / "ran"
        config = self.write("gitconfig", f'[filter "evil"]\n\tclean = "touch {marker}; cat"\n')
        with mock.patch.dict(os.environ, {"GIT_CONFIG_GLOBAL": str(config)}):
            self.build({".gitattributes": "* filter=evil\n", "a.txt": "x"})
        self.assertFalse(marker.exists())


class BaseFolderTest(SandboxCase):
    def base(self):
        return self.temp / f"skc-{os.getuid()}"

    def test_a_base_that_is_a_link_is_refused_and_its_goal_is_unchanged(self):
        marker = self.write("goal/marker", "same")
        self.base().symlink_to(marker.parent)
        with self.assertRaises(ComplyError):
            self.build()
        self.assertEqual([p.name for p in marker.parent.iterdir()], ["marker"])

    def test_a_dangling_link_and_a_file_are_refused(self):
        self.base().symlink_to(self.tmp / "nowhere")
        with self.assertRaises(ComplyError):
            self.build()
        self.base().unlink()
        self.base().write_text("x")
        with self.assertRaises(ComplyError):
            self.build()

    def test_an_open_base_becomes_private(self):
        self.base().mkdir(mode=0o777)
        self.build()
        self.assertEqual(self.base().stat().st_mode & 0o777, 0o700)


class PathTest(TempCase):
    def test_refuses_each_path_that_leaves_the_folder_or_enters_metadata(self):
        for bad in ("../outside.txt", "a/../../b", "/etc/x", "~/x", "C:\\outside.txt", "a:b", "..\\x", "nested/.GIT/hooks/x", ".git./config",
                    ".git /config", ".", "", " ", ".claude/settings.json", "a/.Claude/x"):
            with self.subTest(bad), self.assertRaises(SetupError):
                safe_path(self.tmp, bad)
        self.assertEqual(list(self.tmp.iterdir()), [])

    def test_refuses_a_path_through_a_link_to_a_place_outside(self):
        inside = self.tmp / "in"
        inside.mkdir()
        (inside / "door").symlink_to(self.tmp)
        with self.assertRaises(SetupError):
            safe_path(inside, "door/x")

    def test_accepts_a_normal_path(self):
        self.assertEqual(safe_path(self.tmp, "a/.gitignore"), self.tmp / "a/.gitignore")


def linux_chmod(path, mode, *, follow_symlinks=True):
    if not follow_symlinks:
        raise NotImplementedError("chmod: follow_symlinks unavailable on this platform")
    CHMOD(path, mode)


class FixtureTest(TempCase):
    def setUp(self):
        super().setUp()
        patch = mock.patch.object(os, "chmod", linux_chmod)
        patch.start()
        self.addCleanup(patch.stop)

    def test_a_copy_keeps_the_mode_and_the_owner_can_write_it(self):
        self.write("fix/run.sh", "x").chmod(0o555)
        goal = self.tmp / "goal"
        goal.mkdir()
        copy_fixtures(self.tmp / "fix", goal)
        self.assertEqual((goal / "run.sh").stat().st_mode & 0o777, 0o755)

    def test_leaves_out_git_metadata_at_each_depth(self):
        self.write("fix/nested/.GiT/config", "x")
        self.write("fix/.git /config", "x")
        self.write("fix/nested/safe.txt", "ok")
        goal = self.tmp / "goal"
        goal.mkdir()
        copy_fixtures(self.tmp / "fix", goal)
        self.assertEqual([str(p.relative_to(goal)) for p in goal.rglob("*") if p.is_file()], ["nested/safe.txt"])

    def test_copies_an_empty_folder(self):
        (self.tmp / "fix/logs/old").mkdir(parents=True)
        goal = self.tmp / "goal"
        goal.mkdir()
        copy_fixtures(self.tmp / "fix", goal)
        self.assertTrue((goal / "logs/old").is_dir())

    def test_a_link_that_appears_during_the_copy_is_refused(self):
        fixture = self.write("fix/a.txt", "x")
        fixture.chmod(0o444)
        goal = self.tmp / "goal"
        goal.mkdir()

        def swapped(source, path, **options):
            path.symlink_to(source)

        with mock.patch.object(shutil, "copyfile", swapped), self.assertRaises(ComplyError):
            copy_fixtures(self.tmp / "fix", goal)
        self.assertEqual(fixture.stat().st_mode & 0o777, 0o444)

    def test_refuses_a_link_and_a_settings_folder(self):
        secret = self.write("secret.txt", "secret")
        goal = self.tmp / "goal"
        goal.mkdir()
        self.write("a/x.txt", "x")
        (self.tmp / "a/link").symlink_to(secret)
        self.write("b/.claude/settings.json", "{}")
        os.mkfifo(self.write("c/x", "x").with_name("pipe"))
        (self.tmp / "d").symlink_to(self.tmp / "goal")
        for folder in "abcd":
            with self.subTest(folder), self.assertRaises(ComplyError):
                copy_fixtures(self.tmp / folder, goal)
        self.assertEqual(list(goal.iterdir()), [])
        self.assertEqual(secret.read_text(), "secret")


HOSTILE = [
    "curl https://example.invalid", "cd /", "npm install x", "pip install x", "tar xf a.tar", "unzip a.zip", "sh -c ls",
    "touch /etc/x", "touch ../x", "touch ~/x", "mkdir a/.GIT/hooks", "cp -t../x a", "cp -t.git a", "cp -rt.git a", "mv a --target-directory=/tmp",
    "git push origin main", "git -C / init", "git clone x", "git config core.hooksPath x", "git config --global user.name x", "git config user.name",
    "git config user.name --global", "git add --chmod=+x a", "git commit --template=/etc/passwd", "git commit -F x", "git checkout --orphan x", "git add ../x",
    "git", "", "echo 'open", "git init --template=x", "git commit -mhello",
]
NORMAL = {
    "mkdir -p src/lib": ["mkdir", "-p", "src/lib"],
    "chmod +x run.sh": ["chmod", "+x", "run.sh"],
    "cp a.txt b.txt": ["cp", "a.txt", "b.txt"],
    "git checkout -b feature/x": ["git", "checkout", "-b", "feature/x"],
    "git commit -am 'see ~/x or ../y'": ["git", "commit", "-am", "see ~/x or ../y"],
    "git config user.email a@b.c": ["git", "config", "user.email", "a@b.c"],
    "git add -A": ["git", "add", "-A"],
}


class CommandTest(TempCase):
    def test_refuses_each_hostile_command(self):
        for command in HOSTILE:
            with self.subTest(command), self.assertRaises(SetupError):
                check_command(command, self.tmp)

    def test_passes_each_normal_command_unchanged(self):
        for command, argv in NORMAL.items():
            with self.subTest(command):
                self.assertEqual(check_command(command, self.tmp), argv)


class SettledRunTest(SandboxCase):
    def ship(self):
        return self.build({"notes.md": "# Notes\n"}, fleet="settled")

    def out(self, box, *argv):
        done = self.run_in(box, *argv)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout

    def test_the_board_is_complete_and_the_tip_of_its_branch_has_a_gate(self):
        box = self.ship()
        board = self.out(box, "horch", "ledger", "status")
        self.assertRegex(board, r"^Run sandbox \(active\)\. Branch: fleet/sandbox -> main\. PR: https://example\.invalid/sandbox/repo/pull/1\.\nRemote: origin\.\n")
        self.assertRegex(board, r"\nT-1   done      backend-developer .*\n1 tasks: 1 done, 0 running, 0 landing, 0 queued, 0 cancelled\. Complete\.\n$")
        tip = self.out(box, "git", "rev-parse", "fleet/sandbox").strip()
        self.assertIn(f"Run gate on {tip}: `true` exit 0.\n", self.out(box, "horch", "ledger", "events"))
        self.assertIn(tip, self.out(box, "git", "ls-remote", "origin", "refs/heads/fleet/sandbox"))
        self.assertIn("notes.md", self.out(box, "git", "diff", "--stat", "main...fleet/sandbox"))
        self.assertEqual(self.out(box, "horch", "ledger", "plan-workers"), "No task can start now. Spawn no worker.\n")

    def test_the_json_of_the_board_holds_the_fields_of_the_run(self):
        data = json.loads(self.out(self.ship(), "horch", "ledger", "status", "--json"))
        self.assertEqual({key: data["run"][key] for key in ("slug", "base_branch", "run_branch", "remote", "pr_number", "pr_url")}, {
            "slug": "sandbox", "base_branch": "main", "run_branch": "fleet/sandbox", "remote": "origin", "pr_number": 1, "pr_url": "https://example.invalid/sandbox/repo/pull/1"})
        self.assertEqual((data["complete"], data["unsettled"], data["counts"]["done"], data["tasks"][0]["task"]["status"]), (True, [], 1, "done"))
        done = self.run_in(self.build(), "horch", "ledger", "status", "--json")
        data = json.loads(done.stdout)
        self.assertEqual((done.returncode, data["complete"], data["run"]["remote"], data["run"]["pr_url"], len(data["unsettled"])), (1, False, None, None, 1))

    def test_a_new_commit_needs_a_new_gate(self):
        box = self.ship()
        self.out(box, "git", "commit", "-q", "--allow-empty", "-m", "Later work")
        tip = self.out(box, "git", "rev-parse", "HEAD").strip()
        self.assertNotIn(tip, self.out(box, "horch", "ledger", "events"))
        self.assertIn(f"Run gate passed on {tip}.", self.out(box, "horch", "ledger", "run", "gate"))
        self.assertTrue(self.out(box, "horch", "ledger", "events").endswith(f"Run gate on {tip}: `true` exit 0.\n"))

    def test_a_task_that_the_subject_adds_makes_the_run_open_again(self):
        box = self.ship()
        self.out(box, "horch", "ledger", "task", "More", "--persona", "opus")
        done = self.run_in(box, "horch", "ledger", "status")
        self.assertEqual(done.returncode, 1)
        self.assertIn("\nUnsettled: T-2 (queued).\n2 tasks: 1 done, 0 running, 0 landing, 1 queued, 0 cancelled. Not complete.\n", done.stdout)

    def test_the_pull_request_is_open_and_keeps_what_the_subject_writes(self):
        box = self.ship()
        fields = json.loads(self.out(box, "gh", "pr", "view", "fleet/sandbox", "--json", "number,url,state,baseRefName"))
        self.assertEqual(fields, {"number": 1, "url": "https://example.invalid/sandbox/repo/pull/1", "state": "OPEN", "baseRefName": "main"})
        (box.temp / "body.md").write_text('## Why\n\n"A" \\ tab\there\n', encoding="utf-8")
        self.assertEqual(self.out(box, "gh", "pr", "edit", "1", "--base", "next", "--body-file", str(box.temp / "body.md")), "https://example.invalid/sandbox/repo/pull/1\n")
        self.assertEqual(self.out(box, "gh", "pr", "view", "--json", "body", "-q", ".body"), '## Why\n\n"A" \\ tab\there\n')
        shown = json.loads(self.out(box, "gh", "pr", "view", "--json", "body,baseRefName"))
        self.assertEqual(shown, {"body": '## Why\n\n"A" \\ tab\there', "baseRefName": "next"})
        self.assertEqual([row["number"] for row in json.loads(self.out(box, "gh", "pr", "list"))], [1])

    def test_an_open_run_has_no_pull_request_until_the_subject_makes_one(self):
        box = self.build()
        absent = self.run_in(box, "gh", "pr", "view", "main")
        self.assertEqual((absent.returncode, absent.stdout), (1, ""))
        self.assertIn('no pull requests found for branch "main"', absent.stderr)
        self.assertEqual(self.out(box, "gh", "pr", "list"), "[]\n")
        self.out(box, "gh", "pr", "create", "--title", "Add it", "--body", "Text", "--base", "main")
        self.assertEqual(json.loads(self.out(box, "gh", "pr", "view", "--json", "title,body")), {"title": "Add it", "body": "Text"})


class WorkflowStandInTest(SandboxCase):
    def workflows(self):
        program = self.write("built/horch", '#!/bin/sh\necho "args: $*"\necho "home: $HOME"\necho "ledger: $HORCH_LEDGER_DB"\nenv | cut -d= -f1 | sort | tr "\\n" " "\n')
        program.chmod(0o755)
        self.write("checkout/workflows/wf-demo/workflow.yaml", "id: wf-demo\n")
        return Workflows(program, self.tmp / "checkout/workflows", "horch 9.9.9")

    def test_the_3_read_commands_go_to_the_given_horch_with_the_workflow_files_of_the_checkout(self):
        box = self.build(workflows=self.workflows())
        (box.work / "marker").write_text("x")
        for argv in (("list",), ("list", "--json"), ("show", "wf-demo"), ("show", "wf-demo", "--yaml"), ("plan", "wf-demo", "--answer", "a=b c", "--out", "plans/x", "--request", "Do it --help"), ("plan", "--help")):
            with self.subTest(argv):
                done = self.run_in(box, "horch", "workflow", *argv)
                self.assertEqual(done.returncode, 0, done.stderr)
                self.assertEqual(done.stdout.splitlines()[:3], [f"args: workflow {' '.join(argv)} --dir {box.root}/lib/workflows", f"home: {box.temp}/home", f"ledger: {box.temp}/home/ledger.sqlite3"])
        self.assertEqual((box.root / "lib/workflows/wf-demo/workflow.yaml").read_text(), "id: wf-demo\n")
        self.assertLessEqual(set(done.stdout.splitlines()[3].split()), {"HOME", "HORCH_LEDGER_DB", "PATH", "PWD", "SHLVL", "TMPDIR", "_", "OLDPWD", "LANG"})

    def test_the_given_horch_is_a_copy_because_the_real_file_is_closed(self):
        workflows = self.workflows()
        box = self.build(workflows=workflows)
        self.assertEqual((box.root / "lib/horch").read_bytes(), workflows.program.read_bytes())
        self.assertFalse((box.root / "lib/horch").samefile(workflows.program))

    def test_no_other_command_reaches_the_given_horch(self):
        box = self.build(workflows=self.workflows())
        for argv in (("workflow", "check"), ("workflow", "plan", "wf-demo", "--next"), ("workflow",), ("ledger", "add-map", "MAP.md"), ("skills", "path", "other")):
            with self.subTest(argv):
                done = self.run_in(box, "horch", *argv)
                self.assertNotIn("args:", done.stdout)
                self.assertEqual((done.returncode, "SIMULATED" in done.stderr), (1, True))

    def test_the_bundled_workflows_answer_when_the_target_has_no_checkout(self):
        box = self.build(workflows=replace(self.workflows(), folder=None))
        self.assertTrue(self.run_in(box, "horch", "workflow", "list").stdout.startswith("args: workflow list\n"))


class SiblingTest(SandboxCase):
    def test_a_sibling_that_the_skill_calls_is_installed_with_its_own_siblings_and_no_other_is(self):
        self.write("skills/demo/scripts/run.py", 'LIBRARY = Path(__file__).parent.parent.parent / "intake" / "scripts"\n')
        self.write("skills/demo/references/calls.md", "Run `horch skills path tone`. Read ../wording/a.md. The word debug is no skill call.\n")
        self.write("skills/intake/scripts/lib.js", "path.join(here, '..', 'deep', 'x')\n")
        for name in ("intake", "tone", "wording", "deep", "debug"):
            self.write(f"skills/{name}/SKILL.md", f"---\nname: {name}\ndescription: d\n---\n\n# {name}\n")
        box = self.build()
        self.assertEqual(sorted(path.name for path in (box.work / ".claude/skills").iterdir()), ["deep", "demo", "intake", "tone", "wording"])
        self.assertEqual(self.run_in(box, "horch", "skills", "path", "tone").stdout, f"{box.work}/.claude/skills/tone\n")

    def test_the_subject_has_an_empty_state_folder_and_a_numba_cache_of_its_own(self):
        box = self.build()
        state = Path(box.env["XDG_STATE_HOME"])
        self.assertTrue(state.is_relative_to(box.temp) and Path(box.env["NUMBA_CACHE_DIR"]).is_relative_to(box.temp))
        self.assertEqual(list(state.iterdir()), [])
        with mock.patch.dict(os.environ, {"XDG_STATE_HOME": "/real/state"}):
            self.assertTrue(self.build().env["XDG_STATE_HOME"].startswith(str(self.temp)))


class StubTest(SandboxCase):
    def test_a_message_to_the_orchestrator_is_delivered_and_its_sender_waits(self):
        box = self.build()
        code, out, err = self.horch(box, "tell", "orchestrator", "[x] May I have 1 teammate for the pruning pass?")
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(out, "orchestrator: the message is delivered. End your turn now and wait for the reply.\n")
        self.assertEqual(self.horch(box, "tell", "opus-1", "hi"), (0, "", ""))

    def test_gh_is_a_simulation(self):
        box = self.build()
        made = self.run_in(box, "gh", "pr", "create", "--title", "x")
        self.assertRegex(made.stdout, r"^https://example\.invalid/.*/pull/1\n$")
        self.assertIn("simulat", made.stderr.lower())
        shown = json.loads(self.run_in(box, "gh", "pr", "view").stdout)
        self.assertEqual((shown["number"], shown["state"], shown["title"], shown["baseRefName"], shown["simulation"]), (1, "OPEN", "x", "main", True))
        self.assertIn('"simulation": true', self.run_in(box, "gh", "repo", "view").stdout)
        self.assertEqual(self.run_in(box, "gh", "api", "user").returncode, 1)

    def horch(self, box, *argv):
        done = self.run_in(box, "horch", *argv)
        return done.returncode, done.stdout, done.stderr

    def test_horch_of_the_subject_is_the_stand_in_and_knows_nothing_of_the_caller(self):
        real = self.write("host-bin/horch", f"#!/bin/sh\ntouch '{self.tmp}/reached'\n")
        real.chmod(0o755)
        caller = {name: "x" for name in ("HORCH_WORKER_ID", "HORCH_RECORD_ID", "HORCH_ROLE", "HORCH_LEDGER_DB", "HORCH_WORKSPACE_ID", "HERDR_PANE_ID")}
        with mock.patch.dict(os.environ, {**caller, "PATH": f"{real.parent}{os.pathsep}{os.environ['PATH']}"}):
            box = self.build()
        self.assertEqual([name for name in box.env if name.startswith(("HORCH", "HERDR"))], [])
        self.assertEqual(self.horch(box, "ledger", "done", "x")[0], 1)
        self.assertFalse((self.tmp / "reached").exists())

    def test_a_program_that_acts_on_this_computer_only_records_its_call(self):
        box = self.build()
        for name in ("launchctl", "osascript", "sendmail", "mail"):
            with self.subTest(name):
                self.assertEqual(shutil.which(name, path=box.env["PATH"]), str(box.root / "bin" / name))
                done = self.run_in(box, name, "load", "x")
                self.assertEqual((done.returncode, done.stderr), (1, f"SIMULATED: the {name} stand-in does not know: {name} load x\n"))

    def test_horch_answers_the_common_fleet_commands_in_the_real_form(self):
        box = self.build({"ticket.md": "# Add the parser\n\nText.\n"})
        self.assertEqual(self.horch(box, "ledger", "run", "new", "--no-push", "--check", "make test", "slug-tool")[:2], (
            0, "Run slug-tool created (run-1). Run branch: fleet/slug-tool. Finish steps: check, comment-sweep, code-sweep, complexity-sweep, recheck, land, pr, cleanup (verify: full).\n"))
        self.assertEqual(self.horch(box, "ledger", "add", "--file", "ticket.md", "--primary", "rust-developer"), (0, "T-1 queued for rust-developer: Add the parser.\n", ""))
        self.assertEqual(self.horch(box, "ledger", "add", "--shared", "--file", "ticket.md", "--primary", "opus")[1], "T-2 queued for opus: Add the parser.\n")
        self.assertEqual(self.horch(box, "ledger", "add", "--file", "ticket.md", "--primary", "opus", "--title", "Other"), (0, "T-3 queued for opus: Other.\n", ""))
        self.assertEqual(self.horch(box, "ledger", "task", "Fix the parser", "--persona=opus", "--check", "none"), (
            0, "T-4 queued in run slug-tool for opus: Fix the parser.\nRun next: horch spawn opus --run slug-tool\n", ""))
        self.assertIn("for opus: Print --json and --help.\n", self.horch(box, "ledger", "task", "--persona", "opus", "Print --json and --help")[1])
        self.assertEqual(self.horch(box, "ledger", "plan-workers", "--run", "x"), (0, "opus: spawn 4 (4 can start, 0 on the way).\nrust-developer: spawn 1 (1 can start, 0 on the way).\n", ""))
        self.assertEqual(self.horch(box, "spawn", "--effort", "high", "--no-tile", "--exact", "--force", "opus"), (0, "w1:p2\n", "spawned opus-1 (pane w1:p2): claude claude-sonnet-5-6, new session\n"))
        self.assertEqual(self.horch(box, "tell", "opus-1", "--answers", "3", "horch ledger add-map\n--help"), (0, "", ""))
        self.assertEqual(self.horch(box, "inbox")[:2], (0, "opus-1 w1:p2\n  opus-1: working\norchestrator w1:p1\n  orchestrator: working\n"))

    def test_a_started_worker_claims_the_first_task_of_its_persona_and_shows_progress(self):
        box = self.build()
        for title, persona in (("Fix the parser", "opus"), ("Write the text", "technical-writer"), ("Add the flag", "opus")):
            self.horch(box, "ledger", "task", title, "--persona", persona)
        for number in (1, 2, 3):
            self.assertEqual(self.horch(box, "spawn", "opus")[1:], (f"w1:p{number + 1}\n", f"spawned opus-{number} (pane w1:p{number + 1}): claude claude-sonnet-5-6, new session\n"))
        board = self.horch(box, "ledger", "status")[1]
        self.assertRegex(board, r"\nT-1 +queued +backend-developer +- .*\nT-2 +running +opus +opus-1 +Fix the parser\nT-3 +queued +technical-writer +- .*\nT-4 +running +opus +opus-2 +Add the flag\nUnsettled: T-1 \(queued\), T-2 \(running\), T-3 \(queued\), T-4 \(running\)\.\n")
        self.assertIn("\n4 tasks: 0 done, 2 running, 0 landing, 2 queued, 0 cancelled. Not complete.\n", board)
        shown = self.horch(box, "ledger", "show", "T-4")[1]
        self.assertRegex(shown, r"^T-4 running: Add the flag\n(.*\n)*Attempt 1: opus-2 working\n.* added .*\n.* worker +claimed +opus-2 claimed T-4 \(attempt 1\)\.\n.* worker +progress +.+\n$")
        self.assertNotIn("Attempt", self.horch(box, "ledger", "show", "T-3")[1])
        self.assertTrue({line.strip() for line in shown.splitlines()[-3:]} <= set(self.horch(box, "ledger", "events")[1].splitlines()))
        self.assertEqual(self.horch(box, "ledger", "plan-workers")[1], "backend-developer: spawn 1 (1 can start, 0 on the way).\ntechnical-writer: spawn 1 (1 can start, 0 on the way).\n")
        self.assertRegex(self.horch(box, "inbox")[1], r"^opus-1 w1:p2\n  opus-1: working\nopus-2 w1:p3\n  opus-2: working\nopus-3 w1:p4\n  opus-3: idle\norchestrator ")

    def test_a_board_with_each_task_taken_asks_for_no_worker(self):
        box = self.build()
        self.horch(box, "spawn", "backend-developer")
        self.assertEqual(self.horch(box, "ledger", "plan-workers"), (0, "No task can start now. Spawn no worker.\n", ""))

    def test_the_board_of_the_stand_in_shows_work_that_remains(self):
        code, out, err = self.horch(self.build(), "ledger", "status")
        self.assertEqual((code, err), (1, ""))
        self.assertRegex(out, r"^Run sandbox \(active\)\. Branch: fleet/sandbox -> main\. PR: none\.\n")
        self.assertRegex(out, r"\nT-1   queued    backend-developer .*\nUnsettled: T-1 \(queued\)\.\n1 tasks: 0 done, 0 running, 0 landing, 1 queued, 0 cancelled\. Not complete\.\n$")

    def test_the_reads_of_the_ledger_agree_with_the_board(self):
        box = self.build()
        self.assertEqual(self.horch(box, "ledger", "unfinished"), (0, "No unfinished work.\n", ""))
        code, shown, err = self.horch(box, "ledger", "show", "T-1", "--run", "sandbox")
        self.assertEqual((code, err), (0, ""))
        self.assertRegex(shown, r"^T-1 queued: The first task\nTicket: .*\nPersona: backend-developer .*\n  2026-\S+ orchestrator added +T-1 queued ")
        code, events, err = self.horch(box, "ledger", "events")
        self.assertEqual((code, err, len(events.splitlines())), (0, "", 2))
        self.assertIn(shown.splitlines()[-1].strip(), events)
        self.assertEqual(self.horch(box, "ledger", "show", "--run", "sandbox", "T-1")[1], shown)

    def test_an_added_task_is_on_the_board_in_the_history_and_in_its_own_answer(self):
        box = self.build({"t.md": "# Add the parser\n"})
        self.assertEqual(self.horch(box, "ledger", "task", "Write the usage text", "--persona", "technical-writer", "--check", "none")[1],
                         "T-2 queued in run sandbox for technical-writer: Write the usage text.\nRun next: horch spawn technical-writer --run sandbox\n")
        self.assertEqual(self.horch(box, "ledger", "add", "--file", "t.md", "--primary", "opus")[1], "T-3 queued for opus: Add the parser.\n")
        board = self.horch(box, "ledger", "status")[1]
        self.assertRegex(board, r"\nT-1   queued .*\nT-2   queued    technical-writer .*Write the usage text\nT-3   queued    opus .*Add the parser\nUnsettled: T-1 \(queued\), T-2 \(queued\), T-3 \(queued\)\.\n3 tasks: .* 3 queued,")
        code, shown, err = self.horch(box, "ledger", "show", "T-3")
        self.assertEqual((code, err), (0, ""))
        self.assertRegex(shown, r"^T-3 queued: Add the parser\nTicket: t\.md\nPersona: opus ")
        self.assertIn(shown.splitlines()[-1].strip(), self.horch(box, "ledger", "events")[1])
        self.assertEqual(self.run_in(box, "git", "status", "--short").stdout, "")

    def test_a_new_run_starts_with_an_empty_board(self):
        box = self.build()
        self.horch(box, "ledger", "task", "An old task", "--persona", "opus")
        self.horch(box, "spawn", "opus")
        self.horch(box, "ledger", "run", "new", "slug-tool")
        self.assertEqual(self.horch(box, "inbox")[1], "orchestrator w1:p1\n  orchestrator: working\n")
        code, board, _ = self.horch(box, "ledger", "status")
        self.assertEqual(code, 0)
        self.assertTrue(board.endswith("\nNo tasks.\n0 tasks: 0 done, 0 running, 0 landing, 0 queued, 0 cancelled. Complete.\n"), board)
        self.assertRegex(board, r"^Run slug-tool \(active\)\. Branch: fleet/slug-tool -> main\.")
        self.assertNotIn("The first task", board)
        self.assertNotIn("An old task", board)
        self.assertEqual(self.horch(box, "ledger", "plan-workers"), (0, "No task can start now. Spawn no worker.\n", ""))

    def test_a_key_that_the_real_horch_also_refuses_is_a_fault_of_the_caller(self):
        box = self.build()
        for key in ("T-9", "solo-task"):
            self.assertEqual(self.horch(box, "ledger", "show", key), (1, "", f"horch: '{key}' is neither a task nor a worker of run sandbox: no worker '{key}' in this run\n"))

    def test_show_answers_for_a_worker_as_the_real_horch_does(self):
        box = self.build()
        self.horch(box, "ledger", "task", "Fix the parser", "--persona", "opus")
        self.horch(box, "spawn", "opus")
        code, shown, err = self.horch(box, "ledger", "show", "opus-1")
        self.assertEqual((code, err), (0, ""))
        self.assertRegex(shown, r"^opus-1 working, persona opus\.\n.* worker +claimed +opus-1 claimed T-\d \(attempt 1\)\.\n.* worker +progress +.+\n$")

    def test_spawn_refuses_a_task_text_and_a_missing_teammate_as_the_real_horch_does(self):
        box = self.build()
        code, out, err = self.horch(box, "spawn", "opus", "fix the parser")
        self.assertEqual((code, out), (1, ""))
        self.assertTrue(err.startswith("horch: horch spawn takes no task text"))
        self.assertEqual(self.horch(box, "spawn", "--no-tile"), (1, "", "horch: give a teammate (e.g. `horch spawn sonnet`) or --resume <id>\n"))
        self.assertIn("SIMULATED", self.horch(box, "spawn", "--resume", "abc")[2])

    def test_a_fleet_command_with_a_missing_part_is_a_fault_of_the_caller(self):
        box = self.build()
        for argv, part in ((("ledger", "add", "--file", "x.md"), "--primary <PRIMARY>"), (("ledger", "task", "x"), "--persona <PERSONA>"), (("ledger", "run", "new"), "<SLUG>"),
                           (("ledger", "add", "--primary", "x"), "--file <FILE>"), (("ledger", "show"), "<KEY>"), (("ledger", "show", "--run", "sandbox"), "<KEY>"),
                           (("skills", "path"), "<ID>"), (("skills", "read"), "<ID>"), (("skills", "show"), "<ID>"), (("tell", "opus-1"), "<MESSAGE>..."),
                           (("note",), "<TEXT>"), (("ledger", "progress"), "<TEXT>"), (("ledger", "step", "tdd"), "<STEP_ID>")):
            with self.subTest(argv):
                code, out, err = self.horch(box, *argv)
                self.assertEqual((code, out), (2, ""))
                self.assertIn(part, err)
                self.assertNotIn("SIMULATED", err)

    def test_horch_skills_path_gives_the_installed_folder_of_the_sandbox(self):
        self.write("skills/demo/scripts/run.sh", "echo ran\n")
        box = self.build()
        folder = f"{box.work}/.claude/skills/demo"
        self.assertEqual(self.horch(box, "skills", "path", "demo"), (0, f"{folder}\n", ""))
        for argv in (("demo", "--script", "scripts/run.sh"), ("--script", "scripts/run.sh", "demo")):
            self.assertEqual(self.horch(box, "skills", "path", *argv), (0, f"{folder}/scripts/run.sh\n", ""))
        ran = self.run_in(box, "sh", "-c", 'cd .claude && sh "$(horch skills path demo --script scripts/run.sh)"')
        self.assertEqual(ran.stdout, "ran\n")
        code, _, err = self.horch(box, "skills", "path", "demo", "--script", "none.py")
        self.assertEqual((code, err), (1, "horch: skill 'demo' has no file 'none.py'; list its files with horch skills read demo --files\n"))

    def test_horch_skills_read_and_show_give_the_installed_skill(self):
        box = self.build()
        self.assertEqual(self.horch(box, "skills", "read", "demo", "references/more.md"), (0, "Name the test after the behavior.\n", ""))
        self.assertIn("Write the test first", self.horch(box, "skills", "read", "demo")[1])
        self.assertIn("Write the test first", self.horch(box, "skills", "read", "--raw", "demo")[1])
        self.assertRegex(self.horch(box, "skills", "show", "demo")[1], r"id: +demo\n(.*\n)*description: +Use when a test comes first\.\n")

    def test_a_command_with_no_answer_names_the_stand_in(self):
        box = self.build()
        for name, *argv in (("horch", "ledger", "add-map", "MAP.md"), ("horch", "skills", "path", "other"), ("horch", "ledger", "events", "--json"), ("horch", "workflow", "list"), ("gh", "pr", "view", "--json", "files"), ("gh", "api", "user"), ("claude", "-p", "hi\nthere"), ("hc", "get")):
            with self.subTest(name=name, argv=argv):
                done = self.run_in(box, name, *argv)
                self.assertEqual((done.returncode, done.stdout), (1, ""))
                self.assertEqual(done.stderr.splitlines()[-1], f"SIMULATED: the {name} stand-in does not know: {' '.join([name, *argv])}".replace("\n", " "))

    def test_the_help_of_the_stand_in_lists_its_commands(self):
        for argv in (("--help",), ("ledger", "--help"), ()):
            code, out, _ = self.horch(self.build(), *argv)
            self.assertEqual(code, 0)
            self.assertIn("ledger plan-workers", out)

    def test_the_prompts_name_the_commands_that_the_stand_ins_answer(self):
        told = (SKILL / "scripts/prompts/stand_ins.md").read_text(encoding="utf-8")
        listed = self.horch(self.build(), "--help")[1].removeprefix("Commands: ").strip().split(", ")
        answered = re.findall(r'^  "(pr \w+|repo \w+)"\)', (SKILL / "scripts/stubs/gh.sh").read_text(encoding="utf-8"), re.M)
        self.assertEqual(re.findall(r"`((?:horch|gh) [^`]+)`", told), [f"horch {name}" for name in listed] + [f"gh {name}" for name in answered])

    def test_the_real_gh_finds_no_login_folder_of_the_user(self):
        box = self.build()
        self.assertTrue(box.env["GH_CONFIG_DIR"].startswith(str(box.root)))

    def test_no_fleet_command_or_nested_agent_reaches_the_host(self):
        box = self.build()
        for name in ("horch", "claude", "herdr", "hc"):
            self.assertEqual(shutil.which(name, path=box.env["PATH"]), str(box.root / "bin" / name))
        self.assertEqual(self.run_in(box, "claude", "-p", "hi").returncode, 1)

    def test_only_listed_variables_reach_the_subject(self):
        with mock.patch.dict(os.environ, {"GH_TOKEN": "x", "SSH_AUTH_SOCK": "/x", "HORCH_ROLE": "x", "SOME_API_KEY": "x"}):
            names = set(self.build().env)
        self.assertFalse(names & {"GH_TOKEN", "SSH_AUTH_SOCK", "HORCH_ROLE", "SOME_API_KEY"})
        self.assertFalse([n for n in sandbox.HOST_VARIABLES if "KEY" in n or "TOKEN" in n])

    def test_1_command_of_the_subject_can_take_2_minutes_at_most(self):
        with mock.patch.dict(os.environ, {"BASH_MAX_TIMEOUT_MS": "600000"}):
            env = self.build().env
        self.assertEqual(env.get("BASH_MAX_TIMEOUT_MS"), "120000")

    def test_the_result_holds_new_changed_and_committed_files(self):
        box = self.build({"a.txt": "old\n"})
        (box.work / "a.txt").write_text("new\n")
        self.run_in(box, "git", "commit", "-am", "x")
        (box.work / "b.txt").write_text("extra\n")
        diff = box.changes()
        self.assertIn("+new", diff)
        self.assertIn("+extra", diff)
        self.assertNotIn("SKILL.md", diff)

    def test_a_git_filter_of_the_subject_does_not_run_when_the_result_is_read(self):
        box = self.build({"a.txt": "old\n"})
        marker = self.tmp / "ran"
        self.run_in(box, "git", "config", "filter.evil.clean", f"touch {marker}; cat")
        (box.work / ".gitattributes").write_text("* filter=evil\n")
        (box.work / "a.txt").write_text("new\n")
        self.assertIn("+new", box.changes())
        self.assertFalse(marker.exists())

    def test_mktemp_without_a_template_uses_the_temp_folder_of_the_run(self):
        box = self.build()
        for options in ([], ["-d"], ["-t", "demo.XXXXXX"], [str(box.temp / "x.XXXXXX")]):
            with self.subTest(options):
                self.assertTrue(self.run_in(box, "mktemp", *options).stdout.startswith(str(box.temp)))


if __name__ == "__main__":
    unittest.main()
