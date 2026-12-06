import json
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


SAMPLE_BENCH = HERE.parent.parent / "assets" / "godot" / "sample_game" / "bench"


BARE_BEFORE_MARKS = (
    "all_cost", "all_cost_growth", "all_effect", "all_effect_growth", "all_base_income", "all_active_power",
    "all_wall", "all_unlock", "all_reset_need", "all_reset_gain", "all_reset_bonus", "all_auto", "all_offline",
    "all_reward", "p1_cost", "p2_cost", "p3_cost", "player_decision", "player_active_share", "player_reset_gain",
)


class RefreshControlsTest(unittest.TestCase):
    def test_unmarked_control_stays_as_a_person_left_it(self):
        old = [dict(id="all_cost", group="Whole game", name="All prices", op="mul", min=0.25, max=4.0,
                    select={"role": ["cost_base"]})]
        fresh = [pw_bench.marked(dict(old[0], max=5.0))]
        written, _ = pw_bench.refresh_controls(old, fresh)
        self.assertEqual(written, old)

    def test_marked_unedited_control_is_written_again(self):
        old = [pw_bench.marked(dict(id="all_cost", group="Whole game", name="All prices", op="mul", min=0.25,
                                    max=4.0, select={"role": ["cost_base"]}))]
        fresh = [pw_bench.marked(dict(old[0], max=5.0))]
        written, _ = pw_bench.refresh_controls(old, fresh)
        self.assertEqual(written, fresh)

    def test_sample_bench_files_mark_the_controls_that_init_once_wrote_bare(self):
        for path in sorted(SAMPLE_BENCH.glob("*.json")):
            controls = {c["id"]: c for c in json.loads(path.read_text())["controls"]}
            for cid in BARE_BEFORE_MARKS:
                self.assertEqual(controls[cid].get("by"), pw_bench.stamp(controls[cid]), "%s: %s" % (path.name, cid))


if __name__ == "__main__":
    unittest.main()
