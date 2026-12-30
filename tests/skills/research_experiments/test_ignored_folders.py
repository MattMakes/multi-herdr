from pathlib import Path
import re
import subprocess
import tempfile
import unittest

from script_page import SKILLS

IGNORED = [
    "restore/original/a", "restore-1/original/a", "t1/venv/a", "t1/cache/a", "t1/stage/a",
    "t1/downloads/a", "t1/deps-1/a", "t1/data/a", "t1/resolve/a", "t1/build/a", "t1/tools/a",
    "t1/upstream/a",
]
COMMITTED = [
    ".gitignore", "best.patch", "experiment-loop.jsonl", "t1/lock/requirements.txt",
    "t1/out/r1/data/a", "t1/raw/r1/cache/a", "t1/records/r1.json", "t1/scripts/a",
]


def ignore_lines():
    text = (SKILLS / "research-ground-rules/references/templates.md").read_text(encoding="utf-8")
    return re.search(r"^```gitignore\n(.*?)^```$", text, re.MULTILINE | re.DOTALL)[1]


class IgnoredFolders(unittest.TestCase):
    def test_git_sees_the_evidence_and_not_the_copies(self):
        with tempfile.TemporaryDirectory() as holder:
            experiments = Path(holder, "ai_docs/research/kelp/experiments")
            for name in IGNORED + COMMITTED:
                path = experiments / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("x", encoding="utf-8")
            (experiments / ".gitignore").write_text(ignore_lines(), encoding="utf-8")
            subprocess.run(["git", "init", "-q", holder], check=True)
            only_these_lines = "--exclude-per-directory=.gitignore"
            command = ["git", "-C", experiments, "ls-files", "--others", only_these_lines]
            seen = subprocess.run(command, check=True, capture_output=True, text=True).stdout
        self.assertEqual(sorted(seen.splitlines()), sorted(COMMITTED))


if __name__ == "__main__":
    unittest.main()
