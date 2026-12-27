import json
import subprocess
import sys

folder, home = sys.argv[1:]
server = subprocess.Popen(["codex", "app-server"], cwd=folder, stdin=-1, stdout=-1, text=True)
for message in (
    {"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "live-check", "version": "0"}}},
    {"method": "initialized"},
    {"id": 2, "method": "hooks/list", "params": {"cwds": [folder]}},
):
    server.stdin.write(json.dumps(message) + "\n")
server.stdin.flush()
answers = (json.loads(line) for line in server.stdout)
listed = next(answer["result"]["data"] for answer in answers if answer.get("id") == 2)
server.kill()
with open(f"{home}/config.toml", "a") as config:
    for hook in (hook for entry in listed for hook in entry["hooks"]):
        if hook["source"] == "user":
            config.write(f"[hooks.state.{json.dumps(hook['key'])}]\n")
            config.write(f"trusted_hash = {json.dumps(hook['currentHash'])}\n")
