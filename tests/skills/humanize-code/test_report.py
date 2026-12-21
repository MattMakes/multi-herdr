import unittest

from support import script_module

render_report = script_module("report").render_report


def unify(number, a, b, reading):
    return {
        "lane": "S", "id": f"S-{number:03d}", "key": f"unify:{a}|{b}", "type": "unify", "functions": [a, b],
        "path": "src/x.rs", "start_line": 1, "end_line": 9, "function": a.split("::")[1],
        "reading": reading, "proposed_outcome": "o", "tier": "low" if reading == "young-twin" else "history",
        "evidence": {},
    }


def sweep2_with(candidates, history_weak=False):
    history = {"src/x.rs": {"commits_read": 3, "truncated": False, "wide_skipped": 2, "authors": 1}}
    return {
        "lane": "S", "command": "sweep2", "target": "src/x.rs", "scope": ["src"],
        "config": {"max_commits": 400, "wide_commit_files": 30}, "notes": [], "rules": [], "history": history,
        "history_weak": history_weak, "candidates": candidates,
    }


def depth_output():
    found = {
        "lane": "A", "id": "A-001", "type": "unused-surface", "path": "src/x.rs", "start_line": 4, "end_line": 4,
        "function": None, "reading": "pub item with no use outside its file", "proposed_outcome": "make it private",
        "evidence": {"item": "Thing"},
    }
    return {"lane": "A", "file": "src/x.rs", "scope": ["src"], "numbers": {"A1": {"pub_items": 2}}, "notes": ["n"], "candidates": [found]}


def complexity_output():
    found = {
        "lane": "C", "id": "C-001", "type": "complex", "path": "src/x.rs", "start_line": 7, "end_line": None,
        "function": "load", "reading": "cyclomaticComplexity", "proposed_outcome": "Extract method",
        "evidence": {"metric": "cyclomaticComplexity", "value": 12, "threshold": 10, "severity": "error"},
    }
    return {"lane": "C", "candidates": [found]}


class FamilyTest(unittest.TestCase):
    def setUp(self):
        self.text = render_report([sweep2_with([
            unify(1, "src/x.rs::a", "src/x.rs::b", "battery-duck"),
            unify(2, "src/x.rs::a", "src/x.rs::c", "young-twin"),
            unify(3, "src/x.rs::b", "src/x.rs::c", "young-twin"),
            unify(4, "src/x.rs::d", "src/x.rs::e", "young-twin"),
        ])])

    def test_linked_functions_form_one_family(self):
        self.assertIn("#### Family 1: 3 functions, 3 pairs (battery-duck 1, young-twin 2)", self.text)

    def test_young_twins_inside_a_family_have_no_section(self):
        self.assertNotIn("unify `a` and `c`", self.text)
        self.assertNotIn("unify `b` and `c`", self.text)

    def test_history_readings_and_pairs_outside_families_keep_their_section(self):
        self.assertIn("#### S-001. battery-duck: unify `a` and `b`", self.text)
        self.assertIn("#### S-004. young-twin: unify `d` and `e`", self.text)


class LaneOrderTest(unittest.TestCase):
    def test_lanes_render_in_the_order_a_s_c_whatever_the_input_order(self):
        text = render_report([complexity_output(), sweep2_with([]), depth_output()])
        positions = [text.index(title) for title in ("## Lane A: depth", "## Lane S: shape", "## Lane C: complexity")]
        self.assertEqual(positions, sorted(positions))

    def test_a_single_lane_renders_alone(self):
        text = render_report([complexity_output()])
        self.assertIn("#### C-001. complex: `load`", text)
        self.assertNotIn("## Lane S", text)

    def test_complexity_section_states_metric_threshold_and_severity(self):
        text = render_report([complexity_output()])
        self.assertIn("- cyclomaticComplexity: 12, threshold 10, severity error", text)

    def test_complexity_value_stands_beside_the_size_and_rank_of_the_function(self):
        found = complexity_output()
        found["candidates"][0]["evidence"]["size"] = {"lines": 30, "rank": 2, "of": 9}
        self.assertIn(
            "- cyclomaticComplexity: 12, threshold 10, severity error; 30 lines, rank 2 of 9 functions in the file by lines",
            render_report([found]),
        )

    def test_complexity_value_without_a_measured_size_says_so(self):
        found = complexity_output()
        found["candidates"][0]["evidence"]["size"] = None
        self.assertIn("- cyclomaticComplexity: 12, threshold 10, severity error; size not measured", render_report([found]))

    def test_depth_section_shows_the_numbers_panel_and_the_candidate(self):
        text = render_report([depth_output()])
        self.assertIn("- A1: `{\"pub_items\": 2}`", text)
        self.assertIn("#### A-001. unused-surface: `src/x.rs`", text)


class ShapeSummaryTest(unittest.TestCase):
    def test_wide_commits_skipped_are_counted_with_the_limit(self):
        self.assertIn("- Commits over 30 source files, skipped for co-change: 2", render_report([sweep2_with([])]))

    def test_weak_history_is_stated(self):
        self.assertIn("- History evidence weak:", render_report([sweep2_with([], history_weak=True)]))
        self.assertNotIn("- History evidence weak:", render_report([sweep2_with([])]))


class RuleSectionTest(unittest.TestCase):
    def test_rule_section_states_the_base_rate_and_that_no_score_is_validated(self):
        text = render_report([sweep2_with([])])
        rules = text[text.index("### Reading rules"):]
        self.assertIn("Base rate: in Java overrides the effect sets differ in most pairs (Maddox 2018).", rules)
        self.assertIn("These readings are heuristics. No study validates them as a combined score.", rules)


class ShapeEvidenceTest(unittest.TestCase):
    def test_size_row_states_lines_and_rank_in_the_file(self):
        found = {**unify(1, "src/x.rs::a", "src/x.rs::b", "same-duck"), "evidence": {"size": {"lines": 12, "rank": 2, "of": 7}}}
        self.assertIn("- SIZE: 12 lines, rank 2 of 7 functions in the file by lines", render_report([sweep2_with([found])]))


if __name__ == "__main__":
    unittest.main()
