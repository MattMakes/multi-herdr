from __future__ import annotations

import contextlib
import importlib.util
import io
import sys
import unittest
from unittest import mock

from base import RECREATE


def load_launcher():
    spec = importlib.util.spec_from_file_location("recreate_launcher", RECREATE)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


LAUNCHER = load_launcher()
BROKEN = "intakelib.recreate.cmd_broken"


def every_command(argv: list[str]) -> int:
    return LAUNCHER.run(LAUNCHER.parser(LAUNCHER.commands()), argv)


def outcome(call, argv: list[str]) -> tuple:
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            code = call(argv)
        except SystemExit as stop:
            code = stop.code
    return code, out.getvalue(), err.getvalue()


def import_error(call, argv: list[str]) -> str:
    try:
        call(argv)
    except ImportError as e:
        return str(e)
    return "no import error"


class LazyImportTest(unittest.TestCase):
    def assert_same(self, *argv: str) -> None:
        self.assertEqual(outcome(LAUNCHER.main, list(argv)), outcome(every_command, list(argv)))

    def test_a_known_command_imports_only_its_module(self) -> None:
        self.assertEqual(LAUNCHER.chosen(["role-result", "x"]), ["cmd_role_result"])

    def test_a_known_command_prints_the_same_help(self) -> None:
        self.assert_same("role-result", "--help")

    def test_a_known_command_gives_the_same_refusal(self) -> None:
        self.assert_same("status", "--task", "/nonexistent/app-recreate/contaminated/t")

    def test_help_lists_every_command(self) -> None:
        self.assert_same("--help")

    def test_no_command_prints_the_same_usage(self) -> None:
        self.assert_same()

    def test_an_unknown_command_gives_the_same_error(self) -> None:
        self.assert_same("no-such-command")

    def test_a_module_name_is_not_a_command(self) -> None:
        self.assert_same("role_result", "x")

    def test_a_command_whose_module_fails_to_import_fails_the_same_way(self) -> None:
        names = sorted([*LAUNCHER.commands(), "cmd_broken"])
        with mock.patch.object(LAUNCHER, "commands", return_value=names), mock.patch.dict(sys.modules, {BROKEN: None}):
            lazy, full = import_error(LAUNCHER.main, ["broken"]), import_error(every_command, ["broken"])
        self.assertIn(BROKEN, lazy)
        self.assertEqual(lazy, full)


if __name__ == "__main__":
    unittest.main()
