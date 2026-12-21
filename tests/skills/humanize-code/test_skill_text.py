from pathlib import Path
import re
import shutil
import subprocess
import unittest

from support import REPO

SKILL_FOLDER = REPO / "skills/humanize-code"
SKILL = (SKILL_FOLDER / "SKILL.md").read_text()
LANE_DEPTH = (SKILL_FOLDER / "references/lane-depth.md").read_text()
LANE_SHAPE = (SKILL_FOLDER / "references/lane-shape.md").read_text()


def section(heading):
    start = SKILL.index(heading)
    following = re.search(r"^#{1,3} ", SKILL[start + len(heading):], re.M)
    return SKILL[start: start + len(heading) + following.start()]


class SetupTest(unittest.TestCase):
    def test_the_command_names_work_in_each_shell(self):
        block = re.search(r"```\n(.*?)```", section("## Setup"), re.S).group(1)
        shells = [shell for shell in ("bash", "zsh") if shutil.which(shell)]
        self.assertTrue(shells)
        for shell in shells:
            for name in ("HC", "LA", "LC", "LL"):
                script = f'SK="{SKILL_FOLDER}"\n{block}\n{name} --help'
                done = subprocess.run([shell, "-c", script], capture_output=True, text=True, cwd=Path(REPO))
                self.assertEqual((done.returncode, "usage:" in done.stdout), (0, True), f"{shell} {name}: {done.stderr}")

    def test_the_setup_names_the_checkout_copy_when_horch_has_none(self):
        self.assertIn("<checkout>/skills/humanize-code", section("## Setup"))


class VerifyStepTest(unittest.TestCase):
    def test_a_history_reading_stays_until_a_commit(self):
        self.assertIn("stays until a commit", section("### 5. Verify"))

    def test_candidates_are_matched_without_their_ids(self):
        self.assertIn("not by id", section("### 5. Verify"))


class LaneTextTest(unittest.TestCase):
    def test_lane_a_keeps_an_accessor(self):
        self.assertIn("Keep a forwarder that reads a private field", LANE_DEPTH)

    def test_lane_s_says_that_a_new_whole_test_passes(self):
        self.assertNotIn("A new test inside an existing test module does not pass", LANE_SHAPE)


if __name__ == "__main__":
    unittest.main()
