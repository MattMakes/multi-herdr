"""Tests that the 2 capture scripts use 1 window lock. Run: python3 -m unittest discover -s scripts/godot/tests"""

import re
import unittest
from pathlib import Path

SKILLS = Path(__file__).resolve().parents[3] / "skills"
SCRIPTS = (
    SKILLS / "game-highlight-reel" / "scripts" / "capture.sh",
    SKILLS / "godot-visual-verification" / "scripts" / "capture.sh",
)


def lock_assignment(script):
    found = re.search(r"^LOCK=(\S+)", script.read_text(), re.M)
    return found.group(1) if found else None


class CaptureLockTest(unittest.TestCase):
    def test_both_scripts_lock_the_same_fixed_path(self):
        locks = {lock_assignment(script) for script in SCRIPTS}
        self.assertEqual(locks, {"/tmp/game-reel-window.lock"})

    def test_both_scripts_record_the_owner_in_the_pid_file(self):
        for script in SCRIPTS:
            with self.subTest(script=script):
                self.assertIn('> "$LOCK/pid"', script.read_text())
                self.assertNotIn("$LOCK/owner", script.read_text())


if __name__ == "__main__":
    unittest.main()
