import contextlib
import json
import sqlite3
from datetime import datetime, timedelta
from pathlib import Path

FINISHED = ("done", "cancelled")
AT_WORK = ("running", "landing")
LIVE_WORKERS = ("spawning", "starting", "claiming", "working")
HELD_BY_QUOTA = "held by quota"
QUOTA_WAITS = (
    "SELECT task_id FROM task_waits WHERE reason = 'spawn_refused' "
    "AND sub_reason IN ('pool_pace', 'usage_limit') AND ended_at IS NULL"
)
OPEN_ASKS = (
    "SELECT worker_id FROM events WHERE actor = 'worker' AND kind IN ('question', 'blocked') AND mail_id <> '' "
    "AND mail_id NOT IN (SELECT mail_id FROM events WHERE kind = 'answered' AND mail_id <> '')"
)
TASK_QUESTIONS = "SELECT task_id FROM events WHERE actor = 'worker' AND kind = 'question'"
NEWEST_HOLDS = (
    "SELECT 'T-' || tasks.seq AS name, cause_ref, started_at FROM task_waits JOIN tasks USING (task_id) "
    "WHERE reason = 'held' AND sub_reason = 'operator_hold' AND ended_at IS NULL ORDER BY started_at DESC"
)
GATE_PREFIX = "gate: "
RUNS_WITH_PHASES = "SELECT * FROM runs WHERE run_id IN (SELECT run_id FROM tasks WHERE phase <> '') ORDER BY started_at"
OLDEST_RUN = "SELECT * FROM runs ORDER BY started_at LIMIT 1"
ENDED = ("end_turn", "stop_sequence")
READ = {}
FOUND = {}


def append_text(path: Path, text: str) -> None:
    previous = path.read_text() if path.is_file() else ""
    path.write_text(previous + text)


def rows_of(conn: sqlite3.Connection, sql: str) -> list:
    tables = conn.execute("SELECT count(*) FROM sqlite_master WHERE type = 'table'").fetchone()[0]
    return [dict(row) for row in conn.execute(sql)] if tables else []


def query(db: Path, sql: str) -> list:
    conn = sqlite3.connect(f"file:{db}?mode=ro", uri=True, timeout=30)
    conn.row_factory = sqlite3.Row
    with contextlib.closing(conn):
        return rows_of(conn, sql)


class Ledger:
    def __init__(self, db: Path):
        self.db = db

    def rows(self, sql: str) -> list:
        return query(self.db, sql) if self.db.exists() else []

    def fire_runs(self) -> list:
        return self.rows(RUNS_WITH_PHASES) or self.rows(OLDEST_RUN)

    def run(self) -> dict:
        runs = self.fire_runs()
        return runs[-1] if runs else {}

    def tasks(self) -> list:
        ids = {run["run_id"] for run in self.fire_runs()}
        every = self.rows("SELECT *, 'T-' || seq AS name FROM tasks ORDER BY seq")
        return [task for task in every if task["run_id"] in ids]

    def workers(self) -> list:
        return self.rows("SELECT * FROM workers ORDER BY spawned_at, rowid")

    def default_gates(self) -> dict:
        return {gate["task_id"]: gate for gate in self.rows("SELECT * FROM task_gates")}

    def open_default_gates(self) -> list:
        return [gate for gate in self.default_gates().values() if gate["ready_at"] and not gate["answer"]]

    def blocked_tasks(self) -> set:
        done = {task["task_id"] for task in self.tasks() if task["status"] == "done"}
        edges = self.rows("SELECT task_id, blocked_by FROM task_deps")
        return {edge["task_id"] for edge in edges if edge["blocked_by"] not in done}

    def held_gates(self) -> list:
        skipped = self.blocked_tasks() | set(self.default_gates())
        return [task for task in self.tasks() if is_held(task) and task["task_id"] not in skipped]

    def asked_at(self, asked: str) -> str:
        asking = "kind IN ('question', 'note') AND actor = 'horch'"
        events = self.rows(f"SELECT at, text FROM events WHERE {asking} ORDER BY event_id")
        return next((event["at"] for event in reversed(events) if asked in event["text"]), "")

    def worker_in(self, pane: str) -> dict:
        by_pane = {worker["pane_id"]: worker for worker in self.workers()}
        return by_pane.get(pane, {})

    def live_workers(self) -> list:
        return [w for w in self.workers() if w["kind"] == "worker" and w["status"] in LIVE_WORKERS]

    def live_fire_workers(self) -> list:
        ids = {run["run_id"] for run in self.fire_runs()}
        return [worker for worker in self.live_workers() if worker["run_id"] in ids]

    def held_by_quota(self) -> list:
        if self.live_fire_workers():
            return []
        ids = {task["task_id"] for task in self.tasks()}
        return [wait["task_id"] for wait in self.rows(QUOTA_WAITS) if wait["task_id"] in ids]

    def newest_hold(self) -> str:
        line = "{name} waits on an operator hold since {started_at}: {cause}"
        held = self.rows(NEWEST_HOLDS)[:1]
        return "".join(line.format(**hold, cause=hold["cause_ref"].removeprefix("operator: ")) for hold in held)

    def asking_workers(self) -> set:
        return {row["worker_id"] for row in self.rows(OPEN_ASKS)}

    def asking_tasks(self) -> list:
        asked = {row["task_id"] for row in self.rows(TASK_QUESTIONS)}
        return [task for task in self.tasks() if task["task_id"] in asked and task["status"] not in FINISHED]

    def at_work(self) -> set:
        asking, live = self.asking_workers(), self.live_fire_workers()
        busy = {worker["worker_id"] for worker in live if worker["worker_id"] not in asking}
        stopped = {("running", worker["task_id"]) for worker in live if worker["worker_id"] in asking}
        going = [task for task in self.tasks() if task["status"] in AT_WORK]
        return busy | {task["task_id"] for task in going if (task["status"], task["task_id"]) not in stopped}

    def is_finished(self) -> bool:
        tasks = self.tasks()
        return bool(tasks) and all(task["status"] in FINISHED for task in tasks)


def is_held(task: dict) -> bool:
    return task["status"] == "queued" and (task["held_reason"] or "").startswith(GATE_PREFIX)


def parsed(line: str) -> list:
    found = []
    with contextlib.suppress(json.JSONDecodeError):
        found.append(json.loads(line))
    return found


def entries_in(written: bytes) -> list:
    lines = written.decode(errors="replace").splitlines()
    return [entry for line in lines for entry in parsed(line)]


def kept_of(path: Path) -> tuple:
    read, entries = READ.get(path, (0, []))
    return (read, entries) if path.stat().st_size >= read else (0, [])


def written_after(path: Path, offset: int) -> bytes:
    log = path.open("rb")
    log.seek(offset)
    with contextlib.closing(log):
        return log.read()


def jsonl(path: Path) -> list:
    if not path or not path.is_file():
        return []
    read, entries = kept_of(path)
    fresh = written_after(path, read)
    whole = fresh.rfind(b"\n") + 1
    entries += entries_in(fresh[:whole])
    READ[path] = (read + whole, entries)
    return entries + entries_in(fresh[whole:])


def transcripts_of(config: Path, session: str) -> list:
    found = FOUND.get((config, session)) or list(config.glob(f"projects/*/{session}.jsonl"))
    if found:
        FOUND[config, session] = found
    return found


def is_message(entry: dict) -> bool:
    hidden = entry.get("isSidechain") or entry.get("isMeta")
    return entry.get("type") in ("user", "assistant") and not hidden


def ends_turn(entry: dict) -> bool:
    return is_message(entry) and entry["type"] == "assistant" and entry["message"].get("stop_reason") in ENDED


def last_turn_span(entries: list) -> slice:
    ends = [(index, entry["message"].get("id")) for index, entry in enumerate(entries) if ends_turn(entry)]
    last, identity = ends[-1] if ends else (-1, None)
    before = [index + 1 for index, other in ends if other != identity]
    return slice(max(before, default=0), last + 1)


def moment(stamp: str) -> datetime:
    return datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def began_after(turn: list, since: str) -> bool:
    stamps = [entry.get("timestamp") for entry in turn if entry.get("type") in ("user", "assistant")]
    first = stamps[0] if stamps else None
    return bool(first) and moment(first) > moment(since) + timedelta(seconds=1)


def received(entry: dict, asked: str, since: str) -> bool:
    carries = entry.get("type") in ("user", "attachment") and asked in json.dumps(entry)
    return carries and moment(entry["timestamp"]) >= moment(since)


def texts_of(entries: list, identity: str) -> str:
    own = [e["message"] for e in entries if e["type"] == "assistant" and e["message"].get("id") == identity]
    blocks = [block for message in own for block in message.get("content", [])]
    return "\n".join(block.get("text", "") for block in blocks if block.get("type") == "text")


def command_of(use: dict) -> str:
    given = use.get("input") or {}
    return given.get("command") or f"{use.get('name')} {json.dumps(given)}"


class Transcript:
    def __init__(self, config_dir: Path, session: str):
        self.config_dir = config_dir
        self.session = session

    def path(self):
        found = transcripts_of(self.config_dir, self.session) if self.session else []
        return found[0] if found else None

    def messages(self) -> list:
        return [entry for entry in jsonl(self.path()) if is_message(entry)]

    def ended_turn(self):
        messages = self.messages()
        last = messages[-1] if messages else {}
        message = last.get("message", {})
        if last.get("type") != "assistant" or message.get("stop_reason") not in ENDED:
            return None
        return message.get("id"), texts_of(messages, message.get("id"))

    def turn_answers(self, asked: str, since: str) -> bool:
        entries = [entry for entry in jsonl(self.path()) if not entry.get("isSidechain")]
        span = last_turn_span(entries)
        heard = any(received(entry, asked, since) for entry in entries[: span.stop])
        return heard or began_after(entries[span], since)

    def blocks(self) -> list:
        contents = [entry.get("message", {}).get("content") for entry in self.messages()]
        return [block for content in contents if isinstance(content, list) for block in content]

    def pending_command(self) -> str:
        blocks = self.blocks()
        answered = {block.get("tool_use_id") for block in blocks if block.get("type") == "tool_result"}
        pending = [block for block in blocks if block.get("type") == "tool_use" and block.get("id") not in answered]
        return command_of(pending[0]) if pending else ""

    def user_count(self) -> int:
        return sum(1 for entry in self.messages() if entry["type"] == "user")
