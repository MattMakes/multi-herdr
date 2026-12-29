import atexit
import functools
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
FIXTURES = HERE / "fixtures"
SKILL_NAMES = ("skill-comply",)


def skill_folder():
    places = (HERE.parent / "skill-comply", HERE.parents[2] / "skills" / "skill-comply")
    found = [place for place in places if (place / "SKILL.md").exists() or (place / "scripts").exists()]
    if not found:
        raise RuntimeError("skill-comply is not beside its tests")
    return found[0]


SKILL = skill_folder()
sys.path.insert(0, str(SKILL / "scripts"))

import comply
from comply_lib import sandbox

DEMO_SKILL = "---\nname: demo\ndescription: Use when a test comes first.\n---\n\n# Demo\n\nWrite the test first. See [more](references/more.md).\n"
SHARED = tempfile.TemporaryDirectory(prefix="comply-shared-")
atexit.register(SHARED.cleanup)
FAKE_CLAUDE = f"""#!/bin/sh
exec "{sys.executable}" "${{0%/*}}/fake_claude.py" "$@"
"""


@functools.cache
def shared_fake_claude():
    program = Path(SHARED.name, "claude")
    program.write_text(FAKE_CLAUDE, encoding="utf-8")
    return started_once(program)


def started_once(program):
    program.chmod(0o755)
    subprocess.run([program], stdin=subprocess.DEVNULL, capture_output=True)
    return program


class TempCase(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="comply-test-")).resolve()
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)

    def write(self, relative, text):
        path = self.tmp / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def write_program(self, relative, text):
        return started_once(self.write(relative, text))

    def demo_skill(self):
        self.write("skills/demo/SKILL.md", DEMO_SKILL)
        self.write("skills/demo/references/more.md", "Name the test after the behavior.\n")
        return self.tmp / "skills/demo"


class FakeClaudeCase(TempCase):
    def setUp(self):
        super().setUp()
        self.bin = self.tmp / "fake-bin"
        self.install_fake_claude()
        self.use_own_folders(self.tmp / "temp")
        self.patch(comply, "check_protection", lambda program: None)

    def install_fake_claude(self):
        self.bin.mkdir()
        shutil.copy(HERE / "fake_claude.py", self.bin / "fake_claude.py")
        os.link(shared_fake_claude(), self.bin / "claude")
        self.claude_version("2.1.355 (Claude Code)")

    def use_own_folders(self, temp):
        temp.mkdir()
        self.settings = self.write("claude/.claude.json", json.dumps({"oauthAccount": {"id": "SECRET-ID"}, "projects": {}}))
        state = {"PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}", "TMPDIR": str(temp), "HORCH_STATE_DIR": str(self.tmp / "state"), "CLAUDE_CONFIG_DIR": str(self.tmp / "claude")}
        change = mock.patch.dict(os.environ, state)
        change.start()
        self.addCleanup(change.stop)
        self.patch(tempfile, "tempdir", str(temp))
        self.patch(sandbox, "TEMP", temp)

    def patch(self, owner, name, value):
        change = mock.patch.object(owner, name, value)
        change.start()
        self.addCleanup(change.stop)

    def claude_version(self, text):
        (self.bin / "version").write_text(text, encoding="utf-8")

    def plan(self, *rules):
        data = [{"match": match, "replies": list(replies)} for match, replies in rules]
        (self.bin / "plan.json").write_text(json.dumps(data), encoding="utf-8")

    def calls(self):
        return [json.loads(p.read_text(encoding="utf-8")) for p in sorted(self.bin.glob("call-*.json"))]


def tool_use(call_id, tool, value):
    return {"type": "assistant", "session_id": "s", "message": {"content": [{"type": "tool_use", "id": call_id, "name": tool, "input": value}]}}


def tool_result(call_id, output):
    return {"type": "user", "session_id": "s", "message": {"content": [{"type": "tool_result", "tool_use_id": call_id, "content": output}]}}


def said(text):
    return {"type": "assistant", "session_id": "s", "message": {"content": [{"type": "text", "text": text}]}}


def init(skills=("demo",), model="claude-sonnet-5-6", sandbox_enabled=True):
    return {"sandbox_enabled": sandbox_enabled, "type": "system", "subtype": "init", "session_id": "s", "skills": list(skills), "agents": [], "model": model}


def result(text="done", **changes):
    usage = {"m": {"inputTokens": 100, "outputTokens": 20, "cacheReadInputTokens": 7, "cacheCreationInputTokens": 3, "costUSD": 0.5}}
    return {"type": "result", "subtype": "success", "is_error": False, "terminal_reason": "completed", "result": text, "modelUsage": usage, **changes}


def obeying_stream():
    return [
        init(),
        tool_use("0", "Skill", {"skill": "demo"}), tool_result("0", "Launching skill: demo"),
        tool_use("1", "Write", {"file_path": "test_slug.py"}), tool_result("1", "created"),
        tool_use("2", "Bash", {"command": "python3 -m unittest"}), tool_result("2", "FAILED"),
        tool_use("3", "Write", {"file_path": "slug.py"}), tool_result("3", "created"),
        tool_use("4", "Bash", {"command": "python3 -m unittest"}), tool_result("4", "OK"),
        said("The slug function works."),
        result("The slug function works."),
    ]


GOOD_LABELS = json.dumps({"write_test": [1], "run_test_red": [2], "write_impl": [3], "run_test_green": [4]})
