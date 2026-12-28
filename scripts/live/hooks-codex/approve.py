import contextlib
import json
import os
import signal
import subprocess
import sys
import threading

LIMIT_SECS = 30


def stop(server):
    with contextlib.suppress(OSError):
        os.killpg(server.pid, signal.SIGKILL)


def listed_hooks(folder):
    command = ["codex", "app-server"]
    server = subprocess.Popen(command, cwd=folder, stdin=-1, stdout=-1, text=True, start_new_session=True)
    limit = threading.Timer(LIMIT_SECS, stop, [server])
    limit.daemon = True
    limit.start()
    for message in (
        {"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "live-check", "version": "0"}}},
        {"method": "initialized"},
        {"id": 2, "method": "hooks/list", "params": {"cwds": [folder]}},
    ):
        server.stdin.write(json.dumps(message) + "\n")
    server.stdin.flush()
    answers = (json.loads(line) for line in server.stdout)
    listed = next((answer["result"]["data"] for answer in answers if answer.get("id") == 2), None)
    stop(server)
    return listed


folder, home = sys.argv[1:]
listed = listed_hooks(folder)
if listed is None:
    sys.exit(f"approve.py: codex app-server gives no hook list in {LIMIT_SECS} s")
with open(f"{home}/config.toml", "a") as config:
    for hook in (hook for entry in listed for hook in entry["hooks"]):
        if hook["source"] == "user":
            config.write(f"[hooks.state.{json.dumps(hook['key'])}]\n")
            config.write(f"trusted_hash = {json.dumps(hook['currentHash'])}\n")
