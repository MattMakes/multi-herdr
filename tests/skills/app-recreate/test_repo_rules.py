from __future__ import annotations

import unittest
from pathlib import Path

from base import APP_SKILL, REPO, RecreateTestCase
from intakelib import targets

TESTS = REPO / "tests" / "skills" / "app-recreate"
KEY_NAME = "ANTHROPIC" + "_API_KEY"


def files_under(*roots: Path) -> list[Path]:
    return [p for root in roots for p in sorted(root.rglob("*")) if p.is_file() and "__pycache__" not in p.parts]


def not_plain_ascii(data: bytes) -> list[int]:
    return [b for b in data if not (0x20 <= b <= 0x7E or b in (0x0A, 0x09))]


class RepoRulesTest(RecreateTestCase):
    def test_no_file_holds_the_full_key_name(self):
        for p in files_under(APP_SKILL, TESTS):
            self.assertNotIn(KEY_NAME.encode(), p.read_bytes(), str(p))

    def test_scripts_and_tests_are_plain_ascii_text(self):
        for p in files_under(APP_SKILL / "scripts", TESTS):
            self.assertEqual(not_plain_ascii(p.read_bytes()), [], str(p))

    def test_skill_holds_no_bytecode(self):
        self.assertEqual([p for p in APP_SKILL.rglob("*") if p.suffix == ".pyc" or p.name == "__pycache__"], [])

    def test_skill_holds_no_licence_or_notice_file(self):
        found = [p for p in files_under(APP_SKILL) if p.name.upper().startswith(targets.LICENCE_PREFIXES)]
        self.assertEqual(found, [])


if __name__ == "__main__":
    unittest.main()
