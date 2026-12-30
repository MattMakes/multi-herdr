import json
import os
import shlex
import subprocess
import sys
import tempfile
import unittest

from script_page import unpack_script

TOOL = unpack_script("isolated-experiment-runs", "run-limited")
DIGEST = "python@sha256:" + "c" * 64
CONTAINER_ID = "d" * 64
FAKE = """#!/bin/sh
if [ "$1" = stop ]; then
  echo "$@" > "$FAKE_DIR/stopped"
  kill "$(cat "$FAKE_DIR/pid")"
  exit 0
fi
echo "console text"
echo $$ > "$FAKE_DIR/pid"
previous=
for argument in "$@"; do
  if [ "$previous" = --cidfile ]; then printf %s "$FAKE_ID" > "$argument"; fi
  previous=$argument
done
if [ "$FAKE_MODE" = slow ]; then exec sleep 60; fi
exit "$FAKE_MODE"
"""


class RunLimited(unittest.TestCase):
    def setUp(self):
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = holder.name
        fake = self.path("docker")
        with open(fake, "w", encoding="utf-8") as handle:
            handle.write(FAKE)
        os.chmod(fake, 0o755)
        subprocess.run([fake], env=dict(os.environ, FAKE_DIR=self.root, FAKE_MODE="0"), stdout=subprocess.DEVNULL, check=True)
        self.run_command = [
            "docker", "run", "--rm", "--name", "research-a-1",
            "--cidfile", self.path("a-1.cid"), "--network", "none",
            "--memory", "4g", "--entrypoint", "python", DIGEST, "/code/a.py",
        ]

    def path(self, name):
        return os.path.join(self.root, name)

    def tool(self, command, *extra, mode="0", seconds="20", container_id=CONTAINER_ID):
        env = dict(os.environ, FAKE_DIR=self.root, FAKE_MODE=mode, FAKE_ID=container_id)
        env["PATH"] = self.root + os.pathsep + env["PATH"]
        argv = [
            sys.executable, TOOL, "--container", "research-a-1", "--seconds", seconds,
            "--log", self.path("log"), "--record", self.path("record"), *extra,
            "--", *command,
        ]
        return subprocess.run(argv, capture_output=True, text=True, env=env)

    def record(self):
        with open(self.path("record"), encoding="utf-8") as handle:
            return json.load(handle)

    def test_success_is_recorded_with_limits_and_lock(self):
        with open(self.path("lock"), "w", encoding="utf-8") as handle:
            handle.write("numpy==1\n")
        result = self.tool(self.run_command, "--lock", self.path("lock"))
        self.assertEqual(result.returncode, 0, result.stderr)
        record = self.record()
        self.assertEqual(record["status"], "finished")
        self.assertEqual(record["limits"]["image"], DIGEST)
        self.assertEqual(record["limits"]["network"], "none")
        self.assertEqual(record["lock"]["content"], ["numpy==1"])
        with open(self.path("log"), encoding="utf-8") as handle:
            self.assertEqual(handle.read(), "console text\n")

    def test_failure_status_is_kept(self):
        self.assertEqual(self.tool(self.run_command, mode="3").returncode, 3)
        self.assertEqual(self.record()["status"], "failed")

    def test_memory_kill_has_a_hint(self):
        self.tool(self.run_command, mode="137")
        self.assertIn("memory cap", self.record()["hint"])

    def test_timeout_stops_the_recorded_container(self):
        result = self.tool(self.run_command, mode="slow", seconds="1")
        self.assertEqual(result.returncode, 124)
        self.assertEqual(self.record()["status"], "timeout")
        with open(self.path("stopped"), encoding="utf-8") as handle:
            self.assertEqual(handle.read(), f"stop -t 10 {CONTAINER_ID}\n")

    def test_timeout_without_a_recorded_id_stops_nothing_and_warns(self):
        result = self.tool(self.run_command, mode="slow", seconds="1", container_id="")
        self.assertEqual(result.returncode, 124)
        self.assertIn("WARNING", result.stderr)
        self.assertFalse(self.record()["container_stopped"])
        self.assertFalse(os.path.exists(self.path("stopped")))

    def test_command_without_an_id_file_is_refused(self):
        at = self.run_command.index("--cidfile")
        refused = self.tool(self.run_command[:at] + self.run_command[at + 2:])
        self.assertEqual(refused.returncode, 2)
        self.assertIn("--cidfile", refused.stderr)

    def test_host_value_of_a_variable_is_refused(self):
        for option in (["--env", "HOME"], ["-e", "HOME"], ["--env=HOME"], ["-eHOME"]):
            with self.subTest(option=option):
                refused = self.tool(self.run_command[:2] + option + self.run_command[2:])
                self.assertEqual(refused.returncode, 2)

    def test_exec_takes_its_limits_from_the_creating_command(self):
        with open(self.path("created"), "w", encoding="utf-8") as handle:
            handle.write(shlex.join(self.run_command))
        command = ["docker", "exec", "research-a-1", "python", "/code/a.py"]
        self.assertEqual(self.tool(command).returncode, 2)
        hidden = command[:2] + ["--detach"] + command[2:]
        refused = self.tool(hidden, "--created", self.path("created"))
        self.assertIn("option not allowed: --detach", refused.stderr)
        result = self.tool(command, "--created", self.path("created"))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.record()["limits"]["memory"], "4g")

    def test_unsafe_commands_never_start(self):
        online = [x.replace("none", "bridge") for x in self.run_command]
        wide = self.run_command[:2] + ["--privileged"] + self.run_command[2:]
        other = [x.replace("research-a-1", "database") for x in self.run_command]
        caps = self.run_command[:2] + ["--cap-add=ALL"] + self.run_command[2:]
        engine = self.run_command[:2] + ["--use-api-socket"] + self.run_command[2:]
        borrowed = self.run_command[:2] + ["--volumes-from", "db"] + self.run_command[2:]
        refused_commands = (
            ["python", "a.py"], ["docker", "rm", "x"], online, wide, other, caps, engine, borrowed
        )
        for command in refused_commands:
            with self.subTest(command=command):
                self.assertEqual(self.tool(command).returncode, 2)
                self.assertFalse(os.path.exists(self.path("log")))
        shared = [x.replace("none", "host") for x in self.run_command]
        refused = self.tool(shared, "--relaxed", "network: approved")
        self.assertIn("must be none or bridge", refused.stderr)
        self.assertEqual(self.tool(online, "--relaxed", "network: approved").returncode, 0)


if __name__ == "__main__":
    unittest.main()
