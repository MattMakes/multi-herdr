import json
import tempfile
import unittest
from pathlib import Path

from ledger import reports


class ReportTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "account.json"
        self.path.write_text(json.dumps({"account": "A-1", "as_of": "2026-03-31", "entries": []}), encoding="utf-8")

    def test_an_account_with_no_entry_has_no_reminder(self):
        self.assertEqual(reports.reminders(self.path).splitlines()[-1], "Nothing is late")


class ShowTest(unittest.TestCase):
    def test_a_credit_has_a_sign(self):
        self.assertEqual(reports.show(-1250), "-12.50")


if __name__ == "__main__":
    unittest.main()
