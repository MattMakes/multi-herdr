from pathlib import Path
import re
import unittest

SKILL = Path(__file__).resolve().parents[4] / "skills/humanize-code"
LANE_TEXT = (SKILL / "references/lane-complexity.md").read_text()
SKILL_TEXT = (SKILL / "SKILL.md").read_text()


def section(text, heading):
    start = text.index(heading)
    following = re.search(r"^#{1,4} ", text[start + len(heading):], re.M)
    return text[start: start + len(heading) + following.start()] if following else text[start:]


class LaneCRulesTest(unittest.TestCase):
    def setUp(self):
        self.rules = section(LANE_TEXT, "## Lane rules")

    def test_an_error_opens_a_cycle_and_does_not_block(self):
        self.assertNotRegex(self.rules, r"error`? blocks")
        self.assertIn("An `error` finding opens a cycle.", self.rules)

    def test_a_cycle_ends_with_a_fix_or_a_leave_row_that_states_a_fact_of_the_code(self):
        self.assertIn("The cycle ends with a fix, or with a \"leave\" row in the decision log that states a fact of the code.", self.rules)

    def test_a_helper_only_to_pass_a_threshold_is_forbidden_with_its_reason(self):
        self.assertIn("Never extract a helper only to bring a number under its threshold.", self.rules)
        self.assertIn("mechanical splitting", self.rules)

    def test_the_guard_runs_after_each_lane_c_edit(self):
        self.assertIn("Run `HC guard` after each lane C edit, also when lane S is not chosen.", self.rules)

    def test_the_conflict_with_a_blocking_repository_gate_is_stated(self):
        conflict = section(LANE_TEXT, "## Conflict with a blocking gate")
        self.assertIn("horch ledger complexity", conflict)
        self.assertIn("flag", conflict)


class SkillVerifyStepTest(unittest.TestCase):
    def setUp(self):
        self.verify = section(SKILL_TEXT, "### 5. Verify")

    def test_the_guard_step_covers_lane_c(self):
        self.assertIn("Lane S or lane C: `HC guard", self.verify)

    def test_no_lane_c_error_must_be_left_without_a_fix_or_a_leave_row(self):
        self.assertNotIn("no `error` finding is left", self.verify)
        self.assertIn("each `error` finding has a fix or a \"leave\" row", self.verify)


if __name__ == "__main__":
    unittest.main()
