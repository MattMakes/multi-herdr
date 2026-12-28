import contextlib
import json
import sqlite3
from pathlib import Path

FINISHED = ("done", "cancelled")
LIVE_WORKERS = ("spawning", "starting", "claiming", "working")
GATE_PREFIX = "gate: "


class Ledger:
    def __init__(self, db: Path):
        self.db = db

    def rows(self, sql: str) -> list:
        if not self.db.exists():
            return []
        with contextlib.closing(sqlite3.connect(f"file:{self.db}?mode=ro", uri=True, timeout=30)) as conn:
            conn.row_factory = sqlite3.Row
            if not conn.execute("SELECT 1 FROM sqlite_master WHERE name = 'workers'").fetchone():
                return []
            return [dict(row) for row in conn.execute(sql)]

    def run(self) -> dict:
        runs = self.rows("SELECT * FROM runs ORDER BY started_at")
        return runs[-1] if runs else {}

    def tasks(self) -> list:
        return self.rows("SELECT *, 'T-' || seq AS name FROM tasks ORDER BY seq")

    def workers(self) -> list:
        return self.rows("SELECT * FROM workers ORDER BY spawned_at, rowid")

    def orchestrator(self) -> dict:
        found = [worker for worker in self.workers() if worker["kind"] == "orchestrator"]
        return found[-1] if found else {}

    def default_gates(self) -> dict:
        return {gate["task_id"]: gate for gate in self.rows("SELECT * FROM task_gates")}

    def open_default_gates(self) -> list:
        return [
            gate for gate in self.default_gates().values() if gate["ready_at"] and not gate["answer"]
        ]

    def held_gates(self) -> list:
        done = {task["task_id"] for task in self.tasks() if task["status"] == "done"}
        blockers = self.rows("SELECT task_id, blocked_by FROM task_deps")
        waiting = {edge["task_id"] for edge in blockers if edge["blocked_by"] not in done}
        defaults = self.default_gates()
        return [
            task
            for task in self.tasks()
            if task["status"] == "queued"
            and (task["held_reason"] or "").startswith(GATE_PREFIX)
            and task["task_id"] not in waiting
            and task["task_id"] not in defaults
        ]

    def is_finished(self) -> bool:
        tasks = self.tasks()
        return bool(tasks) and all(task["status"] in FINISHED for task in tasks)


def jsonl(path: Path) -> list:
    if not path or not path.is_file():
        return []
    found = []
    for line in path.read_text(errors="replace").splitlines():
        with contextlib.suppress(json.JSONDecodeError):
            found.append(json.loads(line))
    return found


class Transcript:
    def __init__(self, config_dir: Path, session: str):
        self.config_dir = config_dir
        self.session = session

    def path(self):
        found = list(self.config_dir.glob(f"projects/*/{self.session}.jsonl")) if self.session else []
        return found[0] if found else None

    def messages(self) -> list:
        return [
            entry
            for entry in jsonl(self.path())
            if entry.get("type") in ("user", "assistant")
            and not entry.get("isSidechain")
            and not entry.get("isMeta")
        ]

    def ended_turn(self):
        messages = self.messages()
        if not messages or messages[-1]["type"] != "assistant":
            return None
        last = messages[-1]["message"]
        if last.get("stop_reason") not in ("end_turn", "stop_sequence"):
            return None
        parts = [
            block.get("text", "")
            for entry in messages
            if entry["type"] == "assistant" and entry["message"].get("id") == last.get("id")
            for block in entry["message"].get("content", [])
            if block.get("type") == "text"
        ]
        return last.get("id"), "\n".join(parts)

    def user_count(self) -> int:
        return sum(1 for entry in self.messages() if entry["type"] == "user")
