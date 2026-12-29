from __future__ import annotations

import json
import os
import stat
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

from test_changelog_fragments import ROOT, workflow_step

FAKE_GH = """#!/usr/bin/env python3
import json, pathlib, subprocess, sys

world = pathlib.Path(__file__).with_name("world.json")
state = json.loads(world.read_text())
argv = sys.argv[1:]
state["calls"].append(" ".join(argv[:3]))
attempt = state["attempts"][state["current"] - 1]
if argv[:2] == ["run", "rerun"]:
    state["current"] += 1
    state["polls"] = 0
    doc = None
elif argv[0] == "api":
    number = int(argv[1].split("/attempts/")[1].split("/")[0])
    doc = {"jobs": state["attempts"][number - 1]["jobs"]}
else:
    state["polls"] += 1
    done = state["polls"] > 1 or state["current"] == 1
    doc = {
        "attempt": state["current"],
        "status": "completed" if done else "in_progress",
        "conclusion": attempt["conclusion"] if done else "",
    }
world.write_text(json.dumps(state))
if doc is not None:
    query = argv[argv.index("--jq") + 1]
    sys.exit(subprocess.run(["jq", "-r", query], input=json.dumps(doc), text=True).returncode)
"""

FAKE_CARGO = """#!/usr/bin/env bash
set -euo pipefail
target=""
while [ $# -gt 0 ]; do
  [ "$1" != --target ] || target="$2"
  shift
done
mkdir -p "target/$target/release"
echo "horch for $target" > "target/$target/release/horch"
echo "herdr-install for $target" > "target/$target/release/herdr-install"
"""

STARVED = {"name": "release / build (apple-darwin, macos-15)", "conclusion": "cancelled", "runner_id": 0}
BROKEN = {"name": "release / build (apple-darwin, macos-15)", "conclusion": "failure", "runner_id": 7}
BUILT = {"name": "release / build (apple-darwin, macos-15)", "conclusion": "success", "runner_id": 7}


def no_runner() -> dict:
    return {"conclusion": "failure", "jobs": [STARVED]}


class Scratch(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = Path(temp.name).resolve()
        self.bin = self.temp / "bin"
        self.bin.mkdir()
        self.env = os.environ | {"PATH": f"{self.bin}{os.pathsep}{os.environ['PATH']}"}

    def tool(self, name: str, source: str) -> None:
        path = self.bin / name
        path.write_text(source)
        path.chmod(path.stat().st_mode | stat.S_IXUSR)


class ReleaseRetry(Scratch):
    def retry(self, *attempts: dict) -> tuple[subprocess.CompletedProcess, list[str]]:
        self.tool("gh", FAKE_GH)
        world = self.bin / "world.json"
        world.write_text(json.dumps({"attempts": attempts, "current": 1, "polls": 0, "calls": []}))
        env = self.env | {"RELEASE_RETRY_POLL_SECONDS": "0", "RELEASE_RETRY_MAX_ATTEMPTS": "3"}
        done = subprocess.run(
            [ROOT / "scripts/release-retry.sh", "42"], env=env, capture_output=True, text=True
        )
        calls = json.loads(world.read_text())["calls"]
        return done, [call for call in calls if call.startswith("run rerun")]

    def test_a_job_that_no_runner_took_is_re_run_until_the_run_passes(self):
        done, reruns = self.retry(no_runner(), no_runner(), {"conclusion": "success", "jobs": [BUILT]})
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(reruns, ["run rerun 42", "run rerun 42"])
        self.assertIn("attempt 3 of run 42 ended with 'success'", done.stdout)

    def test_a_job_that_failed_on_a_runner_is_not_re_run(self):
        done, reruns = self.retry({"conclusion": "failure", "jobs": [BROKEN]})
        self.assertEqual(done.returncode, 1)
        self.assertEqual(reruns, [])

    def test_a_run_with_a_job_that_failed_on_a_runner_is_not_re_run_for_a_starved_job(self):
        done, reruns = self.retry({"conclusion": "failure", "jobs": [STARVED, BROKEN]})
        self.assertEqual(done.returncode, 1)
        self.assertEqual(reruns, [])

    def test_a_re_run_that_fails_on_a_runner_ends_the_retries(self):
        done, reruns = self.retry(no_runner(), {"conclusion": "failure", "jobs": [BROKEN]}, no_runner())
        self.assertEqual(done.returncode, 1)
        self.assertEqual(reruns, ["run rerun 42"])

    def test_the_retries_stop_at_the_attempt_limit_and_name_the_job(self):
        done, reruns = self.retry(no_runner(), no_runner(), no_runner(), no_runner())
        self.assertEqual(done.returncode, 1)
        self.assertEqual(len(reruns), 2)
        self.assertIn("::error::no runner took 'release / build (apple-darwin, macos-15)' in 3 attempts", done.stdout)

    def test_a_cancelled_re_run_is_left_alone(self):
        done, reruns = self.retry(no_runner(), {"conclusion": "cancelled", "jobs": [STARVED]}, no_runner())
        self.assertEqual(done.returncode, 1)
        self.assertEqual(reruns, ["run rerun 42"])


class ReleaseBuild(Scratch):
    def test_1_job_builds_and_packs_an_archive_per_target(self):
        self.tool("cargo", FAKE_CARGO)
        work = self.temp / "work"
        (work / "analyser").mkdir(parents=True)
        (work / "analyser/complexity-sweep.tar.gz").write_text("analyser")
        targets = ["aarch64-apple-darwin", "x86_64-apple-darwin"]
        env = self.env | {"TARGETS": ",".join(targets), "VERSION": "1.2.4", "COPYFILE_DISABLE": "1"}
        for name in ("Build", "Package (unix)"):
            script = workflow_step("release.yml", name)
            done = subprocess.run(["bash", "-ec", script], cwd=work, env=env, capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stderr)
        archives = sorted(path.name for path in work.glob("multi-herdr-v*"))
        self.assertEqual(archives, [f"multi-herdr-v1.2.4-{target}.tar.gz" for target in targets])
        for target in targets:
            with tarfile.open(work / f"multi-herdr-v1.2.4-{target}.tar.gz") as archive:
                self.assertEqual(
                    sorted(archive.getnames()), ["complexity-sweep.tar.gz", "herdr-install", "horch"]
                )
                self.assertEqual(archive.extractfile("horch").read().decode(), f"horch for {target}\n")


if __name__ == "__main__":
    unittest.main()
