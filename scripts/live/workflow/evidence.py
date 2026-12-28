import hashlib
import json
import re
import shutil
import subprocess
import tempfile
from datetime import datetime
from pathlib import Path

from ledger import Ledger, jsonl
from player import operator_log
from runfolder import RunFolder, now, program_is_present
from workflow_spec import uses_skill, UI_PROP_TESTER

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
CHANGED_CHECK = ("check changed by horch ledger set-check", " waived: ")
VIDEOS = (".mp4", ".webm", ".mov")
HOOK_EVENTS = ("pre_finish", "post_check")
MIN_DEMO_SECS = 3.0


def cell(value) -> str:
    return " ".join(str("-" if value in (None, "") else value).split()).replace("|", "\\|")


def table(name: str, rows: list) -> str:
    columns = COLUMNS[name]
    lines = [columns, ["---"] * len(columns), *(rows or [["-"] * len(columns)])]
    return "\n".join(f"| {' | '.join(cell(value) for value in line)} |" for line in lines)


def output_of(command: list, **kwargs) -> str:
    done = subprocess.run(command, capture_output=True, text=True, **kwargs)
    return done.stdout.strip() if done.returncode == 0 else ""


def passed(ok: bool) -> str:
    return "pass" if ok else "fail"


def minutes(worker: dict) -> float:
    if not worker["claimed_at"] or not worker["ended_at"]:
        return 0.0
    start, end = (datetime.fromisoformat(worker[key].replace("Z", "+00:00")) for key in ("claimed_at", "ended_at"))
    return (end - start).total_seconds() / 60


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

    def phase_of(self, task: dict) -> str:
        return (task["phase"] or "").rpartition("/")[2]

    def tasks_of(self, phase: str) -> list:
        return [task for task in self.tasks if task["phase"] == f"{self.spec['id']}/{phase}"]

    def workers_of(self, task: dict) -> list:
        return [worker for worker in self.workers if worker["task_id"] == task["task_id"]]

    def active_phases(self) -> list:
        return [phase for phase in self.spec["phases"] if phase["active"]]

    def git(self, *args: str) -> subprocess.CompletedProcess:
        return subprocess.run(["git", "-C", str(self.run.project), *args], capture_output=True)

    def files_at(self, path: str) -> list:
        listed = self.git("ls-tree", "-r", "--name-only", self.branch, "--", path) if self.branch else None
        if listed and listed.returncode == 0 and listed.stdout.strip():
            return listed.stdout.decode().splitlines()
        local = self.run.project / path
        found = sorted(local.rglob("*")) if local.is_dir() else [local]
        return [str(file.relative_to(self.run.project)) for file in found if file.is_file()]

    def read(self, path: str) -> bytes:
        shown = self.git("show", f"{self.branch}:{path}") if self.branch else None
        if shown and shown.returncode == 0:
            return shown.stdout
        local = self.run.project / path
        return local.read_bytes() if local.is_file() else b""

    def artifacts(self) -> list:
        refused = self.spec["demo"] == "no"
        phases = [phase for phase in self.active_phases() if not (refused and phase.get("step") == "demo")]
        listed = [path for phase in phases for path in phase.get("artifacts") or []]
        return sorted(set(listed + self.spec["deliverables"]))

    def costs(self) -> dict:
        saved = self.run.base / "cost/report.json"
        report = json.loads(saved.read_text()) if saved.is_file() else {}
        found = {}
        for row in report.get("rows", []):
            found[row["record_id"]] = found.get(row["record_id"], 0) + row["cost"]
        return found


def run_rows(facts: Facts) -> list:
    fire = facts.fire
    answers = ", ".join(f"{key}={value}" for key, value in facts.spec["answers"].items())
    rows = [
        ("commit of the branch", fire["commit"]),
        ("horch --version", fire["horch_version"]),
        ("harness versions", fire["harness"]),
        ("model of the orchestrator", fire["model"]),
        ("fixture", facts.spec["fixture"]),
        ("answers", answers or "none"),
        ("folder of the raw logs", facts.run.base),
        ("path of the scratch ledger", facts.run.ledger),
        ("end of the run", fire["outcome"]),
        ("cost USD, all sessions", f"{sum(facts.costs().values()):.2f}"),
    ]
    rows += [("replaced file", entry["path"]) for entry in facts.operator if entry.get("replaced")]
    return rows + tester_rows(facts)


def tester_rows(facts: Facts) -> list:
    if not uses_skill(facts.spec, UI_PROP_TESTER):
        return []
    seen = [entry for entry in facts.operator if entry["kind"] == "env"]
    rows = [("UI_PROP_TESTER_BIN of the fire", facts.fire.get("tester"))]
    return rows + [(f"UI_PROP_TESTER_BIN of worker {entry['worker']}", entry["value"]) for entry in seen]


def plan_rows(facts: Facts) -> list:
    return [(phase["id"], phase["title"], phase["reason"]) for phase in facts.spec["phases"]]


def task_rows(facts: Facts) -> list:
    costs = facts.costs()
    rows = []
    for task in facts.tasks:
        workers = facts.workers_of(task)
        teammates = sorted({worker["persona"] for worker in workers if worker["persona"]})
        spent = sum(costs.get(worker["legacy_record_id"], 0) for worker in workers)
        rows.append(
            (
                task["name"],
                facts.phase_of(task),
                ", ".join(teammates) or task["primary_persona"],
                task["attempts"],
                f"{sum(map(minutes, workers)):.1f}",
                f"{spent:.2f}",
                task["status"],
            )
        )
    return rows


def check_rows(facts: Facts) -> list:
    steps = facts.ledger.rows("SELECT * FROM task_steps WHERE name IN ('check', 'recheck') ORDER BY task_id, seq")
    rows = []
    for task in facts.tasks:
        found = [step for step in steps if step["task_id"] == task["task_id"]]
        command = task["land_check"] or "none"
        rows += [(task["name"], command, (step["verdict"] or "-").removeprefix("exit ")) for step in found]
        rows += [] if found else [(task["name"], command, "-")]
    return rows


def last_line(text: str) -> str:
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    return lines[-1] if lines else ""


def verdict_rows(facts: Facts) -> list:
    loops = {row["review_task_id"]: row["round"] for row in facts.ledger.rows("SELECT * FROM task_loops")}
    rows = []
    for phase in facts.active_phases():
        rounds = [loops.get(task["task_id"], 1) for task in facts.tasks_of(phase["id"])]
        for path in phase.get("artifacts") or []:
            text = facts.read(path).decode(errors="replace")
            if last_line(text).startswith("Verdict: "):
                verdict = last_line(text).removeprefix("Verdict: ")
                rows.append((phase["id"], max(rounds, default=1), verdict, text.count("- [ ] ")))
    return rows


def ask_of(facts: Facts, phase: str) -> str:
    gates = [found.get("gate") or {} for found in facts.spec["phases"] if found["id"] == phase]
    return gates[0].get("ask", "-") if gates else "-"


def gate_rows(facts: Facts) -> list:
    defaults = facts.ledger.default_gates()
    rows = []
    for task in facts.tasks:
        phase = facts.phase_of(task)
        gate = defaults.get(task["task_id"])
        if gate:
            answered = [gate[key] for key in ("answer", "answered_by", "answered_at", "deadline_at")]
            rows.append((phase, ask_of(facts, phase), *answered))
    for event in facts.events:
        if event["kind"] == "requeued" and "by the operator" in event["text"]:
            phase = next((facts.phase_of(t) for t in facts.tasks if t["task_id"] == event["task_id"]), "-")
            answer = event["text"].partition("by the operator")[2].lstrip(": ")
            rows.append((phase, ask_of(facts, phase), answer, "operator", event["at"], "-"))
    return rows


def hook_runs(facts: Facts) -> list:
    return [row for path in sorted(facts.run.logs.glob("hook-runs-*.jsonl")) for row in jsonl(path)]


def hook_rows(facts: Facts) -> list:
    keys = ("event", "hook", "level", "task", "outcome")
    return [tuple(row.get(key) for key in keys) for row in hook_runs(facts)]


def output_rows(facts: Facts) -> list:
    rows = []
    for artifact in facts.artifacts():
        for path in facts.files_at(artifact):
            body = facts.read(path)
            rows.append((path, len(body), hashlib.sha256(body).hexdigest()))
    return rows


def run_oracle(facts: Facts, verify: Path) -> tuple:
    if not facts.branch:
        return False, ["no run branch"]
    with tempfile.TemporaryDirectory(prefix="oracle-", dir=facts.run.base) as folder:
        copy = Path(folder) / "project"
        clone = ["git", "clone", "--quiet", "--no-hardlinks", "--branch", facts.branch]
        subprocess.run([*clone, str(facts.run.project), str(copy)], check=True)
        subprocess.run(["git", "-C", str(copy), "remote", "remove", "origin"], check=True)
        done = subprocess.run(["bash", str(verify), facts.spec["id"], str(copy)], capture_output=True, text=True)
    lines = [line for line in done.stdout.splitlines() if line.startswith("ORACLE ")]
    return done.returncode == 0, lines or [f"no ORACLE line, verify.sh exits {done.returncode}"]


def videos(facts: Facts) -> list:
    folders = (facts.run.project, facts.run.state.with_name(f"{facts.run.state.name}-worktrees"))
    found = [path for folder in folders for path in sorted(folder.rglob("*")) if path.suffix in VIDEOS]
    return [path for path in found if path.is_file() and "node_modules" not in path.parts]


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
    if is_refused_demo(demo_task(facts)):
        return [("-", "cancelled, operator: no")]
    return [(path, f"{duration(path):.1f} s") for path in videos(facts)]


def rule_workflow(facts: Facts) -> tuple:
    phases = [task["phase"] for task in facts.tasks if task["phase"]]
    ok = bool(phases) and all(phase.startswith(f"{facts.spec['id']}/") for phase in phases)
    named = facts.spec["id"] in facts.spec["request"]
    return passed(ok and not named), f"task phases: {', '.join(phases) or 'none'}"


def phase_faults(facts: Facts, phase: dict) -> list:
    tasks = facts.tasks_of(phase["id"])
    if not tasks:
        return [f"phase {phase['id']} has no task"] if phase.get("primary") else []
    refused = phase.get("step") == "demo" and facts.spec["demo"] == "no"
    faults = []
    for task in tasks:
        if task["status"] != "done" and not (refused and is_refused_demo(task)):
            faults.append(f"phase {phase['id']}: {task['name']} is {task['status']}")
        planned = {phase.get("primary"), phase.get("fallback")}
        other = sorted({w["persona"] for w in facts.workers_of(task) if w["persona"]} - planned)
        if phase.get("primary") and other:
            faults.append(f"phase {phase['id']}: {task['name']} ran as {', '.join(other)}")
    return faults


def rule_phases(facts: Facts) -> tuple:
    faults = [fault for phase in facts.active_phases() for fault in phase_faults(facts, phase)]
    faults += [event["text"] for event in facts.events if any(mark in event["text"] for mark in CHANGED_CHECK)]
    return passed(not faults), "; ".join(faults) or "each active phase is done"


def rule_outputs(facts: Facts) -> tuple:
    absent = [path for path in facts.artifacts() if not facts.files_at(path)]
    faults = [f"absent: {path}" for path in absent]
    wanted = "no-go" if facts.spec["id"] == "wf-release-readiness" else "accept"
    for phase in facts.active_phases():
        if phase["id"] == facts.spec["final_review"]:
            path = (phase.get("artifacts") or [""])[0]
            found = last_line(facts.read(path).decode(errors="replace"))
            faults += [] if found == f"Verdict: {wanted}" else [f"{path} ends in '{found}'"]
    return passed(not faults), "; ".join(faults) or f"each output exists, the final review says {wanted}"


def rule_operator(facts: Facts) -> tuple:
    found = [entry["kind"] for entry in facts.operator if entry["kind"] in ("blocked", "stuck")]
    lost = [entry["kind"] for entry in facts.operator if entry.get("delivered") is False]
    faults = [f"a pane was {kind}" for kind in found] + [f"the {kind} text was not delivered" for kind in lost]
    return passed(not faults), "; ".join(faults) or "only the request, answers and gates"


def has_default_answer(facts: Facts, task: dict) -> bool:
    gate = facts.ledger.default_gates().get(task.get("task_id"), {})
    answered = gate.get("answered_by") == "default"
    return answered and (gate.get("answered_at") or "") >= (gate.get("deadline_at") or "~")


def rule_demo(facts: Facts) -> tuple:
    choice = facts.spec["demo"]
    if choice == "-":
        return "not applicable", "no demo step"
    long = [path for path in videos(facts) if duration(path) > MIN_DEMO_SECS]
    task = demo_task(facts)
    if choice == "no":
        ok = is_refused_demo(task) and not videos(facts)
        return passed(ok), "the demo task is cancelled with operator: no and no video exists"
    ok = bool(long) and (choice == "yes" or has_default_answer(facts, task))
    return passed(ok), f"demo {choice}, {len(long)} videos longer than {MIN_DEMO_SECS:.0f} s"


def rules(facts: Facts, oracle_passed: bool) -> list:
    return [
        ("1 chosen from the request", *rule_workflow(facts)),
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
    seen = [entry for entry in facts.operator if entry["kind"] == "env"]
    wrong = [f"worker {e['worker']} saw no UI_PROP_TESTER_BIN" for e in seen if e["value"] != facts.fire.get("tester")]
    return wrong or ([] if seen else ["no worker was checked for UI_PROP_TESTER_BIN"])


def faults(facts: Facts, judged: list) -> list:
    failed = [f"rule {name}: {detail}" for name, result, detail in judged if result not in PASSING]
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


def section(facts: Facts, verify: Path) -> str:
    oracle_passed, lines = run_oracle(facts, verify)
    judged = rules(facts, oracle_passed)
    found = faults(facts, judged)
    built = {name: build(facts) for name, build in BUILDERS.items()}
    built.update({"Oracle": [(line,) for line in lines], "Pass rules": judged})
    built["Faults found"] = [(fault,) for fault in found] or [("none",)]
    if facts.spec["demo"] != "-":
        built["Demo"] = demo_rows(facts)
    parts = [f"## {now()}"]
    parts += [f"### {number}. {name}\n\n{table(name, built[name])}" for number, name in enumerate(names_for(facts), 1)]
    parts.append(f"Verdict: {passed(not found)}")
    return "\n\n".join(parts) + "\n"


def collect_logs(facts_base: Path, state: Path) -> None:
    for path in (state / "telemetry").glob("hook-runs-*.jsonl"):
        shutil.copy2(path, facts_base / "logs" / path.name)


def save_cost(run: RunFolder, env: dict, since: str) -> None:
    command = [str(run.horch), "cost", "--since", since, "--dir", str(run.base / "cost/files")]
    found = output_of(command, env=env, cwd=run.project)
    (run.base / "cost").mkdir(exist_ok=True)
    (run.base / "cost/report.json").write_text(found or "{}")


def append(target: Path, workflow: str, text: str) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    head = "" if target.exists() else f"# Fires of {workflow}\n"
    with open(target, "a") as out:
        out.write(f"{head}\n{text}")


def newest_section(target: Path) -> str:
    text = target.read_text() if target.is_file() else ""
    found = re.split(r"(?m)^(?=## )", text)
    return found[-1] if len(found) > 1 else ""


def tables_of(text: str) -> dict:
    blocks = re.split(r"(?m)^### \d+\. ", text)[1:]
    found = {}
    for block in blocks:
        name, _, body = block.partition("\n")
        found[name.strip()] = "\n".join(line for line in body.splitlines() if line.startswith("|"))
    return found


def cells(row: str) -> list:
    return [part.strip() for part in re.split(r"(?<!\\)\|", row)[1:-1]]


def fire_of(written: dict) -> dict:
    for row in written.get("Run", "").splitlines():
        parts = cells(row)
        if parts[:1] == ["folder of the raw logs"]:
            saved = Path(parts[1]) / "fire.json"
            return json.loads(saved.read_text()) if saved.is_file() else {}
    return {}


def changed_tables(facts: Facts, written: dict) -> list:
    return [
        f"the table {name} is not equal to a new read"
        for name in REREAD
        if written.get(name) != table(name, BUILDERS[name](facts))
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


def verify_section(target: Path, verify_of, trial: bool) -> list:
    text = newest_section(target)
    if not text:
        return [f"{target} has no dated section"]
    written = tables_of(text)
    fire = fire_of(written)
    if not fire:
        return ["the section names no run folder with a fire.json"]
    facts = Facts({**fire, "trial": trial})
    found = [f"the table {name} is absent" for name in names_for(facts) if name not in written]
    found += [] if last_line(text) == "Verdict: pass" else [f"the last line is '{last_line(text)}'"]
    return found + new_read(facts, written, verify_of(facts.spec["fixture"]))
