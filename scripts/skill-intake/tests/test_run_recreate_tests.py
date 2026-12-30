from __future__ import annotations

import os
import re
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

sys.dont_write_bytecode = True

RUNNER = Path(__file__).resolve().parents[1] / "run_recreate_tests.py"
sys.path.insert(0, str(RUNNER.parent))

import run_recreate_tests
from base import HANG_LIMIT

PASSING = """import unittest


class T(unittest.TestCase):
    def test_one(self):
        pass

    def test_two(self):
        pass
"""

FAILING = """import unittest


class T(unittest.TestCase):
    def test_one(self):
        self.fail("FAIL-MARKER-7")
"""

IMPORT_ERROR = """import unittest

import no_such_module_for_the_runner_test
"""

NO_TESTS = """import unittest
"""

KILLED = """import os
import signal
import unittest


class T(unittest.TestCase):
    def test_one(self):
        os.kill(os.getpid(), signal.SIGKILL)
"""

HANGS = """import subprocess
import time
import unittest
from pathlib import Path


class T(unittest.TestCase):
    def test_one(self):
        child = subprocess.Popen(["sleep", "120"])
        Path({pid_file!r}).write_text(str(child.pid))
        time.sleep(120)
"""

WAITS = """import os
import subprocess
import time
import unittest
from pathlib import Path


class T(unittest.TestCase):
    def test_one(self):
        child = subprocess.Popen(["sleep", "120"])
        Path({pid_file!r}).write_text(f"{{os.getpid()}} {{child.pid}}")
        time.sleep(120)
"""

MEETS = """import time
import unittest
from pathlib import Path


class T(unittest.TestCase):
    def test_one(self):
        Path({mine!r}).write_text("x")
        deadline = time.monotonic() + 60
        while time.monotonic() < deadline and not Path({other!r}).exists():
            time.sleep(0.05)
        self.assertTrue(Path({other!r}).exists(), "the other file did not run at the same time")
"""

OWN_TMP = """import tempfile
import time
import unittest
from pathlib import Path


class T(unittest.TestCase):
    def test_one(self):
        marker = Path(tempfile.gettempdir()) / "marker"
        self.assertFalse(marker.exists())
        marker.write_text("x")
        time.sleep(0.5)
"""

CREDENTIALS = ("ANTHROPIC" + "_API_KEY", "RECREATE_PROBE_API_KEY", "RECREATE_PROBE_TOKEN", "RECREATE_PROBE_SECRET")
KEPT = {"LANG": "C", "LC_ALL": "C", "CDP_PROPERTY_SEED": "7"}

ENV_NAMES = """import os
import unittest


class T(unittest.TestCase):
    longMessage = False

    def test_one(self):
        self.assertTrue(set({credentials!r}).isdisjoint(os.environ), "a child got a credential name")
        self.assertTrue(set({kept!r}) <= set(os.environ), "a child lost a kept name")
"""


class RunRecreateTestsTest(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="runner-test-")
        self.addCleanup(self._tmp.cleanup)
        self.tmp = Path(self._tmp.name).resolve()
        self.suite = self.tmp / "suite"
        self.suite.mkdir()
        self.outer = self.tmp / "outer"
        self.outer.mkdir()

    def write(self, name: str, content: str) -> None:
        (self.suite / name).write_text(content)

    def run_runner(self, *extra: str, added: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
        env = {**run_recreate_tests.child_environment(self.outer), **(added or {})}
        return subprocess.run(
            [sys.executable, "-B", str(RUNNER), "--start", str(self.suite), "--jobs", "2", *extra],
            env=env,
            capture_output=True,
            text=True,
            timeout=120,
        )

    def assert_failed(self, result: subprocess.CompletedProcess[str], name: str, reason: str) -> None:
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertRegex(result.stdout, rf"(?m)^FAIL {re.escape(name)} \({re.escape(reason)}\)")
        self.assertRegex(result.stdout, r"(?m)^RESULT: FAIL ")
        self.assertRegex(result.stdout, r"(?m)^PASS test_good\.py 2 tests ")

    def test_all_files_pass_and_the_total_counts_every_test(self) -> None:
        self.write("test_good.py", PASSING)
        self.write("test_other.py", PASSING.replace("    def test_two(self):\n        pass\n", ""))
        self.write("helper.py", PASSING)
        result = self.run_runner()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertRegex(result.stdout, r"(?m)^RESULT: PASS 2 files, 3 tests, [0-9.]+ s, jobs 2$")
        self.assertNotIn("helper.py", result.stdout)

    def test_a_failed_file_fails_the_run_and_prints_its_full_output(self) -> None:
        self.write("test_good.py", PASSING)
        self.write("test_bad.py", FAILING)
        result = self.run_runner()
        self.assert_failed(result, "test_bad.py", "exit 1")
        self.assertIn("FAIL-MARKER-7", result.stdout)

    def test_an_import_error_fails_the_run(self) -> None:
        self.write("test_good.py", PASSING)
        self.write("test_bad.py", IMPORT_ERROR)
        result = self.run_runner()
        self.assert_failed(result, "test_bad.py", "exit 1")
        self.assertIn("no_such_module_for_the_runner_test", result.stdout)

    def test_a_file_with_no_tests_fails_the_run(self) -> None:
        self.write("test_good.py", PASSING)
        self.write("test_bad.py", NO_TESTS)
        result = self.run_runner()
        self.assertRegex(result.stdout, r"(?m)^FAIL test_bad\.py \((exit 0|exit 5), 0 tests\)")
        self.assertNotEqual(result.returncode, 0)

    def test_a_process_killed_by_a_signal_fails_the_run(self) -> None:
        self.write("test_good.py", PASSING)
        self.write("test_bad.py", KILLED)
        result = self.run_runner()
        self.assert_failed(result, "test_bad.py", "signal SIGKILL")

    def test_a_file_over_the_time_limit_fails_and_its_children_stop(self) -> None:
        pid_file = self.tmp / "child.pid"
        self.write("test_bad.py", HANGS.format(pid_file=str(pid_file)))
        start = time.monotonic()
        result = self.run_runner("--timeout", "15")
        self.assertLess(time.monotonic() - start, 60)
        self.assertNotEqual(result.returncode, 0, result.stdout)
        self.assertRegex(result.stdout, r"(?m)^FAIL test_bad\.py \(time limit 15 s\)")
        child = int(pid_file.read_text())
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and alive(child):
            time.sleep(0.1)
        self.assertFalse(alive(child))

    def test_a_timeout_that_is_not_finite_or_is_too_large_is_refused_before_any_test(self) -> None:
        self.write("test_bad.py", FAILING)
        for value in ("nan", "inf", "-inf", "1e100", "0", str(run_recreate_tests.MAX_TIMEOUT + 1)):
            with self.subTest(value=value):
                result = self.run_runner("--timeout", value)
                self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
                self.assertIn("--timeout", result.stderr)
                self.assertNotIn("FAIL-MARKER-7", result.stdout + result.stderr)

    def test_sigterm_ends_each_test_process_group_and_removes_the_folders(self) -> None:
        pid_file = self.tmp / "pids"
        self.write("test_bad.py", WAITS.format(pid_file=str(pid_file)))
        env = run_recreate_tests.child_environment(self.outer)
        runner = subprocess.Popen(
            [sys.executable, "-B", str(RUNNER), "--start", str(self.suite), "--jobs", "1"],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        self.addCleanup(runner.kill)
        deadline = time.monotonic() + HANG_LIMIT
        while time.monotonic() < deadline and not pid_file.exists():
            time.sleep(0.05)
        pids = [int(p) for p in pid_file.read_text().split()]
        runner.send_signal(signal.SIGTERM)
        self.assertNotEqual(runner.wait(timeout=HANG_LIMIT), 0)
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline and any(alive(p) for p in pids):
            time.sleep(0.1)
        self.assertEqual([p for p in pids if alive(p)], [])
        self.assertEqual(list(self.outer.iterdir()), [])

    def test_2_jobs_run_2_files_at_the_same_time(self) -> None:
        left, right = str(self.tmp / "left"), str(self.tmp / "right")
        self.write("test_left.py", MEETS.format(mine=left, other=right))
        self.write("test_right.py", MEETS.format(mine=right, other=left))
        result = self.run_runner()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_each_file_gets_its_own_temporary_folder_and_the_runner_removes_it(self) -> None:
        self.write("test_good.py", OWN_TMP)
        self.write("test_twin.py", OWN_TMP)
        self.write("test_third.py", OWN_TMP)
        result = self.run_runner()
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(list(self.outer.iterdir()), [])

    def test_the_slowest_files_print_at_the_end(self) -> None:
        self.write("test_good.py", PASSING)
        self.write("test_other.py", PASSING)
        result = self.run_runner()
        tail = result.stdout.split("Slowest files:\n", 1)[1]
        self.assertRegex(tail, r"(?m)^ +[0-9.]+ s test_good\.py$")
        self.assertRegex(tail, r"(?m)^ +[0-9.]+ s test_other\.py$")

    def test_a_child_gets_no_credential_name_and_keeps_the_rest(self) -> None:
        kept = ("PATH", "HOME", "TMPDIR", *KEPT)
        self.write("test_good.py", PASSING)
        self.write("test_env.py", ENV_NAMES.format(credentials=CREDENTIALS, kept=kept))
        result = self.run_runner(added={**dict.fromkeys(CREDENTIALS, "synthetic"), **KEPT})
        self.assertTrue(result.returncode == 0, "the runner failed")
        self.assertTrue(re.search(r"(?m)^PASS test_env\.py 1 tests ", result.stdout), "test_env.py did not pass")


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


if __name__ == "__main__":
    unittest.main()
