import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HOME_FOLDER = Path(__file__).resolve().parent


def take_reply(prompt):
    plan = json.loads((HOME_FOLDER / "plan.json").read_text(encoding="utf-8"))
    matching = [(number, rule["replies"]) for number, rule in enumerate(plan) if rule["match"] in prompt]
    if not matching:
        raise SystemExit("no rule for the prompt: " + prompt[:200])
    number, replies = matching[0]
    return replies[min(claim_turn(number), len(replies) - 1)]


def claim_turn(rule_number):
    turns = (turn for turn in range(1000) if claim(HOME_FOLDER / f"used-{rule_number}-{turn}"))
    return next(turns)


def claim(path):
    flags = os.O_CREAT | os.O_EXCL
    try:
        file = os.open(path, flags)
    except FileExistsError:
        return False
    os.close(file)
    return True


def record_call(prompt):
    call = {
        "argv": sys.argv[1:],
        "cwd": os.getcwd(),
        "env": sorted(os.environ),
        "path": os.environ.get("PATH", ""),
        "prompt": prompt,
        "files": sorted(str(p.relative_to(os.getcwd())) for p in Path.cwd().rglob("*") if ".git/" not in str(p)),
    }
    name = f"call-{time.time_ns()}-{os.getpid()}.json"
    (HOME_FOLDER / name).write_text(json.dumps(call), encoding="utf-8")


def output_text(reply):
    return stream_text([*reply["stream"][:-1], *command_events(reply), reply["stream"][-1]]) if "runs" in reply else plain_text(reply)


def plain_text(reply):
    return stream_text(reply["stream"]) if "stream" in reply else answer_text(reply)


def command_events(reply):
    return [event for number, command in enumerate(reply["runs"], start=100) for event in run_command(str(number), command)]


def run_command(call_id, command):
    real = [name for name in ("horch", "gh", "claude", "herdr", "hc") if shutil.which(name) != str(Path.cwd().parent / "bin" / name)]
    if real:
        raise SystemExit(f"a real program would start: {real}")
    done = subprocess.run(["sh", "-c", command], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    call = {"type": "tool_use", "id": call_id, "name": "Bash", "input": {"command": command}}
    answer = {"type": "tool_result", "tool_use_id": call_id, "content": done.stdout}
    return [{"type": kind, "session_id": "s", "message": {"content": [part]}} for kind, part in (("assistant", call), ("user", answer))]


def stream_text(events):
    lines = [event if isinstance(event, str) else json.dumps(event) for event in events]
    return "".join(line.replace("SANDBOX", os.getcwd()) + "\n" for line in lines)


def answer_text(reply):
    usage = {"fake": {"inputTokens": 10, "outputTokens": 5, "cacheReadInputTokens": 0, "cacheCreationInputTokens": 0, "costUSD": 0.01}}
    return json.dumps({"type": "result", "result": reply.get("text", ""), "is_error": reply.get("is_error", False), "modelUsage": usage})


def session_folder():
    return Path(os.environ["CLAUDE_CONFIG_DIR"], "projects", re.sub("[^A-Za-z0-9]", "-", os.getcwd()))


def save_nested_agent():
    folder = session_folder() / "s/subagents"
    folder.mkdir(parents=True)
    (folder / "agent-1.meta.json").write_text("{}", encoding="utf-8")


def save_session(loaded_rules):
    folder = session_folder()
    rows = [{"type": "user"}, *({"type": "attachment", "attachment": {"type": "nested_memory", "path": f"{os.getcwd()}/{rule}"}} for rule in loaded_rules)]
    (folder / "s.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")


def leave_files(reply):
    folder = Path.cwd()
    keeps_session = "--no-session-persistence" not in sys.argv
    files = reply.get("writes", {})
    for name, text in files.items():
        (folder / name).write_text(text, encoding="utf-8")
    if keeps_session:
        save_session(reply.get("loaded_rules", []))


def leave_process(command):
    process = subprocess.Popen(["sh", "-c", command], start_new_session=True, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    (HOME_FOLDER / f"left-{process.pid}").touch()


def change_settings(reply):
    if "settings" in reply:
        Path(os.environ["CLAUDE_CONFIG_DIR"], ".claude.json").write_text(reply["settings"], encoding="utf-8")


def send(reply):
    if "leaves" in reply:
        leave_process(reply["leaves"])
    sys.stderr.write(reply.get("stderr", ""))
    print(output_text(reply), end="", flush=True)
    time.sleep(reply.get("sleep", 0))


def answer():
    prompt = sys.stdin.buffer.read().decode("utf-8")
    record_call(prompt)
    reply = take_reply(prompt)
    if "stream" in reply:
        save_nested_agent()
    leave_files(reply)
    change_settings(reply)
    send(reply)
    raise SystemExit(reply.get("exit", 0))


def print_version():
    print((HOME_FOLDER / "version").read_text(encoding="utf-8"))


def main():
    act = print_version if sys.argv[1:] == ["--version"] else answer
    act()


main()
