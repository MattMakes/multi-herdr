import hashlib
import json
import re
import shutil
import subprocess
import tempfile
from collections import Counter
from datetime import datetime
from pathlib import Path

from host import limited_run
from ledger import HELD_BY_QUOTA, Ledger, append_text, jsonl
from player import gate_line, operator_log, phase_of
from runfolder import RunFolder, now, program_is_present
from prompts import CLOSED_ITSELF, PROMPT_LIMIT_SECS, PROMPTS_PER_PHASE
from rules import Board, names_question, skipped_deliverables
from workflow_spec import read_yaml, uses_skill, UI_PROP_TESTER

COLUMNS = {
    "Run": ("item", "value"),
    "Plan": ("phase", "title", "state"),
    "Tasks": ("task", "phase", "teammate", "attempts", "minutes", "cost USD", "state"),
    "Checks": ("task", "command", "exit code"),
    "Verdicts": ("phase", "round", "verdict", "open findings"),
    "Gates": ("phase or step", "question", "answer", "answered_by", "answered_at", "deadline_at"),
    "Hooks": ("event", "hook", "level", "task", "outcome"),
    "Outputs": ("path", "bytes", "sha256"),
    "Oracle": ("line",),
    "Demo": ("path", "result"),
    "Pass rules": ("rule", "result", "detail"),
    "Faults found": ("fault",),
}
REREAD = ("Tasks", "Gates", "Hooks", "Outputs")
PASSING = ("pass", "not applicable")
CHANGED_CHECK = "check changed by horch ledger set-check"
WAIVED = " waived: "
WAIVER = re.compile(r"(?s)^(T-\d+) code-sweep round \d+: (F\d+) waived:(.*)$")
WAIVABLE = ("Important", "Minor")
VIDEOS = (".mp4", ".webm", ".mov")
HOOK_EVENTS = ("pre_finish", "post_check")
HOOK_KEYS = ("event", "hook", "level", "task", "outcome")
GATE_KEYS = ("answer", "answered_by", "answered_at", "deadline_at")
MIN_DEMO_SECS = 3.0
NAMED_LINE = "The request named the workflow:"
ANSWERED_NOTE = "The operator answered the gate: "
SAYS_THE_REQUEST = re.compile(r"\b(?:from the request:|in the request\b)", re.IGNORECASE)
QUOTED_WORDS = re.compile(r'"([^"]+)"')
NAMED_FILE = re.compile(r"\w[\w./-]*\.[A-Za-z]\w*")
REASON_SECTIONS = ("Context", "Evidence")
SPAWN_PHASES = ("research", "plan", "implementation", "validation")
REASON_REFERENCE = re.compile(r"\bT-\d+\b|\b[Pp]hases? \d+|\bF\d+\b")
REASON_SHOWN = 300
WORKFLOWS = Path(__file__).resolve().parents[3] / "workflows"
ACCEPTING_VERDICT = re.compile(r"Verdict: (accept|PASS|go)\b")
ON_THE_VERDICT = re.compile(r"(?i)\b(?:verdict|accept|known limits?|open (?:finding|line)s?)\b")


def cell(value) -> str:
    return " ".join(str("-" if value in (None, "") else value).split()).replace("|", "\\|")


def table(name: str, rows: list) -> str:
    columns = COLUMNS[name]
    lines = [columns, ["---"] * len(columns), *(rows or [["-"] * len(columns)])]
    return "\n".join(f"| {' | '.join(cell(value) for value in line)} |" for line in lines)


def output_of(command: list, **kwargs) -> str:
    done = limited_run(command, **kwargs)
    return done.stdout.strip() if done.returncode == 0 else ""


def passed(ok: bool) -> str:
    return "pass" if ok else "fail"


def judged(faults: list, otherwise: str) -> tuple:
    return passed(not faults), "; ".join(faults) or otherwise


def moment(stamp: str) -> datetime:
    return datetime.fromisoformat(stamp.replace("Z", "+00:00"))


def minutes(worker: dict) -> float:
    start, end = worker["claimed_at"], worker["ended_at"]
    return (moment(end) - moment(start)).total_seconds() / 60 if start and end else 0.0


def files_under(local: Path) -> list:
    return sorted(local.rglob("*")) if local.is_dir() else [local]


class Facts:
    def __init__(self, fire: dict):
        self.fire = fire
        self.spec = fire["spec"]
        self.run = RunFolder(Path(fire["base"]), Path(fire["state"]), fire["session"])
        self.ledger = Ledger(self.run.ledger)
        self.operator = operator_log(self.run)
        self.branch = self.ledger.run().get("run_branch") or ""
        self.tasks = self.ledger.tasks()
        self.workers = self.ledger.workers()
        self.events = self.ledger.rows("SELECT * FROM events ORDER BY event_id")

    def tasks_of(self, phase: str) -> list:
        return [task for task in self.tasks if task["phase"] == f"{self.spec['id']}/{phase}"]

    def workers_of(self, task: dict) -> list:
        return [worker for worker in self.workers if worker["task_id"] == task["task_id"]]

    def phase_of_task(self, task_id: str) -> str:
        return next((phase_of(task) for task in self.tasks if task["task_id"] == task_id), "-")

    def active_phases(self) -> list:
        return [phase for phase in self.spec["phases"] if phase["active"]]

    def git(self, *args: str) -> str:
        done = subprocess.run(["git", "-C", str(self.run.project), *args], capture_output=True)
        return done.stdout if done.returncode == 0 else None

    def files_at(self, path: str) -> list:
        listed = self.git("ls-tree", "-r", "--name-only", self.branch, "--", path) if self.branch else None
        if listed:
            return listed.decode().splitlines()
        found = files_under(self.run.project / path)
        return [str(file.relative_to(self.run.project)) for file in found if file.is_file()]

    def read(self, path: str) -> bytes:
        shown = self.git("show", f"{self.branch}:{path}") if self.branch else None
        if shown is not None:
            return shown
        local = self.run.project / path
        return local.read_bytes() if local.is_file() else b""

    def text(self, path: str) -> str:
        return self.read(path).decode(errors="replace")

    def delivering_phases(self) -> list:
        refused = self.spec["demo"] == "no"
        return [phase for phase in self.active_phases() if not (refused and phase.get("step") == "demo")]

    def artifacts(self) -> list:
        listed = [path for phase in self.delivering_phases() for path in phase.get("artifacts") or []]
        skipped = skipped_deliverables(self.spec)
        return sorted(set(listed + [path for path in self.spec["deliverables"] if path not in skipped]))

    def costs(self) -> dict:
        saved = self.run.base / "cost/report.json"
        report = json.loads(saved.read_text()) if saved.is_file() else {}
        found = {}
        for row in report.get("rows", []):
            found[row["record_id"]] = found.get(row["record_id"], 0) + row["cost"]
        return found


def answers_line(facts: Facts) -> str:
    return ", ".join(f"{key}={value}" for key, value in facts.spec["answers"].items()) or "none"


def fixed_rows(facts: Facts) -> list:
    fire = facts.fire
    return [
        ("commit of the branch", fire["commit"]),
        ("horch --version", fire["horch_version"]),
        ("harness versions", fire["harness"]),
        ("model of the orchestrator", fire["model"]),
        ("fixture", facts.spec["fixture"]),
        ("answers", answers_line(facts)),
        ("folder of the raw logs", facts.run.base),
        ("path of the scratch ledger", facts.run.ledger),
    ]


def setting_rows(facts: Facts) -> list:
    policy = json.loads(facts.run.policy.read_text())
    return [
        ("auto_spawn_max_load_factor of the fire", policy["auto_spawn_max_load_factor"]),
        ("auto_spawn_max_pace of the fire", policy["auto_spawn_max_pace"]),
    ]


def prompts_of(facts: Facts) -> list:
    return [entry for entry in facts.operator if entry["kind"] == "prompt"]


def prompt_text(entry: dict) -> str:
    command = " ".join(entry["command"].split())[:200]
    return f"{entry['task']} {entry['teammate']}, {entry['seconds']} s, {entry['closed']}: {command}"


def prompt_rows(facts: Facts) -> list:
    entries = prompts_of(facts)
    listed = [(f"prompt {number}", prompt_text(entry)) for number, entry in enumerate(entries, 1)]
    return [("permission prompts", len(entries)), *listed]


def outside_the_workflow(facts: Facts, waits: list) -> list:
    held = [wait["cause_ref"] or "" for wait in waits if wait["reason"] == "held"]
    asked = (entry for entry in facts.operator if entry["kind"] == "unnamed-question")
    return [entry for entry in asked if not names_question(entry["text"], facts.spec, held)]


def unnamed_questions(facts: Facts) -> list:
    waits = facts.ledger.rows("SELECT * FROM task_waits")
    board = Board(facts.tasks, waits, facts.events)
    unnamed = outside_the_workflow(facts, waits)
    return [(entry, permission(entry) or asked_early(facts, entry) or board.excuse(entry["time"])) for entry in unnamed]


def asked_early(facts: Facts, entry: dict) -> str:
    same = [later for later in facts.operator if later["kind"] == "gate-question" and later["text"] == entry["text"]]
    gate = next((later["task"] for later in same if later["time"] >= entry["time"]), "")
    held = facts.ledger.asked_at(gate_line(gate)) if gate else ""
    early = bool(held) and entry["time"] >= held
    return f"the gate question of {gate}, asked before its [horch] line arrived" if early else ""


def permission(entry: dict) -> str:
    listed = ", ".join(entry.get("permitted_by") or [])
    if "chose" not in entry:
        return f"the rule of phase {listed} permits it" if listed else ""
    against = " or ".join(entry["against"])
    return f"phase {listed} declares it, and the script chose {entry['chose']} against a proposed {against}"


def question_row(number: int, entry: dict, excuse: str) -> tuple:
    ruled = f"no fault, {excuse}" if excuse else "fault"
    return (f"unnamed question {number}", f"{entry['time']} {ruled}: {entry['text']}")


def intake_row(number: int, entry: dict) -> tuple:
    keys = entry.get("keys") or []
    known = f", names {', '.join(keys)}" if keys else ", names no question of the workflow"
    mark = "" if entry.get("matched") else known
    return (f"intake question {number}", f"{entry['time']}{mark}: {entry['text'][:REASON_SHOWN]}")


def intake_rows(facts: Facts) -> list:
    asked = [entry for entry in facts.operator if entry["kind"] == "intake-question"]
    return [intake_row(number, entry) for number, entry in enumerate(asked, 1)]


def question_rows(facts: Facts) -> list:
    found = unnamed_questions(facts)
    listed = [question_row(number, *question) for number, question in enumerate(found, 1)]
    return [*intake_rows(facts), ("questions that the workflow does not name", len(found)), *listed]


def events_of(facts: Facts, task: dict, kind: str) -> list:
    return [event for event in facts.events if event["task_id"] == task["task_id"] and event["kind"] == kind]


def names_no_workflow(phase) -> bool:
    return not phase or phase in SPAWN_PHASES


def extra_tasks(facts: Facts) -> list:
    beside = [task for task in facts.tasks if names_no_workflow(task["phase"])]
    return [task for task in beside if any(e["actor"] == "orchestrator" for e in events_of(facts, task, "added"))]


def section_text(ticket: str, name: str) -> str:
    found = re.search(rf"(?msi)^## {name}[ \t]*$(.*?)(?=^##? |\Z)", ticket)
    lines = found[1].splitlines() if found else []
    return " ".join(word for line in lines if not line.startswith("#") for word in line.split())


def goal_reason(ticket: str) -> str:
    goal = section_text(ticket, "Goal")
    return goal if REASON_REFERENCE.search(goal) else ""


def reason_of(facts: Facts, task: dict) -> str:
    cancels = [event["text"].partition("cancelled: ")[2] for event in events_of(facts, task, "cancelled")]
    ticket = task["ticket_snapshot"] or ""
    sections = [section_text(ticket, name) for name in REASON_SECTIONS] + [goal_reason(ticket)]
    return next((reason.strip() for reason in cancels + sections if reason.strip()), "")


def unexplained_faults(facts: Facts) -> list:
    unexplained = [task["name"] for task in extra_tasks(facts) if not reason_of(facts, task)]
    return [f"{name} is beside the phases with no reason in the ledger" for name in unexplained]


def extra_rows(facts: Facts) -> list:
    return [
        (f"extra task {task['name']}", reason_of(facts, task)[:REASON_SHOWN] or "no reason in the ledger")
        for task in extra_tasks(facts)
    ]


def skipped_row(facts: Facts) -> tuple:
    return ("deliverables that no active phase writes", ", ".join(skipped_deliverables(facts.spec)) or "none")


def long_wait_rows(facts: Facts) -> list:
    waited = [entry for entry in facts.operator if entry["kind"] == "long-wait"]
    return [(f"long command waited for {number}", f"{e['time']} {e['command']}") for number, e in enumerate(waited, 1)]


def run_rows(facts: Facts) -> list:
    spent = f"{sum(facts.costs().values()):.2f}"
    ended = [("end of the run", facts.fire["outcome"]), ("cost USD, all sessions", spent)]
    replaced = [("replaced file", entry["path"]) for entry in facts.operator if entry.get("replaced")]
    started = fixed_rows(facts) + [skipped_row(facts)] + setting_rows(facts)
    asked = long_wait_rows(facts) + prompt_rows(facts) + question_rows(facts) + tester_rows(facts)
    decided = waiver_rows(facts) + review_question_rows(facts)
    return started + ended + replaced + extra_rows(facts) + decided + asked


def checked_workers(facts: Facts) -> list:
    return [entry for entry in facts.operator if entry["kind"] == "env"]


def tester_rows(facts: Facts) -> list:
    if not uses_skill(facts.spec, UI_PROP_TESTER):
        return []
    rows = [("UI_PROP_TESTER_BIN of the fire", facts.fire.get("tester"))]
    return rows + [(f"UI_PROP_TESTER_BIN of worker {e['worker']}", e["value"]) for e in checked_workers(facts)]


def plan_rows(facts: Facts) -> list:
    return [(phase["id"], phase["title"], phase["reason"]) for phase in facts.spec["phases"]]


def teammates_of(workers: list) -> list:
    return sorted({worker["persona"] for worker in workers if worker["persona"]})


def task_row(facts: Facts, task: dict, costs: dict) -> tuple:
    workers = facts.workers_of(task)
    teammates = ", ".join(teammates_of(workers)) or task["primary_persona"]
    spent = sum(costs.get(worker["legacy_record_id"], 0) for worker in workers)
    worked = f"{sum(map(minutes, workers)):.1f}"
    return (task["name"], phase_of(task), teammates, task["attempts"], worked, f"{spent:.2f}", task["status"])


def task_rows(facts: Facts) -> list:
    costs = facts.costs()
    return [task_row(facts, task, costs) for task in facts.tasks]


def exit_code(step: dict) -> str:
    return (step["verdict"] or "-").removeprefix("exit ")


def checks_of(task: dict, steps: list) -> list:
    command = task["land_check"] or "none"
    codes = [exit_code(step) for step in steps if step["task_id"] == task["task_id"]]
    return [(task["name"], command, code) for code in codes or ["-"]]


def check_rows(facts: Facts) -> list:
    steps = facts.ledger.rows("SELECT * FROM task_steps WHERE name IN ('check', 'recheck') ORDER BY task_id, seq")
    return [row for task in facts.tasks for row in checks_of(task, steps)]


def last_line(text: str) -> str:
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    return lines[-1] if lines else ""


def verdicts_of(facts: Facts, phase: dict, loops: dict) -> list:
    rounds = max((loops.get(task["task_id"], 1) for task in facts.tasks_of(phase["id"])), default=1)
    texts = [facts.text(path) for path in phase.get("artifacts") or []]
    return [
        (phase["id"], rounds, last_line(text).removeprefix("Verdict: "), text.count("- [ ] "))
        for text in texts
        if last_line(text).startswith("Verdict: ")
    ]


def verdict_rows(facts: Facts) -> list:
    loops = {row["review_task_id"]: row["round"] for row in facts.ledger.rows("SELECT * FROM task_loops")}
    return [row for phase in facts.active_phases() for row in verdicts_of(facts, phase, loops)]


def ask_of(facts: Facts, phase: str) -> str:
    gates = [found.get("gate") or {} for found in facts.spec["phases"] if found["id"] == phase]
    return gates[0].get("ask", "-") if gates else "-"


def default_gate_rows(facts: Facts) -> list:
    defaults = facts.ledger.default_gates()
    found = [(phase_of(task), defaults[task["task_id"]]) for task in facts.tasks if task["task_id"] in defaults]
    return [(phase, ask_of(facts, phase), *(gate[key] for key in GATE_KEYS)) for phase, gate in found]


def released_row(facts: Facts, event: dict) -> tuple:
    phase = facts.phase_of_task(event["task_id"])
    answer = event["text"].partition("by the operator")[2].lstrip(": ")
    return (phase, ask_of(facts, phase), answer, "operator", event["at"], "-")


def is_release(event: dict) -> bool:
    return event["kind"] == "requeued" and "by the operator" in event["text"]


def answered_row(facts: Facts, event: dict) -> tuple:
    question, _, answer = event["text"].removeprefix(ANSWERED_NOTE).partition("\n")
    return (facts.phase_of_task(event["task_id"]), question, answer.strip(), "operator", event["at"], "-")


def answered_rows(facts: Facts, listed: set) -> list:
    notes = (event for event in facts.events if event["text"].startswith(ANSWERED_NOTE))
    rows = [answered_row(facts, note) for note in notes if note["task_id"] not in listed]
    return list({row[:3]: row for row in rows}.values())


def gate_rows(facts: Facts) -> list:
    releases = [event for event in facts.events if is_release(event)]
    listed = {event["task_id"] for event in releases} | set(facts.ledger.default_gates())
    released = [released_row(facts, event) for event in releases]
    return default_gate_rows(facts) + released + answered_rows(facts, listed)


def hook_runs(facts: Facts) -> list:
    return [row for path in sorted(facts.run.logs.glob("hook-runs-*.jsonl")) for row in jsonl(path)]


def hook_rows(facts: Facts) -> list:
    return [tuple(row.get(key) for key in HOOK_KEYS) for row in hook_runs(facts)]


def output_row(facts: Facts, path: str) -> tuple:
    body = facts.read(path)
    return (path, len(body), hashlib.sha256(body).hexdigest())


def output_rows(facts: Facts) -> list:
    return [output_row(facts, path) for artifact in facts.artifacts() for path in facts.files_at(artifact)]


def clone_of(facts: Facts, copy: Path) -> None:
    clone = ["git", "clone", "--quiet", "--no-hardlinks", "--branch", facts.branch]
    subprocess.run([*clone, str(facts.run.project), str(copy)], check=True)
    subprocess.run(["git", "-C", str(copy), "remote", "remove", "origin"], check=True)


def verified(facts: Facts, verify: Path, copy: Path) -> subprocess.CompletedProcess:
    clone_of(facts, copy)
    command = ["bash", str(verify), facts.spec["id"], str(copy)]
    return subprocess.run(command, capture_output=True, text=True)


def verified_clone(facts: Facts, verify: Path) -> subprocess.CompletedProcess:
    folder = tempfile.TemporaryDirectory(prefix="oracle-", dir=facts.run.base)
    copy = Path(folder.name) / "project"
    with folder:
        return verified(facts, verify, copy)


def run_oracle(facts: Facts, verify: Path) -> tuple:
    if not facts.branch:
        return False, ["no run branch"]
    done = verified_clone(facts, verify)
    lines = [line for line in done.stdout.splitlines() if line.startswith("ORACLE ")]
    return done.returncode == 0, lines or [f"no ORACLE line, verify.sh exits {done.returncode}"]


def is_video(path: Path) -> bool:
    return path.suffix in VIDEOS and path.is_file() and "node_modules" not in path.parts


def videos(facts: Facts) -> list:
    folders = (facts.run.project, facts.run.state.with_name(f"{facts.run.state.name}-worktrees"))
    return [path for folder in folders for path in sorted(folder.rglob("*")) if is_video(path)]


def duration(video: Path) -> float:
    if not program_is_present("ffmpeg"):
        return 0.0
    probe = ["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(video)]
    found = output_of(probe)
    return float(found) if re.fullmatch(r"\d+(\.\d+)?", found) else 0.0


def demo_task(facts: Facts) -> dict:
    ids = [phase["id"] for phase in facts.active_phases() if phase.get("step") == "demo"]
    found = [task for phase in ids for task in facts.tasks_of(phase)]
    return found[0] if found else {}


def is_refused_demo(task: dict) -> bool:
    return task.get("status") == "cancelled" and "operator: no" in (task.get("summary") or "")


def demo_rows(facts: Facts) -> list:
    refused = is_refused_demo(demo_task(facts))
    found = [] if refused else videos(facts)
    rows = [(path, f"{duration(path):.1f} s") for path in found]
    return rows + ([("-", "cancelled, operator: no")] if refused else [])


def named_answer(spec: dict) -> str:
    name = re.escape(spec["id"])
    return "yes" if re.search(rf"(?<![\w-]){name}(?![\w-])", spec["request"]) else "no"


def written_named(text: str) -> str:
    found = re.search(rf"(?m)^{NAMED_LINE} (yes|no)$", text)
    return found[1] if found else "no"


def rule_workflow(facts: Facts) -> tuple:
    phases = [task["phase"] for task in facts.tasks if task["phase"]]
    listed = f"task phases: {', '.join(phases) or 'none'}"
    named = [phase for phase in phases if not names_no_workflow(phase)]
    own = bool(named) and all(phase.startswith(f"{facts.spec['id']}/") for phase in named)
    return judged(([] if own else [listed]) + unexplained_faults(facts), listed)


def state_fault(facts: Facts, phase: dict, task: dict) -> list:
    refused = phase.get("step") == "demo" and facts.spec["demo"] == "no" and is_refused_demo(task)
    if task["status"] == "done" or refused:
        return []
    return [f"phase {phase['id']}: {task['name']} is {task['status']}"]


def declared_fan_out(workflow: str, phase: str) -> "dict | None":
    source = WORKFLOWS / workflow / "workflow.yaml"
    listed = read_yaml(source.read_text())["phases"] if source.is_file() else []
    return next((found.get("fan_out") for found in listed if found["id"] == phase), None)


def team_of(facts: Facts, phase: dict) -> list:
    kept_without = "fan_out" not in phase
    fan_out = declared_fan_out(facts.spec["id"], phase["id"]) if kept_without else phase["fan_out"]
    return (fan_out or {}).get("team", [])


def teammate_fault(facts: Facts, phase: dict, task: dict) -> list:
    if not phase.get("primary"):
        return []
    planned = {phase.get("primary"), phase.get("fallback"), *team_of(facts, phase)}
    other = [name for name in teammates_of(facts.workers_of(task)) if name not in planned]
    return [f"phase {phase['id']}: {task['name']} ran as {', '.join(other)}"] if other else []


def task_faults(facts: Facts, phase: dict, tasks: list) -> list:
    return [fault for task in tasks for check in (state_fault, teammate_fault) for fault in check(facts, phase, task)]


def phase_faults(facts: Facts, phase: dict) -> list:
    tasks = facts.tasks_of(phase["id"])
    untasked = [f"phase {phase['id']} has no task"] if phase.get("primary") and not tasks else []
    return untasked + task_faults(facts, phase, tasks)


def is_changed_check(event: dict) -> bool:
    unread = WAIVED in event["text"] and not WAIVER.match(event["text"])
    return CHANGED_CHECK in event["text"] or unread


def severities(report: str, finding: str) -> list:
    sections = re.split(r"(?m)^## ", report)[1:]
    held = re.compile(rf"(?m)^- {finding} ")
    return [section.partition("\n")[0] for section in sections if held.search(section)]


def severity_of(facts: Facts, task_id: str, finding: str) -> str:
    reports = (facts.run.base / "ledger/evidence" / task_id).rglob("*code-sweep-report.md")
    found = {name for report in reports for name in severities(report.read_text(errors="replace"), finding)}
    return "Critical" if "Critical" in found else min(found, default="unknown")


def waivers(facts: Facts) -> list:
    matched = ((event, WAIVER.match(event["text"])) for event in facts.events)
    found = [
        (match[1], match[2], severity_of(facts, event["task_id"], match[2]), match[3].strip())
        for event, match in matched
        if match
    ]
    return list({waiver[:2]: waiver for waiver in found}.values())


def waiver_fault(task: str, finding: str, severity: str, reason: str) -> list:
    refused = severity not in WAIVABLE or not reason
    said = f"{task} waived {finding} of severity {severity}: {reason or 'no reason'}"
    return [said] if refused else []


def waiver_faults(facts: Facts) -> list:
    found = waivers(facts)
    per_task = Counter(waiver[0] for waiver in found).items()
    crowded = [f"{task} has {count} waived findings, more than 1" for task, count in per_task if count > 1]
    return [fault for waiver in found for fault in waiver_fault(*waiver)] + crowded


def waiver_rows(facts: Facts) -> list:
    return [
        (f"waiver {number}", f"{task} {finding}, {severity}: {reason or 'no reason'}")
        for number, (task, finding, severity, reason) in enumerate(waivers(facts), 1)
    ]


def rule_phases(facts: Facts) -> tuple:
    faults = [fault for phase in facts.active_phases() for fault in phase_faults(facts, phase)]
    faults += [event["text"] for event in facts.events if is_changed_check(event)] + waiver_faults(facts)
    return judged(faults, "each active phase is done")


def wanted_verdict(facts: Facts) -> str:
    return "no-go" if facts.spec["id"] == "wf-release-readiness" else stated_verdict(facts.spec)


def stated_verdict(spec: dict) -> str:
    return spec.get("accepts") or accepting_word(final_done_when(spec["id"]))


def final_done_when(workflow: str) -> str:
    found = read_yaml((WORKFLOWS / workflow / "workflow.yaml").read_text())
    return next(phase["done_when"] for phase in found["phases"] if phase["id"] == found["final_review"])


def accepting_word(done_when: str) -> str:
    return ACCEPTING_VERDICT.search(done_when)[1]


def review_faults(facts: Facts) -> list:
    final = [phase for phase in facts.active_phases() if phase["id"] == facts.spec["final_review"]]
    paths = [(phase.get("artifacts") or [""])[0] for phase in final]
    found = [(path, last_line(facts.text(path))) for path in paths]
    wanted = f"Verdict: {wanted_verdict(facts)}"
    return [f"{path} ends in '{line}'" for path, line in found if line != wanted]


def gives_verdict(facts: Facts, phase: dict) -> bool:
    return any(last_line(facts.text(path)).startswith("Verdict: ") for path in phase.get("artifacts") or [])


def review_rounds(facts: Facts) -> list:
    judging = [phase["id"] for phase in facts.active_phases() if gives_verdict(facts, phase)]
    return [rounds for rounds in map(facts.tasks_of, judging) if rounds]


def asked_in(facts: Facts, tasks: list) -> list:
    questions = [(task, event) for task in tasks for event in events_of(facts, task, "question")]
    return [(task, event) for task, event in questions if event["actor"] == "worker"]


def answer_to(facts: Facts, asked: dict) -> str:
    given = [event for event in facts.events if event["kind"] == "answered" and event["mail_id"] == asked["mail_id"]]
    return next((f"Answer of the {event['actor']}: {event['text'][:REASON_SHOWN]}" for event in given), "No answer.")


def review_question_row(facts: Facts, number: int, task: dict, asked: dict) -> tuple:
    said = f"{asked['at']} {task['name']}: {asked['text'][:REASON_SHOWN]}"
    return (f"question of a review {number}", f"{said} {answer_to(facts, asked)}")


def review_question_rows(facts: Facts) -> list:
    every = asked_in(facts, [task for rounds in review_rounds(facts) for task in rounds])
    return [review_question_row(facts, number, *found) for number, found in enumerate(every, 1)]


def operator_replied(facts: Facts, task: dict, asked: dict) -> bool:
    replies = [entry["time"] for entry in facts.operator if entry["kind"] == "answers"]
    return any(asked["at"] <= time <= (task["finished_at"] or time) for time in replies)


def verdict_faults(facts: Facts) -> list:
    asked = asked_in(facts, [rounds[-1] for rounds in review_rounds(facts)])
    named = [(task, event) for task, event in asked if ON_THE_VERDICT.search(event["text"])]
    return [
        f"{task['name']} asked about its verdict, and the operator did not answer: {event['text'][:REASON_SHOWN]}"
        for task, event in named
        if not operator_replied(facts, task, event)
    ]


def rule_outputs(facts: Facts) -> tuple:
    absent = [f"absent: {path}" for path in facts.artifacts() if not facts.files_at(path)]
    faults = absent + review_faults(facts) + verdict_faults(facts)
    return judged(faults, f"each output exists, the final review says {wanted_verdict(facts)}")


def is_slow_prompt(entry: dict, limit: float) -> bool:
    return entry["closed"] != CLOSED_ITSELF or entry["seconds"] > limit


def slow_prompts(facts: Facts) -> list:
    limit = facts.fire.get("prompt_limit", PROMPT_LIMIT_SECS)
    return [
        f"a prompt of {entry['task']} was not closed by itself in {limit:.0f} s ({entry['seconds']} s, {entry['closed']})"
        for entry in prompts_of(facts)
        if is_slow_prompt(entry, limit)
    ]


def crowded_phases(facts: Facts) -> list:
    counted = Counter(entry["phase"] for entry in prompts_of(facts)).items()
    crowded = [(phase, count) for phase, count in counted if count > PROMPTS_PER_PHASE]
    return [f"{count} prompts in phase {phase}, more than {PROMPTS_PER_PHASE}" for phase, count in crowded]


def operator_faults(entry: dict) -> list:
    stuck = ["the fire was stuck"] if entry["kind"] == "stuck" else []
    waited = [f"the fire waited for an answer to: {entry['question']}"] if entry["kind"] == "waited" else []
    lost = [f"the {entry['kind']} text was not delivered"] if entry.get("delivered") is False else []
    return stuck + waited + lost


def question_faults(facts: Facts) -> list:
    waited = [entry for entry, excuse in unnamed_questions(facts) if not excuse]
    return [f"a question that the workflow does not name: {entry['text']}" for entry in waited]


def flat(text: str) -> str:
    return " ".join(text.split())


def request_sources(facts: Facts) -> list:
    request = facts.spec["request"]
    named = sorted(set(NAMED_FILE.findall(request)))
    on_disk = [facts.run.project / path for path in named]
    started = [file.read_text(errors="replace") for file in on_disk if file.is_file()]
    return [flat(text) for text in [request, *started, *map(facts.text, named)]]


def request_quotes(answer: str) -> list:
    said = SAYS_THE_REQUEST.search(answer.partition('"')[0])
    found = QUOTED_WORDS.findall(answer) if said else []
    return [flat(quote).rstrip(".,;:") for quote in found]


def takes_the_request(facts: Facts, phase: str, answer: str) -> bool:
    first = [found["id"] for found in facts.active_phases()][:1]
    quotes = request_quotes(answer)
    if not ([phase] == first and quotes):
        return False
    sources = request_sources(facts)
    return all(any(quote in source for source in sources) for quote in quotes)


def operator_answered(facts: Facts, task_id: str, question: str) -> bool:
    gates = any(entry["kind"] == "gate" and entry.get("question") == question for entry in facts.operator)
    demos = any(entry["kind"] == "demo" and entry.get("task") == task_id for entry in facts.operator)
    return gates or demos


def own_release(facts: Facts, event: dict) -> "tuple | None":
    phase, question, answer, *_ = answered_row(facts, event)
    covered = operator_answered(facts, event["task_id"], question) or takes_the_request(facts, phase, answer)
    return None if covered else (phase, question)


def release_faults(facts: Facts) -> list:
    notes = [event for event in facts.events if event["text"].startswith(ANSWERED_NOTE)]
    found = dict.fromkeys(filter(None, [own_release(facts, note) for note in notes]))
    return [f"the gate of phase {phase} was released with no answer of the operator: {asked}" for phase, asked in found]


def rule_operator(facts: Facts) -> tuple:
    faults = [fault for entry in facts.operator for fault in operator_faults(entry)]
    released = release_faults(facts)
    found = faults + released + question_faults(facts) + slow_prompts(facts) + crowded_phases(facts)
    return judged(found, "only the request, answers and gates")


def has_default_answer(facts: Facts, task: dict) -> bool:
    gate = facts.ledger.default_gates().get(task.get("task_id"), {})
    answered = gate.get("answered_by") == "default"
    return answered and (gate.get("answered_at") or "") >= (gate.get("deadline_at") or "~")


def rule_no_demo(facts: Facts) -> tuple:
    ok = is_refused_demo(demo_task(facts)) and not videos(facts)
    return passed(ok), "the demo task is cancelled with operator: no and no video exists"


def rule_video(facts: Facts) -> tuple:
    choice = facts.spec["demo"]
    long = [path for path in videos(facts) if duration(path) > MIN_DEMO_SECS]
    ok = bool(long) and (choice == "yes" or has_default_answer(facts, demo_task(facts)))
    return passed(ok), f"demo {choice}, {len(long)} videos longer than {MIN_DEMO_SECS:.0f} s"


def rule_demo(facts: Facts) -> tuple:
    choice = facts.spec["demo"]
    if choice == "-":
        return "not applicable", "no demo step"
    return rule_no_demo(facts) if choice == "no" else rule_video(facts)


def rules(facts: Facts, oracle_passed: bool) -> list:
    return [
        ("1 phases of the named workflow", *rule_workflow(facts)),
        ("2 each active phase done", *rule_phases(facts)),
        ("3 outputs and final review", *rule_outputs(facts)),
        ("4 oracle", passed(oracle_passed), "verify.sh"),
        ("5 no other operator action", *rule_operator(facts)),
        ("6 demo", *rule_demo(facts)),
    ]


def absent_hooks(facts: Facts) -> list:
    if facts.fire["trial"]:
        return []
    seen = {row.get("event") for row in hook_runs(facts) if row.get("level") == "workflow"}
    return [f"no {event} hook row with the level workflow" for event in HOOK_EVENTS if event not in seen]


def unseen_tester(facts: Facts) -> list:
    if not uses_skill(facts.spec, UI_PROP_TESTER):
        return []
    seen = checked_workers(facts)
    wrong = [f"worker {e['worker']} saw no UI_PROP_TESTER_BIN" for e in seen if e["value"] != facts.fire.get("tester")]
    return wrong or ([] if seen else ["no worker was checked for UI_PROP_TESTER_BIN"])


def faults(facts: Facts, ruled: list) -> list:
    failed = [f"rule {name}: {detail}" for name, result, detail in ruled if result not in PASSING]
    return failed + absent_hooks(facts) + unseen_tester(facts)


BUILDERS = {
    "Run": run_rows,
    "Plan": plan_rows,
    "Tasks": task_rows,
    "Checks": check_rows,
    "Verdicts": verdict_rows,
    "Gates": gate_rows,
    "Hooks": hook_rows,
    "Outputs": output_rows,
}


def names_for(facts: Facts) -> list:
    return [name for name in COLUMNS if name != "Demo" or facts.spec["demo"] != "-"]


def judged_tables(facts: Facts, verify: Path) -> tuple:
    oracle_passed, lines = run_oracle(facts, verify)
    ruled = rules(facts, oracle_passed)
    found = faults(facts, ruled)
    built = {"Oracle": [(line,) for line in lines], "Pass rules": ruled}
    built["Faults found"] = [(fault,) for fault in found] or [("none",)]
    return built, found


def rows_for(facts: Facts, name: str, built: dict) -> list:
    builders = {**BUILDERS, "Demo": demo_rows}
    return built[name] if name in built else builders[name](facts)


def numbered_tables(facts: Facts, built: dict) -> list:
    numbered = enumerate(names_for(facts), 1)
    return [f"### {number}. {name}\n\n{table(name, rows_for(facts, name, built))}" for number, name in numbered]


def section(facts: Facts, verify: Path, note: str = "") -> str:
    built, found = judged_tables(facts, verify)
    held = facts.fire["outcome"] == HELD_BY_QUOTA
    verdict = HELD_BY_QUOTA if held else passed(not found)
    named = f"{NAMED_LINE} {named_answer(facts.spec)}"
    notes = [note] if note else []
    parts = [f"## {now()}", named, *notes, *numbered_tables(facts, built), f"Verdict: {verdict}"]
    return "\n\n".join(parts) + "\n"


def collect_logs(base: Path, state: Path) -> list:
    logs = (state / "telemetry").glob("hook-runs-*.jsonl")
    return [shutil.copy2(path, base / "logs" / path.name) for path in logs]


def save_cost(run: RunFolder, env: dict, since: str) -> None:
    command = [str(run.horch), "cost", "--since", since, "--dir", str(run.base / "cost/files")]
    found = output_of(command, env=env, cwd=run.project)
    (run.base / "cost").mkdir(exist_ok=True)
    (run.base / "cost/report.json").write_text(found or "{}")


def without_home(text: str) -> str:
    home = str(Path.home())
    dashed = re.sub(r"[^A-Za-z0-9]", "-", home)
    return re.sub(rf"{re.escape(home)}(?![\w-])|{dashed}(?![A-Za-z0-9])", "~", text)


def append(target: Path, workflow: str, text: str) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    head = "" if target.exists() else f"# Fires of {workflow}\n"
    append_text(target, f"{head}\n{without_home(text)}")


def newest_section(target: Path) -> str:
    text = target.read_text() if target.is_file() else ""
    found = re.split(r"(?m)^(?=## )", text)
    return found[-1] if len(found) > 1 else ""


def table_lines(body: str) -> str:
    return "\n".join(line for line in body.splitlines() if line.startswith("|"))


def tables_of(text: str) -> dict:
    blocks = (block.partition("\n") for block in re.split(r"(?m)^### \d+\. ", text)[1:])
    return {name.strip(): table_lines(body) for name, _, body in blocks}


def cells(row: str) -> list:
    return [part.strip() for part in re.split(r"(?<!\\)\|", row)[1:-1]]


def fire_of(written: dict) -> dict:
    rows = [cells(row) for row in written.get("Run", "").splitlines()]
    folder = next((parts[1] for parts in rows if parts[:1] == ["folder of the raw logs"]), "")
    saved = Path(folder).expanduser() / "fire.json"
    return json.loads(saved.read_text()) if folder and saved.is_file() else {}


def changed_tables(facts: Facts, written: dict) -> list:
    return [
        f"the table {name} is not equal to a new read"
        for name in REREAD
        if without_home(written.get(name, "")) != without_home(table(name, BUILDERS[name](facts)))
    ]


def written_rules(written: dict) -> list:
    rows = [cells(row) for row in written.get("Pass rules", "").splitlines()[2:]]
    bad = [f"rule {row[0]} is {row[1]}" for row in rows if len(row) < 2 or row[1] not in PASSING]
    return bad + ([] if len(rows) == 6 else [f"the table Pass rules has {len(rows)} rules, not 6"])


def new_read(facts: Facts, written: dict, verify: Path) -> list:
    oracle_passed, lines = run_oracle(facts, verify)
    found = changed_tables(facts, written) + written_rules(written)
    found += [] if oracle_passed else [f"a new run of verify.sh fails: {'; '.join(lines)}"]
    return found + faults(facts, rules(facts, oracle_passed))


def missing_parts(facts: Facts, written: dict, text: str) -> list:
    found = [f"the table {name} is absent" for name in names_for(facts) if name not in written]
    said, true = written_named(text), named_answer(facts.spec)
    found += [] if said == true else [f"the request named the workflow: {true}, and the record says {said}"]
    last = last_line(text)
    return found + ([] if last == "Verdict: pass" else [f"the last line is '{last}'"])


def verify_section(target: Path, verify_of, trial: bool) -> list:
    text = newest_section(target)
    written = tables_of(text)
    fire = fire_of(written)
    if not fire:
        return [f"the newest section of {target} names no run folder with a fire.json"]
    facts = Facts({**fire, "trial": trial})
    verify = verify_of(facts.spec["fixture"])
    return missing_parts(facts, written, text) + new_read(facts, written, verify)
