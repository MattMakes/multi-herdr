import contextlib
import json
import os
import signal
import subprocess
import sys
import threading

LIMIT_SECS = 30


def requests_for(folder):
    client = {"name": "live-check", "version": "0"}
    return (
        {"id": 1, "method": "initialize", "params": {"clientInfo": client}},
        {"method": "initialized"},
        {"id": 2, "method": "hooks/list", "params": {"cwds": [folder]}},
    )


def ask(server, folder):
    server.stdin.write("".join(f"{json.dumps(request)}\n" for request in requests_for(folder)))
    server.stdin.flush()
    answers = (json.loads(line) for line in server.stdout)
    return next((answer["result"]["data"] for answer in answers if answer.get("id") == 2), None)


def start_server(folder):
    command = ["codex", "app-server"]
    return subprocess.Popen(command, cwd=folder, stdin=-1, stdout=-1, text=True, start_new_session=True)


def listed_hooks(folder):
    server = start_server(folder)
    limit = threading.Timer(LIMIT_SECS, os.killpg, [server.pid, signal.SIGKILL])
    limit.daemon = True
    limit.start()
    try:
        listed = ask(server, folder)
    finally:
        limit.cancel()
        with contextlib.suppress(OSError):
            os.killpg(server.pid, signal.SIGKILL)
    if listed is None:
        sys.exit(f"approve.py: codex app-server gives no hook list in {LIMIT_SECS} s")
    return listed


folder, home = sys.argv[1:]
listed = listed_hooks(folder)
with open(f"{home}/config.toml", "a") as config:
    for hook in (hook for entry in listed for hook in entry["hooks"]):
        if hook["source"] == "user":
            config.write(f"[hooks.state.{json.dumps(hook['key'])}]\n")
            config.write(f"trusted_hash = {json.dumps(hook['currentHash'])}\n")
