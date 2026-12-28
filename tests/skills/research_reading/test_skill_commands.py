from pathlib import Path
import re
import shlex
import subprocess
import tempfile
import unittest

from script_page import SKILLS


def first_shell_block(skill):
    text = (SKILLS / skill / "SKILL.md").read_text(encoding="utf-8")
    return re.search(r"^```sh\n(.*?)^```$", text, re.MULTILINE | re.DOTALL)[1]


class SkillCommandsTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)

    def run_shell(self, command):
        return subprocess.run(
            ["sh", "-c", command], cwd=self.folder, capture_output=True, text=True, timeout=60
        )

    def test_paper_tool_is_extracted_and_starts(self):
        command = first_shell_block("paper-reading")
        command = command.replace("SKILL_FOLDER", shlex.quote(str(SKILLS / "paper-reading")))
        result = self.run_shell(command.replace("SCRATCH_FOLDER", "."))
        self.assertEqual((result.returncode, result.stderr), (0, ""))
        result = self.run_shell("python3 -I paper.py notes --folder ai_docs/research/kelp")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('"notes": []', result.stdout)

    def test_hub_program_starts_and_refuses_bad_input(self):
        command = first_shell_block("model-hub-lookup")
        command = command.replace("SKILL/", shlex.quote(str(SKILLS / "model-hub-lookup")) + "/")
        self.assertIn("dataset acme/rain-gauge", command)
        result = self.run_shell(command.replace("acme/rain-gauge", "../x"))
        self.assertEqual(result.returncode, 1)
        self.assertIn("hub-lookup: Bad repository identifier", result.stderr)

    def test_word_helper_starts(self):
        command = first_shell_block("document-reading")
        command = command.replace("SKILL/", shlex.quote(str(SKILLS / "document-reading")) + "/")
        result = self.run_shell(command)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('"reason": "unreadable"', result.stdout)


if __name__ == "__main__":
    unittest.main()
