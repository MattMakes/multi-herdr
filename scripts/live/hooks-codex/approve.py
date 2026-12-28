import contextlib
import functools
import json
import os
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

LIMIT_SECS = 30
TERM_WAIT_SECS = 5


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


def leads_a_group_of_its_own(pid):
    try:
        return os.getpgid(pid) == pid
    except ProcessLookupError:
        return True


def signal_server(server, sent):
    leads = leads_a_group_of_its_own(server.pid)
    with contextlib.suppress(OSError):
        os.killpg(server.pid, sent) if leads else server.send_signal(sent)


def still_runs(server):
    ended = server.poll() is not None
    try:
        os.killpg(server.pid, 0)
    except OSError:
        return not ended
    return True


def stop_server(server):
    signal_server(server, signal.SIGTERM)
    deadline = time.monotonic() + TERM_WAIT_SECS
    while still_runs(server) and time.monotonic() < deadline:
        time.sleep(0.05)
    if still_runs(server):
        signal_server(server, signal.SIGKILL)
    server.wait()


def listed_hooks(folder):
    server = start_server(folder)
    limit = threading.Timer(LIMIT_SECS, stop_server, [server])
    limit.daemon = True
    limit.start()
    try:
        listed = ask(server, folder)
    finally:
        limit.cancel()
        stop_server(server)
    if listed is None:
        sys.exit(f"approve.py: codex app-server gives no hook list in {LIMIT_SECS} s")
    return listed


def trust_user_hooks(folder, home):
    listed = listed_hooks(folder)
    with open(f"{home}/config.toml", "a") as config:
        for hook in (hook for entry in listed for hook in entry["hooks"]):
            if hook["source"] == "user":
                config.write(f"[hooks.state.{json.dumps(hook['key'])}]\n")
                config.write(f"trusted_hash = {json.dumps(hook['currentHash'])}\n")


STAND_IN = """#!{python}
import json, os, signal, subprocess, sys, time
from pathlib import Path
if sys.argv[1:] != ["app-server"]:
    sys.exit()
def note(name, pid):
    Path({folder!r}, name).write_text(str(pid))
note("server", os.getpid())
{body}
"""
BAD_LINE = """print("not json", flush=True)
time.sleep(60)"""
DEAF_TO_TERM = """signal.signal(signal.SIGTERM, signal.SIG_IGN)
child = subprocess.Popen([sys.executable, "-c", "import signal, time; signal.signal(signal.SIGTERM, signal.SIG_IGN); time.sleep(60)"])
note("child", child.pid)
print("not json", flush=True)
time.sleep(60)"""
NOTES_TERM = """signal.signal(signal.SIGTERM, lambda *_: (note("got-term", 1), sys.exit()))
print("not json", flush=True)
time.sleep(60)"""
SILENT = """time.sleep(60)"""
ONE_HOOK = """print(json.dumps({"id": 2, "result": {"data": [{"hooks": [
    {"source": "user", "key": "k", "currentHash": "h"},
    {"source": "plugin", "key": "p", "currentHash": "q"}]}]}}), flush=True)
time.sleep(60)"""


def stand_in(folder, body):
    codex = folder / "codex"
    codex.write_text(STAND_IN.format(python=sys.executable, folder=str(folder), body=body))
    codex.chmod(0o755)
    subprocess.run([str(codex)], check=True)


def is_alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


def left_of(folder):
    notes = [folder / name for name in ("server", "child")]
    pids = [int(note.read_text()) for note in notes if note.exists()]
    time.sleep(0.5)
    return [pid for pid in pids if is_alive(pid)]


def run_stand_in(folder, body):
    folder.mkdir()
    stand_in(folder, body)
    os.environ["PATH"] = f"{folder}{os.pathsep}{os.environ['PATH']}"
    try:
        trust_user_hooks(str(folder), str(folder))
    except (SystemExit, ValueError) as why:
        return type(why).__name__
    return ""


def stopped_case(folder, body, raised):
    found = run_stand_in(folder, body)
    left = left_of(folder)
    ok = found == raised and (folder / "server").exists() and not left
    return ok, f"raised {found or 'nothing'}, processes left: {left}"


def term_case(folder):
    ok, detail = stopped_case(folder, NOTES_TERM, "JSONDecodeError")
    return ok and (folder / "got-term").exists(), f"{detail}, TERM seen: {(folder / 'got-term').exists()}"


def hook_case(folder):
    ok, detail = stopped_case(folder, ONE_HOOK, "")
    config = folder / "config.toml"
    written = config.read_text() if config.exists() else ""
    return ok and written == '[hooks.state."k"]\ntrusted_hash = "h"\n', f"{detail}, config: {written!r}"


def shared_group_case(folder):
    sleeper = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
    stop_server(sleeper)
    return sleeper.returncode == -signal.SIGTERM, f"exit {sleeper.returncode}"


def silent_case(folder):
    global LIMIT_SECS
    LIMIT_SECS = 15
    return stopped_case(folder, SILENT, "SystemExit")


CASES = {
    "a line that is no JSON leaves no app-server": functools.partial(stopped_case, body=BAD_LINE, raised="JSONDecodeError"),
    "an app-server and a child that ignore TERM are killed": functools.partial(
        stopped_case, body=DEAF_TO_TERM, raised="JSONDecodeError"
    ),
    "the app-server gets TERM first": term_case,
    "a hook list writes the trust of the user hook only": hook_case,
    "no answer in the limit leaves no app-server": silent_case,
    "a process in the group of the caller is stopped alone": shared_group_case,
}


def self_test():
    global TERM_WAIT_SECS
    TERM_WAIT_SECS = 2
    failed = 0
    family = Path(__file__).resolve().parents[3] / ".worktrees/_scratch/live-hooks-codex"
    family.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=family) as scratch:
        for number, (name, case) in enumerate(CASES.items()):
            ok, detail = case(Path(scratch, str(number)))
            failed += not ok
            print(f"PASS {name}" if ok else f"FAIL {name}: {detail}", flush=True)
    return 1 if failed else 0


def main(arguments):
    if arguments == ["--self-test"]:
        return self_test()
    trust_user_hooks(*arguments)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
