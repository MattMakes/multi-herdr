import contextlib
import os
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

SCRIPTS = Path(__file__).resolve().parents[1]
WAIT_SECS = 15
TEST_LIMIT_SECS = 60
SLEEPS = [sys.executable, "-c", "import time; time.sleep(600)"]
STARTS_A_DAEMON = f"""import subprocess, sys
silent = dict.fromkeys(("stdin", "stdout", "stderr"), subprocess.DEVNULL)
daemon = subprocess.Popen({SLEEPS!r}, start_new_session=True, env={{"HORCH_STATE_DIR": sys.argv[1]}}, **silent)
print(daemon.pid)
"""
SELF_TEST = f"""import subprocess, sys
sys.path.insert(0, {str(SCRIPTS)!r})
import selftest

def cases(base):
    daemon = subprocess.run([sys.executable, "-c", {STARTS_A_DAEMON!r}, str(base / "a/state")], capture_output=True, text=True)
    waiting = subprocess.Popen({SLEEPS!r}, stdout=subprocess.DEVNULL)
    shell = ["/bin/sh", "-c", selftest.SLOW_CARGO_STAND_IN, "cargo", "build", "--quiet", "-p", "horch"]
    build = subprocess.Popen(shell, cwd=base, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print(daemon.stdout.strip(), waiting.pid, build.pid, flush=True)
    sys.stdin.read()
    if sys.argv[1] == "raise":
        raise RuntimeError("a check of the self-test fails")

selftest.run_cases = cases
sys.exit(selftest.main())
"""


def is_alive(pid: int) -> bool:
    shown = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True)
    return shown.stdout.strip()[:1] not in ("", "Z")


def alive_after_the_wait(pids: list) -> list:
    deadline = time.monotonic() + WAIT_SECS
    while any(map(is_alive, pids)) and time.monotonic() < deadline:
        time.sleep(0.1)
    return [pid for pid in pids if is_alive(pid)]


def killed(pid: int) -> None:
    with contextlib.suppress(ProcessLookupError):
        os.kill(pid, signal.SIGKILL)


def tree_of(root: int) -> list:
    shown = subprocess.run(["ps", "-A", "-o", "pid=,ppid="], capture_output=True, text=True).stdout
    rows = [tuple(map(int, line.split())) for line in shown.splitlines()]
    found = [root]
    for parent in found:
        found.extend(pid for pid, ppid in rows if ppid == parent)
    return found


def heeds_sigint() -> None:
    signal.signal(signal.SIGINT, signal.SIG_DFL)


def past_the_limit(*_) -> None:
    raise TimeoutError(f"the test runs longer than {TEST_LIMIT_SECS} s")


class SelfTestLeftoversTest(unittest.TestCase):
    def setUp(self):
        self.addCleanup(signal.signal, signal.SIGALRM, signal.signal(signal.SIGALRM, past_the_limit))
        self.addCleanup(signal.alarm, 0)
        signal.alarm(TEST_LIMIT_SECS)
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name).resolve()

    def started(self, ending: str) -> tuple:
        command = [sys.executable, "-B", "-c", SELF_TEST, ending]
        piped = {"stdin": subprocess.PIPE, "stdout": subprocess.PIPE, "stderr": subprocess.DEVNULL, "text": True}
        env = {**os.environ, "HOME": str(self.folder)}
        self_test = subprocess.Popen(command, env=env, preexec_fn=heeds_sigint, **piped)
        self.addCleanup(self_test.__exit__, None, None, None)
        self.addCleanup(self_test.kill)
        pids = [int(pid) for pid in self_test.stdout.readline().split()]
        for pid in pids:
            self.addCleanup(killed, pid)
        self.assertEqual([is_alive(pid) for pid in pids], [True, True, True])
        return self_test, pids

    def left_after(self, ending: str) -> list:
        self_test, pids = self.started(ending)
        if ending in ("return", "raise"):
            self_test.stdin.close()
        elif ending == "tree":
            for pid in tree_of(self_test.pid):
                killed(pid)
        else:
            self_test.send_signal(getattr(signal, ending))
        self_test.wait(WAIT_SECS)
        return alive_after_the_wait(pids)

    def test_a_self_test_that_returns_leaves_no_process(self):
        self.assertEqual(self.left_after("return"), [])

    def test_a_self_test_that_raises_leaves_no_process(self):
        self.assertEqual(self.left_after("raise"), [])

    def test_a_self_test_that_gets_sigterm_leaves_no_process(self):
        self.assertEqual(self.left_after("SIGTERM"), [])

    def test_a_self_test_that_gets_sigint_leaves_no_process(self):
        self.assertEqual(self.left_after("SIGINT"), [])

    def test_a_self_test_that_is_killed_leaves_no_process(self):
        self.assertEqual(self.left_after("SIGKILL"), [])

    def test_a_self_test_whose_process_tree_is_killed_leaves_no_process(self):
        self.assertEqual(self.left_after("tree"), [])

    def test_the_processes_of_another_self_test_stay(self):
        other = subprocess.Popen(SLEEPS, env={"HORCH_STATE_DIR": str(self.folder / ".local/state/hwfst-other/state")})
        self.addCleanup(other.wait)
        self.addCleanup(other.kill)

        self.left_after("return")

        self.assertIsNone(other.poll())


if __name__ == "__main__":
    unittest.main()
