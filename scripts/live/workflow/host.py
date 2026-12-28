import contextlib
import json
import os
import shlex
import shutil
import signal
import sqlite3
import subprocess
import time
from pathlib import Path

from ledger import LIVE_WORKERS, Ledger, Transcript
from runfolder import Refused, RunFolder

WAIT_SECS = 60
SEND_TRIES = 3
SEND_WAIT_SECS = 20
STOP_WAIT_SECS = 10
CHANNEL_DIALOG = ("Loading development channels", "server:horch", "\u276f 1. I am using this for local development")
PROBE_SCRIPT = "p=$PATH; . ~/.zshrc >/dev/null 2>&1; PATH=$p; command -v horch; horch --version; printenv UI_PROP_TESTER_BIN; echo end"


def wait_until(done, seconds: float, pause: float = 0.5) -> bool:
    deadline = time.monotonic() + seconds
    while not done():
        if time.monotonic() >= deadline:
            return False
        time.sleep(pause)
    return True


def listed_processes(*flags: str) -> dict:
    command = ["ps", *flags, "-o", "pid=,command="]
    shown = subprocess.run(command, capture_output=True, text=True, errors="replace").stdout
    rows = (line.strip().partition(" ") for line in shown.splitlines())
    return {int(pid): rest for pid, _, rest in rows}


def environments() -> dict:
    arguments = listed_processes("-axww")
    both = listed_processes("eww", "-ax")
    return {
        pid: f"{both[pid][len(shown) :]} "
        for pid, shown in arguments.items()
        if pid != os.getpid() and both.get(pid, "").startswith(shown)
    }


class Host:
    def __init__(self, run: RunFolder, env: dict):
        self.run = run
        self.env = env
        self.server = None
        self.pane = ""
        self.workspace = ""
        self.session = ""
        self.bin = env.get("HORCH_HERDR_BIN") or shutil.which("herdr", path=env["PATH"])

    def herdr(self, *args: str) -> str:
        done = subprocess.run([self.bin, *args], env=self.env, capture_output=True, text=True, timeout=WAIT_SECS)
        if done.returncode != 0:
            raise Refused(f"herdr {' '.join(args[:2])} exits {done.returncode}: {done.stderr.strip()}")
        return done.stdout

    def answers(self, *args: str) -> bool:
        with contextlib.suppress(Refused, subprocess.TimeoutExpired):
            self.herdr(*args)
            return True
        return False

    def result(self, *args: str) -> dict:
        return json.loads(self.herdr(*args).strip())["result"]

    def horch(self, *args: str) -> subprocess.CompletedProcess:
        done = subprocess.run(
            [str(self.run.horch), *args], env=self.env, cwd=self.run.project, capture_output=True, text=True
        )
        with open(self.run.logs / "horch.log", "a") as log:
            log.write(f"$ horch {shlex.join(args)}\n{done.stdout}{done.stderr}[exit {done.returncode}]\n")
        return done

    def start_server(self) -> None:
        with open(self.run.logs / "herdr-server.log", "a") as log:
            self.server = subprocess.Popen(
                [self.bin, "server"],
                env=self.env,
                cwd=self.run.base,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=log,
                start_new_session=True,
            )
        if not wait_until(lambda: self.answers("workspace", "list"), WAIT_SECS):
            raise Refused(f"the herdr server of {self.run.session} did not answer in {WAIT_SECS} s")

    def probe(self, tester) -> list:
        report = self.run.logs / "probe.txt"
        made = self.result("workspace", "create", "--label", "probe", "--cwd", str(self.run.project), "--no-focus")
        path = f"{self.run.horch.parent}:"
        command = f'env PATH={shlex.quote(path)}"$PATH" zsh -c {shlex.quote(PROBE_SCRIPT)} > {shlex.quote(str(report))}'
        self.herdr("pane", "run", made["root_pane"]["pane_id"], command)
        finished = wait_until(lambda: report.is_file() and report.read_text().endswith("end\n"), WAIT_SECS)
        self.herdr("workspace", "close", made["workspace"]["workspace_id"])
        if not finished:
            raise Refused(f"the probe pane wrote no report: {report}")
        seen = report.read_text().splitlines()[:-1]
        self.check_probe(seen, tester)
        return seen

    def check_probe(self, seen: list, tester) -> None:
        version = subprocess.run([str(self.run.horch), "--version"], capture_output=True, text=True).stdout.strip()
        if seen[:2] != [str(self.run.horch), version]:
            raise Refused(f"the pane runs another horch: {seen[:2]}, not {self.run.horch} {version}")
        if tester and seen[2:] != [str(tester)]:
            raise Refused(f"the pane does not see UI_PROP_TESTER_BIN={tester}: {seen[2:]}")

    def orchestrator_record(self) -> dict:
        db = self.run.state / "ledger.sqlite3"
        with contextlib.closing(sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=30)) as conn:
            rows = [json.loads(row[0]) for row in conn.execute("SELECT record_json FROM session_records")]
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

    def transcript(self) -> Transcript:
        default = Path(self.env["HOME"]) / ".claude"
        return Transcript(Path(self.env.get("CLAUDE_CONFIG_DIR") or default), self.session)

    def screen(self, pane: str) -> str:
        with contextlib.suppress(Refused, subprocess.TimeoutExpired):
            return self.herdr("pane", "read", pane, "--source", "visible")
        return ""

    def accept_channel_dialog(self) -> bool:
        shown = self.screen(self.pane)
        if not all(part in shown for part in CHANNEL_DIALOG):
            return False
        self.herdr("pane", "send-keys", self.pane, "enter")
        return True

    def send(self, text: str) -> bool:
        transcript = self.transcript()
        before = transcript.user_count()
        self.herdr("pane", "send-text", self.pane, text)
        for _ in range(SEND_TRIES):
            self.herdr("pane", "send-keys", self.pane, "enter")
            if wait_until(lambda: transcript.user_count() > before, SEND_WAIT_SECS):
                return True
        return False

    def marked_pids(self) -> list:
        mark = f" HORCH_STATE_DIR={self.run.state} "
        return [pid for pid, env in environments().items() if mark in env]

    def stop_workers(self, ledger: Ledger) -> None:
        self.horch("fleet", "stop")
        for worker in ledger.workers():
            if worker["kind"] == "worker" and worker["status"] in LIVE_WORKERS:
                self.horch("ledger", "stop", worker["worker_id"], "--run", worker["run_id"], "--reason", "the fire ended")

    def stop_server(self) -> None:
        self.answers("session", "stop", self.run.session)
        if self.server:
            self.server.terminate()
            try:
                self.server.wait(WAIT_SECS)
            except subprocess.TimeoutExpired:
                self.server.kill()
                self.server.wait()
        self.answers("session", "delete", self.run.session)

    def signal_marked(self, sent: int) -> list:
        found = self.marked_pids()
        for pid in found:
            with contextlib.suppress(ProcessLookupError, PermissionError):
                os.kill(pid, sent)
        return found

    def stop(self, ledger: Ledger) -> list:
        self.stop_workers(ledger)
        self.stop_server()
        stopped = self.signal_marked(signal.SIGTERM)
        if not wait_until(lambda: not self.marked_pids(), STOP_WAIT_SECS):
            self.signal_marked(signal.SIGKILL)
        return stopped
