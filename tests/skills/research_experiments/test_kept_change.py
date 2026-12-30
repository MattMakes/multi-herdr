from pathlib import Path
import os
import subprocess
import tempfile
import unittest

from script_page import unpack_script

TOOL = unpack_script("metric-search-loop", "kept-change", "sh")
IDENTITY = ["-c", "user.name=n", "-c", "user.email=a@example.com"]


class KeptChange(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.project = Path(holder.name).resolve() / "the project"
        self.experiments = self.project / "ai_docs/research/kelp/experiments"
        self.original = self.experiments / "restore/original"
        self.patch = self.experiments / "best.patch"
        self.write("src/search tool.py", "buffer = 64\n")
        self.write("data.bin", b"\0\1\2")
        (self.project / "src/search tool.py").chmod(0o755)
        self.git("init", "-q")
        self.git("add", ".")
        self.git(*IDENTITY, "commit", "-qm", "start")
        self.save_original("src/search tool.py", "data.bin")

    def write(self, name, content):
        path = self.project / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content if isinstance(content, bytes) else content.encode())

    def save_original(self, *names):
        for name in names:
            copy = self.original / name
            copy.parent.mkdir(parents=True, exist_ok=True)
            subprocess.run(["cp", "-p", self.project / name, copy], check=True)

    def git(self, *arguments):
        done = subprocess.run(
            ["git", "-C", str(self.project), *arguments], capture_output=True, text=True
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout

    def close(self, *created, project=None):
        command = ["sh", TOOL, str(project or self.project), str(self.experiments), *created]
        return subprocess.run(command, cwd="/", capture_output=True, text=True)

    def project_state(self):
        return self.git("status", "--porcelain", "--", ".", ":!ai_docs")

    def test_kept_edits_become_a_patch_and_the_project_is_restored(self):
        self.write("src/search tool.py", "buffer = 512\n")
        self.write("data.bin", b"\0\1\3")
        self.write("src/cache.py", "size = 9\n")
        done = self.close("src/cache.py")
        self.assertEqual((done.returncode, done.stderr), (0, ""))
        self.assertEqual(done.stdout, f"status=saved patch={self.patch}\n")
        self.assertEqual(self.project_state(), "")
        self.git("apply", str(self.patch))
        self.assertEqual((self.project / "src/search tool.py").read_text(), "buffer = 512\n")
        self.assertTrue(os.access(self.project / "src/search tool.py", os.X_OK))
        self.assertEqual((self.project / "data.bin").read_bytes(), b"\0\1\3")
        self.assertEqual((self.project / "src/cache.py").read_text(), "size = 9\n")

    def test_a_deleted_and_a_renamed_file(self):
        (self.project / "src/search tool.py").rename(self.project / "src/find.py")
        done = self.close("src/find.py")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.project_state(), "")
        self.git("apply", str(self.patch))
        self.assertFalse((self.project / "src/search tool.py").exists())
        self.assertEqual((self.project / "src/find.py").read_text(), "buffer = 64\n")

    def test_a_second_run_keeps_the_patch(self):
        self.write("src/search tool.py", "buffer = 512\n")
        self.assertEqual(self.close().returncode, 0)
        saved = self.patch.read_bytes()
        done = self.close()
        self.assertEqual((done.returncode, done.stdout), (0, "status=nothing-kept\n"))
        self.assertEqual(self.patch.read_bytes(), saved)

    def test_a_loop_without_a_win_writes_no_patch(self):
        self.assertEqual(self.close().stdout, "status=nothing-kept\n")
        self.assertFalse(self.patch.exists())

    def test_a_project_without_git(self):
        subprocess.run(["rm", "-rf", str(self.project / ".git")], check=True)
        self.write("src/search tool.py", "buffer = 512\n")
        self.assertEqual(self.close().returncode, 0)
        self.assertEqual((self.project / "src/search tool.py").read_text(), "buffer = 64\n")

    def assert_refused(self, reason, *created, **options):
        self.write("src/search tool.py", "buffer = 512\n")
        done = self.close(*created, **options)
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertIn(reason, done.stderr)
        self.assertEqual((self.project / "src/search tool.py").read_text(), "buffer = 512\n")
        self.assertFalse(self.patch.exists())

    def test_a_file_that_git_has_is_not_deleted_as_created(self):
        self.write("notes.txt", "of the user\n")
        self.git("add", "notes.txt")
        self.assert_refused("notes.txt is in git", "notes.txt")
        self.assertTrue((self.project / "notes.txt").exists())

    def test_a_path_outside_the_project_is_refused(self):
        for path in ("../other.py", "/etc/hosts", "src/../../x"):
            with self.subTest(path=path):
                self.assert_refused("not a path inside the project", path)

    def test_a_subfolder_is_refused(self):
        self.assert_refused("top folder", project=self.project / "src")

    def test_absent_originals_are_refused(self):
        self.original.rename(self.original.with_name("gone"))
        self.assert_refused("restore/original")


if __name__ == "__main__":
    unittest.main()
