import json
import os
import unittest
from pathlib import Path
from unittest import mock

from support import TempCase
from comply_lib.session_file import closed_to_the_subject, take_loaded_files


class SessionFileTest(TempCase):
    def setUp(self):
        super().setUp()
        change = mock.patch.dict(os.environ, {"CLAUDE_CONFIG_DIR": str(self.tmp / "claude")})
        change.start()
        self.addCleanup(change.stop)
        self.work = self.tmp / "a_b.c/work"
        self.work.mkdir(parents=True)
        self.folder = self.tmp / "claude/projects" / f"{self.tmp}/a_b.c/work".translate(str.maketrans("/_.", "---"))

    def save(self, *lines, folder=None):
        folder = folder or self.folder
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "s.jsonl").write_bytes(b"\n".join(lines) + b"\n")

    def row(self, kind, path):
        return json.dumps({"type": "attachment", "attachment": {"type": kind, "path": path}}).encode()

    def test_gives_the_files_that_the_harness_loaded_and_removes_the_folder(self):
        self.save(b'{"type": "user"}', self.row("nested_memory", "/w/.claude/rules/one.md"), self.row("date", "/w/x.md"))
        self.assertEqual(take_loaded_files(self.work), ("/w/.claude/rules/one.md",))
        self.assertFalse(self.folder.exists())

    def test_removes_no_other_session(self):
        other = self.folder.with_name(f"{self.folder.name}-2")
        self.save(b"{}", folder=other)
        self.save(b"{}")
        take_loaded_files(self.work)
        self.assertTrue((other / "s.jsonl").exists())

    def test_no_file_and_a_file_with_no_readable_line_give_no_answer(self):
        self.assertIsNone(take_loaded_files(self.work))
        self.save(b"\xff\xfe not json", b"[1]")
        self.assertIsNone(take_loaded_files(self.work))

    def test_a_damaged_line_or_attachment_does_not_hide_the_others(self):
        self.save(b"\xff", b'{"attachment": "text"}', b'{"attachment": {"type": "nested_memory"}}', self.row("nested_memory", "/w/a.md"))
        self.assertEqual(take_loaded_files(self.work), ("/w/a.md",))

    def test_a_linked_settings_folder_is_closed_at_both_places(self):
        real = self.tmp / "real"
        real.mkdir()
        (self.tmp / "claude").symlink_to(real)
        self.assertEqual(closed_to_the_subject(), [f"Read(/{self.tmp}/claude/projects/**/*.jsonl)", f"Read(/{real}/projects/**/*.jsonl)"])

    def test_the_home_folder_holds_the_sessions_by_default(self):
        with mock.patch.dict(os.environ, {"HOME": str(self.tmp)}):
            del os.environ["CLAUDE_CONFIG_DIR"]
            self.assertEqual(closed_to_the_subject(), [f"Read(/{Path.home()}/.claude/projects/**/*.jsonl)"])


if __name__ == "__main__":
    unittest.main()
