"""`intake cr scan --locate`: the leaks file of each draft, and the analyst retry brief that names it."""

from __future__ import annotations

import copy
import json
from pathlib import Path

from test_cr import GOOD_SPEC, Base
from test_roles import RolesCase

from intakelib.task import write_json

PLANTED = 'raise ValueError("duplicate key on line %d" % line_number)'
PLANTED_LINE = ('behaviors[1].then: run of 14 tokens: '
                'raise ValueError ( " duplicate key on line % d " % line_number )')
SOURCE_TEXT = ("duplicate key on line", "ValueError", "line_number", "ZephyrCacheStore", "partition")


class LocateTests(Base):
    def locate(self, spec, *extra: str):
        path = self.draft(spec)
        r = self.run_intake("cr", "scan", "--task", str(self.task.c), "--locate", *extra, str(path))
        return r, self.task.c / "leaks" / f"{path.stem}.txt"

    def lines(self, spec) -> list[str]:
        r, leaks = self.locate(spec)
        self.assertTrue(leaks.is_file(), r.stdout + r.stderr)
        return leaks.read_text().splitlines()

    def test_a_planted_run_is_written_with_its_field_and_full_length(self):
        spec = copy.deepcopy(GOOD_SPEC)
        spec["behaviors"][1]["then"] = f"the parser stops, as in {PLANTED} for the bad line"
        self.assertIn(PLANTED_LINE, self.lines(spec))

    def test_a_run_across_2_list_entries_is_found(self):
        spec = copy.deepcopy(GOOD_SPEC)
        spec["errors"] = ["the split is key, _, value = line", '.partition("=") on each line']
        self.assertIn('errors[0] to errors[1]: run of 14 tokens: key , _ , value = line . partition ( " = " )',
                      self.lines(spec))

    def test_a_declared_public_name_is_not_listed(self):
        spec = copy.deepcopy(GOOD_SPEC)
        spec["summary"] += " It calls parse_zephyr_manifest and keeps a ZephyrCacheStore."
        lines = self.lines(spec)
        self.assertIn("summary: identifier: ZephyrCacheStore", lines)
        self.assertFalse([ln for ln in lines if "parse_zephyr_manifest" in ln], lines)

    def test_a_clean_draft_gives_an_empty_file(self):
        r, leaks = self.locate(GOOD_SPEC)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertEqual(leaks.read_text(), "")

    def test_a_schema_fault_is_in_the_file_that_the_retry_analyst_reads(self):
        spec = copy.deepcopy(GOOD_SPEC)
        spec["replace_or_remove"][0]["finding"] = "AUD-01#1"
        lines = self.lines(spec)
        self.assertEqual(len(lines), 1, lines)
        self.assertTrue(lines[0].startswith("schema: $.replace_or_remove[0].finding: "), lines)

    def test_stdout_and_stderr_show_only_the_count(self):
        spec = copy.deepcopy(GOOD_SPEC)
        spec["behaviors"][1]["then"] = f"{PLANTED}; it keeps a ZephyrCacheStore"
        r, leaks = self.locate(spec)
        self.assertEqual(r.returncode, 1)
        count = len(leaks.read_text().splitlines())
        self.assertGreaterEqual(count, 3)
        self.assertEqual(json.loads(r.stdout)["results"][0]["located"], count)
        self.assertIn(f"{count} located", r.stderr)
        for text in SOURCE_TEXT:
            self.assertNotIn(text, r.stdout + r.stderr)

    def test_without_locate_no_leaks_file_is_written(self):
        spec = copy.deepcopy(GOOD_SPEC)
        spec["behaviors"][1]["then"] = PLANTED
        r = self.run_intake("cr", "scan", "--task", str(self.task.c), str(self.draft(spec)))
        self.assertEqual(r.returncode, 1)
        self.assertFalse((self.task.c / "leaks").exists())


class RetryBriefTest(RolesCase):
    def rejected_draft(self, t) -> tuple[Path, Path]:
        draft = t.d / "drafts" / "spec-word-count.json"
        write_json(draft, GOOD_SPEC)
        r = self.run_intake("cr", "scan", "--task", str(t.c), "--locate", str(draft))
        self.assertIn(r.returncode, (0, 1), r.stdout + r.stderr)
        return draft, t.c / "leaks" / "spec-word-count.txt"

    def brief(self, t, role: str, *extra: str, expect: int = 0) -> str | None:
        r = self.fleet("brief", role, "--task", str(t.c), *extra)
        self.assertEqual(r.returncode, expect, r.stdout + r.stderr)
        return Path(json.loads(r.stdout)["brief"]).read_text() if expect == 0 else None

    def assert_no_leaks_file(self, t, text: str) -> None:
        self.assertNotIn(str(t.c / "leaks"), text)
        self.assertNotIn("leaks file", text.lower())

    def test_only_the_analyst_retry_brief_names_the_leaks_file(self):
        t = self.task()
        draft, leaks = self.rejected_draft(t)
        text = self.brief(t, "analyst", "--unit", "u1", "--retry", str(draft))
        self.assertIn(str(leaks), text)
        self.assertIn(str(draft), text)
        self.assert_no_leaks_file(t, self.brief(t, "analyst", "--unit", "u1"))
        for role in ("auditor", "sanitizer", "writer", "reviewer"):
            self.assert_no_leaks_file(t, self.brief(t, role))
            self.brief(t, role, "--retry", str(draft), expect=2)

    def test_a_retry_needs_the_leaks_file_of_a_draft(self):
        t = self.task()
        draft, leaks = self.rejected_draft(t)
        leaks.unlink()
        self.brief(t, "analyst", "--unit", "u1", "--retry", str(draft), expect=2)
        outside = t.c / "spec-word-count.json"
        write_json(outside, GOOD_SPEC)
        self.brief(t, "analyst", "--unit", "u1", "--retry", str(outside), expect=2)

    def test_spawn_with_retry_starts_the_analyst_on_the_retry_brief(self):
        t = self.task()
        draft, leaks = self.rejected_draft(t)
        self.spawn(t, "analyst", "--unit", "u1", "--retry", str(draft))
        self.assertIn(str(leaks), (t.c / "briefs" / "analyst-1.md").read_text())
