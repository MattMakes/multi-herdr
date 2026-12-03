"""Tests for pw_bench.py. Run: python3 -m unittest discover -s skills/incremental-game-design/scripts/tests"""

import re
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))

import pw_bench

KNOBS = HERE.parent.parent / "assets" / "godot" / "tuning_bench" / "bench_knobs.gd"


def addon_player_fields():
    line = re.search(r"^const PLAYER_FIELDS: Array\[String\] = \[(.*)\]$", KNOBS.read_text(), re.MULTILINE)
    return tuple(re.findall(r'"([^"]+)"', line.group(1)))


class PlayerFieldsTest(unittest.TestCase):
    def test_script_and_addon_list_the_same_player_fields(self):
        self.assertEqual(sorted(pw_bench.PLAYER_FIELDS), sorted(addon_player_fields()))


if __name__ == "__main__":
    unittest.main()
