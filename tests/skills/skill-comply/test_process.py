import json
import os
import signal
import subprocess
import sys
import threading
import time
import unittest
from dataclasses import replace
from unittest import mock

import support
import comply
from comply_lib import sandbox
from comply_lib.model import Claude, ModelError, end_state
from comply_lib.process import Process
from comply_lib.trace import Session
from support import SKILL, init, obeying_stream, result, said
from comply_case import NEUTRAL, SPEC_CALL, ComplyCase

CHILD_SCRIPT = "sleep 40 & echo $!; wait"
LONG_LOOP = "for second in $(seq 90); do sleep 1; done"
AGENT = """import subprocess, sys, time
shell = subprocess.Popen(["sh", "-c", sys.argv[1]], start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
print(shell.pid, flush=True)
time.sleep(int(sys.argv[2]))
"""
COMPLY = """import signal, sys
from pathlib import Path
signal.signal(signal.SIGINT, signal.default_int_handler)
sys.path.insert(0, sys.argv.pop(1))
import comply
from comply_lib import sandbox
sandbox.TEMP = Path(sys.argv.pop(1))
comply.check_protection = lambda program: None
comply.start()
"""


def is_true_soon(check, seconds=10):
    limit = time.monotonic() + seconds
    while time.monotonic() < limit and not check():
        time.sleep(0.05)
    return check()


def is_gone(process_id):
    try:
        os.kill(process_id, 0)
    except ProcessLookupError:
        return True
    return False


class ProcessTest(support.TempCase):
    def setUp(self):
        super().setUp()
        self.claude = Claude("claude")

    def start(self, script, timeout):
        self.done = self.claude.start(["sh", "-c", script], "", str(self.tmp), dict(os.environ), timeout)

    def test_a_call_over_its_limit_stops_its_child_and_keeps_its_output(self):
        self.start(CHILD_SCRIPT, 3)
        self.assertTrue(self.done.timed_out)
        self.assertTrue(is_true_soon(lambda: is_gone(int(self.done.stdout))))

    def test_a_long_prompt_reaches_an_agent_that_starts_slowly(self):
        done = self.claude.start(["sh", "-c", "sleep 1; wc -c"], "x" * 300_000, str(self.tmp), dict(os.environ), 5)
        self.assertEqual((done.stdout.strip(), done.timed_out), ("300000", False))

    def test_stop_all_ends_a_running_call(self):
        call = threading.Thread(target=self.start, args=(CHILD_SCRIPT, 30))
        call.start()
        self.assertTrue(is_true_soon(lambda: self.claude.running))
        self.claude.stop_all()
        call.join(10)
        self.assertFalse(call.is_alive())
        self.assertEqual((self.done.exit_code, self.done.timed_out), (-9, False))

    def test_a_call_after_stop_all_starts_nothing(self):
        self.claude.stop_all()
        with self.assertRaisesRegex(ModelError, "stopped"):
            self.start("touch started", 30)
        self.assertEqual(list(self.tmp.iterdir()), [])

    def test_a_call_that_ended_is_not_a_running_call(self):
        self.start("cat; echo out; echo err >&2; exit 3", 30)
        self.assertEqual((self.done.stdout, self.done.stderr, self.done.exit_code), ("out\n", "err\n", 3))
        self.assertEqual(self.claude.running, set())


class NothingStaysTest(support.TempCase):
    def run_agent(self, command, seconds, timeout=30):
        return Claude("claude").start([sys.executable, "-c", AGENT, command, str(seconds)], "", str(self.tmp), dict(os.environ), timeout)

    def assert_gone(self, process_id):
        self.assertTrue(is_true_soon(lambda: is_gone(int(process_id))), f"process {process_id} stayed")

    def test_a_background_shell_with_its_own_group_ends_with_the_time_limit(self):
        done = self.run_agent(LONG_LOOP, 40, timeout=3)
        self.assertTrue(done.timed_out)
        self.assert_gone(done.stdout)

    def test_a_background_shell_with_its_own_group_ends_when_the_agent_ends(self):
        self.assert_gone(self.run_agent(LONG_LOOP, 1).stdout)

    def test_a_child_whose_shell_already_ended_ends_too(self):
        self.run_agent("nohup sleep 40 >/dev/null 2>&1 & echo $! > orphan; sleep 0.5", 2)
        self.assert_gone((self.tmp / "orphan").read_text())

    def test_a_process_of_someone_else_with_the_same_command_stays(self):
        other = subprocess.Popen(["sh", "-c", LONG_LOOP], start_new_session=True)
        self.addCleanup(other.wait)
        self.addCleanup(os.killpg, other.pid, 9)
        self.assert_gone(self.run_agent(LONG_LOOP, 1).stdout)
        self.assertIsNone(other.poll())


class WaitAfterTheAnswerTest(support.TempCase):
    def setUp(self):
        super().setUp()
        self.patch_wait(2)

    def patch_wait(self, seconds):
        change = mock.patch.object(sandbox, "WAIT_SECONDS", seconds)
        change.start()
        self.addCleanup(change.stop)

    def run_events(self, *parts, timeout=30):
        lines = [f"sleep {part}" if isinstance(part, (int, float)) else f"echo '{json.dumps(part)}'" for part in parts]
        return Claude("claude").start(["sh", "-c", "\n".join(lines)], "", str(self.tmp), dict(os.environ), timeout)

    def test_the_wait_ends_after_the_limit_and_the_answer_stays(self):
        done = self.run_events(init(), result("the answer"), 40)
        self.assertIn("the answer", done.stdout)
        self.assertEqual((done.timed_out, done.wait_ended), (False, True))
        self.assertLess(done.seconds, 15)

    def test_a_new_turn_after_the_answer_has_no_limit_of_its_own(self):
        for start in (init(), said("The worker ended.")):
            with self.subTest(start["type"]):
                done = self.run_events(init(), result("waiting"), 0.5, start, 4, result("the end"))
                self.assertIn("the end", done.stdout)
                self.assertEqual((done.exit_code, done.wait_ended), (0, False))

    def test_a_message_of_a_nested_agent_does_not_make_the_wait_longer(self):
        nested = {**said("Still at work."), "parent_tool_use_id": "1"}
        done = self.run_events(init(), result("the answer"), 1, nested, 1, nested, 40)
        self.assertTrue(done.wait_ended)
        self.assertLess(done.seconds, 15)

    def test_an_answer_counts_when_the_time_limit_comes_during_the_wait(self):
        self.patch_wait(30)
        done = self.run_events(init(), result("the answer"), 40, timeout=3)
        self.assertEqual((done.timed_out, done.wait_ended), (False, True))

    def test_a_turn_that_is_not_complete_at_the_time_limit_is_no_answer(self):
        done = self.run_events(init(), result("waiting"), init(), 40, timeout=3)
        self.assertEqual((done.timed_out, done.wait_ended), (True, False))


class EndedWaitTest(ComplyCase):
    def test_a_subject_that_waits_for_a_worker_gets_its_score_and_no_process_stays(self):
        self.patch(sandbox, "WAIT_SECONDS", 1)
        self.plan_run(neutral=[{"stream": obeying_stream(), "leaves": LONG_LOOP, "sleep": 60}])
        self.assertEqual(self.run_comply("--timeout", "12"), 0, self.stdout)
        text = self.record()
        self.assertIn("neutral-1: completed, 100%", self.stdout)
        self.assertRegex(text, r"### Run neutral-1: completed\n+Reason: the answer counts, and the script ended the wait for background work")
        self.assertEqual(text.count("ended the wait"), 1)
        left = [int(path.name.partition("-")[2]) for path in self.bin.glob("left-*")]
        self.assertEqual(len(left), 1)
        self.assertTrue(is_true_soon(lambda: is_gone(left[0])))


class EndStateTest(unittest.TestCase):
    def test_a_wait_that_the_script_ended_hides_no_failure(self):
        ended = Process("", "", -9, False, 1.0, wait_ended=True)
        good = Session(terminal_reason="completed", is_sandboxed=True)
        self.assertEqual(end_state(ended, good, 9)[0], "completed")
        for session, state in ((replace(good, is_error=True), "failed"), (replace(good, is_sandboxed=False), "failed"), (replace(good, terminal_reason="max_turns"), "turn cap")):
            with self.subTest(session):
                self.assertEqual(end_state(ended, session, 9)[0], state)

    def test_a_stream_with_no_result_is_a_failed_run(self):
        state, reason = end_state(Process("", "", 0, False, 1.0), Session(), 9)
        self.assertEqual(state, "failed")
        self.assertIn("no good result", reason)


class StopSignalTest(ComplyCase):
    def stop_during(self, number, prompt):
        tool = subprocess.Popen(
            [sys.executable, "-B", "-c", COMPLY, str(SKILL / "scripts"), str(sandbox.TEMP), str(self.skill), "--out", str(self.out)],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        self.addCleanup(tool.stdout.close)
        self.addCleanup(tool.kill)
        self.assertTrue(is_true_soon(lambda: self.left() and self.asked(prompt), 60))
        tool.send_signal(number)
        self.assertEqual(tool.wait(60), 128 + number, tool.stdout.read())
        for process_id in self.started():
            self.assertTrue(is_true_soon(lambda: is_gone(process_id)), f"process {process_id} stayed")

    def asked(self, prompt):
        return any(prompt in call["prompt"] for call in self.calls())

    def left(self):
        return [int(path.name.partition("-")[2]) for path in self.bin.glob("left-*")]

    def started(self):
        return [int(path.stem.rpartition("-")[2]) for path in self.bin.glob("call-*.json")] + self.left()

    def plan_a_long_spec_call(self):
        self.plan((SPEC_CALL, [{"text": "", "leaves": LONG_LOOP, "sleep": 60}]))

    def test_a_termination_during_the_spec_call_ends_the_model_and_its_processes(self):
        self.plan_a_long_spec_call()
        self.stop_during(signal.SIGTERM, SPEC_CALL)

    def test_an_interrupt_during_the_spec_call_ends_the_model_and_its_processes(self):
        self.plan_a_long_spec_call()
        self.stop_during(signal.SIGINT, SPEC_CALL)

    def test_a_stop_during_the_subjects_ends_each_subject_and_starts_no_other(self):
        waiting = [{"stream": obeying_stream()[:-1], "leaves": LONG_LOOP, "sleep": 60}]
        self.plan_run(supportive=waiting, neutral=waiting, competing=waiting)
        self.stop_during(signal.SIGHUP, NEUTRAL)
        self.assertLessEqual(len(self.subject_calls()), 2)


class InterruptTest(ComplyCase):
    def test_an_interrupt_stops_the_other_runs(self):
        self.plan_run()
        stopped = mock.Mock()
        self.patch(Claude, "stop_all", stopped)
        self.patch(comply, "build_sandbox", mock.Mock(side_effect=KeyboardInterrupt))
        with self.assertRaises(KeyboardInterrupt):
            self.run_comply()
        stopped.assert_called_with()


if __name__ == "__main__":
    unittest.main()
