# Script: run_limited.py

Starts 1 `docker run` or `docker exec` command, stops its container when the
agreed time is over, and writes the console log and the run record. The full
Docker command stays visible on its command line. Save the Python block as
`run_limited.py` in `tools/`. It stops the container by the id that Docker
wrote to the `--cidfile`, never by a name.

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
import time

IMAGE = re.compile(r"([a-z0-9][a-zA-Z0-9._:/-]*@)?sha256:[0-9a-f]{64}")
FACTS = {
    "--network": "network",
    "--memory": "memory",
    "--cpus": "cpus",
    "--pids-limit": "pids",
    "--user": "user",
    "--gpus": "gpus",
    "--name": "container",
    "--cidfile": "id_file",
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
    "--use-api-socket", "--volumes-from",
}
NEVER_ON_EXEC = {"--user", "-u"}
CONTAINER_ID = re.compile(r"[0-9a-f]{64}")
ID_WAIT_SECONDS = 10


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


def variables(options):
    for index, item in enumerate(options):
        if item in ("-e", "--env"):
            yield options[index + 1]
        elif item.startswith("--env="):
            yield item[len("--env="):]
        elif item.startswith("-e"):
            yield item[len("-e"):]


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
    need("id_file" in found, "no --cidfile in the command that made the container")
    if not is_exec:
        options = command[:command.index(found["image"])]
    banned = NEVER | (NEVER_ON_EXEC if is_exec else set())
    for item in options:
        need(item.split("=")[0] not in banned, f"option not allowed: {item}")
    for variable in variables(options):
        need("=" in variable, f"a variable without a value copies it from the host: {variable}")
    need(found.get("network") in ("none", "bridge"), "--network must be none or bridge")
    need(found["network"] == "none" or args.relaxed, "network access needs --relaxed")
    return found


def recorded_id(id_file):
    give_up = time.monotonic() + ID_WAIT_SECONDS
    while time.monotonic() < give_up:
        if os.path.exists(id_file):
            with open(id_file, encoding="utf-8") as handle:
                text = handle.read().strip()
            if CONTAINER_ID.fullmatch(text):
                return text
        time.sleep(0.1)
    return None


def stop(container, log):
    if container is None:
        return False
    command = ["docker", "stop", "-t", "10", container]
    return subprocess.run(command, stdout=log, stderr=log).returncode == 0


def execute(args, command, id_file):
    with open(args.log, "xb") as log:
        process = subprocess.Popen(
            command, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT
        )
        try:
            return process.wait(timeout=args.seconds), False, True
        except subprocess.TimeoutExpired:
            stopped = stop(recorded_id(id_file), log)
        try:
            return process.wait(timeout=30 if stopped else 0), True, stopped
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
    code, timed_out, stopped = execute(args, command, found["id_file"])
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
        print(f"WARNING: {args.container} is not stopped, it can still run", file=sys.stderr)
    return 124 if timed_out else code


if __name__ == "__main__":
    sys.exit(main())
```
