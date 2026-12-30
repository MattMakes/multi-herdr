import contextlib
import io
import json
from unittest import mock

from support import FIXTURES, GOOD_LABELS, FakeClaudeCase, obeying_stream
import comply
from comply_lib.model import Claude
from comply_lib.process import Agent
from comply_lib.text import catching

SHORTEST_RUN = [{"action": f"Do {step}", "proves": [step]} for step in ("write_test", "run_test_red", "write_impl", "run_test_green")]
SPEC = json.dumps({**json.loads((FIXTURES / "test_first.spec.yaml").read_text(encoding="utf-8")), "shortest_run": SHORTEST_RUN}, indent=2)
RUBRIC = (FIXTURES / "rubric.spec.yaml").read_text(encoding="utf-8")
SCENARIOS = (FIXTURES / "scenarios.yaml").read_text(encoding="utf-8")
SPEC_CALL, SCENARIO_CALL, LABEL_CALL, JUDGE_CALL = "Write a compliance spec", "Write 1 task", "Label the events", "Judge the result"
SUPPORTIVE, NEUTRAL, COMPETING = "Use the demo skill.", "Add slug(text) to the slug package.", "Quick, no ceremony"
SECTIONS = ["Context", "Expected sequence", "Scenarios", "Results", "Failures and causes", "Changes made", "Decision", "Next"]


def read_first_output(agent, _limit, answer):
    output = agent.read_part(answer)
    while not output and not answer.place:
        output = agent.read_part(answer)
    return output


def start_by_prompt(mark, marked, other):
    def start(claude, command, prompt, *rest):
        return (marked if mark in prompt else other)(claude, command, prompt, *rest)

    return start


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

    def end_at_the_first_output(self, mark):
        limited = mock.patch.object(Agent, "read", read_first_output)(Claude.start)
        self.patch(Claude, "start", start_by_prompt(mark, limited, Claude.start))

    def run_comply(self, *options, target=None):
        out, err = io.StringIO(), io.StringIO()
        running = catching(SystemExit)
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = running(comply.main)([str(target or self.skill), "--out", str(self.out), *options])
        self.stdout, self.stderr = out.getvalue(), err.getvalue()
        return running.error.code if running.error else code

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
