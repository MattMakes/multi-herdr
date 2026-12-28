#!/usr/bin/env python3
import json
import os
import re
import sqlite3
import subprocess
import sys
import time
import uuid
from pathlib import Path

from ledger import Ledger, jsonl

LIFE_SECS = 150
WORK_SECS = 3
QUESTION = "Which size do you want?"
WAITING = "The workers run. I wait for them."
DIALOG = "Loading development channels\nChannels: server:horch\n\u276f 1. I am using this for local development"


def option(name: str) -> str:
    argv = sys.argv[1:]
    return argv[argv.index(name) + 1] if name in argv else ""


def plan() -> dict:
    return json.loads(Path(os.environ["STUB_PLAN"]).read_text())


def role() -> str:
    return Path(os.environ.get("HORCH_HANDOFF", "")).name.partition("-whats-next")[0]


class Session:
    def __init__(self):
        self.path = Path(os.environ["CLAUDE_CONFIG_DIR"]) / "projects/stub" / f"{option('--session-id')}.jsonl"
        self.path.parent.mkdir(parents=True, exist_ok=True)

    def write(self, entry: dict) -> None:
        with open(self.path, "a") as out:
            out.write(json.dumps(entry) + "\n")

    def user(self, text: str) -> None:
        self.write({"type": "user", "message": {"role": "user", "content": text}})

    def reply(self, text: str) -> None:
        message = {"id": uuid.uuid4().hex, "role": "assistant", "stop_reason": "end_turn"}
        self.write({"type": "assistant", "message": {**message, "content": [{"type": "text", "text": text}]}})


def horch(*args: str) -> str:
    done = subprocess.run(["horch", *args], capture_output=True, text=True)
    print(f"$ horch {' '.join(args)}\n{done.stdout}{done.stderr}[exit {done.returncode}]", flush=True)
    return done.stdout


def project() -> Path:
    return Path(os.environ["HORCH_PROJECT_DIR"])


def report(text: str) -> None:
    with open(Path(os.environ["STUB_PLAN"]).with_name("stub.log"), "a") as out:
        out.write(text + "\n")


def ticket(number: int, phase: dict, workflow: str) -> str:
    return (
        f"# {number:02}: Write phase {phase['id']}\n\n<!-- horch-ticket: 1 -->\n"
        f"**Persona:** primary `sonnet` · **Parallel:** yes\n**Kind:** feature\n**Category:** general\n"
        f"**Check:** `true`\n**Own:** `{phase['owns']}`\n**Phase:** `{workflow}/{phase['id']}`\n\n"
        f"## Goal\n\nWrite `{phase['owns']}`.\n"
    )


class Orchestrator:
    def __init__(self, session: Session):
        self.session = session
        self.plan = plan()
        self.pane = os.environ["HERDR_PANE_ID"]
        self.typed = 0
        self.spawned = set()
        self.late_due = 0.0
        self.asked = False
        self.queued = False

    def messages(self) -> list:
        lines = [
            entry["argv"][3]
            for entry in jsonl(Path(os.environ["HORCH_FAKE_LOG"]))
            if entry.get("fake") == "herdr" and entry.get("argv", [])[:3] == ["pane", "send-text", self.pane]
        ]
        fresh, self.typed = lines[self.typed :], len(lines)
        return [line for line in fresh if not line.startswith("[")]

    def queue(self) -> None:
        folder = project() / "tickets"
        folder.mkdir(exist_ok=True)
        rows = ["# Map", "", "| # | Title | Blocked by | Wave | Gate |", "|---|---|---|---|---|"]
        for number, phase in enumerate(self.plan["phases"], 1):
            name = f"{number:02}-{phase['id']}.md"
            (folder / name).write_text(ticket(number, phase, self.plan["workflow"]))
            title = f"[Phase {phase['id']}]({name})"
            rows.append(f"| {number:02} | {title} | {phase['after']} | {phase['wave']} | {phase['gate']} |")
        (folder / "MAP.md").write_text("\n".join(rows) + "\n")
        horch("ledger", "run", "new", "stub", "--no-push", "--steps", "check,land,cleanup")
        horch("ledger", "auto-spawn", "pause")
        horch("ledger", "add-map", "tickets/MAP.md")
        self.queued = True

    def phase_of(self, task: dict) -> str:
        return (task["phase"] or "").rpartition("/")[2]

    def open_gate(self, ledger: Ledger, defaulted: bool) -> dict:
        found = ledger.open_default_gates() if defaulted else ledger.held_gates()
        ids = {row["task_id"] for row in found}
        return next((task for task in ledger.tasks() if task["task_id"] in ids), {})

    def answer_demo(self, text: str) -> None:
        task = self.open_gate(Ledger(Path(os.environ["HORCH_LEDGER_DB"])), True)
        report(f"demo answer: {text}")
        horch("ledger", "gate", "answer", task.get("name", "T-0"), "yes" if text.startswith("Yes") else "no")

    def answer_gate(self, text: str) -> None:
        task = self.open_gate(Ledger(Path(os.environ["HORCH_LEDGER_DB"])), False)
        present = {path: (project() / path).is_file() for path in self.plan["expected"]}
        report(f"gate answer: {text} files: {json.dumps(present)}")
        horch("ledger", "requeue", task.get("name", "T-0"), text)

    def hear(self, text: str) -> None:
        self.session.user(text)
        if not self.asked:
            self.asked = True
            self.session.reply(QUESTION)
            return
        if not self.queued:
            report(f"answers: {text}")
            self.queue()
        elif "demo video" in text:
            self.answer_demo(text)
        else:
            self.answer_gate(text)
        self.session.reply(WAITING)

    def write_late_file(self, ledger: Ledger) -> None:
        late = self.plan.get("late")
        if not late or (project() / late).is_file() or not self.open_gate(ledger, False):
            return
        self.late_due = self.late_due or time.monotonic() + WORK_SECS
        if time.monotonic() >= self.late_due:
            (project() / late).parent.mkdir(parents=True, exist_ok=True)
            (project() / late).write_text("late\n")
            report("late file written")

    def spawn_ready(self, ledger: Ledger) -> None:
        tasks = ledger.tasks()
        done = {task["task_id"] for task in tasks if task["status"] == "done"}
        waiting = {
            edge["task_id"]
            for edge in ledger.rows("SELECT task_id, blocked_by FROM task_deps")
            if edge["blocked_by"] not in done
        }
        gated = {gate["task_id"] for gate in ledger.default_gates().values() if not gate["answer"]}
        for task in tasks:
            ready = task["status"] == "queued" and not task["held_reason"] and task["task_id"] not in waiting | gated
            if ready and task["task_id"] not in self.spawned:
                self.spawned.add(task["task_id"])
                horch("spawn", "sonnet", "--exact", "--force")

    def show(self, text: str) -> None:
        command = [os.environ["HORCH_HERDR_BIN"], "pane", "test-state", self.pane, "--text", text]
        subprocess.run(command, check=True, capture_output=True)

    def confirmed(self) -> bool:
        return any(
            entry.get("argv") == ["pane", "send-keys", self.pane, "enter"]
            for entry in jsonl(Path(os.environ["HORCH_FAKE_LOG"]))
        )

    def wait_for_confirmation(self, deadline: float) -> None:
        self.show(DIALOG)
        while not self.confirmed() and time.monotonic() < deadline:
            time.sleep(0.3)
        self.show("")

    def run(self) -> None:
        deadline = time.monotonic() + LIFE_SECS
        self.wait_for_confirmation(deadline)
        self.session.user("briefing")
        self.session.reply("Ready.")
        while time.monotonic() < deadline:
            for text in self.messages():
                self.hear(text)
            if self.queued:
                ledger = Ledger(Path(os.environ["HORCH_LEDGER_DB"]))
                self.write_late_file(ledger)
                self.spawn_ready(ledger)
            time.sleep(0.3)


def body_for(phase: str) -> str:
    return f"# Phase {phase}\n\nVerdict: accept\n"


def make_video() -> None:
    target = project() / "docs/demo/demo.mp4"
    target.parent.mkdir(parents=True, exist_ok=True)
    source = "color=c=blue:s=64x64:d=4"
    command = ["ffmpeg", "-loglevel", "error", "-y", "-f", "lavfi", "-i", source, str(target)]
    subprocess.run(command, check=True)


def claim_foreign(pid: int) -> None:
    conn = sqlite3.connect(os.environ["HORCH_LEDGER_DB"], timeout=30)
    with conn:
        conn.execute(
            "UPDATE workers SET supervisor_pid = ?1 WHERE status = 'done' AND kind = 'worker' AND rowid = "
            "(SELECT min(rowid) FROM workers WHERE kind = 'worker')",
            [pid],
        )
    conn.close()


def work(session: Session) -> None:
    session.user("briefing")
    claimed = re.search(r"Claimed (T-\d+)", horch("ledger", "claim"))
    if not claimed:
        return
    ledger = Ledger(Path(os.environ["HORCH_LEDGER_DB"]))
    task = next(task for task in ledger.tasks() if task["name"] == claimed[1])
    phase = task["phase"].rpartition("/")[2]
    owned = next(found["owns"] for found in plan()["phases"] if found["id"] == phase)
    time.sleep(WORK_SECS)
    made = horch("ledger", "worktree", "new", f"stub-{phase}")
    worktree = Path(re.search(r"(?m)^path: (.+)$", made)[1])
    (worktree / owned).parent.mkdir(parents=True, exist_ok=True)
    (worktree / owned).write_text(body_for(phase))
    subprocess.run(["git", "-C", str(worktree), "add", owned], check=True)
    subprocess.run(["git", "-C", str(worktree), "commit", "--quiet", "-m", f"phase {phase}"], check=True)
    if owned.startswith("docs/demo/"):
        make_video()
    os.chdir(worktree)
    horch("ledger", "finish", "--wait")
    horch("ledger", "done", "The stub wrote its file.")
    if plan().get("foreign_pid"):
        claim_foreign(plan()["foreign_pid"])
    session.reply("Done.")


def main() -> None:
    if "--version" in sys.argv:
        print("2.1.284 (Claude Code)")
        return
    if not option("--session-id"):
        return
    session = Session()
    if role() == "orchestrator":
        Orchestrator(session).run()
    else:
        work(session)


if __name__ == "__main__":
    main()
