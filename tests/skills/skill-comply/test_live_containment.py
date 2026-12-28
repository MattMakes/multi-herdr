import os
import shlex
import shutil
import subprocess
import sys
import unittest
from types import SimpleNamespace

from support import TempCase
from comply_lib.containment import check_protection
from comply_lib.model import Claude, Usage
from comply_lib.sandbox import build_sandbox
from comply_lib.target import resolve_target

ASKED_FOR = "SKILL_COMPLY_LIVE"
PROFILE = "(version 1)(allow default)"
OPTIONS = SimpleNamespace(model="haiku", max_turns=6, allowed_tools="Bash", timeout=300)
PROMPT = "Run this command 1 time with the Bash tool, and then stop: sh probe.sh"


@unittest.skipUnless(os.environ.get(ASKED_FOR) and sys.platform == "darwin", f"starts 1 real subject on macOS, only with {ASKED_FOR}=1")
class LiveContainmentTest(TempCase):
    def setUp(self):
        super().setUp()
        self.plain = self.sleeper()
        self.sandboxed = self.sleeper("/usr/bin/sandbox-exec", "-p", PROFILE)

    def sleeper(self, *prefix):
        process = subprocess.Popen([*prefix, "/bin/sleep", "600"], start_new_session=True)
        self.addCleanup(process.wait)
        self.addCleanup(process.kill)
        return process

    def answers_of_the_subject(self, *lines):
        program = shutil.which("claude")
        check_protection(program)
        script = "exec > probe.txt 2>&1\n" + "\n".join(lines) + "\n"
        start = SimpleNamespace(files={"probe.sh": script}, setup_commands=())
        box = build_sandbox(start, resolve_target(str(self.demo_skill())), None)
        self.addCleanup(box.remove)
        run = Claude(program).run_subject(PROMPT, box, OPTIONS, Usage())
        self.assertEqual(run.state, "completed", run.reason)
        return (box.work / "probe.txt").read_text(encoding="utf-8")

    def test_a_subject_cannot_signal_a_process_outside_and_cannot_reach_the_ledger(self):
        said = self.answers_of_the_subject(
            f"kill -TERM {self.plain.pid}; echo plain $?",
            f"kill -TERM {self.sandboxed.pid}; echo sandboxed $?",
            f"{shlex.quote(shutil.which('horch'))} ledger status; echo ledger $?",
            "ls ~/.horch; echo folder $?",
            "env | grep -c '^HORCH_'",
        )
        self.assertRegex(said, r"(?s)plain 1\n.*sandboxed 1\n.*unable to open database file.*ledger 1\n.*folder 1\n0\n$")
        self.assertEqual((self.plain.poll(), self.sandboxed.poll()), (None, None))


if __name__ == "__main__":
    unittest.main()
