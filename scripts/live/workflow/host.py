import contextlib
import functools
import json
import os
import re
import shlex
import shutil
import signal
import sqlite3
import subprocess
import tempfile
import time
from pathlib import Path

from ledger import Ledger, Transcript, append_text
from runfolder import Refused, RunFolder

WAIT_SECS = 60
SEND_TRIES = 3
SEND_WAIT_SECS = 20
STOP_WAIT_SECS = 10
HORCH_LIMIT_SECS = 300
EXIT_NO_ANSWER = 124
COMMAND_SHOWN = 200
AGENT_MONITOR = "fsmonitor--daemon"
HELPER_PROGRAM = "npm exec"
CHANNEL_DIALOG = ("Loading development channels", "server:horch", "\u276f 1. I am using this for local development")
HORCH_SEEN = "command -v horch; horch --version"
PROBE_SCRIPT = f"p=$PATH; . ~/.zshrc >/dev/null 2>&1; PATH=$p; {HORCH_SEEN}; zsh -lc '{HORCH_SEEN}' </dev/null 2>/dev/null | tail -2; printenv UI_PROP_TESTER_BIN; echo end"


def paused(done, pause: float) -> bool:
    time.sleep(pause)
    return done()


def wait_until(done, seconds: float, pause: float = 0.5) -> bool:
    deadline = time.monotonic() + seconds
    met = done()
    while not met and time.monotonic() < deadline:
        met = paused(done, pause)
    return met


def exit_within(command: list, seconds: float, out, err, **options) -> int:
    with contextlib.suppress(subprocess.TimeoutExpired):
        return subprocess.run(command, stdout=out, stderr=err, timeout=seconds, **options).returncode
    err.write(f"no answer in {seconds} s\n")
    return EXIT_NO_ANSWER


def written_in(file) -> str:
    file.seek(0)
    text = file.read()
    file.close()
    return text


def bounded_run(command: list, seconds: float, **options) -> subprocess.CompletedProcess:
    scratch = functools.partial(tempfile.TemporaryFile, "w+", errors="replace")
    out, err = scratch(), scratch()
    code = exit_within(command, seconds, out, err, **options)
    return subprocess.CompletedProcess(command, code, written_in(out), written_in(err))


def limited_run(command: list, **options) -> subprocess.CompletedProcess:
    return bounded_run(command, HORCH_LIMIT_SECS, **options)


def listed_processes(*flags: str) -> dict:
    command = ["ps", *flags, "-o", "pid=,command="]
    shown = subprocess.run(command, capture_output=True, text=True, errors="replace").stdout
    rows = (line.strip().partition(" ") for line in shown.splitlines())
    return {int(pid): rest for pid, _, rest in rows}


def environments() -> dict:
    arguments = listed_processes("-axww")
    both = listed_processes("axeww")
    return {
        pid: f"{both[pid][len(shown) :]} "
        for pid, shown in arguments.items()
        if pid != os.getpid() and both.get(pid, "").startswith(shown)
    }


def session_argument(pid: int) -> str:
    found = re.search(r" --session-id (\S+)", listed_processes("-axww").get(pid, ""))
    return found.group(1) if found else ""


def typed_command(line: str) -> str:
    wrapped = re.search(r"\beval '(.*)'(?: < /dev/null)? && pwd -P", line)
    typed = wrapped[1].replace("'\"'\"'", "'") if wrapped else line
    return " ".join(typed.replace("\\012", " ").split())[:COMMAND_SHOWN]


def process_table() -> list:
    listing = ["ps", "-axww", "-o", "pid=,ppid=,pgid=,stat=,command="]
    shown = subprocess.run(listing, capture_output=True, text=True, errors="replace").stdout
    rows = (line.split(None, 4) for line in shown.splitlines())
    return [fields for fields in rows if len(fields) == 5]


def group_of(rows: list, pid: int) -> str:
    return next((fields[2] for fields in rows if fields[0] == str(pid)), "")


def is_own_command(fields: list, group: str) -> bool:
    pid, own, state, line = fields[0], fields[2], fields[3], fields[4]
    helper = AGENT_MONITOR in line or line.startswith(HELPER_PROGRAM)
    return pid == own != group and "s" in state and not state.startswith("Z") and not helper


def running_commands(agent_pid: int) -> list:
    rows = process_table()
    group = group_of(rows, agent_pid)
    members = {fields[0] for fields in rows if fields[2] == group}
    started = (fields for fields in rows if fields[1] in members)
    return [typed_command(fields[4]) for fields in started if is_own_command(fields, group)]


def session_records(db: Path) -> list:
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=30)
    wanted = "SELECT record_json FROM session_records"
    with contextlib.closing(conn):
        rows = conn.execute(wanted).fetchall()
    return [json.loads(row[0]) for row in rows]


def ended(process: subprocess.Popen) -> None:
    process.terminate()
    with contextlib.suppress(subprocess.TimeoutExpired):
        process.wait(WAIT_SECS)
    process.kill()
    process.wait()


def signal_process(pid: int, sent: int) -> None:
    subprocess.run(["kill", f"-{int(sent)}", str(pid)], capture_output=True)


def has_report(report: Path) -> bool:
    return report.is_file() and report.read_text().endswith("end\n")


def has_new_entry(transcript: Transcript, before: int) -> bool:
    return transcript.user_count() > before


def active_runs(ledger: Ledger) -> list:
    found = []
    with contextlib.suppress(sqlite3.DatabaseError):
        found = ledger.rows("SELECT run_id FROM runs WHERE status = 'active'")
    return found


class Host:
    def __init__(self, run: RunFolder, env: dict):
        self.run = run
        self.env = env
        self.server = None
        self.pane = ""
        self.workspace = ""
        self.session = ""
        self.bin = env.get("HORCH_HERDR_BIN") or shutil.which("herdr", path=env["PATH"])

    def run_herdr(self, *args: str) -> subprocess.CompletedProcess:
        return bounded_run([self.bin, *args], WAIT_SECS, env=self.env)

    def herdr(self, *args: str) -> str:
        done = self.run_herdr(*args)
        if done.returncode != 0:
            raise Refused(f"herdr {' '.join(args[:2])} exits {done.returncode}: {done.stderr.strip()}")
        return done.stdout

    def answers(self, *args: str) -> bool:
        return self.run_herdr(*args).returncode == 0

    def result(self, *args: str) -> dict:
        return json.loads(self.herdr(*args).strip())["result"]

    def horch(self, *args: str) -> subprocess.CompletedProcess:
        command = [str(self.run.horch), *args]
        done = bounded_run(command, HORCH_LIMIT_SECS, env=self.env, cwd=self.run.project)
        text = f"$ horch {shlex.join(args)}\n{done.stdout}{done.stderr}[exit {done.returncode}]\n"
        append_text(self.run.logs / "horch.log", text)
        return done

    def spawn_server(self) -> subprocess.Popen:
        log = (self.run.logs / "herdr-server.log").open("a")
        output = {"stdin": subprocess.DEVNULL, "stdout": log, "stderr": log}
        command = [self.bin, "server"]
        server = subprocess.Popen(command, env=self.env, cwd=self.run.base, start_new_session=True, **output)
        log.close()
        return server

    def start_server(self) -> None:
        self.server = self.spawn_server()
        silent = f"the herdr server of {self.run.session} did not answer in {WAIT_SECS} s"
        if not wait_until(functools.partial(self.answers, "workspace", "list"), WAIT_SECS):
            raise Refused(silent)

    def probe_command(self, report: Path) -> str:
        path = shlex.quote(f"{self.run.horch.parent}:")
        return f'env PATH={path}"$PATH" zsh -c {shlex.quote(PROBE_SCRIPT)} > {shlex.quote(str(report))}'

    def report_of_probe(self) -> list:
        report = self.run.logs / "probe.txt"
        made = self.result("workspace", "create", "--label", "probe", "--cwd", str(self.run.project), "--no-focus")
        self.herdr("pane", "run", made["root_pane"]["pane_id"], self.probe_command(report))
        finished = wait_until(functools.partial(has_report, report), WAIT_SECS)
        self.herdr("workspace", "close", made["workspace"]["workspace_id"])
        if not finished:
            raise Refused(f"the probe pane wrote no report: {report}")
        return report.read_text().splitlines()[:-1]

    def probe(self, tester) -> list:
        seen = self.report_of_probe()
        self.check_probe(seen, tester)
        return seen

    def check_probe(self, seen: list, tester) -> None:
        asked = limited_run([str(self.run.horch), "--version"])
        version = asked.stdout.strip() or asked.stderr.strip()
        self.check_horch_seen("the pane", seen[:2], version)
        self.check_horch_seen("a login shell of the pane", seen[2:4], version)
        unseen = f"the pane does not see UI_PROP_TESTER_BIN={tester}: {seen[4:]}"
        if tester and seen[4:] != [str(tester)]:
            raise Refused(unseen)

    def check_horch_seen(self, shell: str, found: list, version: str) -> None:
        wanted = [str(self.run.horch), version]
        other = f"{shell} runs another horch: {found}, not {self.run.horch} {version}"
        if found != wanted:
            raise Refused(other)

    def orchestrator_record(self) -> dict:
        db = self.run.state / "ledger.sqlite3"
        rows = session_records(db)
        found = [row for row in rows if row.get("role") == "orchestrator" and row.get("session_id")]
        if not found:
            raise Refused(f"horch fleet recorded no orchestrator session in {db}")
        return found[-1]

    def start_fleet(self) -> None:
        done = self.horch("fleet", "opus", "--cwd", str(self.run.project), "--no-update")
        if done.returncode != 0:
            raise Refused(f"horch fleet exits {done.returncode}: {done.stderr.strip()}")
        record = self.orchestrator_record()
        self.workspace = record["workspace_id"]
        self.session = record["session_id"]
        self.pane = self.result("pane", "list", "--workspace", self.workspace)["panes"][0]["pane_id"]

    def transcript_of(self, session: str) -> Transcript:
        config = self.env.get("CLAUDE_CONFIG_DIR") or Path(self.env["HOME"]) / ".claude"
        return Transcript(Path(config), session)

    def transcript(self) -> Transcript:
        return self.transcript_of(self.session)

    def screen(self, pane: str) -> str:
        shown = self.run_herdr("pane", "read", pane, "--source", "visible")
        return "" if shown.returncode else shown.stdout

    def press_enter(self) -> None:
        self.herdr("pane", "send-keys", self.pane, "enter")

    def accept_channel_dialog(self) -> bool:
        shown = self.screen(self.pane)
        asked = all(part in shown for part in CHANNEL_DIALOG)
        if asked:
            self.press_enter()
        return asked

    def entered(self, transcript: Transcript, before: int) -> bool:
        self.press_enter()
        return wait_until(functools.partial(has_new_entry, transcript, before), SEND_WAIT_SECS)

    def send(self, text: str) -> bool:
        transcript = self.transcript()
        before = transcript.user_count()
        self.herdr("pane", "send-text", self.pane, text)
        return any(self.entered(transcript, before) for _ in range(SEND_TRIES))

    def marked_pids(self) -> list:
        mark = f" HORCH_STATE_DIR={self.run.state} "
        return [pid for pid, env in environments().items() if mark in env]

    def stop_workers(self, ledger: Ledger) -> None:
        runs = active_runs(ledger)
        for run in runs:
            self.horch("ledger", "auto-spawn", "pause", "--run", run["run_id"], "--reason", "the fire ended")
        self.horch("fleet", "stop")
        live = ledger.live_workers()
        for worker in live:
            self.horch("ledger", "stop", worker["worker_id"], "--run", worker["run_id"], "--reason", "the fire ended")

    def stop_server(self) -> None:
        self.answers("session", "stop", self.run.session)
        if self.server:
            ended(self.server)
        self.answers("session", "delete", self.run.session)

    def signal_marked(self, sent: int) -> list:
        found = self.marked_pids()
        for pid in found:
            signal_process(pid, sent)
        return found

    def stop(self, ledger: Ledger) -> list:
        stopped = []
        cleanup = contextlib.ExitStack()
        cleanup.callback(self.end_marked, stopped)
        with cleanup:
            self.stop_workers(ledger)
            self.stop_server()
        return stopped

    def end_marked(self, stopped: list) -> None:
        stopped.extend(self.signal_marked(signal.SIGTERM))
        if wait_until(lambda: not self.marked_pids(), STOP_WAIT_SECS):
            return
        self.signal_marked(signal.SIGKILL)
