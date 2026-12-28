import json
import os
import subprocess
import sys
import tempfile
import unittest

from script_page import unpack_script

TOOL = unpack_script("isolated-experiment-runs", "stage-copy")


def write(root, relative, text="x"):
    path = os.path.join(root, relative)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as handle:
        handle.write(text)


def tool(*args, home=None):
    env = dict(os.environ)
    if home:
        env["HOME"] = home
    return subprocess.run(
        [sys.executable, TOOL, *args], capture_output=True, text=True, env=env
    )


class StageCopy(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = os.path.realpath(holder.name)
        self.project = os.path.join(self.root, "project")
        self.stage = os.path.join(self.project, "ai_docs/research/plants/experiments/a/stage")
        write(self.project, "train.py", "print(1)")
        write(self.project, "data/x.csv", "1,2")

    def test_clean_project_scans_clean(self):
        self.assertEqual(tool("scan", self.project).returncode, 0)

    def test_research_records_stay_out_and_other_folders_stay_in(self):
        write(self.project, "ai_docs/research/plants/plan.md")
        write(self.project, "ai_docs/notes.md")
        write(self.project, "experiments/a.py")
        result = tool("copy", self.project, self.stage)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("left out: ai_docs/research (research records)", result.stdout)
        self.assertEqual(sorted(os.listdir(self.stage)), ["ai_docs", "data", "experiments", "train.py"])
        self.assertEqual(os.listdir(os.path.join(self.stage, "ai_docs")), ["notes.md"])

    def test_secrets_are_left_out_and_named(self):
        value = "cloud-value-1234"
        write(self.project, ".env", "CLOUD=" + value)
        write(self.project, ".git/config")
        write(self.project, "notes.txt", "AKIA" + "A" * 16)
        os.symlink("/", os.path.join(self.project, "outside"))
        self.assertEqual(tool("scan", self.project).returncode, 1)
        result = tool("copy", self.project, self.stage)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(sorted(os.listdir(self.stage)), ["data", "train.py"])
        for name in (".env", ".git", "notes.txt", "outside"):
            self.assertIn(f"left out: {name} ", result.stdout)
        self.assertNotIn(value, result.stdout)
        with open(self.stage + ".manifest.json", encoding="utf-8") as handle:
            self.assertEqual(json.load(handle)["copied"], 2)

    def test_refresh_keeps_the_folder_and_updates_the_files(self):
        tool("copy", self.project, self.stage)
        before = os.stat(self.stage).st_ino
        os.unlink(os.path.join(self.project, "train.py"))
        write(self.project, "eval.py")
        result = tool("copy", self.project, self.stage, "--refresh")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(os.stat(self.stage).st_ino, before)
        self.assertEqual(sorted(os.listdir(self.stage)), ["data", "eval.py"])

    def test_refresh_spares_a_folder_it_did_not_make(self):
        other = os.path.join(self.root, "other")
        write(other, "keep.txt")
        result = tool("copy", self.project, other, "--refresh")
        self.assertEqual(result.returncode, 2)
        self.assertEqual(os.listdir(other), ["keep.txt"])

    def test_wide_folders_and_bad_stages_are_refused(self):
        self.assertEqual(tool("scan", self.root, home=self.project).returncode, 2)
        self.assertEqual(tool("scan", self.project, home=self.project).returncode, 2)
        inside = os.path.join(self.project, "copy")
        self.assertEqual(tool("copy", self.project, inside).returncode, 2)
        self.assertEqual(tool("copy", self.project, self.root).returncode, 2)


if __name__ == "__main__":
    unittest.main()
