# Script: run_limited.py

Starts 1 `docker run` or `docker exec` command, stops its container when the
agreed time is over, and writes the console log and the run record. The full
Docker command stays visible on its command line. Save the first block as
`run_limited.py` in `tools/`, and the second as `test_run_limited.py` beside
it.

```text
python3 run_limited.py --container <name> --seconds <n> --log <new file>
  --record <new file> [--lock <file>] [--created <file>] [--relaxed "<text>"]
  -- docker run ...
```

- `--created` is needed for `docker exec`. It names the text file that holds
  the command which made the container, so the record can state its limits.
- `--lock` adds the package list and its SHA-256 to the record.
- `--relaxed` can be repeated. Give 1 for each limit that was loosened, with
  the approval. A run with network access is refused without it.
- Keep the log and the record outside every folder that a container can write.
- Exit value: that of the research command, or 124 after a timeout, or 2 when
  the script refused to start.

```python
import argparse
import datetime
import hashlib
import json
import os
import re
import shlex
import subprocess
import sys

IMAGE = re.compile(r"([a-z0-9][a-zA-Z0-9._:/-]*@)?sha256:[0-9a-f]{64}")
FACTS = {
    "--network": "network",
    "--memory": "memory",
    "--cpus": "cpus",
    "--pids-limit": "pids",
    "--user": "user",
    "--gpus": "gpus",
    "--name": "container",
}
HINTS = {
    125: "Docker itself refused the command: read the log",
    126: "the program in the container cannot be executed",
    127: "the program is not in the image",
    137: "killed: most often the memory cap was reached",
}
NEVER = {
    "--privileged", "--env-file", "--volume", "-v", "--pid", "--ipc", "--device",
    "--cap-add", "--net", "--uts", "--userns", "--cgroupns", "-d", "--detach",
}
NEVER_ON_EXEC = {"--user", "-u"}


class Refused(Exception):
    pass


def need(condition, message):
    if not condition:
        raise Refused(message)


def facts(command):
    found = {}
    for index, item in enumerate(command):
        if IMAGE.fullmatch(item):
            found["image"] = item
            break
        if item in FACTS:
            found[FACTS[item]] = command[index + 1]
    return found


def check(args, command):
    need(command[:1] == ["docker"], "the command must start with docker")
    need(command[1:2] in (["run"], ["exec"]), "only docker run and docker exec")
    need(args.seconds > 0, "--seconds must be above 0")
    is_exec = command[1] == "exec"
    if is_exec:
        need(args.created, "docker exec needs --created")
        need(args.container in command, "--container is not in the command")
        options = command[:command.index(args.container)]
        with open(args.created, encoding="utf-8") as handle:
            origin = shlex.split(handle.read())
    else:
        need("--detach" not in command, "a detached container has no exit status here")
        origin = options = command
    found = facts(origin)
    need("image" in found, "no image digest in the command")
    need(found.get("container") == args.container, "--container is another container")
    if not is_exec:
        options = command[:command.index(found["image"])]
    banned = NEVER | (NEVER_ON_EXEC if is_exec else set())
    for item in options:
        need(item.split("=")[0] not in banned, f"option not allowed: {item}")
    need(found.get("network") in ("none", "bridge"), "--network must be none or bridge")
    need(found["network"] == "none" or args.relaxed, "network access needs --relaxed")
    return found


def execute(args, command):
    with open(args.log, "xb") as log:
        process = subprocess.Popen(
            command, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT
        )
        try:
            return process.wait(timeout=args.seconds), False, True
        except subprocess.TimeoutExpired:
            stop = ["docker", "stop", "-t", "10", args.container]
            stopped = subprocess.run(stop, stdout=log, stderr=log).returncode == 0
        try:
            return process.wait(timeout=30), True, stopped
        except subprocess.TimeoutExpired:
            process.kill()
            return process.wait(), True, stopped


def lock_facts(path):
    with open(path, encoding="utf-8") as handle:
        text = handle.read()
    digest = hashlib.sha256(text.encode()).hexdigest()
    return {"sha256": digest, "content": text.splitlines()}


def now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat(timespec="seconds")


def outcome(code, timed_out):
    if timed_out:
        return "timeout"
    return "finished" if code == 0 else "failed"


def main():
    split = sys.argv.index("--") if "--" in sys.argv else len(sys.argv)
    command = sys.argv[split + 1:]
    parser = argparse.ArgumentParser(allow_abbrev=False)
    for option in ("container", "log", "record"):
        parser.add_argument(f"--{option}", required=True)
    parser.add_argument("--seconds", type=int, required=True)
    parser.add_argument("--lock")
    parser.add_argument("--created")
    parser.add_argument("--relaxed", action="append", default=[])
    args = parser.parse_args(sys.argv[1:split])
    try:
        found = check(args, command)
        need(not os.path.exists(args.record), "the record file exists")
        need(not os.path.exists(args.log), "the log file exists")
        lock = lock_facts(args.lock) if args.lock else None
    except (Refused, OSError) as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    started = now()
    code, timed_out, stopped = execute(args, command)
    record = {
        "status": outcome(code, timed_out),
        "exit_status": code,
        "hint": None if timed_out else HINTS.get(code),
        "container_stopped": stopped,
        "started": started,
        "ended": now(),
        "time_limit_seconds": args.seconds,
        "limits": found,
        "relaxed": args.relaxed,
        "command": command,
        "lock": lock,
        "log": args.log,
    }
    with open(args.record, "x", encoding="utf-8") as handle:
        json.dump(record, handle, indent=2)
    print(f"{record['status']}, exit status {code}, record {args.record}")
    if not stopped:
        print(f"WARNING: docker stop failed for {args.container}", file=sys.stderr)
    return 124 if timed_out else code


if __name__ == "__main__":
    sys.exit(main())
```

```python
import json
import os
import shlex
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
TOOL = os.path.join(HERE, "run_limited.py")
DIGEST = "python@sha256:" + "c" * 64
FAKE = """#!/bin/sh
if [ "$1" = stop ]; then
  echo "$@" > "$FAKE_DIR/stopped"
  kill "$(cat "$FAKE_DIR/pid")"
  exit 0
fi
echo "console text"
echo $$ > "$FAKE_DIR/pid"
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
        self.run_command = [
            "docker", "run", "--rm", "--name", "research-a-1", "--network", "none",
            "--memory", "4g", "--entrypoint", "python", DIGEST, "/code/a.py",
        ]

    def path(self, name):
        return os.path.join(self.root, name)

    def tool(self, command, *extra, mode="0", seconds="20"):
        env = dict(os.environ, FAKE_DIR=self.root, FAKE_MODE=mode)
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

    def test_timeout_stops_the_named_container(self):
        result = self.tool(self.run_command, mode="slow", seconds="1")
        self.assertEqual(result.returncode, 124)
        self.assertEqual(self.record()["status"], "timeout")
        with open(self.path("stopped"), encoding="utf-8") as handle:
            self.assertEqual(handle.read(), "stop -t 10 research-a-1\n")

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
        for command in (["python", "a.py"], ["docker", "rm", "x"], online, wide, other, caps):
            with self.subTest(command=command):
                self.assertEqual(self.tool(command).returncode, 2)
                self.assertFalse(os.path.exists(self.path("log")))
        shared = [x.replace("none", "host") for x in self.run_command]
        refused = self.tool(shared, "--relaxed", "network: approved")
        self.assertIn("must be none or bridge", refused.stderr)
        self.assertEqual(self.tool(online, "--relaxed", "network: approved").returncode, 0)


if __name__ == "__main__":
    unittest.main()
```
