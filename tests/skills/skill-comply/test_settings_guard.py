import json
import os
import unittest
from unittest import mock

from support import TempCase
from comply_lib import settings_guard
from comply_lib.settings_guard import SettingsGuard
from comply_lib.text import ComplyError

WHOLE = {"oauthAccount": {"id": "SECRET-ID"}, "projects": {"/p": {}}, "numStartups": 4}


class GuardCase(TempCase):
    def setUp(self):
        super().setUp()
        self.home, self.folder = self.tmp / "home", self.tmp / "run"
        self.home.mkdir()
        self.folder.mkdir()
        self.settings = self.home / ".claude.json"
        self.copy = self.folder / "claude-settings.copy.json"
        change = mock.patch.dict(os.environ, {"HOME": str(self.home)})
        change.start()
        self.addCleanup(change.stop)
        os.environ.pop("CLAUDE_CONFIG_DIR", None)
        pause = mock.patch.object(settings_guard, "PAUSES", (0, 0.001))
        pause.start()
        self.addCleanup(pause.stop)

    def guard(self):
        self.stopped = mock.Mock()
        return SettingsGuard(self.folder, self.stopped)

    def save(self, data):
        self.settings.write_text(data if isinstance(data, str) else json.dumps(data), encoding="utf-8")

    def started(self, data=WHOLE):
        self.save(data)
        return self.guard().__enter__()

    def lost(self, guard, change):
        change()
        with self.assertRaises(ComplyError) as caught:
            guard.check()
        self.stopped.assert_called_with()
        return str(caught.exception)


class SettingsGuardTest(GuardCase):
    def test_the_copy_is_private_and_a_good_end_removes_it(self):
        guard = self.started()
        self.assertEqual(self.copy.read_bytes(), self.settings.read_bytes())
        self.assertEqual(self.copy.stat().st_mode & 0o777, 0o600)
        guard.check()
        self.stopped.assert_not_called()
        guard.__exit__(None, None, None)
        self.stopped.assert_called_once_with()
        self.assertFalse(self.copy.exists())

    def test_lost_keys_name_the_copy_and_change_neither_file(self):
        guard = self.started()
        before = self.copy.read_bytes()
        said = self.lost(guard, lambda: self.save({"numStartups": 1}))
        for part in ("oauthAccount", "projects", str(self.copy), str(self.settings), "All runs stop"):
            self.assertIn(part, said)
        self.assertNotIn("SECRET-ID", said)
        with self.assertRaises(ComplyError):
            guard.finish()
        self.assertEqual((self.copy.read_bytes(), self.settings.read_text()), (before, '{"numStartups": 1}'))

    def test_an_empty_an_absent_a_cut_and_a_much_smaller_file_are_a_loss(self):
        large = {**WHOLE, "projects": {f"/p/{number}": {"x": 1} for number in range(100)}}
        for name, change in (("empty", lambda: self.save("")), ("absent", self.settings.unlink), ("cut", lambda: self.save('{"oauthAccount": ')), ("list", lambda: self.save("[]")),
                             ("smaller", lambda: self.save(WHOLE))):
            with self.subTest(name):
                guard = self.started(large)
                self.assertIn(str(self.copy), self.lost(guard, change))
                self.copy.unlink()

    def test_a_file_that_grew_or_changed_a_value_is_no_loss(self):
        guard = self.started()
        self.save({**WHOLE, "numStartups": 5, "newKey": True})
        guard.finish()

    def test_the_start_marker_that_goes_is_no_loss(self):
        guard = self.started({**WHOLE, "fullscreenBootPending": True})
        self.save(WHOLE)
        guard.finish()
        self.stopped.assert_not_called()

    def test_any_other_loss_beside_the_start_marker_stops_the_runs(self):
        large = {**WHOLE, "fullscreenBootPending": True, "fullscreenBoot": 1, "projects": {"/p": {}, "/SECRET-PROJECT": {}}}
        rest = {key: value for key, value in large.items() if key != "fullscreenBootPending"}
        cases = {
            "fullscreenBoot": {key: value for key, value in rest.items() if key != "fullscreenBoot"}, "projects": {key: value for key, value in rest.items() if key != "projects"},
            "1 project entry": {**rest, "projects": {"/p": {}}}, "2 project entries": {**rest, "projects": []}, "oauthAccount": json.dumps(rest)[:-1],
        }
        for name, now in cases.items():
            with self.subTest(name):
                guard = self.started(large)
                said = self.lost(guard, lambda: self.save(now))
                self.assertIn(name, said.split("Lost: ")[1].split(". Size")[0])
                self.assertNotIn("fullscreenBootPending", said)
                self.assertNotIn("SECRET-PROJECT", said)
                self.copy.unlink()

    def test_a_file_that_is_whole_again_a_moment_later_is_no_loss(self):
        guard = self.started()
        self.save("")
        with mock.patch("comply_lib.settings_guard.time.sleep", lambda seconds: self.save(WHOLE if seconds else "")):
            guard.check()

    def test_the_copy_of_a_run_that_lost_keys_is_not_replaced(self):
        guard = self.started()
        self.lost(guard, lambda: self.save("{}"))
        before = self.copy.read_bytes()
        with self.assertRaisesRegex(ComplyError, "claude-settings.copy.json"):
            self.guard().__enter__()
        self.assertEqual(self.copy.read_bytes(), before)

    def test_the_copy_of_a_stopped_run_that_lost_nothing_is_made_again(self):
        self.started()
        self.save({**WHOLE, "newKey": 1})
        self.guard().__enter__()
        self.assertIn("newKey", self.copy.read_text())

    def test_settings_that_do_not_exist_or_are_damaged_before_the_run_stop_it(self):
        with self.assertRaisesRegex(ComplyError, r"\.claude\.json.*No subject started"):
            self.guard().__enter__()
        self.save("")
        with self.assertRaisesRegex(ComplyError, r"\.claude\.json.*No subject started"):
            self.guard().__enter__()
        self.assertFalse(self.copy.exists())

    def test_another_settings_folder_is_guarded_in_its_place(self):
        self.save(WHOLE)
        other = self.write("other/.claude.json", '{"a": 1}')
        with mock.patch.dict(os.environ, {"CLAUDE_CONFIG_DIR": str(other.parent)}):
            self.guard().__enter__()
        self.assertEqual(self.copy.read_text(), '{"a": 1}')


if __name__ == "__main__":
    unittest.main()
