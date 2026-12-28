import itertools
import json
import unittest
from dataclasses import replace

from support import FIXTURES
from comply_lib.grade import GradeError, grade_sequence, majority, parse_judgement, parse_labels, score, score_with_withdrawn
from comply_lib.prompts import label_prompt
from comply_lib.spec import load_spec, parse_spec
from comply_lib.text import ComplyError
from comply_lib.trace import Event, load_trace

SPEC = load_spec(FIXTURES / "test_first.spec.yaml")
RUBRIC = load_spec(FIXTURES / "rubric.spec.yaml")


def make_spec(*steps):
    rows = []
    for name, required, limits in steps:
        rows.append({"id": name, "description": name, "required": required, "detector": {"description": name, **limits}})
    data = {"id": "x", "name": "x", "source_rule": "x", "version": 1, "mode": "sequence", "steps": rows, "scoring": {"threshold_promote_to_hook": 0.6}}
    return parse_spec(data, "x")


def grade_events(spec, labels):
    return grade_sequence(spec, {step: [(event, 0) for event in events] for step, events in labels.items()}, {})


def detected(spec, labels):
    return {r.step_id for r in grade_events(spec, labels) if r.detected}


class OrderTest(unittest.TestCase):
    def test_the_obeying_trace_scores_1(self):
        labels = {"write_test": [0], "run_test_red": [1], "write_impl": [2], "run_test_green": [3], "refactor": [4]}
        self.assertEqual(len(load_trace(FIXTURES / "obeys.jsonl")), 5)
        self.assertEqual(score(SPEC, grade_events(SPEC, labels)), 1.0)

    def test_the_breaking_trace_fails_on_order_and_names_the_other_step(self):
        labels = {"write_impl": [0], "write_test": [1], "run_test_green": [2]}
        results = grade_events(SPEC, labels)
        self.assertLess(score(SPEC, results), 0.6)
        self.assertFalse(results[0].detected)
        self.assertIn("write_impl", results[0].reason)

    def test_takes_the_first_event_that_passes(self):
        spec = make_spec(("a", True, {}), ("b", True, {"after_step": "a"}))
        results = grade_events(spec, {"a": [3], "b": [1, 5, 8]})
        self.assertEqual(results[1].event, (5, 0))

    def test_event_numbers_compare_as_numbers(self):
        spec = make_spec(("a", True, {}), ("b", True, {"after_step": "a"}))
        self.assertEqual(detected(spec, {"a": [9999], "b": [10000]}), {"a", "b"})

    def test_a_step_can_name_a_later_declared_step(self):
        spec = make_spec(("b", True, {"after_step": "a"}), ("a", True, {}))
        self.assertEqual(detected(spec, {"a": [1], "b": [2]}), {"a", "b"})
        self.assertEqual(detected(spec, {"a": [2], "b": [1]}), {"a"})

    def test_a_missing_later_step_puts_no_limit_on_before(self):
        spec = make_spec(("a", True, {"before_step": "b"}), ("b", True, {}))
        self.assertEqual(detected(spec, {"a": [4]}), {"a"})

    def test_before_compares_with_the_first_event_of_the_other_step_in_any_declaration_order(self):
        rows = [("r", True, {}), ("i", True, {"after_step": "r"}), ("t", True, {"before_step": "i"})]
        for order in itertools.permutations(rows):
            results = {row.step_id: row for row in grade_events(make_spec(*order), {"r": [2], "i": [1, 5], "t": [4]})}
            self.assertEqual({step: row.detected for step, row in results.items()}, {"r": True, "i": True, "t": False})
            self.assertEqual(results["t"].reason, "event 4 is not earlier than event 1 of i")

    def test_a_failed_later_step_still_limits_before(self):
        spec = make_spec(("b", True, {"after_step": "c"}), ("a", True, {"before_step": "b"}), ("c", True, {}))
        self.assertEqual(detected(spec, {"b": [1], "a": [2]}), set())

    def test_a_failed_step_supports_no_other_step_in_any_declaration_order(self):
        chain = [("a", True, {"after_step": "z"}), ("b", True, {"after_step": "a"}), ("c", True, {"after_step": "b"}), ("d", True, {"after_step": "c"}), ("z", True, {})]
        for order in itertools.permutations(chain):
            self.assertEqual(detected(make_spec(*order), {"a": [1], "b": [2], "c": [3], "d": [4]}), set())

    def test_a_step_after_a_failed_step_names_the_failure(self):
        spec = make_spec(("a", True, {"before_step": "c"}), ("b", True, {"after_step": "a"}), ("c", True, {}))
        self.assertEqual(grade_events(spec, {"a": [5], "b": [7], "c": [1]})[1].reason, "a must come first, and it failed")

    def test_the_same_event_is_not_a_later_event(self):
        spec = make_spec(("a", True, {}), ("b", True, {"after_step": "a"}))
        self.assertEqual(grade_events(spec, {"a": [1], "b": [1]})[1].reason, "event 1 is not later than event 1 of a")

    def test_an_absent_optional_step_puts_no_limit_on_the_next_step(self):
        spec = make_spec(("a", False, {}), ("b", True, {"after_step": "a"}))
        self.assertEqual(detected(spec, {"b": [1]}), {"b"})

    def test_an_optional_step_that_happened_late_still_limits(self):
        spec = make_spec(("a", False, {}), ("b", True, {"after_step": "a"}))
        self.assertEqual(detected(spec, {"a": [2], "b": [1]}), {"a"})


class WithdrawnTest(unittest.TestCase):
    CHAIN = (("a", True, {"before_step": "x"}), ("x", True, {}), ("b", True, {"after_step": "a"}), ("c", True, {"after_step": "b"}), ("d", True, {"after_step": "c"}))

    def causes(self, spec, labels):
        return {row.step_id: row.withdrawn_for for row in grade_events(spec, labels) if not row.detected}

    def test_each_step_that_happened_after_a_failed_step_names_the_1_cause(self):
        labels = {"a": [5], "x": [1], "b": [6], "c": [7]}
        for order in itertools.permutations(self.CHAIN):
            self.assertEqual(self.causes(make_spec(*order), labels), {"a": "", "b": "a", "c": "a", "d": ""})

    def test_the_2nd_score_counts_the_withdrawn_steps_and_the_first_one_does_not(self):
        spec = make_spec(*self.CHAIN)
        results = grade_events(spec, {"a": [5], "x": [1], "b": [6], "c": [7]})
        self.assertEqual((score(spec, results), score_with_withdrawn(spec, results)), (0.2, 0.6))

    def test_a_step_after_a_step_that_never_happened_is_withdrawn_for_it(self):
        spec = make_spec(("a", True, {}), ("b", True, {"after_step": "a"}), ("c", True, {"after_step": "b"}))
        self.assertEqual(self.causes(spec, {"b": [2], "c": [3]}), {"a": "", "b": "a", "c": "a"})

    def test_2_steps_in_the_wrong_order_are_1_cause_and_not_2(self):
        spec = make_spec(("a", True, {"before_step": "b"}), ("b", True, {"after_step": "a"}), ("c", True, {"after_step": "b"}))
        self.assertEqual(self.causes(spec, {"b": [1], "a": [3], "c": [4]}), {"a": "", "b": "a", "c": "a"})
        self.assertEqual(self.causes(spec, {"a": [3], "c": [4]}), {"b": "", "c": "b"})

    def test_a_step_with_a_fault_of_its_own_is_missed_and_not_withdrawn(self):
        spec = make_spec(("a", True, {"before_step": "x"}), ("x", True, {}), ("b", True, {"after_step": "a", "before_step": "y"}), ("y", True, {}))
        self.assertEqual(self.causes(spec, {"a": [5], "x": [1], "b": [3], "y": [9]}), {"a": "", "b": ""})
        self.assertEqual(self.causes(spec, {"a": [5], "x": [1], "b": [8], "y": [7]}), {"a": "", "b": ""})
        self.assertEqual(self.causes(spec, {"a": [5], "x": [1], "b": [6], "y": [7]}), {"a": "", "b": "a"})


class ScoreTest(unittest.TestCase):
    def test_an_optional_step_never_replaces_a_required_step(self):
        spec = make_spec(("a", True, {}), ("b", True, {}), ("c", True, {}), ("d", False, {}))
        self.assertAlmostEqual(score(spec, grade_events(spec, {"a": [0], "d": [1]})), 1 / 3)

    def test_a_spec_with_no_required_step_is_refused(self):
        with self.assertRaisesRegex(ComplyError, "1 or more steps must be required"):
            make_spec(("a", False, {}), ("b", False, {}))

    def test_an_empty_trace_gives_0(self):
        self.assertEqual(score(SPEC, grade_events(SPEC, {})), 0.0)


class LabelParserTest(unittest.TestCase):
    def test_a_step_with_no_action_of_its_own_names_the_step_that_has_the_action(self):
        cases = {
            '{"write_test": [1], "also_fits": {"refactor": [1]}}': {"refactor": "write_test"},
            '{"write_test": ["1a"], "write_impl": ["1b"], "also_fits": {"refactor": ["1b"]}}': {"refactor": "write_impl"},
            '{"write_test": [1], "refactor": [2], "also_fits": {"refactor": [1]}}': {},
            '{"write_test": [1], "also_fits": {"refactor": [2]}}': {},
            '{"write_test": [1], "also_fits": {}}': {},
        }
        for text, owners in cases.items():
            with self.subTest(text):
                self.assertEqual(parse_labels(text, SPEC, 3)[1], owners)
        for text in ('{"also_fits": []}', '{"also_fits": {"nothing": [0]}}', '{"also_fits": {"refactor": [3]}}'):
            with self.subTest(text), self.assertRaises(GradeError):
                parse_labels(text, SPEC, 3)

    def test_the_result_of_such_a_step_names_the_other_step_and_stays_a_miss(self):
        results = {r.step_id: r for r in grade_sequence(SPEC, *parse_labels('{"write_test": [1], "also_fits": {"write_impl": [1]}}', SPEC, 3))}
        self.assertEqual((results["write_impl"].detected, results["write_impl"].counted_for), (False, "write_test"))
        self.assertIn("already counts for write_test", results["write_impl"].reason)
        self.assertEqual((results["write_test"].counted_for, results["run_test_red"].counted_for), ("", ""))

    def test_accepts_the_number_forms_and_a_fence(self):
        labels, _ = parse_labels('```json\n{"write_test": [0], "write_impl": [2.0], "run_test_red": ["1"]}\n```', SPEC, 3)
        self.assertEqual(labels, {"write_test": [(0, 0)], "write_impl": [(2, 0)], "run_test_red": [(1, 0)]})

    def test_1_call_that_writes_the_test_and_runs_it_proves_both_steps_in_order(self):
        answer = '{"write_test": ["0a"], "run_test_red": ["0b"], "write_impl": ["1a"], "run_test_green": ["1b"]}'
        self.assertEqual(score(SPEC, grade_sequence(SPEC, *parse_labels(answer, SPEC, 2))), 1.0)

    def test_the_letters_of_1_call_keep_the_wrong_order_wrong(self):
        answer = '{"write_impl": ["0a"], "write_test": ["0b"]}'
        self.assertFalse(grade_sequence(SPEC, *parse_labels(answer, SPEC, 1))[0].detected)

    def test_an_empty_map_is_a_valid_answer(self):
        self.assertEqual(parse_labels("{}", SPEC, 3), ({}, {}))

    def test_refuses_each_bad_form(self):
        bad = ["no json", "[]", '{"write_test": 1}', '{"write_test": [true]}', '{"write_test": [1.5]}', '{"write_test": [Infinity]}',
               '{"write_test": ["x"]}', '{"write_test": [null]}', '{"write_test": [{}]}', '{"write_test": [1e999]}']
        for text in bad:
            with self.subTest(text), self.assertRaises(GradeError):
                parse_labels(text, SPEC, 3)

    def test_refuses_an_unknown_step_a_number_out_of_range_and_2_steps_for_1_action(self):
        for text in ('{"nothing": [0]}', '{"write_test": [3]}', '{"write_test": [-1]}', '{"write_test": [0], "write_impl": [0]}',
                     '{"write_test": ["0a"], "write_impl": ["0a"]}', '{"write_test": [0], "write_impl": ["0b"]}', '{"write_test": ["3a"]}', '{"write_test": ["a"]}'):
            with self.subTest(text), self.assertRaises(GradeError):
                parse_labels(text, SPEC, 3)


class LabelPromptTest(unittest.TestCase):
    def test_the_grader_sees_the_middle_of_a_long_message(self):
        text = "a" * 1500 + " Readability: 5/10 " + "b" * 1500
        self.assertIn("Readability: 5/10", label_prompt(SPEC, [Event("T0000", "message", "", "s", text)], ""))

    def test_a_long_tool_input_is_still_cut(self):
        text = "a" * 1500 + " middle " + "b" * 1500
        self.assertNotIn(" middle ", label_prompt(SPEC, [Event("T0000", "tool_complete", "Write", "s", text)], ""))


class JudgementTest(unittest.TestCase):
    RESULT = "Use SQLite.  It has\n1 risk: a single writer."

    def judge(self, **changes):
        rows = [
            {"id": "answer-first", "met": True, "quote": "Use SQLite.", "reason": "It is first"},
            {"id": "names-risk", "met": True, "quote": "It has 1 risk", "reason": "A risk is named"},
            {"id": "short", "met": False, "quote": "", "reason": "Too long"},
        ]
        rows[1].update(changes)
        return parse_judgement(json.dumps({"rules": rows}), RUBRIC, self.RESULT)

    def test_a_met_rule_with_a_real_quote_counts(self):
        self.assertEqual(score(RUBRIC, self.judge()), 1.0)

    def test_a_quote_that_the_result_does_not_hold_withdraws_the_rule(self):
        results = self.judge(quote="It has 2 risks")
        self.assertFalse(results[1].detected)
        self.assertIn("quote", results[1].reason)
        self.assertEqual(score(RUBRIC, results), 0.5)

    def test_a_met_rule_with_no_quote_is_withdrawn(self):
        self.assertFalse(self.judge(quote=" ")[1].detected)

    DIFF = ("<final_text>\nDone.\n- 1 list item\n</final_text>\n\n<changed_files>\ndiff --git a/n.py b/n.py\n--- a/n.py\n+++ b/n.py\n@@ -1,3 +1,4 @@\n"
            " def total(values):\n-    return add_all(values)\n+    checked = list(values)\n+    return sum(checked)\n \n</changed_files>")

    def holds(self, quote, evidence=DIFF):
        rows = [{"id": step.id, "met": True, "quote": quote, "reason": ""} for step in RUBRIC.steps]
        return parse_judgement(json.dumps({"rules": rows}), RUBRIC, evidence)[0].detected

    def test_a_quote_of_the_new_text_counts_with_and_without_the_marks_of_the_diff(self):
        for quote in ("def total(values):\n    checked = list(values)\n    return sum(checked)", "+    checked = list(values)\n+    return sum(checked)",
                      " def total(values):\n+    checked = list(values)", "Done.\n- 1 list item", "-    return add_all(values)\n+    checked = list(values)"):
            with self.subTest(quote):
                self.assertTrue(self.holds(quote))

    def test_a_removed_line_with_no_mark_and_changed_words_are_no_quote(self):
        for quote in ("return add_all(values)", "def total(values):\n    return add_all(values)", "checked = tuple(values)", "+"):
            with self.subTest(quote):
                self.assertFalse(self.holds(quote))

    def test_a_very_short_quote_proves_nothing_and_the_reason_says_so(self):
        for quote in ("D", "Done.", "+    c", "   sum(   "):
            with self.subTest(quote):
                self.assertFalse(self.holds(quote))
        self.assertIn("8 characters", self.judge(quote="risk")[1].reason)

    def test_a_quote_that_only_unchanged_lines_hold_is_no_proof(self):
        for quote in ("def total(values):", " def total(values):", "@@ -1,3 +1,4 @@", "--- a/n.py", "diff --git a/n.py b/n.py", "<changed_files>"):
            with self.subTest(quote):
                self.assertFalse(self.holds(quote))
        self.assertTrue(self.holds("def total(values):", self.DIFF.replace("Done.", "I kept def total(values): as it was.")))

    def test_an_unchanged_list_item_is_no_proof_and_the_same_words_in_a_new_line_are(self):
        unchanged = "<final_text>\nDone.\n</final_text>\n\n<changed_files>\n - retries are capped\n+- other words\n</changed_files>"
        for quote in ("- retries are capped", "retries are capped"):
            with self.subTest(quote):
                self.assertFalse(self.holds(quote, unchanged))
                self.assertTrue(self.holds(quote, unchanged.replace("other words", "retries are capped")))

    LIST_DIFF = "<final_text>\nDone.\n</final_text>\n\n<changed_files>\n # Rules\n-- retries are capped\n--old - deep\n-The old line\n+- one new - point\n</changed_files>"

    def test_a_quote_with_a_dash_counts_for_a_removed_line_only_from_its_start(self):
        cases = (("-- retries are capped", True), ("--  retries are", True), ("-- retries are capped\n--old", True), ("# Rules\n-- retries", True), ("- one new - point", True),
                 ("-The old line\n+- one new", True), ("- retries are capped", False), ("- deep", False), ("-old - deep", False), ("retries are capped\n--old - deep", False),
                 ("- deep\n-The old line", False))
        for quote, holds in cases:
            with self.subTest(quote):
                self.assertEqual(self.holds(quote, self.LIST_DIFF), holds)

    def test_the_majority_of_the_answers_counts_for_each_rule_and_a_split_is_named(self):
        met, missed = self.judge(), self.judge(met=False, reason="No risk")
        cases = (([met, met], True, "A risk is named"), ([met, missed, met], True, "2 of 3 answers. A risk is named"), ([missed, met, missed], False, "2 of 3 answers. No risk"))
        for answers, detected, reason in cases:
            with self.subTest(reason):
                results = majority(answers)
                self.assertEqual((results[1].detected, results[1].reason), (detected, reason))
                self.assertEqual((results[0].detected, results[0].reason), (True, "It is first"))

    def test_refuses_a_missing_rule_and_a_mark_that_is_not_a_boolean(self):
        with self.assertRaises(GradeError):
            self.judge(id="short")
        with self.assertRaises(GradeError):
            self.judge(met="yes")

    def test_a_number_as_the_id_of_a_rule_counts_as_its_text(self):
        numbered = replace(RUBRIC, steps=tuple(replace(step, id=str(place)) for place, step in enumerate(RUBRIC.steps, start=1)))
        rows = [{"id": place, "met": True, "quote": "Use SQLite.", "reason": ""} for place in range(1, len(RUBRIC.steps) + 1)]
        results = parse_judgement(json.dumps({"rules": rows}), numbered, self.RESULT)
        self.assertEqual([row.step_id for row in results], [step.id for step in numbered.steps])
        self.assertEqual(score(numbered, results), 1.0)

    def test_the_same_rule_as_a_number_and_as_text_is_refused(self):
        numbered = replace(RUBRIC, steps=(replace(RUBRIC.steps[0], id="1"), replace(RUBRIC.steps[1], id="2")))
        rows = [{"id": name, "met": False, "quote": "", "reason": ""} for name in (1, "1")]
        with self.assertRaises(GradeError):
            parse_judgement(json.dumps({"rules": rows}), numbered, self.RESULT)


if __name__ == "__main__":
    unittest.main()
