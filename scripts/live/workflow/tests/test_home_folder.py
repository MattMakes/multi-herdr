import json
import os
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import evidence
import fire

FIRE = {"outcome": "settled"}


class HomeFolderTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.home = Path(folder.name).resolve() / "ann"
        self.base = self.home / "runs/first"
        self.base.mkdir(parents=True)
        (self.base / "fire.json").write_text(json.dumps(FIRE))
        self.record = Path(folder.name) / "wf-made.md"
        env = mock.patch.dict(os.environ, {"HOME": str(self.home)})
        env.start()
        self.addCleanup(env.stop)

    def section_of(self, base) -> str:
        run = evidence.table("Run", [("folder of the raw logs", base)])
        return f"## 2026-12-30T00:00:00Z\n\n### 1. Run\n\n{run}\n\nVerdict: pass\n"

    def appended(self, text: str) -> str:
        evidence.append(self.record, "wf-made", text)
        return self.record.read_text()

    def faults_of(self, hook_written: str, hook_read: str) -> list:
        rows = {name: lambda facts: [] for name in evidence.REREAD}
        rows["Hooks"] = lambda facts: [("pre_finish", hook_read, "project", "T-1", "pass")]
        written = {name: evidence.table(name, []) for name in evidence.REREAD}
        written["Hooks"] = evidence.table("Hooks", [("pre_finish", hook_written, "project", "T-1", "pass")])
        with mock.patch.dict(evidence.BUILDERS, rows):
            return evidence.changed_tables(None, written)

    def test_the_record_holds_the_home_folder_as_a_tilde(self):
        text = self.appended(self.section_of(self.base))
        self.assertIn("| folder of the raw logs | ~/runs/first |", text)
        self.assertNotIn(str(self.home), text)

    def test_the_record_holds_the_dashed_name_of_the_home_folder_as_a_tilde(self):
        dashed = re.sub(r"[^A-Za-z0-9]", "-", str(self.home))
        text = self.appended(self.section_of(f"/tmp/claude-1/{dashed}-repo/a.log"))
        self.assertIn("| /tmp/claude-1/~-repo/a.log |", text)

    def test_the_record_keeps_a_folder_whose_name_only_starts_like_the_home_folder(self):
        text = self.appended(self.section_of(f"{self.home}-other/runs"))
        self.assertIn(f"| {self.home}-other/runs |", text)

    def test_the_fire_is_found_from_an_old_and_from_a_new_record(self):
        for base in (self.base, "~/runs/first"):
            with self.subTest(base=base):
                self.assertEqual(evidence.fire_of(evidence.tables_of(self.section_of(base))), FIRE)

    def test_a_new_read_equals_an_old_and_a_new_table(self):
        read = f"{self.home}/hooks/a.sh"
        for written in (read, "~/hooks/a.sh"):
            with self.subTest(written=written):
                self.assertEqual(self.faults_of(written, read), [])

    def test_a_new_read_of_another_file_is_a_fault(self):
        found = self.faults_of("~/hooks/a.sh", f"{self.home}/hooks/b.sh")
        self.assertEqual(found, ["the table Hooks is not equal to a new read"])

    def test_the_earlier_section_is_found_in_an_old_and_in_a_new_record(self):
        for base in (self.base, "~/runs/first"):
            with self.subTest(base=base):
                self.record.write_text(f"# Fires\n\n{self.section_of(base)}")
                self.assertIn("### 1. Run", fire.earlier_section(self.record, str(self.base)))


if __name__ == "__main__":
    unittest.main()
