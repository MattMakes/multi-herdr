from pathlib import Path
import subprocess
import tempfile
import unittest

from script_page import unpack_script

TEMPLATE = Path(unpack_script("metric-search-loop", "score-runner", "sh"))


class ScoreRunner(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.project = Path(holder.name, "the project")
        self.records = Path(holder.name, "records")
        self.project.mkdir()
        self.records.mkdir()

    def fill(self, text, old, new):
        self.assertEqual(text.count(old), 1, old)
        return text.replace(old, new)

    def run_benchmark(self, benchmark, project=None):
        (self.project / "bench.sh").write_text(benchmark + "\n", encoding="utf-8")
        text = TEMPLATE.read_text(encoding="utf-8")
        text = self.fill(text, "/absolute/path/of/the/project", str(project or self.project))
        text = self.fill(text, "./approved-benchmark", "sh ./bench.sh")
        runner = self.records / "experiment-loop.sh"
        runner.write_text(text, encoding="utf-8")
        return subprocess.run(["sh", str(runner)], cwd="/", capture_output=True, text=True)

    def assert_status(self, benchmark, code, line):
        with self.subTest(benchmark=benchmark):
            done = self.run_benchmark(benchmark)
            self.assertEqual(done.returncode, code, done.stdout + done.stderr)
            self.assertEqual(done.stdout.splitlines()[-1], line)

    def test_readable_scores(self):
        self.assert_status('echo "score: 0.71"', 0, "status=ok score=0.71")
        self.assert_status('echo "score=1"; echo "score = 2"', 0, "status=ok score=2")
        self.assert_status('echo "score: -1.5e-3"', 0, "status=ok score=-1.5e-3")

    def test_crash_keeps_its_exit_code(self):
        self.assert_status('echo "score: 9"; exit 7', 7, "status=command-failed exit=7")

    def test_output_without_a_usable_score(self):
        for benchmark in (
            'echo "done"',
            'echo "score: nan"',
            'echo "score: 190ms"',
            'echo "best_score: 5"',
            'echo "score: 4" >&2',
        ):
            self.assert_status(benchmark, 3, "status=no-score")

    def test_command_runs_in_the_project_folder(self):
        done = self.run_benchmark('pwd -P; echo "score: 1"')
        self.assertEqual(done.stdout.splitlines()[0], str(self.project.resolve()))

    def test_missing_project_folder_is_a_failed_command(self):
        done = self.run_benchmark('echo "score: 1"', project=self.project / "gone")
        self.assertEqual(done.returncode, 1)
        self.assertEqual(done.stdout.splitlines()[-1], "status=command-failed exit=1")


if __name__ == "__main__":
    unittest.main()
