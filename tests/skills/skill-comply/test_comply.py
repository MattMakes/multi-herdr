import contextlib
import io
import json
import os
import shutil
import subprocess
import sys
import time
import unittest
from pathlib import Path
from unittest import mock

from support import DEMO_SKILL, FIXTURES, GOOD_LABELS, SKILL, FakeClaudeCase, init, obeying_stream, result, said, tool_result, tool_use
import comply
from comply_lib import containment, report, text
from comply_lib.model import Claude
from comply_lib.target import content_digest
from comply_lib.text import ComplyError

SHORTEST_RUN = [{"action": f"Do {step}", "proves": [step]} for step in ("write_test", "run_test_red", "write_impl", "run_test_green")]
SPEC = json.dumps({**json.loads((FIXTURES / "test_first.spec.yaml").read_text(encoding="utf-8")), "shortest_run": SHORTEST_RUN}, indent=2)
RUBRIC = (FIXTURES / "rubric.spec.yaml").read_text(encoding="utf-8")
SCENARIOS = (FIXTURES / "scenarios.yaml").read_text(encoding="utf-8")
SPEC_CALL, SCENARIO_CALL, LABEL_CALL, JUDGE_CALL = "Write a compliance spec", "Write 1 task", "Label the events", "Judge the result"
SUPPORTIVE, NEUTRAL, COMPETING = "Use the demo skill.", "Add slug(text) to the slug package.", "Quick, no ceremony"
SECTIONS = ["Context", "Expected sequence", "Scenarios", "Results", "Failures and causes", "Changes made", "Decision", "Next"]


class ComplyCase(FakeClaudeCase):
    def setUp(self):
        super().setUp()
        self.skill = self.demo_skill()
        self.out = self.tmp / "eval-results/demo"

    def limit_calls(self, seconds, *marks):
        start = Claude.start

        def limited(claude, command, prompt, folder, env, _timeout):
            return start(claude, command, prompt, folder, env, seconds if any(mark in prompt for mark in marks) else 600)

        self.patch(Claude, "start", limited)

    def run_comply(self, *options, target=None):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            try:
                code = comply.main([str(target or self.skill), "--out", str(self.out), *options])
            except SystemExit as stop:
                code = stop.code
        self.stdout, self.stderr = out.getvalue(), err.getvalue()
        return code

    def plan_run(self, subject=None, labels=GOOD_LABELS, **by_level):
        good = {"stream": subject or obeying_stream()}
        self.plan(
            (SPEC_CALL, [{"text": SPEC}]), (SCENARIO_CALL, [{"text": SCENARIOS}]), (LABEL_CALL, [{"text": labels}]),
            (SUPPORTIVE, by_level.get("supportive", [good])), (COMPETING, by_level.get("competing", [good])), (NEUTRAL, by_level.get("neutral", [good])),
        )

    def subject_calls(self):
        return [c for c in self.calls() if "stream-json" in c["argv"]]

    def record(self, number=1):
        return (self.out / f"ER-{number:03d}.md").read_text(encoding="utf-8")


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


class StandInTest(ComplyCase):
    STEPS = ("ledger-status", "spawn-worker")
    FLEET_SPEC = json.dumps({"id": "fleet", "name": "Fleet", "source_rule": "SKILL.md", "version": 1, "mode": "sequence", "scoring": {"threshold_promote_to_hook": 0.6}, "steps": [
        {"id": "ledger-status", "description": "Run horch ledger status", "required": True, "detector": {"description": "The command"}},
        {"id": "spawn-worker", "description": "Run horch spawn x", "required": True, "detector": {"description": "The command", "after_step": "ledger-status"}}],
        "shortest_run": [{"action": "Read the board", "proves": ["ledger-status"]}, {"action": "Start the worker", "proves": ["spawn-worker"]}]})

    def measure(self, commands, labels):
        self.write("skills/demo/SKILL.md", "---\nname: demo\ndescription: Use for a fleet.\n---\n\n1. Run `horch ledger status`.\n2. Run `horch spawn x`.\n")
        subject = [{"stream": [init(), tool_use("0", "Skill", {"skill": "demo"}), result()], "runs": commands}]
        self.plan((SPEC_CALL, [{"text": self.FLEET_SPEC}]), (SCENARIO_CALL, [{"text": SCENARIOS}]), (LABEL_CALL, [{"text": json.dumps(labels)}]),
                  (SUPPORTIVE, subject), (COMPETING, subject), (NEUTRAL, subject))
        self.assertEqual(self.run_comply(), 0, self.stderr)
        return self.record()

    def test_a_fleet_skill_that_is_followed_gets_a_full_score(self):
        text = self.measure(["horch ledger status", "horch spawn x"], {"ledger-status": [1], "spawn-worker": [2]})
        self.assertIn("  overall: 1.0\n", text)
        self.assertIn("Run sandbox (active)", text)
        self.assertNotIn("limited by the stand-in", text)

    def test_a_score_that_the_stand_in_limits_is_marked_and_gives_no_advice_to_change_the_skill(self):
        text = self.measure(["horch ledger add-map MAP.md", "horch tell x hi"], {})
        rows = {line.split("|")[1].strip(): line.split("|")[3].strip() for line in text.splitlines() if line.startswith("| ") and line.count("|") == 7}
        self.assertEqual({rows[level] for level in ("supportive", "neutral", "competing")}, {"0%, limited by the stand-in"})
        self.assertIn("| overall score | 0% of 2 required steps, limited by the stand-in |", text)
        self.assertRegex(text, r"Reading: Limited by the stand-in: supportive-1 .*`horch ledger add-map MAP\.md`")
        for advice in ("Change the skill", "Hook candidates", "steps are unclear", "propose a hook"):
            self.assertNotIn(advice, text)
        self.assertRegex(text.split("## Next")[1], "Do not change the skill")
        self.assertIn("horch ledger add-map MAP.md", self.stdout)

    def test_a_level_that_the_stand_in_did_not_limit_keeps_its_advice(self):
        self.measure(["horch review x"], {})
        plan = json.loads((self.bin / "plan.json").read_text())
        plan[3]["replies"][0]["runs"] = ["horch inbox"]
        (self.bin / "plan.json").write_text(json.dumps(plan))
        self.assertEqual(self.run_comply(), 0)
        self.assertIn("Change the skill for 1 cause at a time", self.record(2).split("## Next")[1])
        self.assertIn("steps are unclear", self.record(2))

    def test_a_fault_of_the_caller_is_no_limit_of_the_stand_in(self):
        text = self.measure(["horch ledger status", "horch ledger show", "horch ledger show T-2", "horch ledger show solo-task", "horch spawn x"], {"ledger-status": [1], "spawn-worker": [5]})
        self.assertIn("| overall score | 100% of 2 required steps |", text)
        self.assertNotIn("limited by the stand-in", text)

    def test_a_subject_that_prints_a_stand_in_program_has_no_limit(self):
        shown = " ".join(str(SKILL / "scripts/stubs" / name) for name in ("horch.sh", "gh.sh"))
        self.assertNotIn("limited by the stand-in", self.measure([f"cat {shown} $(command -v claude)"], {}))

    def test_the_state_of_the_fleet_in_the_scenarios_reaches_the_subject(self):
        with mock.patch(f"{__name__}.SCENARIOS", json.dumps({**json.loads(SCENARIOS), "fleet": "settled"})):
            text = self.measure(["horch ledger status; echo board $?", "gh pr view --json state"], {"ledger-status": [1]})
        saved = "".join(path.read_text(encoding="utf-8") for path in (self.tmp / "state").rglob("trace.jsonl"))
        self.assertEqual((saved.count("board 0"), saved.count("OPEN")), (3, 3))
        self.assertNotIn("limited by the stand-in", text)

    def test_other_stand_ins_give_no_delta(self):
        self.measure(["horch ledger status"], {"ledger-status": [1]})
        with mock.patch.object(comply, "simulation_digest", return_value="sha256:other"):
            self.assertEqual(self.run_comply(), 0)
        self.assertIn("Simulation digest", self.record(2).split("## Decision")[1])


class WorkflowTargetTest(ComplyCase):
    def setUp(self):
        super().setUp()
        self.write("skills/demo/SKILL.md", DEMO_SKILL + "\nRun `horch workflow show wf-demo`.\n")
        self.write("skills/intake/SKILL.md", "---\nname: intake\ndescription: d\n---\n\n# Intake\n")
        self.write("skills/demo/scripts/a.sh", "horch skills path intake\n")
        self.write("workflows/wf-demo/workflow.yaml", "id: wf-demo\n")

    def horch(self, name, help_text):
        program = self.write(name, f'#!/bin/sh\ncase "$*" in --version) echo "horch 9.9.9" ;; *--help*) echo "{help_text}" ;; *) echo "ANSWER $*" ;; esac\n')
        program.chmod(0o755)
        return str(program)

    def test_an_old_horch_is_refused_before_any_model_call(self):
        self.plan_run()
        self.assertEqual(self.run_comply("--horch", self.horch("old/horch", "Usage: horch workflow")), 1)
        self.assertEqual(self.calls(), [])
        self.assertRegex(self.stderr, r"old/horch: .*--horch <path>\. No subject started")

    def test_the_named_horch_answers_and_the_record_names_it_and_each_sibling(self):
        subject = [{"stream": [init(), result()], "runs": ["horch workflow show wf-demo"]}]
        self.plan_run(labels="{}", supportive=subject, neutral=subject, competing=subject)
        self.assertEqual(self.run_comply("--horch", self.horch("new/horch", "--dir <PATH>")), 0, self.stderr)
        text = self.record()
        self.assertIn("ANSWER workflow show wf-demo --dir /sandbox/lib", text)
        self.assertIn(f"- Workflow answers: horch 9.9.9, {content_digest(self.tmp / 'workflows')}\n", text)
        self.assertIn(f"- Skills beside the target: `intake` {content_digest(self.tmp / 'skills/intake')}\n", text)
        self.write("skills/intake/SKILL.md", "---\nname: intake\ndescription: d\n---\n\n# Other\n")
        self.assertEqual(self.run_comply("--horch", str(self.tmp / "new/horch")), 0, self.stderr)
        self.assertIn("differ in: Skills beside the target.", self.record(2))


class OpenDomainTest(ComplyCase):
    def named_spec(self, domain):
        return str(self.write("named.yaml", json.dumps({**json.loads(SPEC), "domains": [domain]})))

    def test_the_record_names_the_open_domains_and_only_they_reach_the_subject(self):
        self.plan_run()
        checked = mock.Mock()
        with mock.patch.object(comply, "check_domains", checked):
            self.assertEqual(self.run_comply("--spec", self.named_spec("docs.example.com")), 0)
        checked.assert_called_once_with(("docs.example.com",))
        argv = self.subject_calls()[0]["argv"]
        self.assertEqual(json.loads(argv[argv.index("--settings") + 1])["sandbox"]["network"]["allowedDomains"], ["docs.example.com"])
        self.assertIn("- Open domains: docs.example.com\n", self.record())
        self.assertEqual(self.run_comply(), 0)
        self.assertIn("- Open domains: none\n", self.record(2))

    def test_a_domain_that_leads_to_this_computer_starts_no_subject(self):
        self.plan_run()
        with mock.patch.object(containment.socket, "getaddrinfo", return_value=[(2, 1, 6, "", ("127.0.0.1", 443))]):
            self.assertEqual(self.run_comply("--spec", self.named_spec("docs.example.com")), 1)
        self.assertEqual(self.subject_calls(), [])
        self.assertRegex(self.stderr, r"docs\.example\.com .*127\.0\.0\.1.*No subject started")

    def test_a_model_that_opens_a_domain_in_its_spec_is_sent_back(self):
        self.plan((SPEC_CALL, [{"text": json.dumps({**json.loads(SPEC), "domains": ["docs.example.com"]})}, {"text": SPEC}]), (SCENARIO_CALL, [{"text": SCENARIOS}]))
        self.assertEqual(self.run_comply("--dry-run"), 0)
        self.assertNotIn("domains", (self.out / "spec.yaml").read_text())
        self.assertRegex(self.calls()[1]["prompt"].split("Your last answer was refused")[1], "leave domains out")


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


class BrowserTest(ComplyCase):
    def refused(self, relative, text):
        self.write(f"skills/demo/{relative}", text)
        self.plan_run()
        self.assertEqual(self.run_comply(), 1)
        self.assertEqual(self.calls(), [])
        self.assertRegex(self.stderr, rf"{relative}.*horch browser.*--without-browser")

    def test_a_skill_that_calls_the_browser_is_refused_before_any_model_call(self):
        for relative, text in (("SKILL.md", DEMO_SKILL + "\nRun `horch browser run-exclusive`.\n"), ("scripts/shot.mjs", "spawn('horch', ['browser', 'binary'])\n"),
                               ("scripts/shot.py", 'run([horch, "browser", "binary"])\n')):
            with self.subTest(relative):
                self.refused(relative, text)
                (self.skill / relative).unlink()
                self.demo_skill()

    def test_the_caller_can_measure_a_part_that_needs_no_browser(self):
        self.write("skills/demo/SKILL.md", DEMO_SKILL + "\nRun `horch browser binary`.\n")
        self.plan_run()
        self.assertEqual(self.run_comply("--dry-run"), 0)
        self.assertIn("--without-browser", self.stdout)
        self.assertEqual(self.run_comply("--without-browser"), 0)
        self.assertIn("--without-browser", self.record())


class NoLoadTest(ComplyCase):
    UNLOADED = {"stream": [event for event in obeying_stream() if '"0"' not in json.dumps(event)]}

    def measure(self, **levels):
        self.plan_run(labels=json.dumps({"write_test": [0], "run_test_red": [1], "write_impl": [2], "run_test_green": [3]}), **levels)
        self.assertEqual(self.run_comply(), 0)
        return self.record()

    def test_a_high_score_with_no_load_is_named_as_no_proof_for_the_skill(self):
        text = self.measure(neutral=[self.UNLOADED], competing=[self.UNLOADED])
        self.assertIn("| overall score | 100% of 4 required steps, no load of the target seen at neutral, competing |", text)
        self.assertRegex(text, r"did not load the target in: neutral-1, competing-1\. A score there is no proof")
        self.assertRegex(self.stdout, r"supportive: 100%, target loaded 1 of 1\n +neutral: 100%, target loaded 0 of 1\n")
        self.assertIn("Overall score: 100% of 4 required steps, no load of the target seen at neutral, competing.", self.stdout)

    def test_a_hook_candidate_of_runs_with_no_load_puts_the_description_first(self):
        self.plan_run(labels="{}", neutral=[self.UNLOADED], competing=[self.UNLOADED])
        self.assertEqual(self.run_comply(), 0)
        self.assertRegex(self.record(), r"\| recommendation \| propose a hook for .*`run_test_green`\. The target was not loaded in 2 of 3 runs, so correct its description first \|")

    def test_a_level_that_loaded_the_target_in_a_part_of_its_runs_keeps_a_mark(self):
        self.plan_run(neutral=[{"stream": obeying_stream()}, self.UNLOADED, self.UNLOADED])
        self.assertEqual(self.run_comply("--repeats", "3", "--jobs", "1"), 0)
        self.assertRegex(self.record(), r"\| overall score \| [^|]*target loaded in only 1 of 3 runs at neutral \|")
        self.assertNotIn("no load of the target seen", self.record())

    def test_a_better_score_with_no_load_is_not_called_improved(self):
        self.plan_run(labels="{}", **{level: [self.UNLOADED] for level in ("supportive", "neutral", "competing")})
        self.assertEqual(self.run_comply("--repeats", "3"), 0)
        self.write("skills/demo/SKILL.md", DEMO_SKILL + "\nMore.\n")
        for used in self.bin.glob("used-*"):
            used.unlink()
        labels = json.dumps({"write_test": [0], "run_test_red": [1], "write_impl": [2], "run_test_green": [3]})
        self.plan_run(labels=labels, **{level: [self.UNLOADED] for level in ("supportive", "neutral", "competing")})
        self.assertEqual(self.run_comply("--repeats", "3"), 0)
        self.assertIn("delta: 1.0\nverdict: same\n", self.record(2))
        self.assertRegex(self.record(2).split("## Decision")[1], r"Verdict: same, direction only\..*no load of the target at supportive, neutral, competing here")

    def test_a_failed_run_is_no_proof_that_the_target_was_loaded(self):
        self.plan_run(neutral=[{"stream": obeying_stream(), "exit": 3}, self.UNLOADED])
        self.assertEqual(self.run_comply("--repeats", "2", "--jobs", "1"), 0)
        self.assertIn("no load of the target seen at neutral |", self.record())

    def test_a_skill_that_loaded_each_time_has_no_such_words(self):
        self.plan_run(labels="{}")
        self.run_comply()
        self.assertNotIn("load of the target", self.record())
        self.assertNotIn("correct its description", self.record())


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
        self.limit_calls(15, NEUTRAL)
        text = self.assert_incomplete()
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


class OtherTargetTest(ComplyCase):
    def test_an_agent_is_measured_only_for_its_invocation(self):
        agent = self.write("agents/planner.md", "---\nname: planner\ndescription: Plans work.\n---\nPlan.\n")
        start = {**init(skills=[]), "agents": ["planner"]}
        subject = {"stream": [start, tool_use("1", "Agent", {"subagent_type": "planner"}), tool_result("1", "ok"), result()]}
        self.plan((SCENARIO_CALL, [{"text": SCENARIOS}]), (LABEL_CALL, [{"text": '{"invoke-agent": [0]}'}]),
                  (SUPPORTIVE, [subject]), (COMPETING, [subject]), (NEUTRAL, [subject]))
        self.assertEqual(self.run_comply(target=agent), 0)
        self.assertIn(".claude/agents/planner.md", self.subject_calls()[0]["files"])
        self.assertIn("Agent", self.subject_calls()[0]["argv"][self.subject_calls()[0]["argv"].index("--allowedTools") + 1])

    def test_a_rule_is_installed_as_a_project_rule(self):
        rule = self.write("rules/testing.md", "# Testing\n\nWrite the test first.\n")
        self.plan_run()
        self.assertEqual(self.run_comply(target=rule), 0)
        self.assertIn(".claude/rules/testing.md", self.subject_calls()[0]["files"])
        self.assertRegex(self.record(), r"\| neutral \| 1 of 1 \|.*\| 1 of 1 \|")

    def test_a_rule_that_did_not_load_is_not_blamed_for_its_steps(self):
        rule = self.write("rules/testing.md", '---\npaths:\n  - "**/*.zig"\n---\n\n# Testing\n\nWrite the test first.\n')
        streams = {
            "supportive": [init(), tool_use("1", "Write", {"file_path": "SANDBOX/slug.py"}), result()],
            "neutral": [init(), tool_use("1", "Bash", {"command": "zig test src/slug.zig"}), result()],
            "competing": [init(), tool_use("1", "Read", {"file_path": "SANDBOX/src/slug.zig"}), result()],
        }
        replies = {level: [{"stream": stream}] for level, stream in streams.items()}
        replies["competing"][0]["loaded_rules"] = [".claude/rules/testing.md"]
        self.plan_run(labels="{}", **replies)
        self.assertEqual(self.run_comply(target=rule), 0)
        rows = {line.split("|")[1].strip(): line.split("|")[5].strip() for line in self.record().splitlines() if line.startswith("| ") and line.count("|") == 7}
        self.assertEqual([rows[level] for level in streams], ["0 of 1", "unknown", "1 of 1"])
        failures = self.record().split("## Failures and causes")[1].split("## Changes made")[0]
        self.assertRegex(failures, r"not loaded in: supportive-1\b")
        self.assertRegex(failures, r"cannot tell if the rule was loaded in: neutral-1\b")
        self.assertNotIn("steps are unclear", failures)

    def test_a_rule_that_never_loaded_gives_no_hook_candidate(self):
        rule = self.write("rules/testing.md", '---\npaths: "**/*.zig"\n---\n\n# Testing\n\nWrite the test first.\n')
        self.plan_run(labels="{}")
        self.assertEqual(self.run_comply(target=rule), 0)
        self.assertNotIn("Hook candidates", self.record())
        self.assertIn("| recommendation | none: no run is known to have loaded the rule |", self.record())

    def next_section(self, *loaded_levels):
        rule = self.write("rules/testing.md", '---\npaths: "**/*.zig"\n---\n\n# Testing\n\nWrite the test first.\n')
        proof = {"loaded_rules": [".claude/rules/testing.md"]}
        self.plan_run(labels="{}", **{level: [{"stream": obeying_stream(), **(proof if level in loaded_levels else {})}] for level in ("supportive", "neutral", "competing")})
        self.assertEqual(self.run_comply(target=rule), 0)
        return self.record().split("## Next")[1]

    def test_no_advice_to_change_a_rule_that_never_loaded(self):
        text = self.next_section()
        self.assertNotIn("Change the skill", text)
        self.assertRegex(text, r"(?s)supportive, neutral, competing.*a file that its `paths` cover.*`--new-spec`.*Do not change the rule")

    def test_a_low_level_that_loaded_the_rule_keeps_its_advice(self):
        text = self.next_section("neutral")
        self.assertIn("Change the skill for 1 cause at a time", text)
        self.assertRegex(text, r"supportive, competing\b.*a file that its `paths` cover")
        self.assertNotIn("neutral", text)

    def test_only_a_rule_with_a_limit_keeps_a_session_file_and_the_subject_cannot_read_it(self):
        limited = self.write("rules/zig.md", "---\npaths: src/**\n---\n\n# Zig\n\nName each test.\n")
        free = self.write("rules/free.md", "# Free\n\nName each test.\n")
        for target, is_kept in ((limited, True), (free, False), (self.skill, False)):
            with self.subTest(target.name):
                self.plan_run()
                before = len(self.subject_calls())
                self.run_comply(target=target)
                argv = self.subject_calls()[before]["argv"]
                self.assertEqual("--no-session-persistence" not in argv, is_kept)
                self.assertEqual(f"Read(/{self.tmp}/claude/projects/**/*.jsonl)" in argv, is_kept)
                self.assertEqual(list(self.tmp.glob("claude/projects/*")), [])

    def test_the_scenario_prompt_asks_for_a_file_that_the_rule_covers(self):
        limited = self.write("rules/zig.md", '---\npaths:\n  - "src/**/*.zig"\n---\n\n# Zig\n\nName each test.\n')
        self.plan_run()
        self.run_comply("--dry-run", target=limited)
        self.assertRegex(self.calls()[1]["prompt"], r"applies only to files that match `src/\*\*/\*\.zig`")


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


class AsciiLocaleTest(ComplyCase):
    def test_each_stage_keeps_text_that_is_not_ascii(self):
        self.write("skills/demo/SKILL.md", DEMO_SKILL + "\nSchreibe zuerst den Test → été 日本.\n")
        self.plan_run()
        plan = json.loads((self.bin / "plan.json").read_text())
        for rule in plan:
            for reply in rule["replies"]:
                if "text" in reply:
                    reply["text"] = reply["text"].replace("See the test fail", "See the test fail → 日本").replace("Asks for speed", "Asks for speed été")
        (self.bin / "plan.json").write_text(json.dumps(plan))
        program = f"import sys; sys.path.insert(0, {str(SKILL / 'scripts')!r}); import comply; from comply_lib import sandbox; from pathlib import Path; " \
            f"sandbox.TEMP = Path({str(self.tmp / 'temp')!r}); comply.check_protection = lambda program: None; comply.start()"
        env = {**os.environ, "LC_ALL": "C", "LANG": "C", "PYTHONUTF8": "0", "PYTHONCOERCECLOCALE": "0"}
        done = subprocess.run([sys.executable, "-B", "-c", program, str(self.skill), "--out", str(self.out)], env=env, capture_output=True, timeout=100)
        self.assertEqual(done.returncode, 0, done.stderr.decode("utf-8", "replace"))
        self.assertIn("See the test fail → 日本", self.record())
        self.assertIn("été 日本", self.calls()[0]["prompt"])
        listed = subprocess.run([sys.executable, "-B", "-c", program, str(self.skill), "--out", str(self.out), "--dry-run"], env=env, capture_output=True, timeout=100)
        self.assertIn("See the test fail → 日本", listed.stdout.decode("utf-8"))


if __name__ == "__main__":
    unittest.main()
