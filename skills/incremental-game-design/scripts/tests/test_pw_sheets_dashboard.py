import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import pw_sheets


def bk():
    return SimpleNamespace(
        A=dict(last_beat_minutes=1.0, tail_gap_minutes=2.0, lulls=[], longest_gap_minutes=3.0,
                 median_gap_ratio=0.1, dry_session_share=0.0),
        P=dict(max_gap_sessions=2, session_minutes=10, late_ratio=0.5),
        m={}, nT=9, nS=4, tC="tC", tN="tN", tF="tF")


def row(name):
    return (name, 0, None, None, None, "0", "")


class DashboardRefsTest(unittest.TestCase):
    def test_gap_rows_use_the_given_cells(self):
        rows = pw_sheets.dash_gaps(bk(), "C20", "C21")
        tail = next(r for r in rows if r[0].startswith("Tail gap"))
        lulls = next(r for r in rows if r[0] == "Lulls")
        self.assertTrue(tail[2].endswith("-C20"))
        self.assertIn("C21", lulls[2])
        self.assertIn("C20", lulls[2])
        spread = pw_sheets.dash_spread(bk(), "C21")
        self.assertIn(",C21)", spread[0][2])

    def run_indicators(self, head_names):
        with mock.patch.multiple(
                pw_sheets, dash_starts=lambda b: [row(n) for n in head_names[:1]],
                dash_beats=lambda b: [row(n) for n in head_names[1:]],
                dash_gaps=mock.DEFAULT, dash_spread=mock.DEFAULT, dash_robust=lambda b: [],
                dash_options=lambda b: [], dash_links=lambda b: [], dash_misses=lambda b: [],
                dash_runs=lambda b: [], TARGET_HOURS=()) as m:
            m["dash_gaps"].return_value = []
            m["dash_spread"].return_value = []
            pw_sheets.dash_indicators(bk())
            return m["dash_gaps"].call_args.args[1:], m["dash_spread"].call_args.args[1:]

    def test_refs_follow_the_default_order(self):
        gaps, spread = self.run_indicators(["a", "b", "c"])
        self.assertEqual(gaps, ("C8", "C9"))
        self.assertEqual(spread, ("C9",))

    def test_refs_follow_an_added_indicator(self):
        gaps, spread = self.run_indicators(["a", "b", "c", "d"])
        self.assertEqual(gaps, ("C9", "C10"))
        self.assertEqual(spread, ("C10",))


if __name__ == "__main__":
    unittest.main()
