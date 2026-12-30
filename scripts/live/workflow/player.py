import json
import re
import shutil
import subprocess
import time
from dataclasses import dataclass, field
from pathlib import Path

from host import Host, environments, running_commands, session_argument
from ledger import GATE_PREFIX, HELD_BY_QUOTA, Ledger, append_text, jsonl, transcripts_of
from prompts import PROMPT_LIMIT_SECS, Prompts, unnamed_question
from rules import asks_to_change_approved, choosing_phase, named_inputs, names_question, permitting_phases
from rules import questions_in
from runfolder import RunFolder, now

MAX_REPLIES = 10
MAX_INTAKES = 2
WAIT_LIMIT_SECS = 300.0
START_LIMIT_SECS = 180.0
IDLE_LIMIT_SECS = 1200.0
LONG_COMMAND_LIMIT_SECS = 3600.0
SETTLED = "settled"
UNANSWERED = "unanswered question"
IDLE = "no progress"
NOT_STARTED = "not started"
ACCEPT_DEMO = "Yes. Create the demo video."
REFUSE_DEMO = "No. Do not create the demo video."
NO_ANSWERS = "Yes. Use your recommendation and go on."
SWITCH_REVIEWS = "Switch them to Claude."
KEEP_APPROVED = "No. Keep what I approved and find another way. If there is none, record it as an open point."
CODEX_SIGN_IN = re.compile(r"(?i)(?=.*\bcodex\b)(?=.*\b(?:sign(?:ed)?|log(?:ged)?)[- ]?in\b)")


@dataclass(frozen=True)
class Pace:
    poll: float = 5.0
    quiet: float = 30.0
    prompt: float = PROMPT_LIMIT_SECS
    waiting: float = WAIT_LIMIT_SECS
    start: float = START_LIMIT_SECS
    idle: float = IDLE_LIMIT_SECS
    long_command: float = LONG_COMMAND_LIMIT_SECS


@dataclass(frozen=True)
class Script:
    spec: dict
    operator: Path
    tester: str
    pace: Pace


@dataclass
class Memory:
    seen_turn: str = None
    replies: int = 0
    done: set = field(default_factory=set)
    since: dict = field(default_factory=dict)
    awaited: str = ""
    at_work: set = None
    ending: str = ""
    asked: str = ""
    said: int = 0
    launched: float = 0.0
    typed_turn: str = None
    progress: tuple = None
    moved: float = 0.0
    limit: float = 0.0

    def once(self, *key) -> bool:
        fresh = key not in self.done
        self.done.add(key)
        return fresh


def operator_log(run: RunFolder) -> list:
    return jsonl(run.base / "operator.jsonl")


def answers_text(answers: dict) -> str:
    listed = " ".join(f"{key}: {value.rstrip('.')}." for key, value in answers.items())
    return f"My answers to your questions. {listed}" if answers else NO_ANSWERS


def intake_entry(message: str, spec: dict) -> dict:
    return {"kind": "intake-question", "text": message, "keys": named_inputs(message, spec)}


def phase_of(task: dict) -> str:
    return (task["phase"] or "").rpartition("/")[2]


def gate_line(task: str) -> str:
    return f"QUESTION: {task} waits at an operator gate:"


def booked_as(gate: "dict | None") -> dict:
    unnamed = {"kind": "unnamed-question"}
    return {"kind": "gate-question", "task": gate["name"], "phase": phase_of(gate)} if gate else unnamed


def chosen_ruling(phase: dict) -> dict:
    chosen, *others = phase["choice"]
    return {"permitted_by": [phase["id"]], "chose": chosen, "against": others}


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


def claude_sessions(workers: list) -> set:
    return {w["session_id"] for w in workers if w["session_id"] and w.get("harness") != "codex"}


def session_files(config: Path, sessions: set) -> set:
    found = [path for session in sessions for path in transcripts_of(config, session) if path.is_file()]
    nested = [part for path in found for part in path.with_suffix("").rglob("*.jsonl")]
    return {*found, *nested}


def recorded_transcripts(workers: list) -> set:
    paths = (Path(worker["transcript_path"]) for worker in workers if worker["transcript_path"])
    return {path for path in paths if path.is_file()}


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
        self.memory.typed_turn = turn[0] if turn else self.memory.typed_turn
        self.prompts.typed_into(self.host.pane)
        delivered = self.host.send(text)
        self.memory.said += 1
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
        found = {SETTLED: self.is_settled(), UNANSWERED: self.waited_too_long(), IDLE: self.is_idle_too_long()}
        return next((ending for ending, holds in found.items() if holds), "")

    def outcome_of(self, ending: str) -> str:
        self.log_prompts(self.prompts.close_all())
        if ending == NOT_STARTED:
            self.log(NOT_STARTED, screen=self.host.screen(self.host.pane))
        return ending if ending in (SETTLED, NOT_STARTED) else self.unsettled_outcome(ending)

    def unsettled_outcome(self, ending: str) -> str:
        hold = self.ledger.newest_hold()
        question = hold or {UNANSWERED: self.memory.awaited, IDLE: self.last_question()}.get(ending, "")
        asked = {"question": question} if question else {}
        self.log("waited" if question else "stuck", screen=self.host.screen(self.host.pane), **asked)
        if self.ledger.held_by_quota():
            return HELD_BY_QUOTA
        return self.words_for(ending, question, hold)

    def words_for(self, ending: str, question: str, hold: str) -> str:
        idle = f"no progress for {self.memory.limit:.0f} s, last question: {question or 'none'}"
        other = UNANSWERED if ending == UNANSWERED else "time limit"
        named = f"{other}: {hold}" if hold else other
        return idle if ending == IDLE else named

    def last_question(self) -> str:
        held = [task["held_reason"] for task in self.ledger.held_gates()]
        return self.memory.asked or (held[-1] if held else "")

    def play(self, limit_secs: float) -> str:
        self.memory.launched = time.monotonic()
        deadline = self.memory.launched + limit_secs
        if self.until(deadline, self.start_step) and not self.memory.ending:
            self.request_and_follow(deadline)
        return self.outcome_of(self.memory.ending)

    def request_and_follow(self, deadline: float) -> None:
        self.say("request", self.script.spec["request"])
        self.until(deadline, self.step)

    def start_step(self) -> bool:
        ready = self.is_ready()
        self.memory.ending = "" if ready else self.start_failure()
        return ready or bool(self.memory.ending)

    def start_failure(self) -> str:
        waited = time.monotonic() - self.memory.launched
        silent = waited >= self.script.pace.start and not self.host.transcript().messages()
        blocked = self.lasted("blocked", self.is_blocked()) >= self.script.pace.quiet
        return NOT_STARTED if silent or blocked or self.is_idle_too_long() else ""

    def is_blocked(self) -> bool:
        own = [pane for pane in self.panes() if pane["pane_id"] == self.host.pane]
        return any(pane.get("agent_status") == "blocked" for pane in own)

    def transcript_files(self) -> set:
        own = self.host.transcript()
        workers = self.ledger.workers()
        sessions = {own.session, *claude_sessions(workers)}
        return session_files(own.config_dir, sessions) | recorded_transcripts(workers)

    def quiet_secs(self) -> float:
        newest = self.ledger.rows("SELECT max(event_id) AS event FROM events")
        written = sum(path.stat().st_size for path in self.transcript_files())
        progress = (self.memory.said, written, *(row["event"] for row in newest))
        if progress != self.memory.progress:
            self.memory.progress, self.memory.moved = progress, time.monotonic()
        return time.monotonic() - self.memory.moved

    def is_idle_too_long(self) -> bool:
        return self.is_over(self.quiet_secs(), self.script.pace.idle)

    def is_over(self, quiet: float, limit: float) -> bool:
        if quiet < limit:
            return False
        commands = self.awaited_commands()
        for command in [found for found in commands if self.memory.once("long-wait", found)]:
            self.log("long-wait", command=command)
        self.memory.limit = self.script.pace.long_command if commands else limit
        return quiet >= self.memory.limit

    def awaited_commands(self) -> list:
        agents = self.waiting_workers() + self.orchestrators_of_open_runs()
        return [command for agent in agents for command in running_commands(agent)]

    def waiting_workers(self) -> list:
        said = self.ledger.rows("SELECT * FROM events WHERE actor = 'worker' AND kind = 'progress' ORDER BY event_id")
        newest = {event["worker_id"]: event["text"] for event in said}
        asking = self.ledger.asking_workers()
        live = [w for w in self.ledger.live_workers() if w["worker_id"] not in asking]
        return [w["agent_pid"] for w in live if newest.get(w["worker_id"], "").startswith("waiting:")]

    def orchestrators_of_open_runs(self) -> list:
        opened = "JOIN runs ON runs.orchestrator_worker_id = workers.worker_id WHERE runs.status = 'active'"
        return [row["agent_pid"] for row in self.ledger.rows(f"SELECT workers.agent_pid FROM workers {opened}")]

    def tick(self) -> None:
        self.watch_workers()
        self.watch_panes()
        self.hear_orchestrator()
        self.answer_opening()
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
        free = gates if gates and not self.is_blocked() else []
        for task in [task for task in free if self.memory.once("demo", task)]:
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

    def gate_reply(self, task: dict, question: str, heard: str) -> str:
        reply = reply_for(self.script.operator, phase_of(task))
        others = any(unnamed_question(asked, [question]) for asked in questions_in(heard))
        return f"Answer to the gate of {task['name']} ({question}): {reply}" if others else reply

    def give_reply(self, task: dict, question: str, named: list, heard: str) -> None:
        self.memory.once("gate", task["task_id"], task["held_reason"])
        text = self.gate_reply(task, question, heard)
        self.say("gate", text, task=task["name"], phase=phase_of(task), question=question, files=named)

    def answering_turn(self, task: dict):
        asked = gate_line(task["name"])
        since = self.ledger.asked_at(asked)
        turn = self.idle()
        return turn if turn and since and self.host.transcript().turn_answers(asked, since) else None

    def answer_gate(self, task: dict) -> None:
        self.copy_supplied(phase_of(task))
        question = task["held_reason"].removeprefix(GATE_PREFIX)
        named = named_files(self.script.spec, question)
        turn = all(self.exists(path) for path in named) and self.answering_turn(task)
        if turn:
            self.hear_orchestrator()
            self.give_reply(task, question, named, turn[1])

    def sole_gate_asked(self):
        held = self.ledger.held_gates()
        sole = len(held) == 1 and self.fresh_gates(held) and self.answering_turn(held[0])
        return held[0] if sole else None

    def new_turn(self):
        turn = self.idle()
        return turn if turn and turn[0] != self.memory.seen_turn else None

    def answer_by_rule(self, unnamed: list) -> dict:
        return {**self.keep_approved(unnamed), **self.make_declared_choice(unnamed)}

    def make_declared_choice(self, unnamed: list) -> dict:
        asking = {phase_of(task) for task in self.ledger.asking_tasks()}
        phases = {question: choosing_phase(self.script.spec, question, asking) for question in unnamed}
        asked = [question for question in unnamed if phases[question]]
        rulings = {question: chosen_ruling(phases[question]) for question in asked}
        answered = bool(asked) and self.reply("answers", f"My choice: {rulings[asked[-1]]['chose']}.", asked[-1])
        return rulings if answered else {}

    def keep_approved(self, unnamed: list) -> dict:
        phases = permitting_phases(self.script.spec)
        asked = [question for question in unnamed if phases and asks_to_change_approved(question)]
        answered = bool(asked) and self.reply("answers", KEEP_APPROVED, asked[-1])
        return {question: {"permitted_by": phases} for question in asked if answered}

    def book_questions(self, unnamed: list) -> None:
        gate = self.sole_gate_asked()
        permitted = {} if gate else self.answer_by_rule(unnamed)
        kind = booked_as(gate)
        self.write_log({**kind, "text": asked, **permitted.get(asked, {})} for asked in unnamed)
        unanswered = [] if gate else [asked for asked in unnamed if asked not in permitted]
        if unanswered:
            self.memory.awaited, self.memory.at_work = unanswered[-1], None

    def log_unnamed(self, message: str) -> None:
        held = [task["held_reason"] or "" for task in self.ledger.tasks()]
        unnamed = [asked for asked in questions_in(message) if not names_question(asked, self.script.spec, held)]
        if unnamed:
            self.book_questions(unnamed)

    def reply(self, kind: str, text: str, question: str) -> bool:
        within_limit = self.memory.replies < MAX_REPLIES
        self.memory.replies += 1
        if within_limit:
            self.say(kind, text, question=question)
        return within_limit

    def hear_orchestrator(self) -> None:
        turn = self.new_turn()
        identity, message = turn or (self.memory.seen_turn, "")
        self.memory.seen_turn = identity
        if turn:
            self.listen(message)

    def intakes_answered(self) -> int:
        return sum(entry["kind"] == "answers" for entry in operator_log(self.run))

    def is_opening(self) -> bool:
        return not self.ledger.tasks() and self.intakes_answered() < MAX_INTAKES

    def opening_turn(self):
        turn = self.idle() if self.is_opening() and not self.is_blocked() else None
        waiting = turn and turn[0] != self.memory.typed_turn
        stayed = waiting and self.lasted(f"opening {turn[0]}", True) >= self.script.pace.quiet
        return turn if stayed else None

    def answer_intake(self, message: str) -> None:
        self.reply("answers", answers_text(self.script.spec["answers"]), message)
        self.write_log([intake_entry(message, self.script.spec)])

    def answer_opening(self) -> None:
        turn = self.opening_turn()
        if not turn:
            return
        self.answer_intake(turn[1])

    def take_questions(self, asked: list) -> None:
        sign_in = [question for question in asked if CODEX_SIGN_IN.search(question)]
        if sign_in:
            self.reply("codex", SWITCH_REVIEWS, sign_in[-1])
        self.memory.asked = asked[-1] if asked else self.memory.asked

    def listen(self, message: str) -> None:
        self.take_questions(questions_in(message))
        lines = [line for line in message.splitlines() if not CODEX_SIGN_IN.search(line)]
        self.log_unnamed("" if self.is_opening() else "\n".join(lines))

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
        for worker in [found for found in pending if shown.get(found["agent_pid"], "").strip()]:
            self.record_variable(worker, shown[worker["agent_pid"]])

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
        runs = self.ledger.fire_runs()
        return all(self.host.horch("ledger", "status", "--run", run["run_id"]).returncode == 0 for run in runs)

    def lasted(self, state: str, holds: bool) -> float:
        since = self.memory.since.get(state) or time.monotonic()
        self.memory.since[state] = since if holds else None
        return time.monotonic() - since if holds else 0.0

    def is_settled(self) -> bool:
        calm = self.ledger.is_finished() and bool(self.idle())
        quiet = self.lasted("calm", calm) >= self.script.pace.quiet
        return calm and quiet and self.board_is_clean()

    def forget_passed_question(self, at_work: set) -> None:
        if self.memory.at_work is None:
            self.memory.at_work = at_work
        resumed = at_work and bool(self.memory.since.get("stalled"))
        went_on = resumed or at_work - self.memory.at_work
        self.memory.awaited = "" if went_on else self.memory.awaited

    def waited_too_long(self) -> bool:
        at_work = self.ledger.at_work()
        self.forget_passed_question(at_work)
        stalled = bool(self.memory.awaited) and not at_work
        quiet = min(self.lasted("stalled", stalled), self.quiet_secs())
        return stalled and self.is_over(quiet, self.script.pace.waiting) and bool(self.idle())
