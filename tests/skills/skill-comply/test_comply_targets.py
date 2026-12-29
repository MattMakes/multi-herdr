import json
import os
import subprocess
import sys
import unittest
from unittest import mock

from comply_case import ComplyCase, COMPETING, LABEL_CALL, NEUTRAL, SCENARIOS, SCENARIO_CALL, SPEC, SPEC_CALL, SUPPORTIVE
from support import DEMO_SKILL, SKILL, init, obeying_stream, result, tool_result, tool_use
import comply
from comply_lib import containment
from comply_lib.target import content_digest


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
