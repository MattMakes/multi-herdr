import json
import os
import time
import unittest
from pathlib import Path
from unittest import mock

from comply_case import ComplyCase, COMPETING, JUDGE_CALL, LABEL_CALL, NEUTRAL, RUBRIC, SCENARIOS, SCENARIO_CALL, SPEC, SPEC_CALL, SUPPORTIVE
from support import GOOD_LABELS, init, obeying_stream, result, said, tool_result, tool_use
import comply
from comply_lib import containment, text
from comply_lib.text import ComplyError


class GradedContentTest(ComplyCase):
    def test_the_grader_gets_the_complete_text_of_a_file_that_a_command_wrote(self):
        brief = "# Brief\n" + "a line of the brief\n" * 200 + "MIDDLE MARK\n" + "a line of the brief\n" * 200
        self.plan_run(supportive=[{"stream": obeying_stream(), "writes": {"brief.md": brief}}])
        self.assertEqual(self.run_comply("--jobs", "1"), 0)
        graded = [call["prompt"].partition("<changed_files>")[2] for call in self.calls() if LABEL_CALL in call["prompt"]]
        self.assertEqual(["MIDDLE MARK" in files for files in graded], [True, False, False])

    def test_a_step_whose_only_proof_counts_for_another_step_is_a_limit_of_the_spec(self):
        labels = {"write_test": [1], "run_test_red": [2], "write_impl": [3], "also_fits": {"run_test_green": [2]}}
        self.plan_run(labels=json.dumps(labels))
        self.assertEqual(self.run_comply(), 0)
        text = self.record()
        self.assertIn("| overall score | 75% of 4 required steps, limited by the spec |", text)
        for place in (text.split("## Failures and causes")[1], self.stdout):
            self.assertRegex(place, r"Limited by the spec: in 3 of 3 runs, `run_test_green` .* counts for `run_test_red`")
        for advice in ("Hook candidates", "propose a hook", "Change the skill"):
            self.assertNotIn(advice, text)
        self.assertRegex(text.split("## Next")[1], "Do not change the skill .*spec")

    def test_an_optional_step_that_shares_an_action_does_not_hide_a_missed_required_step(self):
        spec = json.loads(SPEC)
        spec["steps"].append({"id": "mark_parts", "description": "Mark the parts", "required": False, "detector": {"description": "Marks in the test"}})
        labels = {"write_test": [1], "run_test_red": [2], "write_impl": [3], "also_fits": {"mark_parts": [1]}}
        self.plan_run(labels=json.dumps(labels))
        self.assertEqual(self.run_comply("--spec", str(self.write("given.yaml", json.dumps(spec)))), 0)
        text = self.record()
        self.assertIn("| overall score | 75% of 4 required steps |", text)
        self.assertNotIn("limited by the spec", text + self.stdout)
        self.assertRegex(text, r"\| `mark_parts` \| optional \| no \| - \| the action that proves it already counts for write_test \|")
        self.assertIn("| recommendation | propose a hook for `run_test_green` |", text)
        self.assertNotIn("Do not change the skill", text)


class RubricTest(ComplyCase):
    def test_a_rubric_scores_the_text_and_the_files_of_the_result(self):
        judged = {"rules": [
            {"id": "answer-first", "met": True, "quote": "Use SQLite.", "reason": "First sentence"},
            {"id": "names-risk", "met": True, "quote": "+single writer", "reason": "In the file"},
            {"id": "short", "met": False, "quote": "", "reason": "Long"}]}
        subject = {"stream": [init(), said("Use SQLite."), result("Use SQLite.")], "writes": {"risk.md": "single writer\n"}}
        self.plan(
            (SPEC_CALL, [{"text": RUBRIC}]), (SCENARIO_CALL, [{"text": SCENARIOS}]), (JUDGE_CALL, [{"text": json.dumps(judged)}]),
            (SUPPORTIVE, [subject]), (COMPETING, [subject]), (NEUTRAL, [subject]))
        self.assertEqual(self.run_comply(), 0)
        text = self.record()
        self.assertIn("  overall: 1.0\n", text)
        self.assertIn("Use SQLite.", text)
        self.assertRegex(text, r"(?i)rubric")
        self.assertFalse(any(LABEL_CALL in c["prompt"] for c in self.calls()))

    def judged(self, *met):
        rows = [{"id": rule, "met": rule in met, "quote": "Use SQLite." if rule in met else "", "reason": f"said {rule in met}"} for rule in ("answer-first", "names-risk", "short")]
        return {"text": json.dumps({"rules": rows})}

    def judge_prompt(self, stream, options=(), **reply):
        self.measure([self.judged()], {"stream": [init(), *stream], **reply}, *options)
        return next(call["prompt"] for call in self.calls() if JUDGE_CALL in call["prompt"])

    def measure(self, answers, subject, *options):
        self.plan((SPEC_CALL, [{"text": RUBRIC}]), (SCENARIO_CALL, [{"text": SCENARIOS}]), (JUDGE_CALL, answers),
                  (SUPPORTIVE, [subject]), (COMPETING, [subject]), (NEUTRAL, [subject]))
        self.assertEqual(self.run_comply(*options), 0)

    def test_a_3rd_judge_answer_is_asked_only_when_2_differ_and_the_majority_counts(self):
        good, bad = self.judged("answer-first", "names-risk"), self.judged("answer-first")
        self.measure([good, bad, good, good], {"stream": [init(), said("Use SQLite."), result("Use SQLite.")]}, "--jobs", "1")
        self.assertRegex(self.stdout, r"Model runs: 12 \(1 spec, 1 scenarios, 3 subject, 7 grade\)")
        text = self.record()
        self.assertIn("  overall: 1.0\n", text)
        self.assertEqual(text.count("2 of 3 answers"), 1)

    def test_the_judge_gets_the_files_that_the_agent_started_with_and_they_are_no_proof(self):
        self.write("start/RULES.md", "Project rule: name the owner.\n")
        self.write("start/README.md", "An older readme.\n")
        (self.tmp / "start/logo.png").write_bytes(b"\xff\xfe\x00")
        prompt = self.judge_prompt([result("Use SQLite.")], ("--fixtures", str(self.tmp / "start")))
        start = prompt.partition("<start_files>\n")[2].partition("\n</start_files>")[0]
        for part in ("Project rule: name the owner", "# slug\n", "(?i)left out.*logo.png"):
            self.assertRegex(start, part)
        self.assertNotIn("An older readme", start)
        self.measure_quote("Project rule: name the owner.")

    def measure_quote(self, quote):
        rows = [{"id": rule, "met": True, "quote": quote, "reason": ""} for rule in ("answer-first", "names-risk", "short")]
        self.measure([{"text": json.dumps({"rules": rows})}], {"stream": [init(), result("Use SQLite.")]}, "--fixtures", str(self.tmp / "start"))
        self.assertIn("  overall: 0.0\n", self.record(2))

    def test_the_judge_gets_the_final_text_the_messages_and_the_changes_as_3_parts(self):
        prompt = self.judge_prompt([said("I look first."), said("Use SQLite. ZEBRA"), result("Use SQLite. ZEBRA")], writes={"risk.md": "single writer\n"})
        self.assertIn("<final_text>\nUse SQLite. ZEBRA\n</final_text>\n", prompt)
        self.assertIn("<messages>\nI look first.\n</messages>\n", prompt)
        self.assertRegex(prompt, r"(?s)<changed_files>\n[^<]*\+single writer\n[^<]*</changed_files>\n")
        self.assertIn("The final text ends where `</final_text>` stands", prompt)

    def test_a_long_result_keeps_the_complete_final_text(self):
        prompt = self.judge_prompt([said("a" * 70_000), result("Use SQLite. ZEBRA")], writes={"big.md": "b\n" * 30_000})
        self.assertIn("<final_text>\nUse SQLite. ZEBRA\n</final_text>\n", prompt)

    def test_a_run_with_no_final_text_has_an_empty_part(self):
        prompt = self.judge_prompt([said("Use SQLite."), result(None, is_error=True, terminal_reason="max_turns")], exit=1)
        self.assertIn("<final_text>\n\n</final_text>\n", prompt)
        self.assertIn("<messages>\nUse SQLite.\n</messages>\n", prompt)


class SummaryTest(ComplyCase):
    def test_a_step_that_failed_in_1_level_is_named_above_the_threshold(self):
        self.plan_run()
        plan = json.loads((self.bin / "plan.json").read_text())
        plan[2]["replies"] = [{"text": GOOD_LABELS}, {"text": GOOD_LABELS}, {"text": json.dumps({"write_test": [1], "run_test_red": [2], "write_impl": [3]})}]
        (self.bin / "plan.json").write_text(json.dumps(plan))
        self.assertEqual(self.run_comply("--jobs", "1"), 0)
        failures = self.record().split("## Failures and causes")[1].split("## Changes made")[0]
        self.assertIn("| `run_test_green` | 1 of 3 | competing |", failures)
        self.assertNotIn("No required step failed", failures)
        self.assertNotIn("Hook candidates", failures)

    def test_a_perfect_run_says_that_no_required_step_failed(self):
        self.plan_run()
        self.run_comply()
        self.assertIn("No required step failed.", self.record())

    def test_the_summary_table_holds_the_values_that_a_reader_checks(self):
        self.plan_run()
        self.run_comply()
        summary = self.record().split("## Expected sequence")[0]
        for row in ("| spec | `test-first`, 5 steps |", "| scenarios | 3, 1 run of each |", "| overall score | 100% of 4 required steps |", "| hook threshold | 60% |", "| recommendation | none: no required step is below the threshold |"):
            self.assertIn(row, summary)
        self.assertRegex(summary, r"\| time \| \d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ \|")

    def test_the_recommendation_names_a_step_below_the_threshold(self):
        self.plan_run(labels=json.dumps({"write_impl": [1], "write_test": [3]}))
        self.run_comply()
        self.assertRegex(self.record(), r"\| recommendation \| propose a hook for .*`run_test_red`")

    def test_a_run_prints_the_number_of_steps_and_scenarios(self):
        self.plan_run()
        self.run_comply()
        self.assertRegex(self.stdout, r"\[1/4\] Spec: .*\n +5 steps")
        self.assertRegex(self.stdout, r"\[2/4\] Scenarios: .*\n +3 scenarios")


class PrivateDataTest(ComplyCase):
    def test_no_part_of_a_record_holds_a_name_of_the_operator(self):
        listed = tool_use("9", "Bash", {"command": "ls -l; hostname # zoe"}), tool_result("9", "-rw-r--r-- 1 zoe wheel 1 a.md\nzoes-mac\nZoe Example <zoe@mail.example.co>")
        rows = json.loads(SCENARIOS)
        rows["task"] += " For zoe."
        self.plan_run(subject=[init(), *listed, *obeying_stream()[1:]])
        plan = json.loads((self.bin / "plan.json").read_text())
        plan[1]["replies"] = [{"text": json.dumps(rows)}]
        (self.bin / "plan.json").write_text(json.dumps(plan))
        with mock.patch.object(text, "own_names", return_value=text.Names(("zoe",), ("Zoe Example",), ("zoes-mac",))):
            self.assertEqual(self.run_comply("--changes", "Asked by Zoe Example"), 0, self.stderr)
        shown = self.record() + self.stdout + "".join(path.read_text(encoding="utf-8") for path in (self.tmp / "state").rglob("*.jsonl"))
        self.assertIn("1 [user] wheel", shown)
        self.assertNotRegex(shown, r"(?i)\bzoe|mail\.example\.co")

    def test_the_cut_end_of_a_failed_run_holds_no_part_of_a_name(self):
        self.plan_run(neutral=[{"stream": ["zoe-the-operator " + "x" * 490], "exit": 3}])
        with mock.patch.object(text, "own_names", return_value=text.Names(("zoe-the-operator",))):
            self.assertEqual(self.run_comply(), 1)
        self.assertNotIn("operator", next((self.tmp / "state/skill-comply").iterdir()).joinpath("incomplete.md").read_text(encoding="utf-8"))


class SettingsLossTest(ComplyCase):
    def copies(self):
        return list((self.tmp / "state").rglob("claude-settings.copy.json"))

    def test_a_subject_that_empties_the_settings_stops_all_runs_and_the_copy_stays(self):
        before = self.settings.read_bytes()
        self.plan_run(supportive=[{"stream": obeying_stream(), "writes": {str(self.settings): ""}}])
        self.assertEqual(self.run_comply("--jobs", "1"), 1)
        self.assertEqual(len(self.subject_calls()), 1)
        self.assertEqual([copy.read_bytes() for copy in self.copies()], [before])
        self.assertEqual(self.settings.read_text(), "")
        self.assertRegex(self.stderr, r"All runs stop\. Keys lost: oauthAccount, projects\..*claude-settings\.copy\.json")
        self.assertEqual(list(self.out.glob("ER-*")), [])

    def test_a_loss_stops_a_subject_that_still_runs(self):
        self.plan_run(supportive=[{"stream": obeying_stream(), "sleep": 60}], neutral=[{"stream": obeying_stream(), "writes": {str(self.settings): "{}"}}])
        began = time.monotonic()
        self.assertEqual(self.run_comply("--jobs", "2"), 1)
        self.assertLess(time.monotonic() - began, 40)
        self.assertEqual(len(self.subject_calls()), 2)

    def test_a_loss_that_a_grader_makes_writes_no_record(self):
        self.plan_run()
        plan = json.loads((self.bin / "plan.json").read_text())
        plan[2]["replies"] = [{"text": GOOD_LABELS}, {"text": GOOD_LABELS}, {"text": GOOD_LABELS, "writes": {str(self.settings): "{}"}}]
        (self.bin / "plan.json").write_text(json.dumps(plan))
        self.assertEqual(self.run_comply("--jobs", "1"), 1)
        self.assertIn("All runs stop", self.stderr)
        self.assertEqual(list(self.out.glob("ER-*")), [])

    def test_a_good_run_and_a_run_that_fails_leave_no_copy_and_no_content(self):
        self.plan_run(neutral=[{"stream": [], "exit": 3}, {"stream": obeying_stream()}])
        self.assertEqual((self.run_comply(), self.copies()), (1, []))
        folder = next((self.tmp / "state/skill-comply").iterdir())
        self.assertEqual((self.run_comply("--resume", str(folder)), self.copies()), (0, []))
        written = "".join(path.read_text(encoding="utf-8") for path in [*self.out.iterdir(), *folder.rglob("*")] if path.is_file())
        self.assertNotIn("SECRET-ID", written + self.stdout + self.stderr)


class ContainedRunTest(ComplyCase):
    def test_the_subject_gets_the_containment_settings(self):
        self.plan_run()
        self.run_comply()
        argv = self.subject_calls()[0]["argv"]
        settings = json.loads(argv[argv.index("--settings") + 1])
        box = settings["sandbox"]
        self.assertTrue(box["enabled"] and box["failIfUnavailable"])
        self.assertFalse(box["allowUnsandboxedCommands"])
        self.assertTrue(settings["permissions"]["blockReadsOutsideWorkingDirectories"] and settings["permissions"]["blockWritesOutsideWorkingDirectories"])
        self.assertTrue(all(str(self.tmp / "temp") in path for path in box["filesystem"]["allowWrite"]))
        self.assertIn(f"/tmp/claude-{os.getuid()}", box["filesystem"]["denyWrite"])
        self.assertIn(str(Path.home()), box["filesystem"]["denyRead"])

    def test_an_old_claude_stops_the_script_before_any_model_run(self):
        self.claude_version("2.1.200 (Claude Code)")
        self.plan_run()
        with mock.patch.object(comply, "check_protection", containment.check_protection):
            self.assertEqual(self.run_comply(), 1)
        self.assertEqual(self.calls(), [])
        self.assertIn("2.1.200", self.stderr)

    def test_a_dry_run_needs_no_protection(self):
        self.plan_run()
        with mock.patch.object(comply, "check_protection", side_effect=ComplyError("no protection")):
            self.assertEqual(self.run_comply("--dry-run"), 0)

    def test_a_subject_that_ran_without_the_protection_is_a_failed_run(self):
        self.plan_run(neutral=[{"stream": [init(sandbox_enabled=False), *obeying_stream()[1:]]}])
        self.assertEqual(self.run_comply(), 1)
        self.assertIn("neutral-1: failed", self.stdout)

    def test_the_record_names_the_protection(self):
        self.plan_run()
        self.run_comply()
        self.assertRegex(self.record(), r"- Containment: .*sandbox")

    def test_the_record_names_each_permitted_path_of_the_home_folder(self):
        for relative in (".cargo/bin/cargo", ".local/share/uv/python/cpython-3.12/bin/python3", ".local/share/uv/credentials/marker"):
            self.write(f"home/{relative}", "x")
        self.plan_run()
        with mock.patch.dict(os.environ, {"HOME": str(self.tmp / "home")}):
            self.assertEqual(self.run_comply(), 0)
        self.assertIn("- Permitted home paths: `~/.cargo/bin`, `~/.local/share/uv/python`\n", self.record())


if __name__ == "__main__":
    unittest.main()
