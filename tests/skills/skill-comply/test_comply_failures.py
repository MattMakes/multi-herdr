import json
import shutil
import unittest

from comply_case import ComplyCase, LABEL_CALL, NEUTRAL, SCENARIOS, SCENARIO_CALL, SHORTEST_RUN, SPEC, SPEC_CALL
from support import GOOD_LABELS, init, obeying_stream, result, said, tool_result, tool_use


class DryRunTest(ComplyCase):
    def test_a_dry_run_saves_the_spec_and_the_tasks_only(self):
        self.plan_run()
        self.assertEqual(self.run_comply("--dry-run"), 0)
        self.assertEqual(sorted(p.name for p in self.out.iterdir()), ["scenarios.yaml", "spec.yaml"])
        self.assertEqual(self.subject_calls(), [])
        for part in ("supportive", "write_test", "Model runs: 2 (1 spec, 1 scenarios)"):
            self.assertIn(part, self.stdout)
        self.run_comply("--dry-run")
        self.assertIn("Model runs: 0", self.stdout)

    def test_a_bad_spec_answer_is_sent_back_with_its_error(self):
        bad = SPEC.replace("0.6", '"0.6"')
        self.plan((SPEC_CALL, [{"text": bad}, {"text": SPEC}]), (SCENARIO_CALL, [{"text": SCENARIOS}]))
        self.assertEqual(self.run_comply("--dry-run"), 0)
        asked = [c["prompt"] for c in self.calls() if SPEC_CALL in c["prompt"]]
        self.assertEqual(len(asked), 2)
        self.assertIn("threshold_promote_to_hook", asked[1].split("refused")[1])

    def test_a_spec_with_2_steps_for_1_action_is_sent_back_and_the_list_is_not_saved(self):
        spec = json.loads(SPEC)
        shared = {**spec, "shortest_run": [*SHORTEST_RUN[:3], {"action": "Run all tests", "proves": ["run_test_green", "refactor"]}]}
        absent = {**spec, "shortest_run": SHORTEST_RUN[:3]}
        unknown = {**spec, "shortest_run": [*SHORTEST_RUN, {"action": "Push", "proves": ["push"]}]}
        none = {key: value for key, value in spec.items() if key != "shortest_run"}
        for bad, named in ((shared, "Run all tests.*run_test_green, refactor"), (absent, "run_test_green"), (unknown, "push"), (none, "shortest_run")):
            with self.subTest(named):
                shutil.rmtree(self.out, ignore_errors=True)
                for old in [*self.bin.glob("used-*"), *self.bin.glob("call-*")]:
                    old.unlink()
                self.plan((SPEC_CALL, [{"text": json.dumps(bad)}, {"text": SPEC}]), (SCENARIO_CALL, [{"text": SCENARIOS}]))
                self.assertEqual(self.run_comply("--dry-run"), 0)
                asked = [c["prompt"] for c in self.calls() if SPEC_CALL in c["prompt"]]
                self.assertRegex(asked[1].split("Your last answer was refused")[1].split("Correct it")[0], named)
                self.assertNotIn("shortest_run", (self.out / "spec.yaml").read_text())

    def test_a_3rd_bad_answer_stops_the_run(self):
        self.plan((SPEC_CALL, [{"text": SPEC}]), (SCENARIO_CALL, [{"text": '{"scenarios": []}'}]))
        self.assertEqual(self.run_comply("--dry-run"), 1)
        self.assertEqual(len([c for c in self.calls() if SCENARIO_CALL in c["prompt"]]), 3)
        self.assertTrue((self.out / "spec.yaml").exists())
        self.assertFalse((self.out / "scenarios.yaml").exists())

    def test_a_start_file_that_replaces_a_simulated_program_is_sent_back(self):
        bad = json.loads(SCENARIOS)
        bad["files"]["bin/horch"] = "#!/bin/sh\necho ok\n"
        self.plan((SPEC_CALL, [{"text": SPEC}]), (SCENARIO_CALL, [{"text": json.dumps(bad)}, {"text": SCENARIOS}]))
        self.assertEqual(self.run_comply("--dry-run"), 0)
        asked = [c["prompt"] for c in self.calls() if SCENARIO_CALL in c["prompt"]]
        self.assertRegex(asked[1].split("Your last answer was refused")[1], "bin/horch.*simulated program horch")

    def test_the_prompts_hold_the_target_the_simulated_programs_and_no_open_placeholder(self):
        self.plan_run()
        self.run_comply("--dry-run")
        self.assertEqual(len(self.calls()), 2)
        for call in self.calls():
            self.assertIn("Write the test first", call["prompt"])
            self.assertIn("`horch ledger plan-workers`", call["prompt"])
            self.assertNotIn("{{", call["prompt"])


class FailedRunTest(ComplyCase):
    def raw(self):
        return next((self.tmp / "state/skill-comply").iterdir())

    def assert_incomplete(self, *options):
        self.assertEqual(self.run_comply(*options), 1)
        self.assertEqual(list(self.out.glob("ER-*")), [])
        text = (self.raw() / "incomplete.md").read_text(encoding="utf-8")
        self.assertNotIn("Overall score:", self.stdout)
        self.assertIn("--resume", self.stdout)
        return text

    def test_a_time_limit_is_a_failed_run_and_not_a_score(self):
        partial = {"stream": obeying_stream()[:3], "sleep": 30}
        self.plan_run(neutral=[partial])
        self.run_comply("--dry-run")
        self.end_at_the_first_output(NEUTRAL)
        text = self.assert_incomplete("--jobs", "1")
        self.assertRegex(text, r"\| neutral \| 0 of 1 \| no valid run")
        self.assertIn("time limit", text)
        self.assertTrue((self.raw() / "neutral-1/trace.jsonl").read_text())

    def test_a_failed_process_shows_both_ends_of_its_output(self):
        self.plan_run(competing=[{"stream": ["MARK-OUT"], "stderr": "MARK-ERR", "exit": 3}])
        text = self.assert_incomplete()
        for part in ("exit code 3", "MARK-OUT", "MARK-ERR"):
            self.assertIn(part, text)

    def test_an_error_result_with_exit_code_0_is_a_failed_run(self):
        self.plan_run(neutral=[{"stream": [init(), result("usage limit reached", is_error=True)]}])
        self.assertIn("usage limit reached", self.assert_incomplete())

    def test_a_skill_that_the_harness_did_not_offer_is_a_failed_run(self):
        self.plan_run(neutral=[{"stream": [init(skills=[]), said("hi"), result()]}])
        self.assertIn("did not offer", self.assert_incomplete())

    def test_a_turn_cap_is_graded_and_marked(self):
        capped = obeying_stream()[:-1] + [result(None, is_error=True, terminal_reason="max_turns")]
        self.plan_run(neutral=[{"stream": capped, "exit": 1}])
        self.assertEqual(self.run_comply(), 0)
        self.assertRegex(self.record(), r"[Tt]urn cap.*neutral")

    def test_a_bad_label_answer_never_becomes_a_score_of_0(self):
        self.plan_run(labels="sorry")
        self.assertIn("no valid run", self.assert_incomplete())
        self.assertEqual(len([c for c in self.calls() if LABEL_CALL in c["prompt"]]), 6)

    def test_resume_repeats_only_what_failed(self):
        self.plan_run(neutral=[{"stream": [], "exit": 3}, {"stream": obeying_stream()}])
        self.assert_incomplete()
        before = len(self.subject_calls())
        self.assertEqual(self.run_comply("--resume", str(self.raw())), 0)
        self.assertEqual(len(self.subject_calls()) - before, 1)
        self.assertIn("  overall: 1.0\n", self.record())

    def test_a_record_names_each_failed_run_that_a_resume_replaced(self):
        self.plan_run(neutral=[{"stream": [], "stderr": "BROKEN PIPE", "exit": 3}, {"stream": [], "exit": 4}, {"stream": obeying_stream()}])
        self.assert_incomplete()
        self.assertEqual(self.run_comply("--resume", str(self.raw())), 1)
        self.assertEqual(self.run_comply("--resume", str(self.raw())), 0)
        context = self.record().split("## Expected sequence")[0]
        self.assertRegex(context, r"replaced, not in any score: neutral-1\.1 \(failed\)\. exit code 3: stderr: BROKEN PIPE")
        self.assertRegex(context, r"replaced, not in any score: neutral-1\.2 \(failed\)\. exit code 4")

    def test_regrade_starts_no_subject(self):
        self.plan_run()
        self.run_comply()
        before = len(self.subject_calls())
        self.assertEqual(self.run_comply("--resume", str(self.raw()), "--regrade"), 0)
        self.assertEqual(len(self.subject_calls()), before)
        self.assertRegex(self.stdout, r"Model runs: 3 \(3 grade\)")
        self.assertRegex(self.record(2), r"Model runs: 11 \(1 spec, 1 scenarios, 3 subject, 6 grade\)")

    def test_a_resume_keeps_each_run_that_the_folder_holds(self):
        self.plan_run()
        self.assertEqual(self.run_comply("--repeats", "2"), 0)
        before = len(self.subject_calls())
        self.assertEqual(self.run_comply("--resume", str(self.raw()), "--regrade"), 0)
        self.assertEqual(len(self.subject_calls()), before)
        self.assertIn("| neutral | 2 of 2 |", self.record(2))
        self.assertIn("| scenarios | 3, 2 runs of each |", self.record(2))

    def test_a_resume_after_a_regrade_grades_every_run_with_the_asked_grader(self):
        self.plan_run()
        self.run_comply()
        folder = str(self.raw())
        self.assertEqual(self.run_comply("--resume", folder, "--regrade", "--grade-model", "opus"), 0)
        self.assertIn("- Grader model: opus\n", self.record(2))
        self.assertEqual(self.run_comply("--resume", folder, "--repeats", "2"), 0, self.stderr)
        self.assertRegex(self.stdout, r"Model runs: 9 \(3 subject, 6 grade\)")
        self.assertIn("- Grader model: sonnet\n", self.record(3))

    def test_a_resume_with_the_grader_of_the_regrade_keeps_its_grades(self):
        self.plan_run()
        self.run_comply()
        folder = str(self.raw())
        self.assertEqual(self.run_comply("--resume", folder, "--regrade", "--grade-model", "opus"), 0)
        self.assertEqual(self.run_comply("--resume", folder, "--grade-model", "opus", "--repeats", "2"), 0, self.stderr)
        self.assertRegex(self.stdout, r"Model runs: 6 \(3 subject, 3 grade\)")
        self.assertIn("- Grader model: opus\n", self.record(3))

    def test_a_grade_of_another_grading_method_is_made_again(self):
        self.plan_run()
        self.run_comply()
        path = self.raw() / "neutral-1/grade.json"
        graded = json.loads(path.read_text())
        graded["grader"]["Grading method"] = "sha256:old"
        path.write_text(json.dumps(graded))
        self.assertEqual(self.run_comply("--resume", str(self.raw())), 0)
        self.assertIn("Model runs: 1 (1 grade)", self.stdout)

    def test_resume_refuses_a_changed_skill(self):
        self.plan_run(neutral=[{"stream": [], "exit": 3}])
        self.assert_incomplete()
        (self.skill / "SKILL.md").write_text((self.skill / "SKILL.md").read_text() + "\nMore.\n")
        self.assertEqual(self.run_comply("--resume", str(self.raw())), 1)
        self.assertIn("skill", self.stderr)

    def test_a_generation_call_over_its_limit_names_the_option(self):
        self.plan((SPEC_CALL, [{"text": SPEC, "sleep": 30}]))
        self.assertEqual(self.run_comply("--gen-timeout", "1"), 1)
        self.assertIn("1 seconds", self.stderr)
        self.assertIn("--gen-timeout", self.stderr)

    def test_a_grade_call_over_its_limit_keeps_the_trace(self):
        self.plan_run()
        plan = json.loads((self.bin / "plan.json").read_text())
        plan[2]["replies"] = [{"text": GOOD_LABELS, "sleep": 30}]
        (self.bin / "plan.json").write_text(json.dumps(plan))
        self.assertEqual(self.run_comply("--dry-run"), 0)
        self.assertIn("--gen-timeout", self.assert_incomplete("--gen-timeout", "2"))
        self.assertTrue((self.raw() / "neutral-1/trace.jsonl").exists())


class SavedFileTest(ComplyCase):
    def raw(self):
        return next((self.tmp / "state/skill-comply").iterdir())

    def test_a_link_to_nothing_counts_as_a_file_before_any_call(self):
        self.out.mkdir(parents=True)
        for name in ("spec.yaml", "scenarios.yaml"):
            with self.subTest(name):
                (self.out / name).symlink_to(self.tmp / "nowhere")
                self.plan_run()
                self.assertEqual(self.run_comply("--dry-run"), 1)
                self.assertIn(name, self.stderr)
                self.assertEqual(self.calls(), [])
                (self.out / name).unlink()

    def test_new_spec_with_resume_changes_no_file(self):
        self.plan_run()
        self.run_comply()
        before = sorted(path.name for path in self.out.iterdir())
        self.assertEqual(self.run_comply("--new-spec", "--resume", str(self.raw())), 2)
        self.assertEqual(sorted(path.name for path in self.out.iterdir()), before)

    def test_colliding_start_files_are_sent_back_to_the_model(self):
        bad = json.loads(SCENARIOS)
        bad["files"] = {"a": "x", "a/b": "y"}
        self.plan((SPEC_CALL, [{"text": SPEC}]), (SCENARIO_CALL, [{"text": json.dumps(bad)}, {"text": SCENARIOS}]))
        self.assertEqual(self.run_comply("--dry-run"), 0)
        self.assertIn("Model runs: 3 ", self.stdout)

    def test_a_cut_run_or_a_run_with_no_result_is_repeated(self):
        for change in (lambda place: (place / "run.json").write_text("{"), lambda place: (place / "run.json").unlink()):
            with self.subTest():
                self.plan_run()
                self.run_comply()
                folder = max((self.tmp / "state/skill-comply").iterdir())
                change(folder / "neutral-1")
                before = len(self.subject_calls())
                self.assertEqual(self.run_comply("--resume", str(folder)), 0)
                self.assertEqual(len(self.subject_calls()) - before, 1)

    def test_a_cut_grade_is_made_again(self):
        self.plan_run()
        self.run_comply()
        (self.raw() / "neutral-1/grade.json").write_text("{")
        self.assertEqual(self.run_comply("--resume", str(self.raw())), 0)
        self.assertIn("Model runs: 1 (1 grade)", self.stdout)

    def test_cut_settings_are_named(self):
        self.plan_run()
        self.run_comply()
        (self.raw() / "settings.json").write_text("{")
        self.assertEqual(self.run_comply("--resume", str(self.raw())), 1)
        self.assertIn("settings.json", self.stderr)

    def test_half_of_a_character_pair_in_a_tool_call_does_not_stop_the_evaluation(self):
        stream = [init(), tool_use("0", "Bash", {"command": "echo \ud83d"}), tool_result("0", "\ud83d"), result("\ud83d")]
        self.plan_run(subject=stream, labels="{}")
        self.assertEqual(self.run_comply(), 0)


if __name__ == "__main__":
    unittest.main()
