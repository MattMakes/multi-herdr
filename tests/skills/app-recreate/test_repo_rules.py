from __future__ import annotations

import unittest
from pathlib import Path

from base import APP_SKILL, INTAKE_SCRIPTS, REPO, RecreateTestCase
from intakelib import targets

TESTS = REPO / "tests" / "skills" / "app-recreate"
PACKAGE = INTAKE_SCRIPTS / "intakelib" / "recreate"
KEY_NAME = "ANTHROPIC" + "_API_KEY"


def files_under(*roots: Path) -> list[Path]:
    return [p for root in roots for p in sorted(root.rglob("*")) if p.is_file() and "__pycache__" not in p.parts]


def not_plain_ascii(data: bytes) -> list[int]:
    return [b for b in data if not (0x20 <= b <= 0x7E or b in (0x0A, 0x09))]


class RepoRulesTest(RecreateTestCase):
    def test_no_file_holds_the_full_key_name(self):
        for p in files_under(APP_SKILL, PACKAGE, TESTS):
            self.assertNotIn(KEY_NAME.encode(), p.read_bytes(), str(p))

    def test_scripts_and_tests_are_plain_ascii_text(self):
        for p in files_under(APP_SKILL / "scripts", PACKAGE, TESTS):
            self.assertEqual(not_plain_ascii(p.read_bytes()), [], str(p))

    def test_skill_holds_no_bytecode(self):
        found = [p for root in (APP_SKILL, PACKAGE) for p in root.rglob("*")
                 if p.suffix == ".pyc" or p.name == "__pycache__"]
        self.assertEqual(found, [])

    def test_rules_cover_the_package_of_the_cli(self):
        self.assertIn(PACKAGE / "export.py", files_under(PACKAGE))

    def test_skill_holds_no_licence_or_notice_file(self):
        found = [p for p in files_under(APP_SKILL) if p.name.upper().startswith(targets.LICENCE_PREFIXES)]
        self.assertEqual(found, [])


if __name__ == "__main__":
    unittest.main()
