import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

from script_page import SKILLS, unpack_script

RUNNER = Path(unpack_script("metric-search-loop", "score-runner", "sh"))
TOOLS = [unpack_script("isolated-experiment-runs", name) for name in ("stage-copy", "run-limited")]
PAGE = SKILLS / "isolated-experiment-runs/references/repeated-runs.md"
CREATED = (
    "docker run --detach --name research-loop-series --cidfile {cid} --network none"
    " --entrypoint sleep python@sha256:" + "c" * 64 + " infinity\n"
)
FAKE_DOCKER = """#!/bin/sh
[ "$1 $2 $3 $4" = "exec research-loop-series python /code/score.py" ] || exit 9
exec python3 '{stage}/score.py'
"""


def container_function():
    text = PAGE.read_text(encoding="utf-8")
    return re.search(r"^```sh\n(EXPERIMENT=.*?)^```$", text, re.MULTILINE | re.DOTALL)[1]


class ContainerScore(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.project = Path(holder.name).resolve() / "project"
        self.experiment = self.project / "ai_docs/research/kelp/experiments/loop"
        for folder in ("tools", "records", "out/series", "bin"):
            (self.experiment / folder).mkdir(parents=True)
        for tool in TOOLS:
            shutil.copy(tool, self.experiment / "tools")
        self.score("print('score: 212')")
        self.make_stage()
        self.write_runner()
        self.write_docker()

    def score(self, program):
        (self.project / "score.py").write_text(program + "\n", encoding="utf-8")

    def make_stage(self):
        tool = self.experiment / "tools/stage_copy.py"
        command = ["python3", tool, "copy", self.project, self.experiment / "stage"]
        subprocess.run(command, check=True, capture_output=True)

    def write_runner(self):
        text = RUNNER.read_text(encoding="utf-8")
        text = text.replace("/absolute/path/of/the/project", str(self.project))
        text, count = re.subn(
            r"^run_benchmark\(\) \{.*?^\}\n", lambda _: container_function(), text,
            flags=re.MULTILINE | re.DOTALL,
        )
        self.assertEqual(count, 1)
        text = text.replace("/absolute/path/of/experiments/loop", str(self.experiment))
        self.runner = self.experiment / "experiment-loop.sh"
        self.runner.write_text(text, encoding="utf-8")

    def write_docker(self):
        records = self.experiment / "records"
        created = CREATED.format(cid=records / "loop-series.cid")
        (records / "series.container.txt").write_text(created, encoding="utf-8")
        docker = self.experiment / "bin/docker"
        docker.write_text(FAKE_DOCKER.format(stage=self.experiment / "stage"), encoding="utf-8")
        docker.chmod(0o755)

    def measure(self):
        env = dict(os.environ)
        env["PATH"] = f"{self.experiment / 'bin'}{os.pathsep}{env['PATH']}"
        return subprocess.run(["sh", self.runner], env=env, capture_output=True, text=True)

    def test_the_container_scores_the_newest_edit(self):
        self.score("print('score: 190')")
        done = self.measure()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(done.stdout.splitlines()[-1], "status=ok score=190")
        self.assertEqual(len(list((self.experiment / "out/series").iterdir())), 1)

    def test_a_crash_in_the_container_is_a_failed_command(self):
        self.score("print('score: 190'); raise SystemExit(7)")
        done = self.measure()
        self.assertEqual(done.returncode, 7, done.stderr)
        self.assertEqual(done.stdout.splitlines()[-1], "status=command-failed exit=7")


if __name__ == "__main__":
    unittest.main()
