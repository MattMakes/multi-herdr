#!/usr/bin/env python3
import functools
import json
import os
import re
import subprocess
import sys
import time
import uuid
from datetime import datetime, timezone
from pathlib import Path

from host import wait_until
from ledger import Ledger, append_text, jsonl
from runfolder import require_below

LIFE_SECS = 420
PROMPT_WAIT_SECS = 180
WORK_SECS = 3
QUESTION = "Which size do you want?"
WAITING = "The workers run. I wait for them."
GATE_ASKED = "waits at an operator gate:"
GATE_REWORDED = "Are you content with that, so that I can go on?"
DIALOG = "Loading development channels\nChannels: server:horch\n\u276f 1. I am using this for local development"
IDENTITY = ["-c", "user.name=stub", "-c", "user.email=stub@example.invalid", "-c", "commit.gpgsign=false"]
MAP_HEAD = ["# Map", "", "| # | Title | Blocked by | Wave | Gate |", "|---|---|---|---|---|"]


def option(name: str) -> str:
    argv = sys.argv[1:]
    return argv[argv.index(name) + 1] if name in argv else ""


def plan() -> dict:
    return json.loads(Path(os.environ["STUB_PLAN"]).read_text())


def role() -> str:
    return Path(os.environ.get("HORCH_HANDOFF", "")).name.partition("-whats-next")[0]


def scratch_ledger() -> Ledger:
    return Ledger(Path(os.environ["HORCH_LEDGER_DB"]))


class Session:
    def __init__(self):
        self.path = Path(os.environ["CLAUDE_CONFIG_DIR"]) / "projects/stub" / f"{option('--session-id')}.jsonl"
        self.path.parent.mkdir(parents=True, exist_ok=True)

    def write(self, entry: dict) -> None:
        stamped = {**entry, "timestamp": datetime.now(timezone.utc).isoformat(timespec="milliseconds")}
        append_text(self.path, json.dumps(stamped) + "\n")

    def user(self, text: str) -> None:
        self.write({"type": "user", "message": {"role": "user", "content": text}})

    def turn_part(self, role: str, block: dict) -> None:
        message = {"id": uuid.uuid4().hex, "role": role, "content": [block]}
        self.write({"type": role, "message": message})

    def reply(self, text: str) -> None:
        message = {"id": uuid.uuid4().hex, "role": "assistant", "stop_reason": "end_turn"}
        self.write({"type": "assistant", "message": {**message, "content": [{"type": "text", "text": text}]}})


def horch(*args: str) -> str:
    done = subprocess.run(["horch", *args], capture_output=True, text=True)
    print(f"$ horch {' '.join(args)}\n{done.stdout}{done.stderr}[exit {done.returncode}]", flush=True)
    return done.stdout


def project() -> Path:
    return Path(os.environ["HORCH_PROJECT_DIR"])


def write_file(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def report(text: str) -> None:
    append_text(Path(os.environ["STUB_PLAN"]).with_name("stub.log"), text + "\n")


def ticket(number: int, phase: dict, workflow: str) -> str:
    head = f"# {number:02}: Write phase {phase['id']}\n\n<!-- horch-ticket: 1 -->\n"
    persona = "**Persona:** primary `sonnet` · **Parallel:** yes\n**Kind:** feature\n**Category:** general\n"
    checked = f"**Check:** `true`\n**Own:** `{phase['owns']}`\n**Phase:** `{workflow}/{phase['id']}`\n\n"
    return f"{head}{persona}{checked}## Goal\n\nWrite `{phase['owns']}`.\n"


def map_row(folder: Path, number: int, phase: dict, workflow: str) -> str:
    name = f"{number:02}-{phase['id']}.md"
    write_file(folder / name, ticket(number, phase, workflow))
    title = f"[Phase {phase['id']}]({name})"
    return f"| {number:02} | {title} | {phase['after']} | {phase['wave']} | {phase['gate']} |"


def write_tickets(found: dict) -> None:
    folder = project() / "tickets"
    numbered = enumerate(found["phases"], 1)
    rows = [map_row(folder, number, phase, found["workflow"]) for number, phase in numbered]
    write_file(folder / "MAP.md", "\n".join(MAP_HEAD + rows) + "\n")


def first_task(ledger: Ledger, ids: set) -> dict:
    return next((task for task in ledger.tasks() if task["task_id"] in ids), {})


def default_gate(ledger: Ledger) -> dict:
    return first_task(ledger, {row["task_id"] for row in ledger.open_default_gates()})


def held_gate(ledger: Ledger) -> dict:
    return first_task(ledger, {row["task_id"] for row in ledger.held_gates()})


def asks_held_gate(text: str) -> bool:
    held = scratch_ledger().held_gates()
    return any(f"QUESTION: {task['name']} {GATE_ASKED}" in text for task in held)


def ready_tasks(ledger: Ledger) -> list:
    gated = {gate["task_id"] for gate in ledger.default_gates().values() if not gate["answer"]}
    waiting = ledger.blocked_tasks() | gated
    queued = [task for task in ledger.tasks() if task["status"] == "queued" and not task["held_reason"]]
    return [task["task_id"] for task in queued if task["task_id"] not in waiting]


def answer_demo(text: str) -> None:
    task = default_gate(scratch_ledger())
    report(f"demo answer: {text}")
    horch("ledger", "gate", "answer", task.get("name", "T-0"), "yes" if text.startswith("Yes") else "no")


def answer_gate(text: str, expected: list) -> None:
    task = held_gate(scratch_ledger())
    present = {path: (project() / path).is_file() for path in expected}
    report(f"gate answer: {text} files: {json.dumps(present)}")
    horch("ledger", "requeue", task.get("name", "T-0"), text)


class Orchestrator:
    def __init__(self, session: Session):
        self.session = session
        self.plan = plan()
        self.pane = os.environ["HERDR_PANE_ID"]
        self.typed = 0
        self.late_due = 0.0
        self.heard = 0

    def fake_calls(self) -> list:
        return jsonl(Path(os.environ["HORCH_FAKE_LOG"]))

    def is_heard(self, argv: list) -> bool:
        typed = argv[:3] == ["pane", "send-text", self.pane] and not argv[3].startswith("[")
        woken = argv[:3] == ["agent", "prompt", self.pane] and asks_held_gate(argv[3])
        return typed or woken

    def messages(self) -> list:
        calls = [entry.get("argv", []) for entry in self.fake_calls() if entry.get("fake") == "herdr"]
        fresh, self.typed = calls[self.typed :], len(calls)
        return [argv[3] for argv in fresh if self.is_heard(argv)]

    def queue(self, text: str) -> None:
        report(f"answers: {text}")
        write_tickets(self.plan)
        horch("ledger", "run", "new", "stub", "--no-push", "--steps", "check,land,cleanup")
        quota = self.plan.get("quota")
        if quota:
            write_file(Path(os.environ["HORCH_QUOTA_FILE"]), json.dumps(quota))
        else:
            horch("ledger", "auto-spawn", "pause")
        horch("ledger", "add-map", "tickets/MAP.md")

    def answer_of(self, text: str):
        gate = functools.partial(answer_gate, expected=self.plan["expected"])
        other = answer_demo if "demo video" in text else gate
        known = report if text.startswith("My answers") else other
        return self.queue if self.heard == 2 else known

    def act(self, text: str) -> None:
        self.answer_of(text)(text)

    def closing_line(self) -> str:
        extra = self.heard == 2 and self.plan.get("extra_question")
        working = extra or WAITING
        return working if self.heard > 1 else self.plan.get("first_question", QUESTION)

    def works(self) -> bool:
        waits = self.plan.get("waits_for_answer") and self.heard == 2
        return self.heard > 1 and not waits

    def answer_to(self, text: str) -> str:
        self.heard += 1
        if self.heard > 1:
            self.act(text)
        return self.closing_line()

    def hear(self, text: str) -> None:
        self.session.user(text)
        asked = GATE_ASKED in text
        self.session.reply(GATE_REWORDED if asked else self.answer_to(text))

    def write_late_file(self, ledger: Ledger) -> None:
        late = project() / self.plan["late"]
        waiting = not late.is_file() and bool(held_gate(ledger))
        self.late_due = self.late_due or (time.monotonic() + WORK_SECS if waiting else 0.0)
        due = waiting and time.monotonic() >= self.late_due
        if due:
            write_file(late, "late\n")
            report("late file written")

    def spawn_ready(self, ledger: Ledger) -> None:
        unclaimed = [worker for worker in ledger.live_workers() if not worker["claimed_at"]]
        waiting = ready_tasks(ledger)[len(unclaimed) :]
        for _ in waiting:
            horch("spawn", "sonnet", "--exact", "--force")

    def show(self, text: str) -> None:
        command = [os.environ["HORCH_HERDR_BIN"], "pane", "test-state", self.pane, "--text", text]
        subprocess.run(command, check=True, capture_output=True)

    def confirmed(self) -> bool:
        enter = ["pane", "send-keys", self.pane, "enter"]
        return any(entry.get("argv") == enter for entry in self.fake_calls())

    def wait_for_confirmation(self, deadline: float) -> None:
        self.show(DIALOG)
        while not self.confirmed() and time.monotonic() < deadline:
            time.sleep(0.3)
        self.show("")

    def progress(self) -> None:
        ledger = scratch_ledger()
        self.write_late_file(ledger)
        if not self.plan.get("quota"):
            self.spawn_ready(ledger)

    def turn(self) -> None:
        fresh = self.messages()
        for text in fresh:
            self.hear(text)
        working = self.works()
        if working:
            self.progress()
        time.sleep(0.3)

    def run(self) -> None:
        report(f"launch arguments: {sum(len(part.encode()) for part in sys.argv[1:])} bytes")
        deadline = time.monotonic() + LIFE_SECS
        self.wait_for_confirmation(deadline)
        self.session.user("briefing")
        self.session.reply("Ready.")
        while time.monotonic() < deadline:
            self.turn()


def make_video() -> None:
    target = project() / "docs/demo/demo.mp4"
    target.parent.mkdir(parents=True, exist_ok=True)
    source = "color=c=blue:s=64x64:d=4"
    command = ["ffmpeg", "-loglevel", "error", "-y", "-f", "lavfi", "-i", source, str(target)]
    subprocess.run(command, check=True)


def claim_foreign(pid: int) -> None:
    first = "(SELECT min(rowid) FROM workers WHERE kind = 'worker')"
    update = f"UPDATE workers SET supervisor_pid = {int(pid)} WHERE status = 'done' AND rowid = {first}"
    subprocess.run(["sqlite3", "-cmd", ".timeout 30000", os.environ["HORCH_LEDGER_DB"], update], check=True)


def claimed_phase() -> str:
    claimed = re.search(r"Claimed (T-\d+)", horch("ledger", "claim"))
    if not claimed:
        return ""
    task = next(task for task in scratch_ledger().tasks() if task["name"] == claimed[1])
    return task["phase"].rpartition("/")[2]


def git_in(folder: Path, *args: str) -> None:
    require_below(folder, Path(os.environ["HOME"]).parent)
    subprocess.run(["git", "-C", str(folder.resolve()), *IDENTITY, *args], check=True)


def committed_worktree(phase: str, owned: str) -> Path:
    made = horch("ledger", "worktree", "new", f"stub-{phase}")
    worktree = Path(re.search(r"(?m)^path: (.+)$", made)[1])
    write_file(worktree / owned, f"# Phase {phase}\n\nVerdict: accept\n")
    git_in(worktree, "add", owned)
    git_in(worktree, "commit", "--quiet", "-m", f"phase {phase}")
    return worktree


def finish_in(worktree: Path) -> None:
    os.chdir(worktree)
    horch("ledger", "finish", "--wait")
    horch("ledger", "done", "The stub wrote its file.")
    foreign = plan().get("foreign_pid")
    if foreign:
        claim_foreign(foreign)


def seen(kind: str, command: str) -> bool:
    log = Path(os.environ["HORCH_LEDGER_DB"]).parent.parent / "operator.jsonl"
    return any(entry["kind"] == kind and entry.get("command") == command for entry in jsonl(log))


def set_status(status: str) -> None:
    pane = os.environ["HERDR_PANE_ID"]
    command = [os.environ["HORCH_HERDR_BIN"], "pane", "test-state", pane, "--status", status]
    subprocess.run(command, check=True, capture_output=True)


def show_prompt(session: Session, command: str, extra_secs: float) -> None:
    session.turn_part("assistant", {"type": "tool_use", "id": command, "name": "Bash", "input": {"command": command}})
    set_status("blocked")
    wait_until(functools.partial(seen, "blocked", command), PROMPT_WAIT_SECS, 0.3)
    time.sleep(extra_secs)
    set_status("working")
    wait_until(functools.partial(seen, "prompt", command), PROMPT_WAIT_SECS, 0.3)
    session.turn_part("user", {"type": "tool_result", "tool_use_id": command, "content": "blocked"})


def show_prompts(session: Session, phase: str) -> None:
    waits = plan().get("prompts", {}).get(phase, [])
    commands = [f"rm -rf $SCRATCH/{phase}-{number}" for number in range(1, len(waits) + 1)]
    for command, extra_secs in zip(commands, waits):
        show_prompt(session, command, extra_secs)


def deliver(session: Session, phase: str) -> None:
    show_prompts(session, phase)
    owned = next(found["owns"] for found in plan()["phases"] if found["id"] == phase)
    time.sleep(WORK_SECS)
    worktree = committed_worktree(phase, owned)
    if owned.startswith("docs/demo/"):
        make_video()
    finish_in(worktree)


def work(session: Session) -> None:
    session.user("briefing")
    phase = claimed_phase()
    if phase:
        deliver(session, phase)
    session.reply("Done.")


def start_session() -> None:
    session = Session()
    orchestrates = role() == "orchestrator"
    action = Orchestrator(session).run if orchestrates else functools.partial(work, session)
    action()


def main() -> None:
    version = "--version" in sys.argv
    session = option("--session-id")
    print("2.1.284 (Claude Code)" if version else "")
    if session and not version:
        start_session()


if __name__ == "__main__":
    main()
