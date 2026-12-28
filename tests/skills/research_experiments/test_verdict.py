import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from script_page import unpack_script

SCRIPT = unpack_script("experiment-reproduction", "verdict")


def check(name="top1", expected=81.0, tolerance=0.5, mode="within"):
    return {"id": name, "expected": expected, "tolerance": tolerance, "mode": mode}


class VerdictTest(unittest.TestCase):
    def run_script(self, checks, results=None):
        criteria = {"claims": [{"id": "c1", "claim": "x", "checks": checks}]}
        with tempfile.TemporaryDirectory() as folder:
            paths = [Path(folder, "criteria.json")]
            paths[0].write_text(json.dumps(criteria))
            if results is not None:
                paths.append(Path(folder, "results.json"))
                paths[1].write_text(json.dumps(results))
            return subprocess.run(
                [sys.executable, str(SCRIPT), *map(str, paths)],
                capture_output=True,
                text=True,
            )

    def verdict(self, checks, results=None):
        done = self.run_script(checks, results)
        self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.splitlines()[2].split(" | ")[-1].removesuffix(" |")

    def test_value_outside_tolerance_is_not_reproduced(self):
        done = self.run_script([check()], {"top1": {"measured": 78.2}})
        row = "| c1 | top1 | within | 81.0 | 0.5 | 78.2 | not reproduced |"
        self.assertIn(row, done.stdout)

    def test_limits_are_inclusive_without_rounding_error(self):
        near = [check(expected=0.3, tolerance=0.1)]
        self.assertEqual(self.verdict(near, {"top1": {"measured": 0.4}}), "reproduced")
        self.assertEqual(self.verdict(near, {"top1": {"measured": 0.2}}), "reproduced")
        self.assertEqual(
            self.verdict(near, {"top1": {"measured": 0.4001}}), "not reproduced"
        )

    def test_one_sided_modes(self):
        high = {"top1": {"measured": 90}}
        low = {"top1": {"measured": 70}}
        self.assertEqual(self.verdict([check(mode="at_least")], high), "reproduced")
        self.assertEqual(self.verdict([check(mode="at_least")], low), "not reproduced")
        self.assertEqual(self.verdict([check(mode="at_most")], low), "reproduced")
        self.assertEqual(self.verdict([check(mode="at_most")], high), "not reproduced")

    def test_skipped_check_blocks_reproduced(self):
        checks = [check(), check("top5")]
        self.assertEqual(
            self.verdict(checks, {"top1": {"measured": 81}}), "inconclusive"
        )

    def test_failed_check_outranks_skipped_check(self):
        checks = [check(), check("top5")]
        self.assertEqual(
            self.verdict(checks, {"top1": {"measured": 10}}), "not reproduced"
        )

    def test_run_without_value_is_inconclusive(self):
        self.assertEqual(
            self.verdict([check()], {"top1": {"measured": None}}), "inconclusive"
        )

    def test_no_run_is_not_tested(self):
        self.assertEqual(self.verdict([check()]), "not tested")

    def test_fingerprint_changes_with_the_tolerance(self):
        first = self.run_script([check()]).stdout.splitlines()[-1]
        again = self.run_script([check()]).stdout.splitlines()[-1]
        wider = self.run_script([check(tolerance=3)]).stdout.splitlines()[-1]
        self.assertEqual(first, again)
        self.assertNotEqual(first, wider)

    def test_bad_input_exits_2(self):
        incomplete = check()
        del incomplete["tolerance"]
        cases = [
            ([], None),
            ([incomplete], None),
            ([check(tolerance=-1)], None),
            ([check(mode="close")], None),
            ([check(), check()], None),
            ([check()], {"other": {"measured": 1}}),
            ([check()], {"top1": {"measured": float("nan")}}),
            ([check()], {"top1": {"measured": "81"}}),
            ([check()], {"top1": 78.2}),
            ([check()], [78.2]),
        ]
        for checks, results in cases:
            with self.subTest(checks=checks, results=results):
                done = self.run_script(checks, results)
                self.assertEqual(done.returncode, 2)
                self.assertTrue(done.stderr.startswith("error: "))


if __name__ == "__main__":
    unittest.main()
