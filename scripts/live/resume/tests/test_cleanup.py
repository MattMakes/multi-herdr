import os
import shutil
import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.dont_write_bytecode = True
RESUME = Path(__file__).resolve().parent.parent
sys.path[:0] = [str(RESUME), str(RESUME.parent / "workflow")]

import resume_test


class CleanUp(unittest.TestCase):
    def run_main_with(self, fail) -> int:
        def start_a_process_then_fail(base: Path) -> None:
            env = {**os.environ, "HOME": f"{base}/r/h"}
            sleeps = [sys.executable, "-c", "import time; time.sleep(60)"]
            self.base, self.process = base, subprocess.Popen(sleeps, env=env, start_new_session=True)
            self.addCleanup(shutil.rmtree, base, ignore_errors=True)
            self.addCleanup(self.process.wait)
            self.addCleanup(self.process.kill)
            fail()

        stubbed = mock.patch.object(resume_test, "check_with_the_stub", start_a_process_then_fail)
        with stubbed, mock.patch.object(resume_test, "MEMORY_CASES", ()), mock.patch("builtins.print"):
            return resume_test.main()

    def assert_nothing_is_left(self) -> None:
        try:
            ended = self.process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            ended = None
        self.assertIsNotNone(ended, "the process of the test still runs")
        self.assertFalse(self.base.exists(), f"{self.base} is left")

    def test_a_run_that_raises_leaves_no_process_and_no_folder(self) -> None:
        with self.assertRaises(ZeroDivisionError):
            self.run_main_with(lambda: 1 / 0)
        self.assert_nothing_is_left()

    def test_a_run_with_a_failed_check_leaves_no_process_and_no_folder(self) -> None:
        with mock.patch.object(resume_test, "failures", []) as failures:
            self.assertEqual(self.run_main_with(lambda: failures.append("a check")), 1)
        self.assert_nothing_is_left()


if __name__ == "__main__":
    unittest.main()
