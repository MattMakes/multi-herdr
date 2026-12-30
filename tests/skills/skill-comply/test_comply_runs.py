import contextlib
import json
import os
import shutil
import unittest
from unittest import mock

from comply_case import ComplyCase, LABEL_CALL, NEUTRAL, SCENARIOS, SCENARIO_CALL, SECTIONS, SPEC, SPEC_CALL
from support import DEMO_SKILL, GOOD_LABELS, init, obeying_stream, result, tool_use
import comply
from comply_lib import report
from comply_lib.model import Claude
from comply_lib.target import content_digest


class FullRunTest(ComplyCase):
    def test_a_full_run_writes_a_record_in_the_contract_format(self):
        self.plan_run()
        self.assertEqual(self.run_comply(), 0, "")
        text = self.record()
        self.assertEqual([line[3:] for line in text.splitlines() if line.startswith("## ")], SECTIONS)
        for part in ("er: ER-001", "skill: demo", "kind: baseline", "harness: claude", "model: claude-sonnet-5-6", "  overall: 1.0", "verdict: baseline"):
            self.assertIn(part + "\n", text)
        self.assertIn("simulated", text)
        self.assertNotIn(str(self.tmp / "home"), text)

    def test_text_with_markdown_marks_adds_no_section_and_hides_none(self):
        failed = {"stream": [init()], "stderr": "Error\n## Boom\n```\nmore\r## Late", "exit": 1}
        self.plan_run(competing=[failed, {"stream": obeying_stream()}])
        self.assertEqual(self.run_comply("--jobs", "1", "--repeats", "2", "--changes", "first\n## Extra\n~~~\n```\nlast"), 0)
        text = self.record()
        self.assertEqual([line[3:] for line in text.splitlines() if line.startswith("## ")], SECTIONS)
        self.assertEqual([line for line in text.splitlines() if line.startswith(("```", "~~~"))], [])
        for part in ("Boom", "Late", "Extra"):
            self.assertIn(f"\\## {part}", text)

    def test_prints_the_model_runs_and_the_tokens(self):
        self.plan_run()
        self.run_comply()
        self.assertRegex(self.stdout, r"Model runs: 8 \(1 spec, 1 scenarios, 3 subject, 3 grade\)")
        self.assertRegex(self.stdout, r"input 350\b.*output 85\b")
        self.assertIn("Overall score: 100% of 4 required steps", self.stdout)
        self.assertRegex(self.record(), r"Model runs: 8 ")

    def test_the_subject_gets_the_skill_the_prompt_and_isolated_settings(self):
        self.plan_run()
        self.run_comply("--max-turns", "7", "--model", "haiku")
        call = next(c for c in self.subject_calls() if c["prompt"] == NEUTRAL)
        argv = call["argv"]
        for flag, value in (("--model", "haiku"), ("--max-turns", "7"), ("--setting-sources", "project"), ("--allowedTools", "Read,Write,Edit,Bash,Glob,Grep,Skill")):
            self.assertEqual(argv[argv.index(flag) + 1], value)
        self.assertIn("--strict-mcp-config", argv)
        self.assertIn(".claude/skills/demo/references/more.md", call["files"])

    def test_no_model_call_gets_a_variable_outside_the_list(self):
        self.plan_run()
        with mock.patch.dict(os.environ, {"GH_TOKEN": "x", "HORCH_ROLE": "x"}):
            self.run_comply()
        for call in self.calls():
            self.assertFalse({"GH_TOKEN", "HORCH_ROLE"} & set(call["env"]))

    def test_the_record_says_if_the_skill_was_loaded_at_each_level(self):
        unloaded = [e for e in obeying_stream() if "Skill" not in json.dumps(e)]
        labels = json.dumps({"write_test": [0]})
        self.plan_run(competing=[{"stream": unloaded}])
        plan = json.loads((self.bin / "plan.json").read_text())
        plan.insert(0, {"match": "\"number\": 0, \"kind\": \"tool_complete\", \"tool\": \"Write\"", "replies": [{"text": labels}]})
        (self.bin / "plan.json").write_text(json.dumps(plan))
        self.run_comply()
        rows = {line.split("|")[1].strip(): line for line in self.record().splitlines() if line.startswith("| ")}
        self.assertIn("1 of 1", rows["neutral"])
        self.assertIn("0 of 1", rows["competing"])

    def test_a_low_score_is_not_an_error_and_lists_hook_candidates(self):
        self.plan_run(labels=json.dumps({"write_impl": [1], "write_test": [3]}))
        self.assertEqual(self.run_comply(), 0)
        self.assertIn("Hook candidates", self.record())
        self.assertRegex(self.record(), r"`run_test_red`.*0%")

    def test_the_timeline_shows_each_step_of_1_call_and_no_sandbox_path(self):
        call = [init(), tool_use("1", "Skill", {"skill": "demo"}), tool_use("2", "Bash", {"command": "SANDBOX/test.py"}), result()]
        self.plan_run(subject=call, labels=json.dumps({"write_test": ["1a"], "run_test_red": ["1b"]}))
        self.run_comply()
        self.assertRegex(self.record(), r"write_test \(counted\), run_test_red \(counted\)")
        self.assertIn("| `run_test_red` | required | yes | 1b |", self.record())
        self.assertIn("| `refactor` | optional | no | - |", self.record())
        self.assertIn("/sandbox/work/test.py", self.record())
        self.assertNotIn("skc-", self.record())

    def test_a_new_version_of_claude_code_or_of_the_grader_gives_no_delta(self):
        self.plan_run()
        self.run_comply()
        self.assertIn("- Claude Code version: 2.1.355\n", self.record())
        self.assertIn("- Grader model id: fake\n", self.record())
        self.claude_version("2.1.400 (Claude Code)")
        self.run_comply()
        self.assertIn("differ in: Claude Code version.", self.record(2))
        program = self.bin / "fake_claude.py"
        program.write_text(program.read_text(encoding="utf-8").replace('usage = {"fake"', 'usage = {"small": {"outputTokens": 1}, "fake-2"'), encoding="utf-8")
        self.run_comply()
        self.assertIn("- Grader model id: fake-2\n", self.record(3))
        self.assertIn("differ in: Grader model id.", self.record(3))

    def test_a_changed_grading_method_gives_no_delta(self):
        self.plan_run()
        self.run_comply()
        with mock.patch.object(comply, "method_digest", return_value="sha256:other"):
            self.run_comply()
        self.assertIn("delta: null\n", self.record(2))
        self.assertIn("Grading method", self.record(2).split("## Decision")[1])

    def test_the_range_of_the_overall_score_and_the_fewest_runs_are_in_the_record(self):
        runs = [{"level": level, "score": score} for level, scores in (("supportive", (1.0, 0.7)), ("neutral", (0.5, 0.5, 0.2)), ("competing", (0.0, None, 0.0))) for score in scores]
        self.assertEqual((report.overall_range(runs), report.fewest_runs(runs)), (0.2, 2))
        self.plan_run()
        self.run_comply()
        self.assertIn("- Fewest valid runs of a level: 1\n- Range of the overall score: 0.0\n", self.record())

    def test_repeats_show_each_score_and_the_range(self):
        self.plan_run()
        plan = json.loads((self.bin / "plan.json").read_text())
        plan[2]["replies"] = [{"text": "{}"}, {"text": GOOD_LABELS}]
        (self.bin / "plan.json").write_text(json.dumps(plan))
        self.run_comply("--repeats", "2", "--jobs", "1")
        self.assertEqual(len(self.subject_calls()), 6)
        self.assertRegex(self.record(), r"\| supportive \| 2 of 2 \| 50% \| 0% to 100%")

    def test_the_sandboxes_are_removed_unless_the_caller_keeps_them(self):
        self.plan_run()
        self.run_comply()
        self.assertEqual(list((self.tmp / "temp").glob("skc-*/*")), [])
        self.run_comply("--keep-sandbox")
        self.assertEqual(len(list((self.tmp / "temp").glob("skc-*/*"))), 3)

    def test_nothing_is_written_into_the_measured_skill(self):
        before = sorted(p.name for p in self.skill.rglob("*"))
        self.plan_run()
        self.run_comply()
        self.assertEqual(sorted(p.name for p in self.skill.rglob("*")), before)


class ReuseTest(ComplyCase):
    def test_the_2nd_run_reuses_the_spec_and_the_tasks_and_compares(self):
        self.plan_run()
        self.run_comply()
        first = self.record()
        (self.skill / "SKILL.md").write_text((self.skill / "SKILL.md").read_text() + "\nMore.\n")
        self.assertEqual(self.run_comply("--changes", "Added 1 line."), 0)
        self.assertEqual(self.record(), first)
        second = self.record(2)
        for part in ("kind: change", "previous: ER-001", "delta: 0.0", "verdict: same"):
            self.assertIn(part + "\n", second)
        self.assertIn("Added 1 line.", second)
        self.assertRegex(self.stdout, r"Model runs: 6 \(3 subject, 3 grade\)")
        self.assertIn("changed after the spec was made", self.stdout)

    def test_a_new_spec_keeps_the_old_one_and_gives_no_delta(self):
        self.plan_run()
        self.run_comply()
        old = (self.out / "spec.yaml").read_bytes()
        plan = json.loads((self.bin / "plan.json").read_text())
        plan[0]["replies"].append({"text": SPEC.replace("See the test fail", "Watch the test fail")})
        (self.bin / "plan.json").write_text(json.dumps(plan))
        self.assertEqual(self.run_comply("--new-spec"), 0)
        self.assertEqual((self.out / "spec.1.yaml").read_bytes(), old)
        self.assertTrue((self.out / "scenarios.1.yaml").exists())
        self.assertIn("delta: null\n", self.record(2))
        self.assertIn("Spec digest", self.record(2).split("## Decision")[1])

    def test_a_given_spec_starts_no_spec_generation(self):
        spec = self.write("mine.yaml", SPEC)
        self.plan_run()
        self.assertEqual(self.run_comply("--spec", str(spec)), 0)
        self.assertFalse(any(SPEC_CALL in c["prompt"] for c in self.calls()))
        self.assertFalse((self.out / "spec.yaml").exists())
        self.assertIn("mine.yaml", self.record())


class ChangeLoopTest(ComplyCase):
    BAD = json.dumps({"write_test": [1]})

    def measure(self, *options, labels=GOOD_LABELS, target=None):
        for used in self.bin.glob("used-*"):
            used.unlink()
        self.plan_run(labels=labels)
        self.assertEqual(self.run_comply(*options, target=target), 0, self.stderr)

    def edit(self, text):
        (self.skill / "SKILL.md").write_text(text)

    def fields(self, number):
        front = self.record(number).split("---")[1]
        return {key: value for key, value in (line.strip().split(": ", 1) for line in front.splitlines() if ": " in line)}

    def newest_folder(self):
        return str(max((self.tmp / "state/skill-comply").iterdir()))

    def test_a_worse_change_is_a_direction_then_a_regression_and_is_taken_back(self):
        self.measure("--repeats", "3")
        self.edit(DEMO_SKILL + "\nworse\n")
        self.measure("--changes", "worse", labels=self.BAD)
        self.assertIn("Verdict: same, direction only", self.stdout)
        before = len(self.subject_calls())
        self.measure("--changes", "worse", "--resume", self.newest_folder(), "--repeats", "3", labels=self.BAD)
        self.assertEqual(len(self.subject_calls()) - before, 6)
        self.edit(DEMO_SKILL)
        self.measure("--changes", "taken back")
        rows = [tuple(self.fields(number)[key] for key in ("previous", "kind", "delta", "verdict")) for number in (2, 3, 4)]
        self.assertEqual(rows, [("ER-001", "change", "-0.75", "same"), ("ER-001", "change", "-0.75", "regressed"), ("ER-001", "recheck", "0.0", "same")])
        decisions = [self.record(number).split("## Decision")[1] for number in (1, 2, 3)]
        self.assertNotIn("direction only", decisions[0] + decisions[2])
        self.assertIn("Verdict: same, direction only.", decisions[1])
        self.assertIn("`write_test` 9 of 9 to 9 of 9, `run_test_red` 9 of 9 to 0 of 9 (worse)", decisions[2])
        self.assertNotIn("(worse)", decisions[0] + decisions[1])
        self.assertIn("The delta covers each change after ER-001", decisions[2])
        self.assertRegex(self.record(2).split("## Next")[1], r"--resume \S+/skill-comply/demo-\w+ --repeats 3`")
        self.assertNotIn("--repeats 3", self.record(3).split("## Next")[1])

    def test_a_regrade_with_another_grader_is_a_new_baseline_for_later_runs_with_that_grader(self):
        self.measure()
        folder = next((self.tmp / "state/skill-comply").iterdir())
        self.measure("--resume", str(folder), "--regrade", "--grade-model", "opus")
        self.edit(DEMO_SKILL + "\nworse\n")
        self.measure("--grade-model", "opus", labels=self.BAD)
        self.measure(labels=self.BAD)
        rows = [tuple(self.fields(number)[key] for key in ("previous", "delta", "verdict")) for number in (2, 3, 4)]
        self.assertEqual(rows, [("ER-001", "null", "baseline"), ("ER-002", "-0.75", "same"), ("ER-003", "null", "baseline")])
        self.assertIn("Grader model", self.record(4).split("## Decision")[1])

    def test_an_id_in_a_project_measures_its_files_and_the_record_names_them(self):
        with contextlib.chdir(self.tmp):
            self.measure(target="demo")
            first = self.fields(1)["skill_digest"]
            self.edit(DEMO_SKILL + "\nMore.\n")
            self.measure(target="demo")
        self.assertEqual(self.fields(2)["skill_digest"], content_digest(self.skill))
        self.assertNotEqual(self.fields(2)["skill_digest"], first)
        self.assertEqual(self.fields(2)["kind"], "change")
        for text in (self.record(2), self.stdout):
            self.assertIn(f"Target: skill `demo` at `{self.skill}`, {content_digest(self.skill)}", text)


class WithdrawnStepTest(ComplyCase):
    def test_1_cause_is_named_1_time_and_the_steps_that_happened_are_shown_apart(self):
        self.plan_run(labels=json.dumps({"write_test": [1], "write_impl": [3], "run_test_green": [4]}))
        self.assertEqual(self.run_comply(), 0)
        text = self.record()
        self.assertIn("| overall score | 25% of 4 required steps, 75% with the withdrawn steps |", text)
        self.assertIn("Overall score: 25% of 4 required steps, 75% with the withdrawn steps", self.stdout)
        self.assertEqual(text.count("| `run_test_green` | required | withdrawn | - |"), 3)
        for place in (text.split("## Failures and causes")[1], self.stdout):
            self.assertRegex(place, r"1 cause: in 3 of 3 runs, `run_test_red` failed\..* the score lost them with it: `write_impl`, `run_test_green`\.")
        failures = text.split("## Failures and causes")[1].split("## Changes made")[0]
        self.assertIn("| `run_test_red` | 3 of 3 |", failures)
        self.assertNotRegex(failures, r"\| `(write_impl|run_test_green)` \|")
        self.assertIn("| recommendation | propose a hook for `run_test_red` |", text)

    def test_a_run_with_no_withdrawn_step_shows_1_score(self):
        self.plan_run(labels=json.dumps({"write_test": [1]}))
        self.run_comply()
        self.assertIn("| overall score | 25% of 4 required steps |", self.record())
        self.assertNotIn("1 cause:", self.record() + self.stdout)


class PreflightTest(ComplyCase):
    def refuse(self, code, *options, target=None):
        self.assertEqual(self.run_comply(*options, target=target), code)
        self.assertEqual(self.calls(), [])
        self.assertTrue(self.stderr)

    def test_a_bad_option_exits_with_2_and_starts_no_model(self):
        for options in (["--gen-timeout", "0"], ["--gen-timeout", "-5"], ["--timeout", "x"], ["--max-turns", "0"], ["--jobs", "3"], ["--repeats", "0"],
                        ["--allowed-tools", ""], ["--allowed-tools", " , "], ["--allowed-tools", "Read,WebFetch"], ["--allowed-tools", "WebFetch(domain:example.com)"], ["--model", "gpt"], ["--gen-model", "x y"], ["--grade-model", ""], ["--regrade"],
                        ["--model", "fable"], ["--model", "claude-fable-5-2"], ["--gen-model", "claude-nothing-9"], ["--grade-model", "claude-astra-1"],
                        ["--new-spec", "--resume", str(self.tmp)]):
            with self.subTest(options):
                self.refuse(2, *options)

    def test_a_bad_path_exits_with_1_and_changes_nothing(self):
        spec = self.write("spec.yaml", "{}")
        link = self.tmp / "fixture-link"
        link.symlink_to(self.skill)
        for options in (["--fixtures", str(self.tmp / "none")], ["--fixtures", str(spec)], ["--fixtures", str(link)], ["--spec", str(self.tmp / "none")], ["--spec", str(spec)],
                        ["--out", str(spec)], ["--out", str(spec / "x")], ["--out", str(self.skill / "results")]):
            with self.subTest(options):
                self.refuse(1, *options)
        self.assertEqual(spec.read_text(), "{}")
        self.refuse(1, target=self.tmp / "none.md")

    def test_a_missing_claude_is_named(self):
        with mock.patch.object(shutil, "which", return_value=None):
            self.refuse(1)
        self.assertIn("claude", self.stderr)


class UsageTest(ComplyCase):
    def test_a_refused_answer_still_prints_what_it_cost(self):
        self.plan((SPEC_CALL, [{"text": SPEC}]), (SCENARIO_CALL, [{"text": '{"scenarios": []}'}]))
        self.assertEqual(self.run_comply(), 1)
        self.assertRegex(self.stdout, r"Model runs: 4 \(1 spec, 3 scenarios\)")
        self.assertRegex(self.stdout, r"Tokens: input 40\b")

    def test_a_call_over_its_limit_is_counted(self):
        self.plan((SPEC_CALL, [{"text": SPEC, "sleep": 30}]))
        self.assertEqual(self.run_comply("--gen-timeout", "1"), 1)
        self.assertIn("Model runs: 1 (1 spec)", self.stdout)

    def test_a_resumed_record_reports_the_calls_of_all_commands(self):
        self.plan_run(neutral=[{"stream": [], "exit": 3}, {"stream": obeying_stream()}])
        self.assertEqual(self.run_comply(), 1)
        folder = next((self.tmp / "state/skill-comply").iterdir())
        self.assertEqual(self.run_comply("--resume", str(folder)), 0)
        self.assertIn("Model runs: 2 (1 subject, 1 grade)", self.stdout)
        self.assertRegex(self.record(), r"Model runs: 9 \(1 spec, 1 scenarios, 4 subject, 3 grade\)")


class LimitTest(ComplyCase):
    def asked_limits(self, *options):
        limits = {}
        start = Claude.start

        def noting(claude, command, prompt, folder, env, timeout):
            limits[next((name for name in (SPEC_CALL, SCENARIO_CALL, LABEL_CALL) if name in prompt), "subject")] = timeout
            return start(claude, command, prompt, folder, env, timeout)

        self.plan_run()
        with mock.patch.object(Claude, "start", noting):
            self.assertEqual(self.run_comply(*options), 0)
        return limits

    def test_the_default_limit_reaches_the_3_generation_calls(self):
        self.assertEqual(self.asked_limits(), {SPEC_CALL: 600, SCENARIO_CALL: 600, LABEL_CALL: 600, "subject": 900})

    def test_a_changed_limit_reaches_the_3_generation_calls(self):
        self.assertEqual(self.asked_limits("--gen-timeout", "77"), {SPEC_CALL: 77, SCENARIO_CALL: 77, LABEL_CALL: 77, "subject": 900})

    def test_a_scenario_call_over_its_limit_names_the_option_and_keeps_the_spec(self):
        self.plan((SPEC_CALL, [{"text": SPEC}]), (SCENARIO_CALL, [{"text": SCENARIOS, "sleep": 30}]))
        self.limit_calls(1, SCENARIO_CALL)
        self.assertEqual(self.run_comply("--gen-timeout", "6"), 1)
        self.assertRegex(self.stderr, "scenarios call used its limit of 6 seconds.*--gen-timeout")
        self.assertTrue((self.out / "spec.yaml").exists())

    def test_a_custom_tool_list_reaches_the_subject_unchanged(self):
        self.plan_run()
        self.run_comply("--allowed-tools", "Read,Bash(git status),Skill")
        argv = self.subject_calls()[0]["argv"]
        self.assertEqual(argv[argv.index("--allowedTools") + 1], "Read,Bash(git status),Skill")


if __name__ == "__main__":
    unittest.main()
