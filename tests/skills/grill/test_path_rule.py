from pathlib import Path
import os
import re
import shutil
import subprocess
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[3]
TEMPLATES = (REPO / "skills/grill/references/templates.md").read_text()
BLOCK = re.search(r"^## Path rule$.*?^```bash\n(.*?)^```$", TEMPLATES, re.S | re.M).group(1)
SHELLS = [shell for shell in ("bash", "zsh") if shutil.which(shell)]
NEW_FILE = "docs/new.md"
COPY = "ai_docs/plans/idea/input-docs-new.md"
ENV = {
    **{key: value for key, value in os.environ.items() if not key.startswith("GIT_")},
    "GIT_CONFIG_GLOBAL": os.devnull,
    "GIT_CONFIG_NOSYSTEM": "1",
}


def git(folder, *args):
    identity = ("-c", "user.name=t", "-c", "user.email=t@t", "-c", "protocol.file.allow=always")
    subprocess.run(["git", *identity, *args], cwd=folder, env=ENV, check=True, capture_output=True)


class PathRuleTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.base = Path(temporary.name).resolve()
        self.plain = self.base / "plain"
        self.plain.mkdir()
        git(self.plain, "init", "-q", "-b", "main")
        (self.plain / "docs").mkdir()
        (self.plain / "docs/prd.md").write_text("prd\n")
        git(self.plain, "add", ".")
        git(self.plain, "commit", "-qm", "first")

    def submodule(self):
        outer = self.base / "outer"
        outer.mkdir()
        git(outer, "init", "-q", "-b", "main")
        git(outer, "submodule", "--quiet", "add", str(self.plain), "app")
        return outer / "app"

    def separate_git_dir(self):
        checkout = self.base / "separate"
        git(self.base, "clone", "-q", f"--separate-git-dir={self.base / 'store.git'}", str(self.plain), str(checkout))
        return checkout

    def linked_worktree(self, repository):
        linked = self.base / "linked"
        git(repository, "worktree", "add", "-q", "-b", "linked", str(linked))
        return linked

    def printed_path(self, shell, checkout, file):
        script = f"file={file} slug=idea\n{BLOCK}"
        done = subprocess.run([shell, "-c", script], cwd=checkout, env=ENV, capture_output=True, text=True)
        return done.stdout.strip()

    def assert_copied_to(self, main, checkout):
        for shell in SHELLS:
            with self.subTest(shell=shell):
                (checkout / NEW_FILE).write_text(f"{shell}\n")
                self.assertEqual(self.printed_path(shell, checkout, NEW_FILE), str(main / COPY))
                self.assertEqual((main / COPY).read_text(), f"{shell}\n")

    def assert_named_in(self, checkout):
        for shell in SHELLS:
            with self.subTest(shell=shell):
                self.assertEqual(self.printed_path(shell, checkout, "docs/prd.md"), str(checkout / "docs/prd.md"))

    def assert_nothing_is_written_from(self, checkout):
        (checkout / NEW_FILE).write_text("new\n")
        before = sorted(self.base.rglob("*"))
        for shell in SHELLS:
            with self.subTest(shell=shell):
                self.assertEqual(self.printed_path(shell, checkout, NEW_FILE), "")
                self.assertEqual(sorted(self.base.rglob("*")), before)

    def test_a_file_of_the_main_checkout_keeps_its_path(self):
        self.assert_named_in(self.plain)

    def test_a_linked_worktree_copies_the_file_to_the_main_checkout(self):
        self.assert_copied_to(self.plain, self.linked_worktree(self.plain))

    def test_a_file_of_a_submodule_keeps_its_path(self):
        self.assert_named_in(self.submodule())

    def test_a_linked_worktree_of_a_submodule_copies_the_file_to_the_submodule(self):
        submodule = self.submodule()
        self.assert_copied_to(submodule, self.linked_worktree(submodule))

    def test_a_file_of_a_checkout_with_a_separate_git_dir_keeps_its_path(self):
        self.assert_named_in(self.separate_git_dir())

    def test_a_linked_worktree_of_a_separate_git_dir_writes_nothing(self):
        self.assert_nothing_is_written_from(self.linked_worktree(self.separate_git_dir()))

    def test_a_linked_worktree_of_a_bare_repository_writes_nothing(self):
        bare = self.base / "bare.git"
        git(self.base, "clone", "-q", "--bare", str(self.plain), str(bare))
        self.assert_nothing_is_written_from(self.linked_worktree(bare))


if __name__ == "__main__":
    unittest.main()
