import unittest

from support import script_module

render_report = script_module("report").render_report


def unify(a, b, reading):
    return {
        "id": f"unify:{a}|{b}", "type": "unify", "functions": [a, b], "path": "src/x.rs", "line": 1,
        "reading": reading, "outcome": "o", "tier": "low" if reading == "young-twin" else "history", "score": 0,
        "evidence": {},
    }


def sweep2_with(candidates):
    return {
        "command": "sweep2", "target": "src/x.rs", "scope": ["src"], "config": {"max_commits": 400},
        "notes": [], "rules": [], "history": {"src/x.rs": {"commits_read": 3, "truncated": False}},
        "candidates": candidates,
    }


class FamilyTest(unittest.TestCase):
    def setUp(self):
        self.text = render_report(sweep2_with([
            unify("src/x.rs::a", "src/x.rs::b", "battery-duck"),
            unify("src/x.rs::a", "src/x.rs::c", "young-twin"),
            unify("src/x.rs::b", "src/x.rs::c", "young-twin"),
            unify("src/x.rs::d", "src/x.rs::e", "young-twin"),
        ]))

    def test_linked_functions_form_one_family(self):
        self.assertIn("### Family 1: 3 functions, 3 pairs (battery-duck 1, young-twin 2)", self.text)

    def test_young_twins_inside_a_family_have_no_section(self):
        self.assertNotIn("unify `a` and `c`", self.text)
        self.assertNotIn("unify `b` and `c`", self.text)

    def test_history_readings_and_pairs_outside_families_keep_their_section(self):
        self.assertIn("battery-duck: unify `a` and `b`", self.text)
        self.assertIn("young-twin: unify `d` and `e`", self.text)


if __name__ == "__main__":
    unittest.main()
