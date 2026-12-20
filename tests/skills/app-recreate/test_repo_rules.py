from __future__ import annotations

import unittest
from pathlib import Path

from base import APP_SKILL, INTAKE_SCRIPTS, REPO, RecreateTestCase
from intakelib import targets

TESTS = REPO / "tests" / "skills" / "app-recreate"
PACKAGE = INTAKE_SCRIPTS / "intakelib" / "recreate"
KEY_NAME = "ANTHROPIC" + "_API_KEY"
KEY_ROOTS = (APP_SKILL, PACKAGE, TESTS)
ASCII_ROOTS = (APP_SKILL / "scripts", PACKAGE, TESTS)
BYTECODE_ROOTS = (APP_SKILL, PACKAGE)


def files_under(*roots: Path) -> list[Path]:
    return [p for root in roots for p in sorted(root.rglob("*")) if p.is_file() and "__pycache__" not in p.parts]


def not_plain_ascii(data: bytes) -> list[int]:
    return [b for b in data if not (0x20 <= b <= 0x7E or b in (0x0A, 0x09))]


def holds_key(p: Path) -> bool:
    return KEY_NAME.encode() in p.read_bytes()


def holds_non_ascii(p: Path) -> bool:
    return bool(not_plain_ascii(p.read_bytes()))


def is_bytecode(p: Path) -> bool:
    return p.suffix == ".pyc" or p.name == "__pycache__"


def every_path(*roots: Path) -> list[Path]:
    return [p for root in roots for p in root.rglob("*")]


RULES = {"key": (KEY_ROOTS, files_under, holds_key), "ascii": (ASCII_ROOTS, files_under, holds_non_ascii),
         "bytecode": (BYTECODE_ROOTS, every_path, is_bytecode)}


def violations(rule: str) -> list[str]:
    roots, walk, bad = RULES[rule]
    return [str(p) for p in walk(*roots) if bad(p)]


class RepoRulesTest(RecreateTestCase):
    def test_no_file_holds_the_full_key_name(self):
        self.assertEqual(violations("key"), [])

    def test_scripts_and_tests_are_plain_ascii_text(self):
        self.assertEqual(violations("ascii"), [])

    def test_skill_holds_no_bytecode(self):
        self.assertEqual(violations("bytecode"), [])

    def test_each_rule_covers_the_package_of_the_cli(self):
        for roots, walk, _ in RULES.values():
            self.assertIn(PACKAGE, roots)
            self.assertIn(PACKAGE / "export.py", walk(*roots))

    def test_skill_holds_no_licence_or_notice_file(self):
        found = [p for p in files_under(APP_SKILL) if p.name.upper().startswith(targets.LICENCE_PREFIXES)]
        self.assertEqual(found, [])


if __name__ == "__main__":
    unittest.main()
