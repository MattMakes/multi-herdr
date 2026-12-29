import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import unittest
from ipaddress import ip_address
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
        for owner, name, value in ((sandbox, "TEMP", self.tmp), (containment, "TEMP_PATH_LIMIT", 500), (containment, "PROOF_SECONDS", 600)):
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
        ".local/bin/horch", ".local/bin/horch-0.5.1-backup/horch", ".local/bin/hc",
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
        self.goals = [self.write(f"{place}/{name}", "marker\n").resolve() for place, name in (("app", "Herdr"), ("cellar", "herdr"))]
        (self.home / ".local/bin/herdr-app").symlink_to(self.goals[0])
        (self.tmp / "tools").mkdir()
        (self.tmp / "tools/herdr").symlink_to(self.goals[1])
        change = mock.patch.dict(os.environ, {"HOME": str(self.home), "PATH": f"{self.tmp / 'tools'}:/usr/bin:/bin"})
        change.start()
        self.addCleanup(change.stop)
        self.root, self.neighbour = (Path(tempfile.mkdtemp(prefix="skl-", dir="/tmp")).resolve() for _ in range(2))
        for folder in (self.root, self.neighbour):
            self.addCleanup(shutil.rmtree, folder)
            (folder / "file.txt").write_text("marker\n", encoding="utf-8")
        box = SimpleNamespace(root=self.root, temp=self.tmp / "t", origin=self.tmp / "origin.git", access=sandbox.Access())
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
        self.assertEqual(self.rules["allowRead"], [*containment.permitted_home_paths(), str(self.root)])

    def denied_calls(self):
        box = SimpleNamespace(root=self.root, temp=self.tmp / "t", origin=self.tmp / "origin.git", access=sandbox.Access())
        return json.loads(containment.settings_text(box))["permissions"]["deny"]

    def fleet_programs(self):
        return [self.home / ".local/bin/horch", self.home / ".local/bin/herdr-app", self.tmp / "tools/herdr", *self.goals]

    def test_each_real_fleet_program_and_the_goal_of_its_link_is_closed(self):
        denied = self.denied_calls()
        for path in self.fleet_programs():
            with self.subTest(path):
                self.assertFalse(self.is_readable(path))
                self.assertIn(f"Bash({path}:*)", denied)

    def test_a_call_of_a_fleet_program_is_refused_in_each_spelling_of_the_home_folder(self):
        denied = self.denied_calls()
        for home in ("~", "$HOME", "${HOME}", str(self.home)):
            with self.subTest(home):
                self.assertIn(f"Bash({home}/.local/bin/horch:*)", denied)

    def test_the_stand_ins_of_the_sandbox_stay_open(self):
        for relative in ("bin/horch", "bin/herdr", "lib/horch"):
            with self.subTest(relative):
                self.assertTrue(self.is_readable(self.root / relative))
                self.assertNotIn(f"Bash({self.root / relative}:*)", self.denied_calls())

    @unittest.skipUnless(sys.platform == "darwin", "sandbox-exec is a program of macOS")
    def test_the_system_refuses_to_read_or_copy_a_fleet_program(self):
        for path in self.fleet_programs():
            for command in (("/bin/cat", str(path)), ("/bin/cp", str(path), str(self.root / "copy")), ("/bin/ln", str(path), str(self.root / "link"))):
                with self.subTest(command):
                    refused = self.run_contained(*command)
                    self.assertEqual((refused.returncode, refused.stdout), (1, ""))
                    self.assertIn("Operation not permitted", refused.stderr)

    def test_a_call_of_a_host_program_by_its_full_path_is_refused(self):
        denied = self.denied_calls()
        for path in ("/usr/sbin/sendmail", "/usr/bin/mail", "/usr/bin/mailx", "/bin/launchctl", "/usr/bin/at", "/usr/bin/crontab"):
            with self.subTest(path):
                self.assertIn(f"Bash({path}:*)", denied)

    @unittest.skipUnless(sys.platform == "darwin", "sandbox-exec is a program of macOS")
    def test_the_system_enforces_the_read_rules(self):
        profile = self.profile()
        paths = [self.home / relative for relative in (*self.PRIVATE, *self.PROGRAMS)]
        script = 'for path; do cat "$path" >/dev/null 2>&1 && echo "$path"; done; true'
        done = subprocess.run(["/usr/bin/sandbox-exec", "-p", profile, "/bin/sh", "-c", script, "sh", *map(str, paths)], capture_output=True, text=True)
        self.assertEqual(done.stdout.splitlines(), [str(self.home / relative) for relative in self.PROGRAMS])

    def profile(self):
        denied, permitted = (" ".join(f'(subpath "{place}")' for place in places) for places in (self.rules["denyRead"], self.rules["allowRead"]))
        return f"(version 1)(allow default)(deny file-read* {denied})(allow file-read* {permitted})"

    def run_contained(self, *argv):
        return subprocess.run(["/usr/bin/sandbox-exec", "-p", self.profile(), *argv], capture_output=True, text=True, cwd="/")

    @unittest.skipUnless(sys.platform == "darwin", "sandbox-exec is a program of macOS")
    def test_a_file_of_another_session_in_the_shared_temp_folder_is_closed_and_the_own_sandbox_is_open(self):
        self.assertEqual(self.run_contained("/bin/cat", str(self.root / "file.txt")).stdout, "marker\n")
        for path in (self.neighbour / "file.txt", Path("/tmp") / self.neighbour.name / "file.txt"):
            with self.subTest(path):
                refused = self.run_contained("/bin/cat", str(path))
                self.assertEqual((refused.returncode, refused.stdout), (1, ""))
                self.assertIn("Operation not permitted", refused.stderr)


class NetworkTest(TempCase):
    def network(self, *domains):
        return json.loads(containment.settings_text(SimpleNamespace(root=self.tmp, temp=self.tmp, origin=self.tmp, access=sandbox.Access(domains))))["sandbox"]["network"]

    def resolved_to(self, *addresses):
        found = [(None, None, None, "", (address, 443)) for address in addresses]
        change = mock.patch.object(socket, "getaddrinfo", return_value=found)
        change.start()
        self.addCleanup(change.stop)

    def refuse(self, message):
        with self.assertRaisesRegex(ComplyError, message):
            containment.check_domains(("docs.example.com",))

    def test_the_network_and_the_local_ports_are_closed_by_default(self):
        self.assertEqual(self.network(), {"allowedDomains": [], "strictAllowlist": True, "allowLocalBinding": False})

    def test_only_the_domains_of_the_spec_are_open(self):
        self.assertEqual(self.network("docs.example.com")["allowedDomains"], ["docs.example.com"])

    def test_a_domain_with_a_local_or_private_address_is_refused(self):
        for address in ("127.0.0.1", "::1", "0.0.0.0", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "fd00::1", "fe80::1%en0", "::ffff:10.1.2.3", "224.0.0.251"):
            with self.subTest(address):
                self.resolved_to("93.184.216.34", address)
                self.refuse("docs.example.com.* not a public address")

    def test_a_domain_with_a_public_address_of_this_computer_is_refused(self):
        self.resolved_to("93.184.216.34")
        with mock.patch.object(containment, "is_own_address", return_value=True):
            self.refuse("docs.example.com.* this computer")

    def test_an_address_of_this_computer_is_known_and_another_one_is_not(self):
        self.assertEqual([containment.is_own_address(ip_address(text)) for text in ("127.0.0.1", "::1", "192.0.2.1")], [True, True, False])

    def test_a_domain_with_no_address_is_refused(self):
        with mock.patch.object(socket, "getaddrinfo", side_effect=socket.gaierror(8, "not known")):
            self.refuse("docs.example.com.*not known")

    def test_a_public_domain_is_accepted(self):
        self.resolved_to("93.184.216.34", "2606:2800:21f:cb07:6820:80da:af6b:8b2c")
        containment.check_domains(("docs.example.com",))


if __name__ == "__main__":
    unittest.main()
