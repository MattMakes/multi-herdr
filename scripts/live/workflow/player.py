import json
import re
import shutil
import subprocess
import time
from dataclasses import dataclass
from pathlib import Path

from host import Host, environments, session_argument
from ledger import GATE_PREFIX, HELD_BY_QUOTA, Ledger, append_text, jsonl
from prompts import PROMPT_LIMIT_SECS, Prompts
from rules import names_input, names_question, questions_in
from runfolder import RunFolder, now

MAX_REPLIES = 10
WAIT_LIMIT_SECS = 1200.0
SETTLED = "settled"
UNANSWERED = "unanswered question"
ACCEPT_DEMO = "Yes. Create the demo video."
REFUSE_DEMO = "No. Do not create the demo video."
NO_ANSWERS = "Yes. Use your recommendation and go on."


@dataclass(frozen=True)
class Pace:
    poll: float = 5.0
    quiet: float = 30.0
    prompt: float = PROMPT_LIMIT_SECS
    waiting: float = WAIT_LIMIT_SECS


@dataclass(frozen=True)
class Script:
    spec: dict
    operator: Path
    tester: str
    pace: Pace


class Memory:
    def __init__(self):
        self.seen_turn = None
        self.replies = 0
        self.done = set()
        self.since = {}
        self.awaited = ""
        self.ending = ""

    def once(self, *key) -> bool:
        fresh = key not in self.done
        self.done.add(key)
        return fresh


def operator_log(run: RunFolder) -> list:
    return jsonl(run.base / "operator.jsonl")


def answers_text(answers: dict) -> str:
    listed = " ".join(f"{key}: {value.rstrip('.')}." for key, value in answers.items())
    return f"My answers to your questions. {listed}" if answers else NO_ANSWERS


def phase_of(task: dict) -> str:
    return (task["phase"] or "").rpartition("/")[2]


def reply_for(operator: Path, phase: str) -> str:
    replies = operator / "replies.txt"
    lines = replies.read_text().splitlines() if replies.is_file() else []
    return dict(line.split("=", 1) for line in lines if "=" in line).get(phase, "yes")


def names_path(question: str, path: str) -> bool:
    return bool(re.search(rf"(?<![\w./-]){re.escape(path)}", question))


def named_files(spec: dict, question: str) -> list:
    artifacts = [path for phase in spec["phases"] for path in phase.get("artifacts") or []]
    return sorted({path for path in artifacts if names_path(question, path)})


def is_on_disk(local: Path) -> bool:
    return local.is_file() or any(found.is_file() for found in local.rglob("*"))


def is_on_branch(project: Path, branch: str, path: str) -> bool:
    command = ["git", "-C", str(project), "ls-tree", "-r", "--name-only", branch, "--", path]
    listed = subprocess.run(command, capture_output=True, text=True)
    return listed.returncode == 0 and bool(listed.stdout.strip())


def differs(target: Path, source: Path) -> bool:
    return target.is_file() and target.read_bytes() != source.read_bytes()


class Player:
    def __init__(self, host: Host, run: RunFolder, script: Script):
        self.host = host
        self.run = run
        self.script = script
        self.ledger = Ledger(run.ledger)
        self.memory = Memory()
        self.prompts = Prompts()

    def write_log(self, entries) -> None:
        lines = "".join(f"{json.dumps({'time': now(), **entry})}\n" for entry in entries)
        append_text(self.run.base / "operator.jsonl", lines)

    def log(self, kind: str, **fields) -> None:
        self.write_log([{"kind": kind, **fields}])

    def idle(self):
        return self.host.transcript().ended_turn()

    def say(self, kind: str, text: str, **fields) -> None:
        turn = self.idle()
        self.memory.seen_turn = turn[0] if turn else self.memory.seen_turn
        self.prompts.typed_into(self.host.pane)
        delivered = self.host.send(text)
        self.log(kind, text=text, delivered=delivered, **fields)

    def is_ready(self) -> bool:
        ready = bool(self.idle())
        asked = not ready and self.host.accept_channel_dialog()
        if asked:
            self.log("channel-dialog", answer="enter")
        return ready

    def attempt(self, step) -> bool:
        met = step()
        if not met:
            time.sleep(self.script.pace.poll)
        return met

    def until(self, deadline: float, step) -> bool:
        met = False
        while not met and time.monotonic() < deadline:
            met = self.attempt(step)
        return met

    def step(self) -> bool:
        self.tick()
        self.memory.ending = self.ending_now()
        return bool(self.memory.ending)

    def ending_now(self) -> str:
        found = {SETTLED: self.is_settled(), UNANSWERED: self.waited_too_long()}
        return next((ending for ending, holds in found.items() if holds), "")

    def outcome_of(self, ending: str) -> str:
        self.log_prompts(self.prompts.close_all())
        return SETTLED if ending == SETTLED else self.unsettled_outcome(ending)

    def unsettled_outcome(self, ending: str) -> str:
        waited = ending == UNANSWERED
        asked = {"question": self.memory.awaited} if waited else {}
        self.log("waited" if waited else "stuck", screen=self.host.screen(self.host.pane), **asked)
        if self.ledger.held_by_quota():
            return HELD_BY_QUOTA
        return UNANSWERED if waited else "time limit"

    def play(self, limit_secs: float) -> str:
        deadline = time.monotonic() + limit_secs
        ready = self.until(deadline, self.is_ready)
        if ready:
            self.say("request", self.script.spec["request"])
        ended = ready and self.until(deadline, self.step)
        return self.outcome_of(self.memory.ending if ended else "")

    def tick(self) -> None:
        self.watch_workers()
        self.watch_panes()
        self.hear_orchestrator()
        self.answer_demo(self.ledger.open_default_gates())
        self.answer_waiting()

    def fresh_gates(self, held: list) -> list:
        return [task for task in held if ("gate", task["task_id"], task["held_reason"]) not in self.memory.done]

    def answer_waiting(self) -> None:
        held = self.ledger.held_gates()
        fresh = self.fresh_gates(held)
        if fresh:
            self.answer_gate(fresh[0])

    def answer_demo(self, open_defaults: list) -> None:
        text = {"yes": ACCEPT_DEMO, "no": REFUSE_DEMO}.get(self.script.spec["demo"])
        gates = [gate["task_id"] for gate in open_defaults if text]
        for task in [task for task in gates if self.memory.once("demo", task)]:
            self.say("demo", text, task=task)

    def copy_file(self, source: Path, relative: Path, phase: str) -> None:
        target = self.run.project / relative
        replaced = differs(target, source)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
        self.log("file", phase=phase, path=str(relative), replaced=replaced)

    def copy_supplied(self, phase: str) -> None:
        folder = self.script.operator / "files" / phase
        files = sorted(path for path in folder.rglob("*") if path.is_file())
        fresh = files if self.memory.once("files", phase) else []
        for source in fresh:
            self.copy_file(source, source.relative_to(folder), phase)

    def exists(self, path: str) -> bool:
        branch = self.ledger.run().get("run_branch")
        if is_on_disk(self.run.project / path):
            return True
        return bool(branch) and is_on_branch(self.run.project, branch, path)

    def give_reply(self, task: dict, question: str, named: list) -> None:
        phase = phase_of(task)
        self.memory.once("gate", task["task_id"], task["held_reason"])
        reply = reply_for(self.script.operator, phase)
        self.say("gate", reply, task=task["name"], phase=phase, question=question, files=named)

    def answer_gate(self, task: dict) -> None:
        self.copy_supplied(phase_of(task))
        question = task["held_reason"].removeprefix(GATE_PREFIX)
        named = named_files(self.script.spec, question)
        if all(self.exists(path) for path in named) and self.idle():
            self.give_reply(task, question, named)

    def new_turn(self):
        turn = self.idle()
        return turn if turn and turn[0] != self.memory.seen_turn else None

    def log_unnamed(self, message: str) -> None:
        held = [task["held_reason"] or "" for task in self.ledger.tasks()]
        unnamed = [asked for asked in questions_in(message) if not names_question(asked, self.script.spec, held)]
        self.write_log({"kind": "unnamed-question", "text": asked} for asked in unnamed)
        self.memory.awaited = unnamed[-1] if unnamed else self.memory.awaited

    def interview(self, message: str) -> None:
        within_limit = self.memory.replies < MAX_REPLIES
        self.memory.replies += 1
        answers = answers_text(self.script.spec["answers"])
        if within_limit:
            self.say("answers", answers, question=message)

    def hear_orchestrator(self) -> None:
        turn = self.new_turn()
        identity, message = turn or (self.memory.seen_turn, "")
        self.memory.seen_turn = identity
        if turn:
            self.listen(message)

    def listen(self, message: str) -> None:
        lines = message.splitlines()
        interviewing = not self.ledger.tasks()
        named = [line for line in lines if interviewing and names_input(line, self.script.spec)]
        if named:
            self.interview(message)
        self.log_unnamed("\n".join(line for line in lines if line not in named))

    def unchecked_workers(self) -> list:
        live = self.ledger.live_workers()
        return [w for w in live if w["agent_pid"] and ("env", w["worker_id"]) not in self.memory.done]

    def record_variable(self, worker: dict, env: str) -> None:
        self.memory.once("env", worker["worker_id"])
        found = re.search(r" UI_PROP_TESTER_BIN=(\S+)", env)
        value = found.group(1) if found else ""
        self.log("env", worker=worker["worker_id"], pid=worker["agent_pid"], value=value)

    def watch_workers(self) -> None:
        pending = self.unchecked_workers() if self.script.tester else []
        shown = environments() if pending else {}
        for worker in pending:
            self.record_variable(worker, shown.get(worker["agent_pid"], ""))

    def panes(self) -> list:
        listed = ("pane", "list", "--workspace", self.host.workspace)
        return self.host.result(*listed).get("panes", []) if self.host.answers(*listed) else []

    def worker_session(self, pane: str) -> str:
        worker = self.ledger.worker_in(pane)
        return worker.get("session_id") or session_argument(worker.get("agent_pid"))

    def pending_in(self, pane: str) -> str:
        session = self.host.session if pane == self.host.pane else self.worker_session(pane)
        return self.host.transcript_of(session).pending_command()

    def owner_of(self, pane: str) -> dict:
        worker = self.ledger.worker_in(pane)
        unowned = {"name": "-", "phase": None}
        task = next((task for task in self.ledger.tasks() if task["task_id"] == worker.get("task_id")), unowned)
        phase = phase_of(task) or task["name"]
        return {"task": task["name"], "phase": phase, "teammate": worker.get("persona") or "-"}

    def log_prompts(self, records: list) -> None:
        self.write_log({"kind": "prompt", **record} for record in records)

    def open_prompt(self, pane: str, command: str) -> None:
        self.prompts.add(pane, command, self.owner_of(pane))
        self.log("blocked", pane=pane, command=command, screen=self.host.screen(pane))

    def follow_prompts(self, found: dict) -> None:
        ended = self.prompts.ended(found)
        fresh = self.prompts.fresh(found)
        self.log_prompts(ended)
        for pane in fresh:
            self.open_prompt(pane, found[pane])

    def watch_panes(self) -> None:
        listed = self.panes()
        blocked = [pane["pane_id"] for pane in listed if pane.get("agent_status") == "blocked"]
        if listed:
            self.follow_prompts({pane: self.pending_in(pane) for pane in blocked})

    def board_is_clean(self) -> bool:
        runs = self.ledger.rows("SELECT run_id FROM runs")
        return all(self.host.horch("ledger", "status", "--run", run["run_id"]).returncode == 0 for run in runs)

    def lasted(self, state: str, holds: bool) -> float:
        since = self.memory.since.get(state) or time.monotonic()
        self.memory.since[state] = since if holds else None
        return time.monotonic() - since if holds else 0.0

    def is_settled(self) -> bool:
        calm = self.ledger.is_finished() and bool(self.idle())
        quiet = self.lasted("calm", calm) >= self.script.pace.quiet
        return calm and quiet and self.board_is_clean()

    def waited_too_long(self) -> bool:
        stalled = bool(self.memory.awaited) and not self.ledger.is_working()
        long = self.lasted("stalled", stalled) >= self.script.pace.waiting
        return stalled and long and bool(self.idle())
