import os
import shutil
import subprocess
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

from support import TempCase
from comply_lib import containment, sandbox
from comply_lib.containment import check_protection
from comply_lib.stand_in import unknown_calls
from comply_lib.text import ComplyError
from comply_lib.trace import Event


class ProtectionTest(TempCase):
    def setUp(self):
        super().setUp()
        self.program = self.write("claude", "#!/bin/sh\necho '2.1.355 (Claude Code)'\n")
        self.program.chmod(0o755)
        for owner, name, value in ((sandbox, "TEMP", self.tmp), (containment, "TEMP_PATH_LIMIT", 500)):
            change = mock.patch.object(owner, name, value)
            change.start()
            self.addCleanup(change.stop)

    def refuse(self, message):
        with self.assertRaisesRegex(ComplyError, message):
            check_protection(str(self.program))

    def test_a_version_without_the_settings_is_refused(self):
        for text in ("2.1.345 (Claude Code)", "1.9.999", "unknown"):
            with self.subTest(text):
                self.program.write_text(f"#!/bin/sh\necho '{text}'\n")
                self.refuse(r"2\.1\.346")

    def test_the_version_check_shows_the_error_text_of_the_program(self):
        self.program.write_text("#!/bin/sh\necho 'SIMULATED: the claude stand-in does not know: claude --version' >&2\nexit 1\n")
        with self.assertRaises(ComplyError) as refused:
            check_protection(str(self.program))
        output = Event("T0000", "tool_complete", "Bash", "s", "{}", str(refused.exception))
        self.assertEqual(unknown_calls([output]), ["claude --version"])
        self.assertTrue(str(refused.exception).endswith("No subject started"))

    def test_the_version_check_gets_only_the_listed_variables(self):
        seen = self.tmp / "seen"
        self.program.write_text(f"#!/bin/sh\nenv > '{seen}'\necho '2.1.355 (Claude Code)'\n")
        with mock.patch.dict(os.environ, {"MARKER_OF_THE_SHELL": "1"}):
            containment.check_version(str(self.program))
        self.assertNotIn("MARKER_OF_THE_SHELL", seen.read_text())
        self.assertIn("PATH=", seen.read_text())

    def test_a_sandbox_program_that_does_not_start_is_refused(self):
        with mock.patch.object(containment, "proof_command", return_value=[shutil.which("false")]):
            self.refuse("does not start")

    def test_a_missing_sandbox_program_is_refused(self):
        with mock.patch.object(containment, "proof_command", return_value=[str(self.tmp / "none")]):
            self.refuse("does not start")

    def test_a_sandbox_that_blocks_no_write_is_refused(self):
        with mock.patch.object(containment, "proof_command", return_value=[shutil.which("env")]):
            self.refuse("blocked no write")

    def test_a_temp_path_that_claude_code_does_not_use_is_refused(self):
        with mock.patch.object(containment, "TEMP_PATH_LIMIT", 5):
            self.refuse("too long")

    @unittest.skipUnless(sys.platform == "darwin", "sandbox-exec is a program of macOS")
    def test_the_sandbox_of_this_system_is_accepted_and_leaves_no_file(self):
        check_protection(str(self.program))
        self.assertEqual([path for path in (self.tmp / f"skc-{os.getuid()}").rglob("*")], [])

    @unittest.skipUnless(sys.platform == "darwin", "the length of /tmp/skc-<uid> is known on macOS only")
    def test_the_real_base_folder_is_short_enough(self):
        with mock.patch.object(sandbox, "TEMP", Path("/tmp").resolve()), mock.patch.object(containment, "TEMP_PATH_LIMIT", 31):
            check_protection(str(self.program))



class HomeFolderTest(TempCase):
    PRIVATE = (
        ".local/share/uv/credentials/credentials.toml", ".local/share/uv/marker", ".local/share/uv/tools/ruff/uv-receipt.toml", ".local/share/marker",
        ".horch/ledger.sqlite3", ".ssh/id_ed25519", ".aws/credentials", ".config/gh/hosts.yml", ".netrc", ".npmrc", ".gitconfig", ".claude.json", ".claude/.credentials.json",
        ".docker/config.json", ".cargo/credentials.toml", ".nvm/versions/node/v24.0.0/etc/npmrc", ".pyenv/versions/3.12.1/pip.conf",
        "miniconda3/.condarc", "Library/Keychains/login.keychain-db", "Documents/marker", "a folder nobody listed/marker", "marker",
    )
    PROGRAMS = (
        ".local/share/uv/python/cpython-3.12/bin/python3", ".local/share/uv/tools/ruff/bin/ruff", ".local/bin/uv", ".cargo/bin/cargo",
        ".nvm/versions/node/v24.0.0/bin/node", ".rustup/toolchains/stable/bin/rustc", ".pyenv/versions/3.12.1/bin/python3",
        "miniconda3/bin/python3", "Library/Python/3.12/bin/tool",
    )

    def setUp(self):
        super().setUp()
        self.home = self.tmp / "home"
        for relative in (*self.PRIVATE, *self.PROGRAMS):
            self.write(f"home/{relative}", "marker\n")
        change = mock.patch.dict(os.environ, {"HOME": str(self.home)})
        change.start()
        self.addCleanup(change.stop)
        box = SimpleNamespace(temp=self.tmp / "t", origin=self.tmp / "origin.git")
        self.rules = containment.filesystem_settings(box)

    def is_readable(self, path):
        return not self.is_below(path, self.rules["denyRead"]) or self.is_below(path, self.rules["allowRead"])

    def is_below(self, path, places):
        return any(path.is_relative_to(place) for place in places)

    def test_no_file_of_the_home_folder_is_readable_unless_it_belongs_to_a_program(self):
        for relative in self.PRIVATE:
            with self.subTest(relative):
                self.assertFalse(self.is_readable(self.home / relative))

    def test_the_programs_of_the_home_folder_stay_readable(self):
        for relative in self.PROGRAMS:
            with self.subTest(relative):
                self.assertTrue(self.is_readable(self.home / relative))

    def test_each_permitted_path_is_named(self):
        self.assertEqual(self.rules["allowRead"], containment.permitted_home_paths())

    @unittest.skipUnless(sys.platform == "darwin", "sandbox-exec is a program of macOS")
    def test_the_system_enforces_the_read_rules(self):
        denied, permitted = (" ".join(f'(subpath "{place}")' for place in self.rules[key]) for key in ("denyRead", "allowRead"))
        profile = f"(version 1)(allow default)(deny file-read* {denied})(allow file-read* {permitted})"
        paths = [self.home / relative for relative in (*self.PRIVATE, *self.PROGRAMS)]
        script = 'for path; do cat "$path" >/dev/null 2>&1 && echo "$path"; done; true'
        done = subprocess.run(["/usr/bin/sandbox-exec", "-p", profile, "/bin/sh", "-c", script, "sh", *map(str, paths)], capture_output=True, text=True)
        self.assertEqual(done.stdout.splitlines(), [str(self.home / relative) for relative in self.PROGRAMS])


if __name__ == "__main__":
    unittest.main()
