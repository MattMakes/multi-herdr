import json
import re
import shutil
import subprocess
import time
from dataclasses import dataclass
from pathlib import Path

from host import Host, environments
from ledger import GATE_PREFIX, LIVE_WORKERS, Ledger
from runfolder import RunFolder, now

MAX_REPLIES = 10
ACCEPT_DEMO = "Yes. Create the demo video."
REFUSE_DEMO = "No. Do not create the demo video."
NO_ANSWERS = "Yes. Use your recommendation and go on."


@dataclass(frozen=True)
class Pace:
    poll: float = 5.0
    quiet: float = 30.0


class Player:
    def __init__(self, host: Host, run: RunFolder, spec: dict, operator: Path, tester, pace: Pace):
        self.host = host
        self.run = run
        self.spec = spec
        self.operator = operator
        self.tester = tester
        self.pace = pace
        self.ledger = Ledger(run.ledger)
        self.seen_turn = None
        self.replies = 0
        self.demo_answered = set()
        self.gates_answered = set()
        self.files_copied = set()
        self.env_checked = set()
        self.blocked = set()
        self.quiet_since = None

    def log(self, kind: str, **fields) -> None:
        with open(self.run.base / "operator.jsonl", "a") as out:
            out.write(json.dumps({"time": now(), "kind": kind, **fields}) + "\n")

    def say(self, kind: str, text: str, **fields) -> None:
        turn = self.host.transcript().ended_turn()
        self.seen_turn = turn[0] if turn else self.seen_turn
        delivered = self.host.send(text)
        self.log(kind, text=text, delivered=delivered, **fields)

    def play(self, limit_secs: float) -> str:
        deadline = time.monotonic() + limit_secs
        while not self.host.transcript().ended_turn():
            if time.monotonic() >= deadline:
                self.log("stuck", screen=self.host.screen(self.host.pane))
                return "time limit"
            if self.host.accept_channel_dialog():
                self.log("channel-dialog", answer="enter")
            time.sleep(self.pace.poll)
        self.say("request", self.spec["request"])
        while time.monotonic() < deadline:
            self.tick()
            if self.is_settled():
                return "settled"
            time.sleep(self.pace.poll)
        self.log("stuck", screen=self.host.screen(self.host.pane))
        return "time limit"

    def tick(self) -> None:
        self.watch_workers()
        self.watch_panes()
        open_defaults = self.ledger.open_default_gates()
        held = self.ledger.held_gates()
        self.answer_demo(open_defaults)
        fresh = [task for task in held if (task["task_id"], task["held_reason"]) not in self.gates_answered]
        if fresh:
            self.answer_gate(fresh[0])
        elif not open_defaults and not held:
            self.answer_question()

    def answer_demo(self, open_defaults: list) -> None:
        choice = self.spec["demo"]
        for gate in open_defaults:
            if choice in ("yes", "no") and gate["task_id"] not in self.demo_answered:
                self.demo_answered.add(gate["task_id"])
                self.say("demo", ACCEPT_DEMO if choice == "yes" else REFUSE_DEMO, task=gate["task_id"])

    def phase_of(self, task: dict) -> str:
        return (task["phase"] or "").rpartition("/")[2]

    def copy_supplied(self, phase: str) -> None:
        source = self.operator / "files" / phase
        if phase in self.files_copied or not source.is_dir():
            return
        self.files_copied.add(phase)
        for file in sorted(path for path in source.rglob("*") if path.is_file()):
            relative = file.relative_to(source)
            target = self.run.project / relative
            replaced = target.is_file() and target.read_bytes() != file.read_bytes()
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(file, target)
            self.log("file", phase=phase, path=str(relative), replaced=replaced)

    def exists(self, path: str) -> bool:
        local = self.run.project / path
        if local.is_file():
            return True
        if local.is_dir() and any(found.is_file() for found in local.rglob("*")):
            return True
        branch = self.ledger.run().get("run_branch")
        if not branch:
            return False
        listed = subprocess.run(
            ["git", "-C", str(self.run.project), "ls-tree", "-r", "--name-only", branch, "--", path],
            capture_output=True,
            text=True,
        )
        return listed.returncode == 0 and bool(listed.stdout.strip())

    def named_files(self, question: str) -> list:
        artifacts = [path for phase in self.spec["phases"] for path in phase.get("artifacts") or []]
        return sorted({path for path in artifacts if re.search(rf"(?<![\w./-]){re.escape(path)}", question)})

    def reply_for(self, phase: str) -> str:
        replies = self.operator / "replies.txt"
        lines = replies.read_text().splitlines() if replies.is_file() else []
        found = dict(line.split("=", 1) for line in lines if "=" in line)
        return found.get(phase, "yes")

    def answer_gate(self, task: dict) -> None:
        phase = self.phase_of(task)
        self.copy_supplied(phase)
        question = task["held_reason"].removeprefix(GATE_PREFIX)
        named = self.named_files(question)
        if not all(self.exists(path) for path in named):
            return
        if not self.host.transcript().ended_turn():
            return
        self.gates_answered.add((task["task_id"], task["held_reason"]))
        self.say("gate", self.reply_for(phase), task=task["name"], phase=phase, question=question, files=named)

    def answers_text(self) -> str:
        answers = self.spec["answers"]
        if not answers:
            return NO_ANSWERS
        listed = " ".join(f"{key}: {value.rstrip('.')}." for key, value in answers.items())
        return f"My answers to your questions. {listed}"

    def answer_question(self) -> None:
        turn = self.host.transcript().ended_turn()
        if not turn or turn[0] == self.seen_turn or self.replies >= MAX_REPLIES:
            return
        identity, text = turn
        if self.ledger.is_finished() or ("?" not in text and self.ledger.tasks()):
            self.seen_turn = identity
            return
        self.replies += 1
        self.say("answers", self.answers_text(), question=text)

    def watch_workers(self) -> None:
        if not self.tester:
            return
        for worker in self.ledger.workers():
            live = worker["kind"] == "worker" and worker["status"] in LIVE_WORKERS
            if not live or not worker["agent_pid"] or worker["worker_id"] in self.env_checked:
                continue
            found = re.search(r" UI_PROP_TESTER_BIN=(\S+)", environments().get(worker["agent_pid"], ""))
            self.env_checked.add(worker["worker_id"])
            seen = found.group(1) if found else ""
            self.log("env", worker=worker["worker_id"], pid=worker["agent_pid"], value=seen)

    def watch_panes(self) -> None:
        if not self.host.answers("pane", "list", "--workspace", self.host.workspace):
            return
        for pane in self.host.result("pane", "list", "--workspace", self.host.workspace).get("panes", []):
            if pane.get("agent_status") == "blocked" and pane["pane_id"] not in self.blocked:
                self.blocked.add(pane["pane_id"])
                self.log("blocked", pane=pane["pane_id"], screen=self.host.screen(pane["pane_id"]))

    def board_is_clean(self) -> bool:
        runs = self.ledger.rows("SELECT run_id FROM runs")
        return all(self.host.horch("ledger", "status", "--run", run["run_id"]).returncode == 0 for run in runs)

    def is_settled(self) -> bool:
        if not self.ledger.is_finished() or not self.host.transcript().ended_turn():
            self.quiet_since = None
            return False
        self.quiet_since = self.quiet_since or time.monotonic()
        return time.monotonic() - self.quiet_since >= self.pace.quiet and self.board_is_clean()


def operator_log(run: RunFolder) -> list:
    path = run.base / "operator.jsonl"
    return [json.loads(line) for line in path.read_text().splitlines()] if path.is_file() else []
