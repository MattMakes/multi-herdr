import sys
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "skills" / "incremental-game-design" / "scripts"))

import pw_rebalance  # noqa: E402
import pw_timing  # noqa: E402


class ContentRepairRemovedTest(unittest.TestCase):
    def test_fit_has_no_disabled_repair(self):
        for name in ("REPAIR_ROUNDS", "repair_round"):
            self.assertFalse(hasattr(pw_timing, name), name)

    def test_repair_helpers_are_gone(self):
        for name in ("content_slots", "freeze_some", "REPAIR_STEPS", "repair_moves", "try_move"):
            self.assertFalse(hasattr(pw_rebalance, name), name)


if __name__ == "__main__":
    unittest.main()
