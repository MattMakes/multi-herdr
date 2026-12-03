import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "skills" / "incremental-game-design" / "scripts"))

import pw_sheets  # noqa: E402


def book():
    A = dict(last_beat_minutes=50.0, tail_gap_minutes=10.0, lulls=[], longest_gap_minutes=12.0,
             median_gap_ratio=0.2, dry_session_share=0.0)
    return SimpleNamespace(A=A, P=dict(max_gap_sessions=2, session_minutes=10, late_ratio=0.5), m={}, nS=4, nT=9,
                           tC="Timeline!$C$2:$C$9", tN="Timeline!$N$2:$N$9")


def row(name):
    return (name, 0, None, None, None, "0", "")


def stub(n):
    return mock.Mock(return_value=[row(f"x{i}") for i in range(n)])


class DashboardRowsTest(unittest.TestCase):
    def rows(self, n_starts):
        empty = mock.Mock(return_value=[])
        with mock.patch.multiple(pw_sheets, dash_starts=stub(n_starts), dash_beats=stub(4), dash_robust=empty,
                                 dash_options=empty, dash_links=empty, dash_misses=empty, dash_runs=empty,
                                 dash_target=mock.Mock(return_value=row("target"))):
            ind = pw_sheets.dash_indicators(book())
        return {r[0].split(" (")[0]: (i + pw_sheets.DASH_FIRST_ROW, r[2]) for i, r in enumerate(ind)}

    def check_refs(self, n_starts):
        rows = self.rows(n_starts)
        last, tail = f"C{rows['Last beat at'][0]}", f"C{rows['Tail gap'][0]}"
        self.assertTrue(rows["Tail gap"][1].endswith("-" + last))
        self.assertIn(f"IF(AND({tail}>=", rows["Lulls"][1])
        self.assertIn(f"MAX({last},", rows["Lulls"][1])
        self.assertTrue(rows["Longest gap between beats"][1].endswith(f",{tail})"))

    def test_refs_follow_the_default_order(self):
        self.check_refs(4)

    def test_refs_follow_an_added_indicator(self):
        self.check_refs(5)


if __name__ == "__main__":
    unittest.main()
