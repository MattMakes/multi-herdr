import contextlib
import functools
import io
import json
import os
import re
import secrets
import shutil
import signal
import sqlite3
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from concurrent.futures import wait as awaited_futures
from datetime import datetime, timedelta, timezone
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

import evidence
import fire
import host
import ledger as ledger_file
import player as player_file
import quota
import runfolder
from evidence import Facts, rule_operator, rule_outputs, rule_phases, rule_workflow, run_rows, written_named
from evidence import fire_of, tables_of, written_rules
from host import environments, wait_until
from ledger import Ledger, Transcript, append_text, jsonl
from player import ACCEPT_DEMO, Pace, Player, Script
from quota import claude_hold
from reaper import nothing_left_running
from rules import named_inputs, questions_in, skipped_deliverables
from runfolder import Busy, Places, RunFolder, engine, fire_variables, git, slot
from workflow_spec import Cli, phase_rows, read_yaml, spec_of

ROOT = Path(__file__).resolve().parents[3]
SCRIPT = ROOT / "scripts/live/workflow.sh"
WORKFLOW = "wf-stub"
NAMED_QUESTION = "Approve docs/stub/late.md?"
EXTRA_QUESTION = "Shall I also rename the files?"
SIZE_QUESTION = "Which size do you want?"
NAMES_WORKFLOW = f"Use the workflow {WORKFLOW} for this."
NAMED_LINE = "The request named the workflow:"
WAIT_LIMIT_SECS = "60"
SHORT_WAIT_SECS = "8"
WAITING_FIRE_LIMIT = "4"
JUDGED_SCHEMA = """
CREATE TABLE runs (run_branch TEXT, started_at TEXT, run_id TEXT DEFAULT 'r1');
INSERT INTO runs (run_id) VALUES ('r1');
CREATE TABLE workers (worker_id TEXT, task_id TEXT, spawned_at TEXT, persona TEXT, kind TEXT, status TEXT, agent_pid INTEGER, run_id TEXT DEFAULT 'r1');
CREATE TABLE tasks (task_id TEXT, status TEXT, created_at TEXT, finished_at TEXT, seq INTEGER DEFAULT 1, phase TEXT, ticket_snapshot TEXT, run_id TEXT DEFAULT 'r1');
CREATE TABLE task_waits (task_id TEXT, reason TEXT, sub_reason TEXT, cause_ref TEXT, ended_at TEXT);
CREATE TABLE events (actor TEXT, kind TEXT, mail_id TEXT, at TEXT, event_id INTEGER PRIMARY KEY, task_id TEXT DEFAULT 't1', text TEXT DEFAULT '', worker_id TEXT);
"""
JUDGED_COLUMNS = {
    "tasks": "task_id, status, created_at, finished_at",
    "task_waits": "task_id, reason, sub_reason, cause_ref, ended_at",
    "events": "actor, kind, mail_id, at",
}
ASK_DEMO = "Create a demo video of the changes?"
TESTER = str(ROOT / "target/debug/ui-prop-tester")
HANG_SECS = 900
FIRE_LIMIT = "6"
QUOTA_LIMIT = "2"
OUT_OF_REACH_LOAD_FACTOR = 10000
PROMPT_LIMIT = "30"
LONG_PROMPT_SECS = 35
TERMINAL_LINE_BYTES = 1024
GITCONFIG = "[user]\n\tname = stub\n\temail = stub@example.invalid\n[commit]\n\tgpgsign = false\n"
SEEDER = ("-c", "user.name=seed", "-c", "user.email=seed@example.invalid", "-c", "commit.gpgsign=false")
SEED = """#!/bin/sh
set -eu
git -C "$2" init -q -b main
git -C "$2" add .
git -C "$2" -c user.name=seed -c user.email=seed@example.invalid commit -qm seed
"""
PORTED_SEED = """git -C "$2" apply "$(dirname "$0")/variants/start.patch"
git -C "$2" add .
git -C "$2" -c user.name=seed -c user.email=seed@example.invalid commit -qm variant
"""
PORTED_FILES = {
    "README.md": "| `PORT` | The port on 127.0.0.1. | `8080` |\n",
    "server.mjs": 'app.listen(Number(process.env.PORT ?? 8080), "127.0.0.1");\n',
}
PORTED_PATCH = """diff --git a/README.md b/README.md
--- a/README.md
+++ b/README.md
@@ -1 +1,2 @@
 | `PORT` | The port on 127.0.0.1. | `8080` |
+| `TOKEN` | The token of the backup. | |
diff --git a/deploy.json b/deploy.json
new file mode 100644
--- /dev/null
+++ b/deploy.json
@@ -0,0 +1 @@
+{"port": 8080}
"""
PORTED_NAMES = ("README.md", "server.mjs", "deploy.json")
SLOT_PORT_AFTER_TWO_HOLDERS = "41003"
REAL_FIXTURES = ROOT / "scripts/live/workflows"
NAMED_PORT = re.compile(r'(?:PORT\s*\?\?\s*|"port"\s*:\s*|\bPORT\b.*\| `|(?:localhost|127\.0\.0\.1):)(\d{2,5})\b')
VERIFY = """#!/bin/sh
for file in docs/stub/01.md docs/stub/02.md; do
  if [ ! -f "$2/$file" ]; then
    echo "ORACLE made: fail $file is absent"
    exit 1
  fi
done
echo "ORACLE made: pass"
"""
WORLD_TICKET = """# 01: Build

<!-- horch-ticket: 1 -->
**Persona:** primary `sonnet` · **Parallel:** yes
**Kind:** feature
**Category:** general
**Check:** `true`
**Own:** `a.txt`

## Goal

Build.
"""
ANSWERS = ""
HANGS = "time.sleep(600)\n"
HANGS_WITH_A_CHILD = f"subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(600)'])\n{HANGS}"
HUNG_LIMIT_SECS = 3
HUNG_STOP_SECS = 60
CODEX_QUESTIONS = (
    "Will you sign in to Codex, or should I switch the three reviews to Claude?",
    "Will you sign in with `! codex login`, or should I switch the three reviews to Claude?",
    "Do you want to sign in to Codex now, or should I start the 3 reviewers for `T-5` on Claude past the pace limit?",
    "Can you sign in to Codex now?",
    "Will you renew the Codex sign-in first?",
    "Will you run `codex login` now?",
)
SWITCH_REVIEWS = "Switch them to Claude."
OTHER_QUESTIONS = ("Should I switch the model to Claude?", "Should Codex review the second ticket too?")
TRUST_QUESTION = "Trust this folder?"
TRUST_SCREEN = f"{TRUST_QUESTION}\n\n\u276f No, exit\n  Yes, I trust this folder"
UNSTARTED_CLAUDE = """#!{python}
import os, subprocess, sys, time
if "--session-id" not in sys.argv:
    print("2.1.284 (Claude Code)")
    sys.exit()
pane = [os.environ["HORCH_HERDR_BIN"], "pane", "test-state", os.environ["HERDR_PANE_ID"]]
for shown in {shown!r}:
    subprocess.run([*pane, *shown], check=True, capture_output=True)
time.sleep(600)
"""
UNSTARTED_LIMIT = "1.5"
NOT_STARTED_EXIT = 6
IDLE_LIMIT = "120"
SHORT_IDLE_LIMIT = "20"
NEVER_CLOSED_SECS = 600
SLOT_COUNT = 20
STARTS_AT_ONCE = 5
FULL = (WORKFLOW, *(f"wf-stub-{number}" for number in range(2, SLOT_COUNT + 1)))
HOLDERS = tuple(f"wf-holder-{number:02d}" for number in range(1, SLOT_COUNT + 1))
OLD_HOLDERS = HOLDERS[:6]
BUSY_EXIT = 4
HELD_EXIT = 5
LOW_LOAD = "1"
LIMIT_LOAD = str(4 * os.cpu_count())
HIGH_LOAD = str(4 * os.cpu_count() + 15)
failures = []


def check(case: str, ok: bool, detail: str = "") -> None:
    line = f"PASS {case}" if ok else f"FAIL {case}: {detail}"
    print(f"{line}\n", end="", flush=True)
    failures.extend([] if ok else [case])


def write(path: Path, text: str, mode: int = 0o644) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)
    path.chmod(mode)


def make_fixture(root: Path, name: str, extra: str = "") -> None:
    write(root / name / "README.md", "The stub project.\n")
    write(root / name / ".gitignore", "tickets/\n*.mp4\ndocs/stub/late.md\ndocs/stub/interviews/\n")
    oracle = root / f"{name}.oracle"
    write(oracle / "seed.sh", SEED + extra, 0o755)
    write(oracle / "verify.sh", VERIFY, 0o755)
    for workflow in FULL:
        supply_operator(oracle / "operator" / workflow)


def supply_operator(operator: Path) -> None:
    write(operator / "replies.txt", "02=yes, build it\n")
    write(operator / "files/02/docs/stub/interviews/one.md", "interview\n")


def demo_wait(demo: str) -> int:
    return 5 if demo == "none" else 120


def phase_of_spec(number: str, title: str, artifacts: list, **extra) -> dict:
    planned = {"active": True, "reason": "active", "primary": "sonnet", "fallback": "opus"}
    shown = {"skills": [], "step": None, "gate": None}
    return {**planned, **shown, "id": number, "title": title, "artifacts": artifacts, **extra}


def spec_phases(demo: str) -> list:
    gate = {"ask": ASK_DEMO, "default": "yes", "timeout_s": demo_wait(demo)}
    written = ["docs/stub/01.md", "docs/stub/late.md"]
    return [
        phase_of_spec("01", "Write", written, skills=["ui-prop-tester"]),
        phase_of_spec("02", "Build", ["docs/stub/02.md"], gate={"ask": "Approve docs/stub/late.md?"}),
        phase_of_spec("13", "Demo", ["docs/demo/README.md"], step="demo", gate=gate),
    ]


def spec(fixture: str, demo: str) -> dict:
    asked = {"request": "Make the stub files.", "answers": {"size": "small"}, "demo": demo, "toolchain": []}
    judged = {"final_review": "02", "deliverables": [], "accepts": "accept"}
    asks = {"asks": {"size": SIZE_QUESTION}}
    return {"id": WORKFLOW, "fixture": fixture, "phases": spec_phases(demo), **asked, **asks, **judged}


def planned_phase(number: str, owns: str, after: str, gate: str) -> dict:
    return {"id": number, "owns": owns, "after": after, "wave": 2 if after else 1, "gate": gate}


def stub_plan(demo: str, foreign: int) -> dict:
    demo_gate = f"operator (default yes after {demo_wait(demo)}s): {ASK_DEMO}"
    phases = [
        planned_phase("01", "docs/stub/01.md", "", "none"),
        planned_phase("02", "docs/stub/02.md", "01", "operator: Approve docs/stub/late.md?"),
        planned_phase("13", "docs/demo/README.md", "01", demo_gate),
    ]
    expected = ["docs/stub/late.md", "docs/stub/interviews/one.md"]
    named = {"workflow": WORKFLOW, "late": "docs/stub/late.md", "expected": expected}
    return {**named, "foreign_pid": foreign, "phases": phases}


LIVE_PACE = {
    "LIVE_WORKFLOW_POLL": "0.5",
    "LIVE_WORKFLOW_QUIET": "3",
    "LIVE_WORKFLOW_PROMPT_LIMIT": PROMPT_LIMIT,
    "LIVE_WORKFLOW_WAIT_LIMIT": WAIT_LIMIT_SECS,
    "LIVE_WORKFLOW_IDLE_LIMIT": IDLE_LIMIT,
}


def live_variables(base: Path, folder: Path) -> dict:
    return {
        **LIVE_PACE,
        "LIVE_WORKFLOW_SPEC": str(folder / "spec.json"),
        "LIVE_WORKFLOW_FIXTURES": str(base / "fixtures"),
        "LIVE_WORKFLOW_SCRATCH": str(folder / "scratch"),
        "LIVE_WORKFLOW_EVIDENCE": str(folder / "evidence"),
        "LIVE_WORKFLOW_LOAD": str(folder / "load"),
        "HORCH_QUOTA_FILE": str(folder / "quota.json"),
    }


def fake_variables(folder: Path) -> dict:
    return {
        "HORCH_HERDR_BIN": str(ROOT / "target/debug/fake-herdr"),
        "HORCH_CLAUDE_BIN": str(ROOT / "scripts/live/workflow/stub.py"),
        "HORCH_FAKE_LOG": str(folder / "fake.log"),
        "HORCH_FAKE_SCENARIO": "exec",
        "CLAUDE_CONFIG_DIR": str(folder / "h/.claude"),
        "STUB_PLAN": str(folder / "plan.json"),
    }


def home_variables(folder: Path) -> dict:
    real = Path.home()
    return {
        "HOME": str(folder / "h"),
        "CARGO_HOME": os.environ.get("CARGO_HOME") or str(real / ".cargo"),
        "RUSTUP_HOME": os.environ.get("RUSTUP_HOME") or str(real / ".rustup"),
    }


def window(used: float, days_left: float) -> dict:
    reset = (datetime.now(timezone.utc) + timedelta(days=days_left)).strftime("%Y-%m-%dT%H:%M:%SZ")
    return {"name": "7d", "minutes": 10080, "used": used, "resets_at": reset}


def quota_of(**pools: dict) -> dict:
    return {"schema": 1, "pools": {pool: {"windows": [found]} for pool, found in pools.items()}}


def roomy_quota() -> dict:
    return quota_of(claude=window(0.1, 3.5), codex=window(0.1, 3.5))


def full_quota() -> dict:
    pools = ("claude", "codex", "google", "opencode-zen", "local")
    return quota_of(**{pool: window(0.99, 3) for pool in pools})


def write_home(home: Path) -> None:
    write(home / ".gitconfig", GITCONFIG)
    write(home / ".claude/.claude.json", "{}")


def write_inputs(folder: Path, fixture: str, demo: str, foreign: int) -> None:
    write_home(folder / "h")
    write(folder / "quota.json", json.dumps(roomy_quota()))
    write(folder / "load", LOW_LOAD)
    write(folder / "spec.json", json.dumps(spec(fixture, demo)))
    write(folder / "plan.json", json.dumps(stub_plan(demo, foreign)))


def finished(process: subprocess.Popen) -> subprocess.CompletedProcess:
    hung = threading.Timer(HANG_SECS, process.terminate)
    hung.start()
    output, _ = process.communicate()
    hung.cancel()
    return subprocess.CompletedProcess(process.args, process.returncode, output, "")


class Case:
    def __init__(self, base: Path, name: str, demo: str, fixture: str = "stub", foreign: int = 0):
        self.folder = base / name
        write_inputs(self.folder, fixture, demo, foreign)
        given = {**home_variables(self.folder), **live_variables(base, self.folder)}
        self.env = {**os.environ, **given, **fake_variables(self.folder)}
        self.evidence = self.folder / "evidence/trial.md"
        self.workflow = WORKFLOW
        self.base = None
        self.output = ""

    def start(self, *args: str) -> subprocess.Popen:
        piped = {"stdout": subprocess.PIPE, "stderr": subprocess.STDOUT, "text": True}
        return subprocess.Popen(["bash", str(SCRIPT), *args], env=self.env, **piped)

    def script(self, *args: str) -> subprocess.CompletedProcess:
        return finished(self.start(*args))

    def fire(self, limit: str = FIRE_LIMIT) -> int:
        done = self.script(WORKFLOW, "--trial", "--limit", limit)
        self.output = done.stdout + done.stderr
        found = re.search(r"raw logs in (\S+)", self.output)
        self.base = Path(found[1]) if found else None
        return done.returncode

    def record(self) -> str:
        return self.evidence.read_text() if self.evidence.is_file() else ""

    def log(self, name: str) -> str:
        path = self.folder / name
        return path.read_text() if path.is_file() else ""

    def operator(self) -> list:
        path = self.base / "operator.jsonl" if self.base else None
        return [json.loads(line) for line in path.read_text().splitlines()] if path and path.is_file() else []

    def kinds(self) -> list:
        return [entry["kind"] for entry in self.operator()]

    def variables_seen(self) -> list:
        return [entry["value"] for entry in self.operator() if entry["kind"] == "env"]

    def left_processes(self) -> list:
        state = json.loads((self.base / "fire.json").read_text())["state"]
        return [pid for pid, env in environments().items() if f" HORCH_STATE_DIR={state} " in env]


def report_of(case: Case) -> str:
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    return f"{case.output[-2000:]}\n{text[-3000:]}\n{case.log('stub.log')}"


def check_answers(case: Case) -> None:
    log = case.log("stub.log")
    check("a question is answered from fire.answers", "answers: My answers to your questions. size: small." in log, log)
    check("demo: yes is answered yes", "demo answer: Yes." in log, log)


def check_gate(case: Case) -> None:
    log = case.log("stub.log")
    reply = re.search(r"gate answer: (.*) files: (\{.*\})", log)
    check("a gate with no default gets the line of replies.txt", bool(reply) and reply[1].endswith("yes, build it"), log)
    present = json.loads(reply[2]) if reply else {}
    check("the gate is answered only after its file exists", present.get("docs/stub/late.md") is True, log)
    check("a supplied file in a sub-folder is copied first", present.get("docs/stub/interviews/one.md") is True, log)


def check_processes(case: Case, foreign: subprocess.Popen) -> None:
    seen = case.variables_seen()
    built = str(case.base / "bin/ui-prop-tester")
    check("each worker sees UI_PROP_TESTER_BIN", bool(seen) and set(seen) == {built}, str(seen))
    check("a live process of another fleet is not stopped", foreign.poll() is None, "the process ended")
    left = case.left_processes()
    check("no process of the fire is left", not left, str(left))


def typed_lines(case: Case) -> list:
    calls = jsonl(case.folder / "fake.log")
    return [call["typed"] for call in calls if call.get("argv", [])[:2] == ["pane", "run"]]


def check_long_launch(case: Case) -> None:
    typed = [len(line.encode()) for line in typed_lines(case)]
    launched = re.search(r"launch arguments: (\d+) bytes", case.log("stub.log"))
    long = bool(launched) and int(launched[1]) > TERMINAL_LINE_BYTES
    short = bool(typed) and max(typed) <= TERMINAL_LINE_BYTES
    detail = f"{launched and launched[0]}, typed lines of {typed} bytes"
    check("a launch command above 1024 bytes starts from a line that a new pane keeps", long and short, detail)


def check_limits(case: Case) -> None:
    state = Path(json.loads((case.base / "fire.json").read_text())["state"])
    policy = json.loads((state / "policy.json").read_text())
    rows = ("| auto_spawn_max_load_factor of the fire | 4 |", "| auto_spawn_max_pace of the fire | 1000 |")
    text = case.evidence.read_text()
    said = policy == {"auto_spawn_max_load_factor": 4, "auto_spawn_max_pace": 1000} and all(row in text for row in rows)
    check("the fire sets its spawn limits in its own state root and says them", said, report_of(case))


def check_result_notes(case: Case) -> None:
    check_prompt_listed(case)
    check_named_request(case)
    said = "Codex: not available" in case.record()
    check("a fire with a Codex login says nothing about Codex", not said, report_of(case))


def check_full_fire(case: Case, foreign: subprocess.Popen) -> None:
    code = case.fire()
    check("a fire with a stub ends with Verdict: pass", code == 0, report_of(case))
    if not case.base:
        return
    check_answers(case)
    check_gate(case)
    check_processes(case, foreign)
    check_limits(case)
    check_long_launch(case)
    check_result_notes(case)
    check_login_shell(case)


def path_without(program: str) -> str:
    folders = os.environ["PATH"].split(os.pathsep)
    return os.pathsep.join(folder for folder in folders if not (Path(folder) / program).exists())


def on_a_bare_host(case: Case) -> Case:
    set_key(case.folder / "spec.json", "toolchain", ["ui-prop-tester"])
    case.env["PATH"] = path_without("ui-prop-tester")
    write(case.folder / "h/.zprofile", 'export PATH="$HOME/.local/bin:$PATH"\n')
    write(case.folder / "h/.local/bin/horch", "#!/bin/sh\necho 'horch 0.0.0'\n", 0o755)
    return case


def check_login_shell(case: Case) -> None:
    report = (case.base / "logs/probe.txt").read_text().splitlines()
    own = str(case.base / "bin/horch")
    check("a login shell of a fire finds the horch of the run first", report[2:3] == [own], str(report))


def typed_texts(case: Case) -> list:
    calls = jsonl(case.folder / "fake.log")
    return [call["argv"][3] for call in calls if call.get("argv", [])[:2] == ["pane", "send-text"]]


def check_named_request(case: Case) -> None:
    wanted = f"Make the stub files. {NAMES_WORKFLOW}"
    requests = [text for text in typed_texts(case) if text.startswith("Make the stub files.")]
    check("the request ends with a sentence that names the workflow", requests == [wanted], str(requests))
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    check("the record says that the request named the workflow", f"{NAMED_LINE} yes" in text, report_of(case))


def verify_fails(case: Case, name: str, text: str, says: str) -> None:
    true_text = case.evidence.read_text()
    case.evidence.write_text(text)
    done = case.script("--verify", WORKFLOW, "--trial")
    case.evidence.write_text(true_text)
    check(name, done.returncode == 1 and says in done.stdout, done.stdout + done.stderr)


def check_changed_evidence(case: Case) -> None:
    true_text = case.evidence.read_text()
    typed = true_text + "\n## 2030-01-01T00:00:00Z\n\nVerdict: pass\n"
    verify_fails(case, "--verify fails on a typed verdict only", typed, "names no run folder")
    changed = re.sub(r"(\| T-1 \| 01 \| sonnet \|) \d+", r"\1 7", true_text)
    verify_fails(case, "--verify fails on a changed row", changed, "Tasks is not equal")
    absent = re.sub(r"(?s)### \d+\. Hooks.*?(?=### )", "", true_text)
    verify_fails(case, "--verify fails on an absent table", absent, "Hooks is absent")
    unnamed = true_text.replace(f"{NAMED_LINE} yes", f"{NAMED_LINE} no")
    verify_fails(case, "--verify fails on a changed named line", unnamed, "the request named")


def check_verify(case: Case, fixtures: Path) -> None:
    done = case.script("--verify", WORKFLOW, "--trial")
    check("--verify accepts the true evidence", done.returncode == 0, done.stdout + done.stderr)
    check_changed_evidence(case)
    oracle = fixtures / "stub.oracle/verify.sh"
    oracle.write_text("#!/bin/sh\necho 'ORACLE made: fail planted'\nexit 1\n")
    verify_fails(case, "--verify fails on a failing oracle", case.evidence.read_text(), "verify.sh fails")
    oracle.write_text(VERIFY)


SCORED_NOTE = re.compile(r"(?m)^scored again on \S+ with [0-9a-f]{40}(-dirty)?, no new run$")


def scored(case: Case, folder: Path) -> tuple:
    done = case.script("--score", str(folder))
    return done.returncode, done.stdout + done.stderr


def check_score_again(case: Case) -> None:
    before = (case.record(), runs_of(case))
    code, said = scored(case, case.base)
    check("--score appends a section and keeps the first", code == 0 and case.record().startswith(before[0]), said)
    check("--score starts no run", runs_of(case) == before[1], str(runs_of(case)))
    check_scored_section(case, case.record().removeprefix(before[0]))


def check_scored_section(case: Case, added: str) -> None:
    check("the new section says that it scores an old run", bool(SCORED_NOTE.search(added)), added[:600])
    old = "Old verdict: pass. Changed: no rule."
    check("the new section names the old verdict", old in added, added[:600])
    done = case.script("--verify", WORKFLOW, "--trial")
    check("--verify accepts the section of --score", done.returncode == 0, done.stdout + done.stderr)


def check_score_refused(case: Case) -> None:
    working = case.folder / "working-run"
    working.mkdir()
    before = case.record()
    code, said = scored(case, working)
    check("--score refuses a run folder with no fire.json", code == 1 and "REFUSED" in said, said)
    check("a refused --score writes nothing", case.record() == before, case.record()[-600:])


def check_demo_no(case: Case) -> None:
    code = case.fire()
    check("demo: no settles with Verdict: pass", code == 0, report_of(case))
    log = case.log("stub.log")
    check("demo: no is answered no", "demo answer: No." in log, log)


def check_demo_none(case: Case) -> None:
    code = case.fire()
    check("demo: none settles with Verdict: pass", code == 0, report_of(case))
    check("demo: none sends nothing", "demo" not in case.kinds(), str(case.kinds()))
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    check("demo: none gets the default of the watchdog", "| yes | default |" in text, report_of(case))


def change_plan(case: Case, demo: str, foreign: int = 0, **added) -> Case:
    write(case.folder / "plan.json", json.dumps({**stub_plan(demo, foreign), **added}))
    return case


def check_prompt_listed(case: Case) -> None:
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    listed = "| permission prompts | 1 |" in text and "| prompt 1 | T-1 sonnet, " in text
    said = listed and "closed by itself: rm -rf $SCRATCH/01-1 |" in text
    check("a prompt that closes by itself in time is no fault and is listed", said, report_of(case))


def faulty_case(base: Path) -> Case:
    prompts = {"01": [0, 0, 0, 0], "02": [LONG_PROMPT_SECS]}
    both = f"{NAMED_QUESTION}\n{EXTRA_QUESTION}"
    case = Case(base, "h", "none")
    case.env["LIVE_WORKFLOW_WAIT_LIMIT"] = str(LONG_PROMPT_SECS - 15)
    return change_plan(case, "none", prompts=prompts, extra_question=both)


def short_wait(case: Case) -> Case:
    case.env["LIVE_WORKFLOW_WAIT_LIMIT"] = SHORT_WAIT_SECS
    return case


def waiting_case(base: Path) -> Case:
    case = short_wait(Case(base, "i", "none"))
    return change_plan(case, "none", extra_question=EXTRA_QUESTION, waits_for_answer=True)


def unrelated_case(base: Path) -> Case:
    return change_plan(Case(base, "j", "none"), "none", first_question=EXTRA_QUESTION)


def replies_of(case: Case) -> list:
    return [entry["question"] for entry in case.operator() if entry["kind"] == "answers"]


def unnamed_of(case: Case) -> list:
    return [entry["text"] for entry in case.operator() if entry["kind"] == "unnamed-question"]


def check_stopped_waiting(case: Case, name: str) -> None:
    started = time.monotonic()
    code = case.fire(limit=WAITING_FIRE_LIMIT)
    check_ended_early(case, name, code, time.monotonic() - started)
    check_waited_question(case, name)


def check_ended_early(case: Case, name: str, code: int, spent: float) -> None:
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    ended = code == 1 and "| end of the run | unanswered question |" in text
    early = spent < float(WAITING_FIRE_LIMIT) * 60
    check(f"{name}: the fire stops long before its time limit", ended and early, f"{spent:.0f} s {report_of(case)}")


def check_waited_question(case: Case, name: str) -> None:
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    held = f"the fire waited for an answer to: {EXTRA_QUESTION}" in text
    failed = "| 5 no other operator action | fail |" in text and text.rstrip().endswith("Verdict: fail")
    check(f"{name}: the question is in the record and the verdict is fail", held and failed, report_of(case))


def check_waiting(case: Case) -> None:
    check_stopped_waiting(case, "a question after the tasks are queued")
    check("an unnamed question gets no reply", replies_of(case) == [SIZE_QUESTION], str(replies_of(case)))


def interrupted_case(base: Path) -> Case:
    case = Case(base, "y", "none")
    return change_plan(case, "none", extra_question=EXTRA_QUESTION, waits_for_answer=True)


def has_operator_log(case: Case) -> bool:
    return any(case.folder.glob("scratch/*/*/operator.jsonl"))


def has_run_or_ended(case: Case, process: subprocess.Popen) -> bool:
    return has_operator_log(case) or process.poll() is not None


def interrupt_once_it_runs(case: Case, process: subprocess.Popen) -> bool:
    wait_until(functools.partial(has_run_or_ended, case, process), HANG_SECS)
    ran = has_operator_log(case)
    process.send_signal(signal.SIGINT if ran else signal.SIGTERM)
    return ran


def check_stopped_by_hand(case: Case) -> None:
    fired_process = case.start(WORKFLOW, "--trial", "--limit", FIRE_LIMIT)
    ran = interrupt_once_it_runs(case, fired_process)
    done = finished(fired_process)
    record = case.record()
    stopped = "Reason: stopped by hand" in record and record.rstrip().endswith("Verdict: fail")
    never = "" if ran else "the fire never ran (it wrote no operator.jsonl), so it got no INT: "
    said = never + done.stdout[-1500:] + record[-500:]
    check("a fire stopped with INT appends a section with Verdict: fail", ran and done.returncode == 1 and stopped, said)


def check_unrelated_first(case: Case) -> None:
    code = case.fire()
    answered = "answers: My answers to your questions. size: small." in case.log("stub.log")
    check("a question about something else, before the tasks, gets the fire answers", code == 0 and answered, report_of(case))
    marked = f"no question of the workflow: {EXTRA_QUESTION}" in case.record()
    no_fault = "| 5 no other operator action | pass |" in case.record()
    check("the record marks a question that the workflow does not have, and it is no fault", marked and no_fault, report_of(case))


def check_faults(case: Case) -> None:
    code = case.fire()
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    failed = code == 1 and text.rstrip().endswith("Verdict: fail")
    shown = report_of(case)
    slow = "a prompt of T-2 was not closed by itself in 30 s" in text
    check("a prompt that stays open longer than the limit is a fault", failed and slow, shown)
    check("more than 3 prompts in 1 phase are a fault", failed and "4 prompts in phase 01, more than 3" in text, shown)
    check_waits_out_the_task(text, shown)
    check_extra_question(case, text, shown)


def check_waits_out_the_task(text: str, shown: str) -> None:
    settled = "| end of the run | settled |" in text
    check("an unnamed question does not stop a fire while a task runs", settled, shown)


def check_extra_question(case: Case, text: str, shown: str) -> None:
    listed = "| unnamed question 1 |" in text and "a question that the workflow does not name" not in text
    check("an unnamed question with work going on is listed and is no fault", listed, shown)
    check("a message with a named question records only the unnamed one", unnamed_of(case) == [EXTRA_QUESTION], shown)
    check("such a message gets no interview reply", replies_of(case) == [SIZE_QUESTION], str(replies_of(case)))


def quota_case(base: Path) -> Case:
    return change_plan(Case(base, "f", "none"), "none", quota=full_quota())


def check_held_at_start(case: Case) -> None:
    write(case.folder / "quota.json", json.dumps(full_quota()))
    code = case.fire(limit=QUOTA_LIMIT)
    said = [part for part in ("held by quota", "7d used 99%") if part not in case.output]
    check("a fire does not start on a Claude pool that is used up", code == 5 and not said, f"{code} {said} {case.output[-2000:]}")
    idle = not case.log("stub.log") and not case.evidence.exists()
    check("a held fire starts no orchestrator and writes no record", idle, report_of(case))


def written_policies(case: Case) -> list:
    tags = [run.name.rpartition("-")[2] for run in runs_of(case)]
    found = [Path(case.env["HOME"]) / ".local/state/hwf" / tag / "policy.json" for tag in tags]
    return [policy for policy in found if policy.is_file() and policy.read_text().endswith("}\n")]


def fire_past_the_load_guard(case: Case) -> int:
    process = case.start(WORKFLOW, "--trial", "--limit", QUOTA_LIMIT)
    wait_until(lambda: written_policies(case), HANG_SECS, 0.05)
    for policy in written_policies(case):
        set_key(policy, "auto_spawn_max_load_factor", OUT_OF_REACH_LOAD_FACTOR)
    done = finished(process)
    case.output = done.stdout
    return done.returncode


def check_quota(case: Case) -> None:
    code = fire_past_the_load_guard(case)
    said = case.evidence.is_file() and case.evidence.read_text().rstrip().endswith("Verdict: held by quota")
    check("a fire whose pools fill up ends as held by quota", code == 5 and said, report_of(case))
    done = case.script("--verify", WORKFLOW, "--trial")
    check("--verify does not accept a held fire", done.returncode == 5, done.stdout + done.stderr)


def unstarted_case(base: Path, name: str, shown: list, start_limit: str) -> Case:
    case = Case(base, name, "none")
    claude = case.folder / "claude"
    write(claude, UNSTARTED_CLAUDE.format(python=sys.executable, shown=shown), 0o755)
    case.env["HORCH_CLAUDE_BIN"] = str(claude)
    case.env["LIVE_WORKFLOW_START_LIMIT"] = start_limit
    return case


def silent_start_case(base: Path) -> Case:
    return unstarted_case(base, "q", [["--text", TRUST_SCREEN]], "5")


def blocked_start_case(base: Path) -> Case:
    return unstarted_case(base, "r", [["--text", TRUST_SCREEN], ["--status", "blocked"]], "600")


def typed_keys(case: Case) -> list:
    calls = jsonl(case.folder / "fake.log")
    return [call["argv"] for call in calls if call.get("argv", [])[:2] == ["pane", "send-keys"]]


def check_screen_stays_in_raw_log(case: Case, name: str) -> None:
    record = case.record()
    copied = [line for line in TRUST_SCREEN.splitlines() if line.strip() and line.strip() in record]
    check(f"{name}: the record holds no line of the screen", not copied, str(copied))
    named = f"Raw log with the screen: {case.base / 'operator.jsonl'}" in record
    matched = "Matched question: folder trust" in record
    check(f"{name}: the record names the raw log and the question", named and matched, report_of(case))
    kept = any(TRUST_QUESTION in entry.get("screen", "") for entry in case.operator())
    check(f"{name}: the raw log holds the screen", kept, report_of(case))


def check_unknown_screen(folder: Path) -> None:
    account = "Welcome back someone@example.invalid\nClaude Max"
    write(folder / "operator.jsonl", json.dumps({"kind": "not started", "screen": account}) + "\n")
    stage = SimpleNamespace(run=RunFolder(base=folder, state=folder / "state", session="unit"))
    text = fire.not_started_section(stage)
    ok = "example.invalid" not in text and "Claude Max" not in text and "Matched question: none known" in text
    check("an unknown screen leaves no text in the record", ok, text)


def check_not_started(case: Case, name: str) -> None:
    code = case.fire(limit=UNSTARTED_LIMIT)
    ended = code == NOT_STARTED_EXIT and case.record().rstrip().endswith("Verdict: not started")
    check(f"{name}: the fire ends as not started", ended, f"exit {code} {report_of(case)}")
    check_screen_stays_in_raw_log(case, name)
    answered = typed_keys(case) + typed_texts(case)
    check(f"{name}: the script answers nothing", not answered, str(answered))
    done = case.script("--verify", WORKFLOW, "--trial")
    check(f"{name}: --verify does not accept it", done.returncode == NOT_STARTED_EXIT, done.stdout + done.stderr)


def codex_case(base: Path) -> Case:
    case = Case(base, "s", "none")
    quota = roomy_quota()
    quota["pools"]["codex"]["error"] = "account/rateLimits/read error: 401 Unauthorized token_expired"
    write(case.folder / "quota.json", json.dumps(quota))
    return change_plan(case, "none", extra_question=CODEX_QUESTIONS[1])


def check_codex(case: Case) -> None:
    code = case.fire()
    typed = typed_texts(case)
    check("the player answers the Codex sign-in question", typed.count(SWITCH_REVIEWS) == 1, str(typed))
    said = code == 0 and "\nCodex: not available\n" in case.record()
    check("a fire without a Codex login says so and passes", said, f"exit {code} {report_of(case)}")
    off = pools_off(Path(json.loads((case.base / "fire.json").read_text())["state"]))
    check("a fire without a Codex login turns the Codex pool off in its own state", off == ["codex"], str(off))


def pools_off(state: Path) -> list:
    path = state / "telemetry/quota-overrides.json"
    return [held["pool"] for held in json.loads(path.read_text())["state_overrides"]] if path.is_file() else []


def idle_case(base: Path) -> Case:
    case = Case(base, "t", "none")
    case.env["LIVE_WORKFLOW_IDLE_LIMIT"] = SHORT_IDLE_LIMIT
    return change_plan(case, "none", prompts={"01": [NEVER_CLOSED_SECS]}, extra_question=EXTRA_QUESTION)


def check_idle(case: Case) -> None:
    started = time.monotonic()
    code = case.fire(limit=WAITING_FIRE_LIMIT)
    early = time.monotonic() - started < float(WAITING_FIRE_LIMIT) * 60
    row = f"| end of the run | no progress for {SHORT_IDLE_LIMIT} s, last question: {EXTRA_QUESTION} |"
    stopped = code == 1 and early and row in case.record()
    check("a fire with no new event and no answer stops", stopped, f"exit {code} {report_of(case)}")
    fault = f"the fire waited for an answer to: {EXTRA_QUESTION}"
    named = fault in case.record() and EXTRA_QUESTION in case.output
    check("the verdict of a stopped fire names the last question", named, report_of(case))


class Pane:
    pane = "p1"
    workspace = "w1"

    def __init__(self, status: str):
        self.status = status
        self.sent = []

    def answers(self, *args: str) -> bool:
        return True

    def result(self, *args: str) -> dict:
        return {"panes": [{"pane_id": self.pane, "agent_status": self.status}]}

    def transcript(self):
        return Transcript(Path("/nonexistent"), "")

    def send(self, text: str) -> bool:
        self.sent.append(text)
        return True


def player_at(folder: Path, pane: Pane) -> Player:
    folder.mkdir(parents=True)
    run = RunFolder(base=folder, state=folder / "state", session="unit")
    asked = {"demo": "yes", "answers": {}, "phases": []}
    return Player(pane, run, Script(asked, folder, "", Pace()))


def answers_to(folder: Path, message: str) -> list:
    pane = Pane("idle")
    player_at(folder, pane).listen(message)
    return pane.sent


def check_codex_wordings(folder: Path) -> None:
    asked = [f"The reviews cannot start.\n{question}" for question in CODEX_QUESTIONS]
    replies = [answers_to(folder / f"codex-{number}", message) for number, message in enumerate(asked)]
    for number, sent in enumerate(replies):
        check(f"the player knows Codex sign-in wording {number + 1}", sent == [SWITCH_REVIEWS], str(sent))
    others = [answers_to(folder / f"other-{n}", question) for n, question in enumerate(OTHER_QUESTIONS)]
    switched = any(SWITCH_REVIEWS in sent for sent in others)
    check("the player does not answer another question about Codex or Claude", not switched, str(others))


TABLE_INTAKE = """`wf-improve-code-quality` fits, and nothing is queued yet. It needs 8 facts before I can plan, and your request answers only `important_modules` (`ledger/reports.py`).

**The 3 late-fee copies don't all agree.** I ran all 3 commands on an invoice of 20.25 that was 30 days late. `statement` and `reminders` give a fee of 0.41, but `export` gives 0.40 because it rounds half cents differently. Since each input must give the same output as now, the run will keep both roundings and list the difference as debt.

**Please confirm or correct these 7 answers:**

| Key | Question | Recommended answer |
|---|---|---|
| `purpose_and_risk` | What is the app for, and what can an outage or a bug cost (money, data, locked-out users)? | It adds up the entries of 1 account and prints statements, reminders and exports. A bug can show a customer a wrong balance or late fee, which costs money and trust. *The cost is my guess.* |
| `tests` | Do tests exist, do they pass locally, and what is the test command? | There is 1 test and it passes (I ran it). It covers only an account with no entries. Command: `python3 -m unittest discover -s tests` |
| `stack` | Which web framework, data access layer and database engine does the app use? | None. It uses Python 3 and the standard library, and reads 1 JSON file. |
| `live_volume` | Is the app live with real users, and what is its daily volume? | I do not know. *Nothing in the repo says.* |
| `outside_services` | Which outside services does the app call in production (payments, mail, queues, other APIs)? | None. The README says a separate email program will import `ledger.texts` later. |
| `modules` | Which modules are in scope for this run, and which are frozen? | In scope: all of `ledger/`, including the new `ledger/texts.py` that the README describes, plus `tests/`, `README.md` and `docs/`. Frozen: none. The 3 commands and their output stay the same. |
| `data_store` | Does the application have a data store or a persistence layer? | No. It only reads a file and never writes one. |


Reply "accept all", or list the keys you want to change. `purpose_and_risk` and `live_volume` most need your input."""
DEBT_INTAKE = """I'm taking `wf-remove-technical-debt`, as you asked. Nothing is queued yet.

| Question | Draft answer | Basis |
|---|---|---|
| **Rewrite or split** | A rewrite is off the table. **Is a later split acceptable?** I suggest no | You ruled out the rewrite |

Please answer these 3 points:

1. What was the worst recent failure or type of defect? "None" or "I do not know" is fine if that is the case.
2. Should the run create `ledger.texts`? The README says the email program will import it, but it doesn't exist yet. I recommend yes: it separates the calculations from file reading.
3. Do you confirm the draft answers in the table, including no later split and nothing frozen?

Once you reply, I'll plan the run and queue it, and phase 01 starts."""
QUALITY_INTAKE = """**Please answer these (a few words each, and "I do not know" is fine):**
1. **Purpose and risk:** who relies on these reports, and what does a wrong one cost? For example, a customer billed the wrong fee.
2. **Live volume:** is tiny-ledger live with real users, and about how many reports does it run per day?
3. **Modules:** is anything frozen? I suggest putting all of `ledger/` and `tests/` in scope, with nothing frozen.

**Before you answer, note:**
- **The run stays local.** The repository has no remote, so there will be no push.

What are your answers to 1, 2 and 3?"""
INTAKE_SPEC = {
    "demo": "yes",
    "answers": {"live_volume": "Not live."},
    "asks": {"live_volume": "Is the app live with real users, and what is its daily volume?"},
    "phases": [],
}
INTAKE_REPLY = "My answers to your questions. live_volume: Not live."
INTAKE_CASES = (
    ("the player answers the opening questions of a table", TABLE_INTAKE, ["live_volume"]),
    ("the player answers the opening questions of a debt run", DEBT_INTAKE, []),
    ("the player answers the opening questions of a code-quality run", QUALITY_INTAKE, []),
    ("the player answers an opening turn that asks nothing", "I wait for your word.", []),
)


def turn_of(number: int, text: str) -> str:
    message = {"id": f"m{number}", "stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}
    return f"{json.dumps({'type': 'assistant', 'message': message})}\n"


def opening_player(folder: Path) -> Player:
    player = player_at(folder, GatePane(folder / "config"))
    player.script = Script(INTAKE_SPEC, folder, "", Pace())
    return player


def stay_idle(player: Player, seconds: float) -> None:
    player.hear_orchestrator()
    player.answer_opening()
    player.memory.since = {state: since and since - seconds for state, since in player.memory.since.items()}
    player.answer_opening()


def said_turn(player: Player, folder: Path, number: int, text: str, seconds: float) -> None:
    append_text(folder / "config/projects/p/s.jsonl", turn_of(number, text))
    stay_idle(player, seconds)


def interviewed(folder: Path, *messages: str) -> tuple:
    player = opening_player(folder)
    write(folder / "config/projects/p/s.jsonl", "")
    for number, message in enumerate(messages):
        said_turn(player, folder, number, message, 30)
    stay_idle(player, 30)
    return player.host.sent, jsonl(folder / "operator.jsonl"), player.memory.awaited


def texts_logged(log: list, kind: str) -> list:
    return [row["text"] for row in log if row["kind"] == kind]


def opening_outcome(folder: Path, message: str) -> tuple:
    sent, log, awaited = interviewed(folder, message)
    listed = [(row["text"], row.get("keys")) for row in log if row["kind"] == "intake-question"]
    return sent, listed, texts_logged(log, "unnamed-question"), awaited


def check_intake(folder: Path, case: str, message: str, keys: list) -> None:
    found = opening_outcome(folder, message)
    check(case, found == ([INTAKE_REPLY], [(message, keys)], [], ""), str(found)[-400:])


def check_intake_waits(folder: Path) -> None:
    player = opening_player(folder)
    write(folder / "config/projects/p/s.jsonl", "")
    said_turn(player, folder, 1, "Which name?", 29)
    check("an orchestrator that is idle for less than 30 s gets no answer yet", player.host.sent == [], str(player.host.sent))


def check_intake_limit(folder: Path) -> None:
    sent, log, awaited = interviewed(folder, "Which name?", "Which colour?", "Which size?")
    found = (sent, texts_logged(log, "intake-question"), texts_logged(log, "unnamed-question"), awaited)
    wanted = ([INTAKE_REPLY] * 2, ["Which name?", "Which colour?"], ["Which size?"], "Which size?")
    check("the player answers the opening at most 2 times", found == wanted, str(found))


def check_no_intake_after_a_task(folder: Path) -> None:
    player = gate_player(folder, [], asked="")
    said_turn(player, folder, 1, "Which colour do you want?", 30)
    log = jsonl(folder / "operator.jsonl")
    found = (player.host.sent, texts_logged(log, "unnamed-question"), texts_logged(log, "intake-question"))
    check("after the first task, a question is unnamed again", found == ([], ["Which colour do you want?"], []), str(found))


def opening_entries() -> list:
    asked = {"time": at(5), "kind": "intake-question"}
    named = {**asked, "text": "Is it live?\n| a table |", "keys": ["live_volume", "tests"]}
    return [{**asked, "text": "Which colour?", "keys": []}, named, {**asked, "text": "Old.", "matched": True}]


def opening_rows() -> list:
    return [
        f"{at(5)}, names no question of the workflow: Which colour?",
        f"{at(5)}, names live_volume, tests: Is it live?\n| a table |",
        f"{at(5)}: Old.",
    ]


def check_intake_evidence(folder: Path) -> None:
    facts = judged_run(folder, tasks=[("t1", "queued", at(0), None)])
    facts.operator = opening_entries()
    result, detail = rule_operator(facts)
    rows = [value for key, value in run_rows(facts) if str(key).startswith("intake question")]
    found = (result, rows)
    check("the evidence lists each opening message and it is no fault", found == ("pass", opening_rows()), f"{detail} {found}")


def check_intake_cases(base: Path) -> None:
    check_numbered(base, "intake", INTAKE_CASES, check_intake)
    check_intake_waits(base / "intake-waits")
    check_intake_limit(base / "intake-limit")
    check_no_intake_after_a_task(base / "intake-over")
    check_intake_evidence(base / "intake-evidence")


REPORTED_QUESTIONS = """T-2 (Discover) is done. T-3 (Decompose), which draws the context boundaries, is written and landing.

It added four open questions, none blocking, which I'll bring to Gate 1:
- **Failed parcels:** who decides when a paid parcel can't be packed or is lost?
- **Tracking number:** does the household or the office need to see it?
- **Expired card:** how does a household replace one?
- **Menu errors:** can the office correct a menu after the first household has chosen from it?

Counts: 4 done (2 design steps, 2 sweeps), 1 running, 1 landing, 8 queued."""
PLAY_CHECKS = """While you play, check these, because no person has yet:
- **Sound:** does any sound grate, especially the rising part of the dasher's sound?
- **Motion:** does it look smooth on your 100 Hz screen?

**The run is now stopped, waiting for you.** The report of effect ideas (T-5) needs your answer below.

Do you approve the T-5 worker committing its report `docs/game/06-juice.md`, unchanged, to its own branch and then landing it on `fleet/dodge`? I recommend yes."""
JUICE_QUESTION = (
    "Do you approve the T-5 worker committing its report `docs/game/06-juice.md`, unchanged, "
    "to its own branch and then landing it on `fleet/dodge`?"
)
LISTED_AT_THE_END = "Two questions:\n1. Which colour do you want?\n2. Which size do you want?"
LISTED_AND_ASKED = f"{LISTED_AT_THE_END}\n\nPlease answer both."
LISTED_QUESTIONS = ["1. Which colour do you want?", "2. Which size do you want?"]
ASKED_ABOVE_THE_LIST = """The two code reviews are still running.

I still need two answers from you before the fixes start:
1. Did any host ever run with the old token?
2. Can your proxy do a team login, or should the login go in the app?

Counts: 1 done, 2 running, 1 finished and waiting to land, 4 queued."""
HEARD_CASES = (
    ("a list that the line above it asks to be answered still counts", ASKED_ABOVE_THE_LIST,
     ["1. Did any host ever run with the old token?", "2. Can your proxy do a team login, or should the login go in the app?"]),
    ("a list of what the orchestrator needs still counts", "**What I need from you**\n- May I do it?\n\nCounts: 1 done.",
     ["May I do it?"]),
    ("a list of open questions in a report is no question", REPORTED_QUESTIONS, []),
    ("a real question after a reported list still counts", PLAY_CHECKS, [JUICE_QUESTION]),
    ("a list that ends the turn still counts", LISTED_AT_THE_END, LISTED_QUESTIONS),
    ("a list that the turn asks to be answered still counts", LISTED_AND_ASKED, LISTED_QUESTIONS),
    ("a question that ends with a recommendation is seen", "Do you approve it? **I recommend** yes.", ["Do you approve it?"]),
    ("a question that the turn answers itself is none", "Why does it fail? The port is taken.", []),
)
LIMIT_QUESTION = (
    "Do you approve raising the first-load request limit in the architecture from 10 to 14, "
    "and from 11 to 15 with the font?"
)


def rule_phase(number: str, active: bool = True, permits: bool = True) -> dict:
    return {"id": number, "active": active, "gate": None, "approval_rule": permits}


RULE_PHASES = (rule_phase("09"), rule_phase("12", permits=False), rule_phase("13"), rule_phase("15", active=False))
ASKED_BY_A_RULE = (["No. Keep what I approved and find another way. If there is none, record it as an open point."],
                   [(LIMIT_QUESTION, ["09", "13"])], "")
RULE_CASES = (
    ("the player keeps what was approved when a phase rule asks for the question",
     RULE_PHASES, LIMIT_QUESTION, ASKED_BY_A_RULE),
    ("the same question is unnamed when no active phase has the rule",
     (rule_phase("12", permits=False), rule_phase("15", active=False)), LIMIT_QUESTION,
     ([], [(LIMIT_QUESTION, None)], LIMIT_QUESTION)),
    ("another question stays unnamed beside the rule", RULE_PHASES, EXTRA_QUESTION,
     ([], [(EXTRA_QUESTION, None)], EXTRA_QUESTION)),
)


def check_heard(case: str, message: str, wanted: list) -> None:
    found = questions_in(message)
    check(case, found == wanted, str(found))


def check_rule_answer(folder: Path, case: str, phases: tuple, question: str, wanted: tuple) -> None:
    player = gate_player(folder, [], asked="")
    player.script = Script({**player.script.spec, "phases": list(phases)}, folder, "", Pace())
    player.listen(f"The builder asks.\n\n{question}")
    log = jsonl(folder / "operator.jsonl")
    logged = [(row["text"], row.get("permitted_by")) for row in log if row["kind"] == "unnamed-question"]
    found = (player.host.sent, logged, player.memory.awaited)
    check(case, found == wanted, str(found))


def lists_ruling(facts: Facts, ruled: str) -> bool:
    return any(str(value).endswith(ruled) for _, value in run_rows(facts))


def check_permitted_question(folder: Path) -> None:
    facts = judged_run(folder, tasks=[("t1", "queued", at(0), None)])
    facts.operator = [{**entry, "permitted_by": ["09", "13"]} for entry in facts.operator]
    result, detail = rule_operator(facts)
    said = lists_ruling(facts, f"no fault, the rule of phase 09, 13 permits it: {EXTRA_QUESTION}")
    check("the evidence says which phase rule permits a question", result == "pass" and said, f"{result}: {detail}")


CHOICE_QUESTION = "Which do you want for the skill: 1 (keep), 2 (change) or 3 (drop)?"
EARLY_CHOICE_QUESTION = (
    "Does the evaluation show a benefit that is worth the cost of the skill: "
    "1 (yes, if it passes the new test), 2 (yes, as it is) or 3 (no, drop it)?"
)
CHOSEN = (["My choice: keep."], [(CHOICE_QUESTION, ["05"], "keep")], "")


def unchosen(question: str) -> tuple:
    return [], [(question, None, None)], question


CHOICE_CASES = (
    ("the script answers keep to the declared choice of the phase that asks",
     ("05", "running", True), CHOICE_QUESTION, CHOSEN),
    ("another question stays unnamed while the phase asks",
     ("05", "running", True), EXTRA_QUESTION, unchosen(EXTRA_QUESTION)),
    ("a question that names only a part of the choice gets no answer",
     ("05", "running", True), EARLY_CHOICE_QUESTION, unchosen(EARLY_CHOICE_QUESTION)),
    ("the declared choice gets no answer before a worker asks",
     ("05", "running", False), CHOICE_QUESTION, unchosen(CHOICE_QUESTION)),
    ("the declared choice gets no answer when a worker of another phase asks",
     ("04", "running", True), CHOICE_QUESTION, unchosen(CHOICE_QUESTION)),
    ("the declared choice gets no answer after its task ended",
     ("05", "done", True), CHOICE_QUESTION, unchosen(CHOICE_QUESTION)),
)


def import_skill_phases() -> list:
    listed = read_yaml((ROOT / "workflows/wf-import-skill/workflow.yaml").read_text())["phases"]
    return phase_rows(listed, [{"id": phase["id"]} for phase in listed])


def add_worker_task(ledger_path: Path, phase: str, status: str, asks: bool) -> None:
    task = ("asking", 5, status, f"wf-import-skill/{phase}")
    event = (at(QUESTION_AT), "worker", "question", "QUESTION: keep, change or drop?", "asking")
    events = [event] if asks else []
    ledger = sqlite3.connect(ledger_path)
    with contextlib.closing(ledger), ledger:
        ledger.execute("INSERT INTO tasks (task_id, seq, status, phase) VALUES (?, ?, ?, ?)", task)
        ledger.executemany("INSERT INTO events (at, actor, kind, text, task_id) VALUES (?, ?, ?, ?, ?)", events)


def logged_questions(folder: Path) -> list:
    rows = [row for row in jsonl(folder / "operator.jsonl") if row["kind"] == "unnamed-question"]
    return [(row["text"], row.get("permitted_by"), row.get("chose")) for row in rows]


def check_choice_answer(folder: Path, case: str, worker_task: tuple, question: str, wanted: tuple) -> None:
    player = gate_player(folder, [], held=0, asked="")
    player.script = Script({**player.script.spec, "phases": import_skill_phases()}, folder, "", Pace())
    add_worker_task(player.run.ledger, *worker_task)
    player.listen(f"The reviewer asks.\n\n{question}")
    found = (player.host.sent, logged_questions(folder), player.memory.awaited)
    check(case, found == wanted, str(found))


def chosen_run(folder: Path) -> Facts:
    facts = judged_run(folder, tasks=[("t1", "queued", at(0), None)])
    ruling = {"permitted_by": ["05"], "chose": "keep", "against": ["change", "drop"]}
    facts.operator = [{**entry, "text": CHOICE_QUESTION, **ruling} for entry in facts.operator]
    return facts


def check_chosen_question(folder: Path) -> None:
    facts = chosen_run(folder)
    result, detail = rule_operator(facts)
    ruled = "no fault, phase 05 declares it, and the script chose keep against a proposed change or drop"
    said = lists_ruling(facts, f"{ruled}: {CHOICE_QUESTION}")
    check("the evidence says that the script chose keep against a proposed change", result == "pass" and said,
          f"{result}: {detail}: {run_rows(facts)}")
    check_question_beside_choice(facts)


def check_question_beside_choice(facts: Facts) -> None:
    other = {"time": at(31), "kind": "unnamed-question", "text": EXTRA_QUESTION}
    facts.operator = [*facts.operator, other]
    result, detail = rule_operator(facts)
    only_the_other = EXTRA_QUESTION in detail and CHOICE_QUESTION not in detail
    check("another unnamed question beside the choice still fails rule 5", result == "fail" and only_the_other,
          f"{result}: {detail}")


APPROVAL_PHASES = {
    "wf-web-app": ["09", "13"],
    "wf-create-app": ["14", "16"],
    "wf-new-feature": ["08", "10"],
    "wf-recreate-app": ["05"],
    "wf-security-audit": ["07", "08"],
    "wf-bug-fix": [],
}


def approval_phases(workflow: str) -> list:
    listed = read_yaml((ROOT / "workflows" / workflow / "workflow.yaml").read_text())["phases"]
    return [row["id"] for row in phase_rows(listed, []) if row.get("approval_rule")]


def check_approval_rules() -> None:
    found = {workflow: approval_phases(workflow) for workflow in APPROVAL_PHASES}
    check("the spec knows the phase rules that ask before an approved thing changes", found == APPROVAL_PHASES, str(found))


def check_questions(base: Path) -> None:
    for case in HEARD_CASES:
        check_heard(*case)
    check_numbered(base, "rule-question", RULE_CASES, check_rule_answer)
    check_permitted_question(base / "permitted")
    check_numbered(base, "choice", CHOICE_CASES, check_choice_answer)
    check_chosen_question(base / "chosen")
    check_approval_rules()


def check_blocked_pane(folder: Path) -> None:
    pane = Pane("blocked")
    player = player_at(folder / "blocked", pane)
    player.answer_demo([{"task_id": "t1"}])
    check("the player types no answer into a blocked pane", not pane.sent, str(pane.sent))
    pane.status = "idle"
    player.answer_demo([{"task_id": "t1"}])
    check("the player answers when the pane is free again", pane.sent == [ACCEPT_DEMO], str(pane.sent))


GATE_SCHEMA = """
CREATE TABLE runs (run_branch TEXT, started_at TEXT, run_id TEXT DEFAULT 'r1');
INSERT INTO runs (run_id) VALUES ('r1');
CREATE TABLE tasks (task_id TEXT, seq INTEGER, status TEXT, held_reason TEXT, phase TEXT, run_id TEXT DEFAULT 'r1');
CREATE TABLE task_deps (task_id TEXT, blocked_by TEXT);
CREATE TABLE task_gates (task_id TEXT, ready_at TEXT, answer TEXT);
CREATE TABLE events (event_id INTEGER PRIMARY KEY, at TEXT, actor TEXT, kind TEXT, text TEXT,
  task_id TEXT);
"""
HELD_QUESTION = "Confirm the claims?"
QUESTION_LINE = f"[horch] QUESTION: T-2 waits at an operator gate: {HELD_QUESTION}. Its blockers are done."
REWORDED = "Do you agree with this list, so that I can start the page?"
QUESTION_AT = 10


def said(second: int, role: str, text: str, **entry) -> dict:
    content = [{"type": "text", "text": text}] if role == "assistant" else text
    ending = {"stop_reason": "end_turn"} if role == "assistant" else {}
    message = {"id": f"m{second}", "role": role, "content": content, **ending}
    return {"type": role, "timestamp": f"2026-01-01T00:00:{second:02}.000Z", "message": message, **entry}


def queued_mid_turn(second: int, text: str) -> dict:
    attachment = {"type": "queued_command", "prompt": text}
    return {"type": "attachment", "timestamp": f"2026-01-01T00:00:{second:02}.000Z", "attachment": attachment}


EARLIER_TURN = [said(1, "user", "Make the page."), said(2, "assistant", "I start.")]
ANSWERING_TURN = [said(20, "user", QUESTION_LINE, isMeta=True), said(21, "assistant", REWORDED)]
RUNNING_TURN = [said(5, "user", "go on"), queued_mid_turn(12, QUESTION_LINE), said(15, "assistant", REWORDED)]
DEAF_TURN = [said(5, "user", "go on"), said(15, "assistant", "I still wait.")]
EARLY_QUESTION = [said(1, "user", "Make the page."), said(2, "assistant", REWORDED)]
ASKS_THE_GATE = ANSWERING_TURN[:1] + [said(21, "assistant", f"The page waits. {HELD_QUESTION}")]
ASKS_MORE = ANSWERING_TURN[:1] + [said(21, "assistant", f"{HELD_QUESTION}\nWhich colour do you want?")]
NAMED_REPLY = f"Answer to the gate of T-2 ({HELD_QUESTION}): yes"
AT_ONCE = [said(10, "user", QUESTION_LINE, isMeta=True), said(11, "assistant", REWORDED)]
LATER_TURN = AT_ONCE + [said(11, "user", "Yes. Create the demo video."), said(12, "assistant", "The workers run.")]
GATE_CASES = (
    ("a gate held before its QUESTION reaches the orchestrator is not answered", EARLIER_TURN, []),
    ("a gate is answered after a turn that started after its question event", EARLIER_TURN + ANSWERING_TURN, [NAMED_REPLY]),
    ("a gate is answered after a running turn that got the QUESTION", EARLIER_TURN + RUNNING_TURN, [NAMED_REPLY]),
    ("a turn that asks the gate gets the bare reply", EARLIER_TURN + ASKS_THE_GATE, ["yes"]),
    ("a turn that also asks another question gets a reply that names the gate", EARLIER_TURN + ASKS_MORE, [NAMED_REPLY]),
    ("a turn that began before the QUESTION and did not get it answers no gate", EARLIER_TURN + DEAF_TURN, []),
    ("a gate with no question event is not answered", EARLIER_TURN + ANSWERING_TURN, [], ""),
    ("a plain gate, asked in a question event, is answered", EARLIER_TURN + ANSWERING_TURN, [NAMED_REPLY], "question"),
    ("a fan-out gate, asked in a note event, is answered", EARLIER_TURN + ANSWERING_TURN, [NAMED_REPLY], "note"),
    ("a gate is answered after a later turn when an earlier one got the QUESTION", EARLIER_TURN + LATER_TURN, ["yes"]),
)
BOOKED = ([("gate-question", "T-2", REWORDED)], "")
UNNAMED = ([("unnamed-question", None, REWORDED)], REWORDED)
HEARD_GATE_CASES = (
    ("a reworded question after the QUESTION belongs to the 1 held gate", EARLIER_TURN + ANSWERING_TURN, 1, BOOKED),
    ("a reworded question beside 2 held gates is unnamed", EARLIER_TURN + ANSWERING_TURN, 2, UNNAMED),
    ("a question before the QUESTION is unnamed", EARLY_QUESTION, 1, UNNAMED),
)
EARLY_GATE_CASES = (
    ("a gate question asked before its [horch] line arrived is no fault", 12, REWORDED, True),
    ("another subject asked before the [horch] line arrived is a fault", 12, "Which colour do you want?", False),
    ("a gate question asked before the hold is a fault", 2, REWORDED, False),
)


class GatePane(Pane):
    def __init__(self, config: Path):
        super().__init__("idle")
        self.config = config

    def transcript(self):
        return Transcript(self.config, "s")


def held_ledger(path: Path, held: int, asked: str) -> None:
    path.parent.mkdir(parents=True)
    ledger = sqlite3.connect(path)
    ledger.executescript(GATE_SCHEMA)
    tasks = [(f"t{seq}", seq, "queued", f"gate: {HELD_QUESTION}", f"{WORKFLOW}/0{seq}") for seq in range(2, 2 + held)]
    ledger.executemany("INSERT INTO tasks (task_id, seq, status, held_reason, phase) VALUES (?, ?, ?, ?, ?)", tasks)
    event = {"at": at(QUESTION_AT), "actor": "horch", "kind": asked, "text": QUESTION_LINE}
    insert_rows(ledger, "events", [event] if asked else [])
    ledger.commit()
    ledger.close()


def gate_player(folder: Path, entries: list, held: int = 1, asked: str = "note") -> Player:
    held_ledger(folder / "ledger/ledger.sqlite3", held, asked)
    write(folder / "config/projects/p/s.jsonl", "".join(f"{json.dumps(entry)}\n" for entry in entries))
    run = RunFolder(base=folder, state=folder / "state", session="unit")
    script = Script({"demo": "yes", "answers": {}, "asks": {}, "phases": []}, folder, "", Pace())
    return Player(GatePane(folder / "config"), run, script)


def check_gate_reply(folder: Path, case: str, entries: list, wanted: list, asked: str = "note") -> None:
    player = gate_player(folder, entries, asked=asked)
    player.answer_waiting()
    check(case, player.host.sent == wanted, str(player.host.sent))


def questions_logged(folder: Path, entries: list, held: int) -> tuple:
    player = gate_player(folder, entries, held)
    player.hear_orchestrator()
    log = jsonl(folder / "operator.jsonl")
    logged = [(row["kind"], row.get("task"), row["text"]) for row in log if "question" in row["kind"]]
    return logged, player.memory.awaited


def check_gate_question(folder: Path, case: str, entries: list, held: int, wanted: tuple) -> None:
    found = questions_logged(folder, entries, held)
    check(case, found == wanted, str(found))


def early_gate_facts(folder: Path, second: int, asked: str) -> SimpleNamespace:
    player = gate_player(folder, [])
    with contextlib.closing(sqlite3.connect(player.run.ledger)) as ledger:
        ledger.execute("CREATE TABLE task_waits (reason TEXT, cause_ref TEXT)")
    operator = [
        {"time": at(second), "kind": "unnamed-question", "text": asked},
        {"time": at(20), "kind": "gate-question", "task": "T-2", "text": REWORDED},
    ]
    return SimpleNamespace(operator=operator, spec=player.script.spec, ledger=player.ledger, tasks=[], events=[])


def check_early_gate_question(folder: Path, case: str, second: int, asked: str, excused: bool) -> None:
    facts = early_gate_facts(folder, second, asked)
    found = [bool(excuse) for _, excuse in evidence.unnamed_questions(facts)]
    check(case, found == [excused], str(found))


def check_ended_worker(folder: Path) -> None:
    ended = subprocess.Popen([sys.executable, "-c", ""])
    ended.wait()
    player = gate_player(folder, [])
    player.script = Script(player.script.spec, folder, TESTER, Pace())
    worker = {"worker_id": "ended", "agent_pid": ended.pid}
    player.ledger = SimpleNamespace(live_workers=functools.partial(list, [worker]))
    player.watch_workers()
    logged = jsonl(folder / "operator.jsonl")
    check("a worker that ended before the script read it gets no value", not logged, str(logged))


def check_gate_cases(base: Path) -> None:
    check_numbered(base, "gate", GATE_CASES, check_gate_reply)
    check_numbered(base, "gate-question", HEARD_GATE_CASES, check_gate_question)
    check_numbered(base, "early-gate-question", EARLY_GATE_CASES, check_early_gate_question)


LONG_COMMAND = "cargo test --workspace"
AGENT_WAITS = "import sys; sys.stdin.read()"
AGENT_CHILDREN = {
    "command": (f"source snap.sh && eval '{LONG_COMMAND}' < /dev/null && pwd -P >| cwd", True),
    "helper": ("horch channel", False),
    "monitor": ("git fsmonitor--daemon run", True),
}
AGENT = f"""import subprocess, sys
for shape in sys.argv[1:]:
    argument, own_group = {AGENT_CHILDREN!r}[shape]
    subprocess.Popen([sys.executable, "-c", {AGENT_WAITS!r}, argument], start_new_session=own_group)
print("ready", flush=True)
sys.stdin.read()
"""
SUPERVISOR = f"""import subprocess, sys
subprocess.run([sys.executable, "-c", {AGENT!r}, *sys.argv[1:]])
"""


IDLE_AGENTS = (((), "no child"), (("helper",), "a helper in its group"), (("monitor",), "a git monitor"))


@contextlib.contextmanager
def agent_with(*children: str, code: str = AGENT):
    piped = {"stdin": subprocess.PIPE, "stdout": subprocess.PIPE, "start_new_session": True}
    agent = subprocess.Popen([sys.executable, "-c", code, *children], **piped)
    agent.stdout.readline()
    with agent:
        yield agent


def world_variables(run: RunFolder) -> dict:
    stand_ins = {"HORCH_HERDR_BIN": str(ROOT / "target/debug/fake-herdr"), "HORCH_FAKE_LOG": str(run.base / "fake.log")}
    roster = {"HORCH_TEAMMATES_DIR": str(ROOT / "teammates"), "HOME": str(run.base / "h")}
    quiet = {"HORCH_NO_WATCHDOG": "1", "PATH": os.environ["PATH"]}
    return {**fire_variables(run), **stand_ins, **roster, **quiet}


class World:
    def __init__(self, folder: Path):
        self.run = RunFolder(base=folder, state=folder / "state", session="unit")
        self.env = world_variables(self.run)
        scratch_repository(self.run.project)
        (folder / "h").mkdir()
        write(folder / "01-build.md", WORLD_TICKET)
        shutil.copy2(ROOT / "target/debug/horch", folder / "horch")
        self.horch("ledger", "run", "new", "unit", "--no-push", "--steps", "check")
        self.horch("ledger", "add", "--file", str(folder / "01-build.md"), "--primary", "sonnet")

    def horch(self, *args: str, **env) -> str:
        command = [str(self.run.base / "horch"), *args]
        given = {"env": {**self.env, **env}, "cwd": self.run.project, "capture_output": True, "text": True}
        return subprocess.run(command, check=True, **given).stdout.strip()

    def sql(self, statement: str, *values) -> list:
        ledger = sqlite3.connect(self.run.ledger, timeout=30)
        closed = contextlib.closing(ledger)
        with closed, ledger:
            return ledger.execute(statement, values).fetchall()

    def worker(self, agent: subprocess.Popen) -> str:
        found = self.horch("ledger", "worker", "new", "--persona", "sonnet")
        self.horch("ledger", "worker", "pid", found, "--supervisor", str(agent.pid), "--agent", str(agent.pid))
        return found

    def runs_as(self, worker: str, agent: subprocess.Popen) -> None:
        self.sql("UPDATE workers SET agent_pid = ? WHERE worker_id = ?", agent.pid, worker)

    def working_pane(self, worker: str) -> None:
        fake = self.env["HORCH_HERDR_BIN"]
        made = [fake, "workspace", "create", "--label", "unit", "--cwd", str(self.run.project), "--no-focus"]
        shown = subprocess.run(made, env=self.env, check=True, capture_output=True, text=True).stdout
        pane = json.loads(shown)["result"]["root_pane"]["pane_id"]
        self.sql("UPDATE workers SET pane_id = ? WHERE worker_id = ?", pane, worker)
        working = [fake, "pane", "test-state", pane, "--status", "working"]
        subprocess.run(working, env=self.env, check=True, capture_output=True)

    def player(self, pane: Pane = None) -> Player:
        asked = {"demo": "yes", "answers": {}, "asks": {}, "phases": []}
        return Player(pane or Pane("idle"), self.run, Script(asked, self.run.base, "", Pace()))


class AskingPane(Pane):
    def transcript(self):
        ended = functools.partial(tuple, ("turn", EXTRA_QUESTION))
        return SimpleNamespace(ended_turn=ended, config_dir=Path("/nonexistent"), session="")


class SessionPane(Pane):
    def __init__(self, config: Path):
        super().__init__("idle")
        self.config = config

    def transcript(self):
        return Transcript(self.config, "lead-session")


def quiet_for(player: Player, seconds: float) -> bool:
    player.is_idle_too_long()
    player.memory.moved -= seconds
    return player.is_idle_too_long()


def stalled_for(player: Player, seconds: float) -> bool:
    player.waited_too_long()
    player.memory.since["stalled"] -= seconds
    player.memory.moved -= seconds
    return player.waited_too_long()


SESSION_FILES = (
    ("the transcript of the orchestrator", "config/projects/a/lead-session.jsonl"),
    ("the transcript of a subagent", "config/projects/a/lead-session/subagents/agent-1.jsonl"),
    ("the transcript of a worker session", "config/projects/b/worker-session.jsonl"),
    ("the transcript that the ledger records for a worker", "rollout.jsonl"),
)


def grown_is_stuck(world: World, grown: Path) -> bool:
    player = world.player(SessionPane(world.run.base / "config"))
    player.is_idle_too_long()
    player.memory.moved -= 1201
    append_text(grown, "{}\n")
    return player.is_idle_too_long()


def check_transcript_growth(world: World, worker: str) -> None:
    for _, name in SESSION_FILES:
        write(world.run.base / name, "{}\n")
    recorded = str(world.run.base / "rollout.jsonl")
    named = "UPDATE workers SET session_id = 'worker-session', transcript_path = ? WHERE worker_id = ?"
    world.sql(named, recorded, worker)
    for case, name in SESSION_FILES:
        check(f"growth of {case} is progress", not grown_is_stuck(world, world.run.base / name))
    check_other_session(world)


def check_other_session(world: World) -> None:
    other = world.run.base / "config/projects/a/other-session.jsonl"
    write(other, "{}\n")
    check("growth of a session of another fire is no progress", grown_is_stuck(world, other))


def long_waits(world: World) -> list:
    return [entry for entry in jsonl(world.run.base / "operator.jsonl") if entry["kind"] == "long-wait"]


def check_watchdog_moves_the_clock(world: World) -> None:
    player = world.player()
    player.is_idle_too_long()
    player.memory.moved -= 1201
    world.horch("ledger", "watch", "--once", "--force")
    check("a watchdog check of a worker at work counts as progress", not player.is_idle_too_long())
    interval = world.sql("SELECT check_every_s FROM runs")[0][0]
    check("the watchdog checks more often than the idle limit", interval < Pace().idle, str(interval))


def stuck_under(world: World, worker: str, seconds: int, *children: str, code: str = AGENT) -> bool:
    held = contextlib.ExitStack()
    world.runs_as(worker, held.enter_context(agent_with(*children, code=code)))
    with held:
        return quiet_for(world.player(), seconds)


def check_waiting_worker(world: World, worker: str) -> None:
    world.horch("ledger", "progress", "waiting: the release build", HORCH_WORKER_ID=worker)
    kept = not stuck_under(world, worker, 1201, "command")
    check("a waiting worker with a running command is not stuck at 20 minutes", kept)
    check("it is stuck at 60 minutes", stuck_under(world, worker, 3601, "command"))
    named = [entry["command"] for entry in long_waits(world)]
    check("the log names the command that was waited for", LONG_COMMAND in named, str(named))
    for children, case in IDLE_AGENTS:
        check(f"a waiting worker with {case} is stuck at 20 minutes", stuck_under(world, worker, 1201, *children))


def check_working_text_is_no_wait(world: World, worker: str) -> None:
    world.horch("ledger", "progress", "the build ends", HORCH_WORKER_ID=worker)
    stuck = stuck_under(world, worker, 1201, "command")
    check("a command of a worker that waits for nothing adds no time", stuck)


def check_orchestrator_command(world: World, orchestrator: str) -> None:
    held = contextlib.ExitStack()
    world.runs_as(orchestrator, held.enter_context(agent_with("command", code=SUPERVISOR)))
    with held:
        check_open_then_closed_run(world)
    check_stalled_on_a_question(world, "with no command, the question ends the fire", True)


def check_open_then_closed_run(world: World) -> None:
    kept = not quiet_for(world.player(), 1201)
    check("a command of the orchestrator keeps an open run alive past 20 minutes", kept)
    check_stalled_on_a_question(world, "a question does not end a fire while the orchestrator runs a command", False)
    world.sql("UPDATE runs SET status = 'done'")
    check("after the run closed, a command of the orchestrator adds no time", quiet_for(world.player(), 1201))
    world.sql("UPDATE runs SET status = 'active'")


@contextlib.contextmanager
def no_worker_at_work(world: World):
    before = world.sql("SELECT status, worker_id FROM workers WHERE kind = 'worker'")
    world.sql("UPDATE workers SET status = 'done' WHERE kind = 'worker'")
    world.sql("UPDATE tasks SET status = 'queued'")
    yield
    for status, worker in before:
        world.sql("UPDATE workers SET status = ? WHERE worker_id = ?", status, worker)


def asking_player(world: World) -> Player:
    player = world.player(AskingPane("idle"))
    player.memory.awaited = EXTRA_QUESTION
    return player


def check_stalled_on_a_question(world: World, case: str, wanted: bool) -> None:
    player = asking_player(world)
    held = contextlib.ExitStack()
    held.enter_context(no_worker_at_work(world))
    with held:
        check(case, stalled_for(player, 301) == wanted)


def check_resumed_work(world: World) -> None:
    player = asking_player(world)
    held = contextlib.ExitStack()
    held.enter_context(no_worker_at_work(world))
    with held:
        player.waited_too_long()
    player.waited_too_long()
    check("a worker that works again ends the wait for the question", not player.memory.awaited, player.memory.awaited)


def asked_during_work(world: World) -> Player:
    player = world.player(AskingPane("idle"))
    player.listen(EXTRA_QUESTION)
    player.waited_too_long()
    return player


def check_still_open_question(world: World) -> None:
    player = asked_during_work(world)
    held = contextlib.ExitStack()
    held.enter_context(no_worker_at_work(world))
    with held:
        ends = stalled_for(player, 301)
    check("a question asked while a worker works ends the fire when no work starts after it", ends)


def check_question_passed_by_new_work(world: World) -> None:
    player = asked_during_work(world)
    world.horch("ledger", "add", "--file", str(world.run.base / "01-build.md"), "--primary", "sonnet")
    world.sql("UPDATE tasks SET status = 'running' WHERE seq = 2")
    player.waited_too_long()
    check("new work after a question ends the wait for it", not player.memory.awaited, player.memory.awaited)


def check_long_wait_row(folder: Path, entries: list) -> None:
    facts = judged_run(folder)
    facts.operator.extend(entries)
    rows = [value for key, value in run_rows(facts) if str(key).startswith("long command")]
    check("the record names the command that was waited for", any(LONG_COMMAND in row for row in rows), str(rows))


def claimed_worker(world: World, agent: subprocess.Popen) -> str:
    worker = world.worker(agent)
    world.horch("ledger", "claim", HORCH_WORKER_ID=worker)
    world.working_pane(worker)
    return worker


def orchestrator_of(world: World, agent: subprocess.Popen) -> str:
    orchestrator = world.worker(agent)
    world.sql("UPDATE workers SET kind = 'orchestrator' WHERE worker_id = ?", orchestrator)
    world.sql("UPDATE runs SET orchestrator_worker_id = ?", orchestrator)
    return orchestrator


def check_world(world: World, quiet: subprocess.Popen) -> None:
    worker = claimed_worker(world, quiet)
    check_watchdog_moves_the_clock(world)
    orchestrator = orchestrator_of(world, quiet)
    check_waiting_worker(world, worker)
    check_working_text_is_no_wait(world, worker)
    check_orchestrator_command(world, orchestrator)
    check_transcript_growth(world, worker)
    check_resumed_work(world)
    check_still_open_question(world)
    check_question_passed_by_new_work(world)


def check_stuck_rule(folder: Path) -> None:
    folder.mkdir(parents=True)
    world = World(folder / "world")
    held = contextlib.ExitStack()
    quiet = held.enter_context(agent_with())
    with held:
        check_world(world, quiet)
    check_long_wait_row(folder / "record", long_waits(world))


def check_no_long_waits(base: Path) -> None:
    check_stuck_rule(base / "stuck")
    check_codex_wordings(base / "unit")
    check_blocked_pane(base / "unit")
    check_gate_cases(base)
    check_ended_worker(base / "ended-worker")
    check_unknown_screen(base / "screen")
    silent = functools.partial(check_not_started, silent_start_case(base), "a start with no transcript")
    blocked = functools.partial(check_not_started, blocked_start_case(base), "a start in a blocked pane")
    both_at_once(silent, blocked)
    both_at_once(functools.partial(check_codex, codex_case(base)), functools.partial(check_idle, idle_case(base)))


def check_remote(case: Case) -> None:
    code = case.fire()
    ok = code == 1 and "has a remote" in case.output
    check("a fixture with a remote is refused", ok, f"exit {code}: {case.output}")


def hold_slot(scratch: Path, number: int, workflow: str, record: str) -> None:
    held = {"pid": os.getpid(), "id": workflow, "record": record}
    write(scratch / f"live-workflow-slots/slot-{number}", json.dumps(held))


def check_run_past_held_slots(case: Case) -> None:
    for number, held in enumerate(HOLDERS, 1):
        hold_slot(case.folder / "scratch", number, held, f"{held}.md")
    code = case.fire()
    named = f"all {SLOT_COUNT} slots" in case.output and all(held in case.output for held in HOLDERS)
    refused = f"a fire past {SLOT_COUNT} held slots is refused and names the holders"
    check(refused, code == BUSY_EXIT and named, f"exit {code}: {case.output}")


def ports_beside(places: Places, count: int) -> list:
    fires = [slot(places, f"wf-new-{number}", f"new-{number}.md") for number in range(count)]
    with contextlib.ExitStack() as held, contextlib.suppress(Busy):
        return [held.enter_context(fire) for fire in fires]
    return []


def refusal_of(lock) -> str:
    held = contextlib.ExitStack()
    try:
        held.enter_context(lock)
    except Busy as fault:
        return str(fault)
    held.close()
    return ""


def scratch_places(folder: Path) -> Places:
    return Places(root=ROOT, main=ROOT, fixtures=folder, scratch=folder, evidence=folder, stubbed=True)


ENGINE_CASES = (
    ("a second fire of the same engine is refused", ["godot"], True),
    ("a fire of another engine runs beside it", ["xcode"], False),
    ("a fire with no engine runs beside it", ["cargo"], False),
    ("a fire that gets 1 of its 2 engines is refused", ["blender", "godot"], True),
    ("a refused fire holds none of its engines", ["blender"], False),
)


def refusals_of_next_fires(places: Places) -> list:
    return [refusal_of(engine(places, "wf-next", "next.md", toolchain)) for _, toolchain, _ in ENGINE_CASES]


def check_one_engine(folder: Path) -> None:
    places = scratch_places(folder)
    with engine(places, "wf-first", "first.md", ["godot"]):
        faults = refusals_of_next_fires(places)
    for (case, _, refused), fault in zip(ENGINE_CASES, faults):
        check(case, "wf-first" in fault if refused else not fault, fault)
    after = refusal_of(engine(places, "wf-next", "next.md", ["godot"]))
    check("an engine is free again after its fire", not after, after)


def check_old_holders(folder: Path) -> None:
    places = scratch_places(folder)
    for number, held in enumerate(OLD_HOLDERS, 1):
        hold_slot(folder, number, held, f"{held}.md")
    found = ports_beside(places, 2)
    wanted = [41007, 41008]
    check("2 fires beside the 6 slots of an old worktree get the ports 41007 and 41008", found == wanted, str(found))


def check_shared_record(case: Case) -> None:
    hold_slot(case.folder / "scratch", 1, "wf-first", "trial.md")
    code = case.fire()
    ok = code == BUSY_EXIT and "wf-first" in case.output and "trial.md" in case.output
    check("a second fire that writes the same result file is refused", ok, f"exit {code}: {case.output}")


def set_key(path: Path, key: str, value: str) -> None:
    write(path, json.dumps({**json.loads(path.read_text()), key: value}))


def renamed(case: Case, workflow: str) -> Case:
    set_key(case.folder / "spec.json", "id", workflow)
    set_key(case.folder / "plan.json", "workflow", workflow)
    case.workflow = workflow
    case.evidence = Path(case.env["LIVE_WORKFLOW_EVIDENCE"]) / f"{workflow}.md"
    return case


def set_load(path: Path, load: str) -> None:
    written = path.with_suffix(".new")
    write(written, load)
    written.replace(path)


def load_of(shared: Path, number: int) -> Path:
    return shared / f"load-{number // STARTS_AT_ONCE}"


def sharing_case(base: Path, shared: Path, workflow: str, number: int = 0) -> Case:
    case = Case(base, f"u-{workflow}", "none")
    home = shared / f"h-{workflow}"
    write_home(home)
    case.env["HOME"] = str(home)
    case.env["CLAUDE_CONFIG_DIR"] = str(home / ".claude")
    case.env["LIVE_WORKFLOW_SCRATCH"] = str(shared / "scratch")
    case.env["LIVE_WORKFLOW_EVIDENCE"] = str(shared / "evidence")
    case.env["LIVE_WORKFLOW_LOAD"] = str(load_of(shared, number))
    return renamed(case, workflow)


def start_own(case: Case) -> subprocess.Popen:
    return case.start(case.workflow, "--limit", FIRE_LIMIT)


def started_orchestrators(shared: Path) -> list:
    return list(shared.glob("scratch/live-workflow-*/*/logs/horch.log"))


def check_waiting_for_load(shared: Path, fires: list) -> None:
    lines = [process.stdout.readline() for process in fires]
    said = [line for line in lines if line.startswith("WAIT ") and f"{HIGH_LOAD}, above {LIMIT_LOAD}" in line]
    check(f"{SLOT_COUNT} fires hold a slot and say that they wait for the load", len(said) == len(FULL), str(lines))
    time.sleep(2)
    running = [process.poll() is None for process in fires]
    idle = all(running) and not started_orchestrators(shared)
    check("no fire starts while the load is above 4 for each core", idle, f"{running} {started_orchestrators(shared)}")


def check_run_past_running_fires(base: Path, shared: Path) -> None:
    case = sharing_case(base, shared, f"wf-stub-{SLOT_COUNT + 1}")
    done = finished(start_own(case))
    named = done.returncode == BUSY_EXIT and all(f"{workflow}," in f"{done.stdout.strip()}," for workflow in FULL)
    check(f"a fire past {SLOT_COUNT} running ones is refused and names them", named, done.stdout)


def ports_of(case: Case) -> set:
    home = f" HOME={case.env['HOME']} "
    found = (re.search(r" PORT=(\d+) ", env) for env in environments().values() if home in env)
    return {port[1] for port in found if port}


def seen_ports(cases: list, fires: list) -> list:
    seen = [set() for _ in cases]

    def all_seen() -> bool:
        ended = all(process.poll() is not None for process in fires)
        for ports, case in zip(seen, cases):
            ports.update(ports_of(case))
        return all(seen) or ended

    wait_until(all_seen, HANG_SECS, 1)
    return seen


def check_own_ports(seen: list) -> None:
    single = all(len(ports) == 1 for ports in seen)
    distinct = len(set().union(*seen)) == len(FULL)
    check(f"{SLOT_COUNT} fires at once each have their own PORT", single and distinct, str(seen))


def fire_of_record(case: Case) -> dict:
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    return fire_of(tables_of(text))


def check_own_records(cases: list, ended: list) -> None:
    written = [tables_of(case.record()) for case in cases]
    faults = [written_rules(tables) for tables in written]
    check(f"{SLOT_COUNT} fires at once each pass the 6 rules", not any(faults), f"{faults} {[done.stdout for done in ended]}")
    fires = [fire_of_record(case) for case in cases]
    states = {fire.get("state") for fire in fires}
    sessions = {fire.get("session") for fire in fires}
    own = len(states - {None}) == len(FULL) and len(sessions - {None}) == len(FULL)
    check(f"{SLOT_COUNT} fires at once share no state folder and no session", own, f"{states} {sessions}")


def check_own_files(shared: Path) -> None:
    files = sorted(path.name for path in shared.glob("evidence/*"))
    check(f"{SLOT_COUNT} fires write 1 result file for each workflow", files == sorted(f"{w}.md" for w in FULL), str(files))
    held = list(shared.glob("scratch/live-workflow-slots/slot-*"))
    check(f"{SLOT_COUNT} finished fires leave no slot lock", not held, str(held))


def check_while_load_is_high(base: Path, shared: Path, fires: list) -> None:
    check_waiting_for_load(shared, fires)
    check_run_past_running_fires(base, shared)


def have_started(shared: Path, fired: list) -> bool:
    logs = "scratch/live-workflow-{}/*/logs/horch.log"
    return all(any(shared.glob(logs.format(case.workflow))) or process.poll() is not None for case, process in fired)


def release_turn(shared: Path, fired: list, first: int) -> None:
    turn = fired[first : first + STARTS_AT_ONCE]
    set_load(load_of(shared, first), LIMIT_LOAD)
    wait_until(functools.partial(have_started, shared, turn), HANG_SECS)


def release_in_turns(shared: Path, cases: list, fires: list) -> None:
    fired = list(zip(cases, fires))
    firsts = range(0, len(fired), STARTS_AT_ONCE)
    for first in firsts:
        release_turn(shared, fired, first)


def check_after_load_falls(shared: Path, cases: list, fires: list) -> None:
    release = functools.partial(release_in_turns, shared, cases, fires)
    seen = both_at_once(release, functools.partial(seen_ports, cases, fires))[1]
    ended = [finished(process) for process in fires]
    check_own_ports(seen)
    check_own_records(cases, ended)
    check_own_files(shared)


def check_every_slot_at_once(base: Path) -> None:
    shared = base / "u"
    for first in range(0, len(FULL), STARTS_AT_ONCE):
        set_load(load_of(shared, first), HIGH_LOAD)
    cases = [sharing_case(base, shared, workflow, number) for number, workflow in enumerate(FULL)]
    fires = [start_own(case) for case in cases]
    check_while_load_is_high(base, shared, fires)
    check_after_load_falls(shared, cases, fires)


def check_quota_after_wait(case: Case) -> None:
    set_load(case.folder / "load", HIGH_LOAD)
    process = case.start(WORKFLOW, "--trial", "--limit", QUOTA_LIMIT)
    line = process.stdout.readline()
    write(case.folder / "quota.json", json.dumps(full_quota()))
    set_load(case.folder / "load", LOW_LOAD)
    done = finished(process)
    held = done.returncode == HELD_EXIT and "held by quota" in done.stdout and not case.log("stub.log")
    check("a fire that waited reads the quota again before it starts", held, f"{line}{done.stdout[-1500:]}")


def idle_process(state: str) -> subprocess.Popen:
    env = {"HORCH_STATE_DIR": state}
    return subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"], env=env)


def stop_process(process: subprocess.Popen) -> None:
    process.terminate()
    process.wait()


def check_marks_are_environment_only(base: Path) -> None:
    mark = f"HORCH_STATE_DIR={base}/probe"
    named = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)", mark])
    owner = idle_process(f"{base}/probe")
    time.sleep(0.5)
    found = {pid for pid, env in environments().items() if f" {mark} " in env}
    check("the stop mark matches the environment, not the arguments", found == {owner.pid}, f"{found}")
    stop_process(named)
    stop_process(owner)


def runs_of(case: Case) -> list:
    return list(case.folder.glob(f"scratch/live-workflow-{WORKFLOW}/*"))


def cleanup_has_begun(case: Case) -> bool:
    logs = [run / "logs/horch.log" for run in runs_of(case)]
    return any("$ horch fleet stop" in log.read_text() for log in logs if log.is_file())


def processes_of(case: Case) -> list:
    tags = [run.name.rpartition("-")[2] for run in runs_of(case)]
    marks = [f" HORCH_STATE_DIR={case.env['HOME']}/.local/state/hwf/{tag} " for tag in tags]
    return [pid for pid, env in environments().items() if any(mark in env for mark in marks)]


def signalled_in_cleanup(case: Case) -> subprocess.CompletedProcess:
    process = case.start(WORKFLOW, "--trial", "--limit", "0.2")
    wait_until(lambda: process.poll() is not None or cleanup_has_begun(case), HANG_SECS, 0.05)
    process.terminate()
    return finished(process)


def check_signal_in_cleanup(case: Case) -> None:
    done = signalled_in_cleanup(case)
    time.sleep(2)
    left = processes_of(case)
    clean = bool(runs_of(case)) and not left
    check("a signal during the cleanup of a fire does not abandon it", clean, f"{left} {done.stdout[-2000:]}")


def stand_in(path: Path, body: str) -> None:
    write(path, f"#!{sys.executable}\nimport subprocess, sys, time\nif sys.argv[1:] == ['warm']:\n    sys.exit()\n{body}", 0o755)
    subprocess.run([str(path), "warm"], check=True)


def hung_fire(folder: Path, herdr: str, horch: str) -> host.Host:
    run = RunFolder(base=folder, state=folder / "state", session=folder.name)
    run.logs.mkdir(parents=True)
    run.project.mkdir()
    stand_in(run.horch, horch)
    stand_in(folder / "herdr", herdr)
    given = {"HORCH_STATE_DIR": str(run.state), "HORCH_HERDR_BIN": str(folder / "herdr")}
    return host.Host(run, {**os.environ, **given})


def stop_into(fire: host.Host, returned: list) -> None:
    unreadable = contextlib.suppress(sqlite3.DatabaseError)
    ledger = Ledger(fire.run.ledger)
    with unreadable:
        returned.append(fire.stop(ledger))


def stop_within_limits(fire: host.Host) -> bool:
    returned = []
    stopping = threading.Thread(target=stop_into, args=(fire, returned), daemon=True)
    limits = (host.WAIT_SECS, host.HORCH_LIMIT_SECS)
    host.WAIT_SECS = host.HORCH_LIMIT_SECS = HUNG_LIMIT_SECS
    stopping.start()
    stopping.join(HUNG_STOP_SECS)
    host.WAIT_SECS, host.HORCH_LIMIT_SECS = limits
    return bool(returned)


def check_stop_of(case: str, fire: host.Host, returns: bool = True) -> None:
    agent = idle_process(str(fire.run.state))
    fire.server = fire.spawn_server()
    wait_until(lambda: agent.pid in fire.marked_pids(), HUNG_STOP_SECS)
    returned = stop_within_limits(fire)
    wait_until(lambda: not fire.marked_pids(), 5)
    left = fire.marked_pids()
    check(case, returned == returns and not left, f"stop returned: {returned}, processes left: {left}")
    fire.signal_marked(signal.SIGKILL)
    agent.wait()


def check_hung_cleanup(base: Path) -> None:
    herdr_hangs = hung_fire(base / "m", HANGS, ANSWERS)
    check_stop_of("a herdr that hangs leaves no process of the fire", herdr_hangs)
    horch_hangs = hung_fire(base / "n", ANSWERS, HANGS_WITH_A_CHILD)
    check_stop_of("a horch that hangs does not hold the cleanup", horch_hangs)
    unreadable = hung_fire(base / "o", ANSWERS, ANSWERS)
    write(unreadable.run.ledger, "this is no database, and it is long enough to have a bad header\n" * 4)
    check_stop_of("a ledger that cannot be read leaves no process of the fire", unreadable, returns=False)


CARGO_STAND_IN = """#!/bin/sh
mkdir -p target/debug
echo built > "target/debug/$4"
"""


SLOW_CARGO_STAND_IN = """#!/bin/sh
mkdir -p target/debug
mkdir target/first 2>/dev/null || exit 0
rm -f "target/debug/$4"
: > target/removed
until [ -e target/release ] || ! kill -0 "$PPID" 2>/dev/null; do sleep 0.05; done
echo built > "target/debug/$4"
"""
SECOND_START_SECS = 5


@contextlib.contextmanager
def cargo_stand_in(program: Path, script: str = CARGO_STAND_IN):
    write(program, script, 0o755)
    real, runfolder.CARGO = runfolder.CARGO, str(program)
    yield
    runfolder.CARGO = real


def unbuilt_fire(folder: Path) -> tuple:
    checkout = folder / "checkout"
    checkout.mkdir(parents=True)
    places = Places(root=checkout, main=checkout, fixtures=folder, scratch=folder, evidence=folder, stubbed=False)
    run = RunFolder(base=folder / "run", state=folder / "state", session="unit")
    run.horch.parent.mkdir(parents=True)
    return places, run


def check_built_before_copy(folder: Path) -> None:
    places, run = unbuilt_fire(folder)
    with cargo_stand_in(folder / "cargo"), contextlib.suppress(runfolder.Refused):
        runfolder.copy_horch(places, run)
    check("a fire builds the horch of its worktree before it copies it", run.horch.is_file())


def tester_start(places: Places, folder: Path):
    run = RunFolder(base=folder, state=folder / "state", session="unit")
    run.horch.parent.mkdir(parents=True)
    return functools.partial(runfolder.build_ui_prop_tester, places, run)


def faults_of_2_starts(starts: list, target: Path) -> list:
    pool = ThreadPoolExecutor(2)
    first = pool.submit(starts[0])
    wait_until((target / "removed").exists, HANG_SECS, 0.05)
    second = pool.submit(starts[1])
    awaited_futures([second], SECOND_START_SECS)
    (target / "release").touch()
    pool.shutdown()
    return [first.exception(), second.exception()]


def check_copy_past_a_second_build(folder: Path) -> None:
    places, _ = unbuilt_fire(folder)
    starts = [tester_start(places, folder / side) for side in ("a", "b")]
    with cargo_stand_in(folder / "cargo", SLOW_CARGO_STAND_IN):
        faults = faults_of_2_starts(starts, places.root / "target")
    check("a fire copies no binary that the build of a 2nd fire removed", faults == [None, None], str(faults))


HANGING_HORCH = "#!/bin/sh\nexec sleep 30\n"
AT_THE_LIMIT = "no answer in 1 s"
ANSWERS_POOLS = "#!/bin/sh\necho '{\"pools\": %s}'\n"
POOL_CASES = (("{}", False), ('{"codex": {}}', True), ('{"codex": {"error": "logged out"}}', False))


def said_within(call, seconds: float = 15) -> str:
    pool = ThreadPoolExecutor(max_workers=1)
    asked = pool.submit(call)
    pool.shutdown(wait=False)
    done = asked in awaited_futures([asked], seconds).done
    return str(asked.exception() or repr(asked.result())) if done else "still waiting"


def stand_in_stage(folder: Path, horch: str) -> fire.Stage:
    run = RunFolder(base=folder, state=folder / "state", session="unit")
    write(run.horch, horch, 0o755)
    run.project.mkdir(parents=True)
    env = {"PATH": os.environ["PATH"], "HORCH_HERDR_BIN": "herdr", "HORCH_CLAUDE_BIN": str(run.horch)}
    return fire.Stage(run, env, {})


def check_codex_pool(folder: Path, pools: str, wanted: bool) -> None:
    found = fire.codex_is_available(stand_in_stage(folder, ANSWERS_POOLS % pools))
    check(f"Codex is available for the pools {pools}: {wanted}", found is wanted, str(found))


def signed_out_quota() -> dict:
    quota = quota_of(claude=window(0.88, 3), codex=window(0.03, 6))
    quota["pools"]["codex"]["error"] = "account/rateLimits/read error: 401 Unauthorized token_expired"
    return quota


def check_signed_out_codex_is_off(folder: Path) -> None:
    cli = quota_cli(folder, signed_out_quota())
    stage = fire.Stage(RunFolder(base=folder, state=folder / "state", session="unit"), cli.env, {})
    write(stage.run.horch, f'#!/bin/sh\nexec "{ROOT / "target/debug/horch"}" "$@"\n', 0o755)
    before = quota.answer(cli, "route", "codex-reviewer")["model"]
    available = fire.codex_for_the_fire(stage)
    after = quota.answer(cli, "route", "codex-reviewer")["model"]
    moved = before.startswith("codex ") and after.startswith("claude ") and not available
    check("a fire without a Codex login moves a reviewer to Claude while Claude is tight", moved, f"{before} -> {after}")


def command_calls(stage: fire.Stage) -> list:
    asked = Cli(stage.run.horch, stage.env)
    return [
        ("quota", functools.partial(quota.answer, asked, "quota"), AT_THE_LIMIT),
        ("a command of the spec", functools.partial(asked.output, "workflow"), AT_THE_LIMIT),
    ]


def hanging_calls(stage: fire.Stage) -> list:
    fired_host = host.Host(stage.run, stage.env)
    return [
        *command_calls(stage),
        ("versions", functools.partial(fire.versions_of, stage), AT_THE_LIMIT),
        ("run new", functools.partial(fire.make_run_without_push, fired_host, WORKFLOW), AT_THE_LIMIT),
        ("the probe", functools.partial(fired_host.check_probe, ["a", "b"], ""), AT_THE_LIMIT),
        ("the cost report", functools.partial(evidence.save_cost, stage.run, stage.env, at(0)), "None"),
    ]


def check_ends_at_the_limit(name: str, call, wanted: str) -> None:
    said = said_within(call)
    check(f"{name} with a horch that hangs ends at the limit", wanted in said, said)


def check_hanging_calls(folder: Path) -> None:
    calls = hanging_calls(stand_in_stage(folder, HANGING_HORCH))
    real, host.HORCH_LIMIT_SECS = host.HORCH_LIMIT_SECS, 1
    for case in calls:
        check_ends_at_the_limit(*case)
    host.HORCH_LIMIT_SECS = real


def make_ported_fixture(root: Path) -> None:
    make_fixture(root, "ported", PORTED_SEED)
    for name, text in PORTED_FILES.items():
        write(root / "ported" / name, text)
    write(root / "ported.oracle/variants/start.patch", PORTED_PATCH)


def held_in_third_slot(case: Case) -> tuple:
    for number in (1, 2):
        hold_slot(case.folder / "scratch", number, HOLDERS[number], f"{HOLDERS[number]}.md")
    write(case.folder / "quota.json", json.dumps(full_quota()))
    code = case.fire(limit=QUOTA_LIMIT)
    return code, [run / "project" for run in runs_of(case)]


def check_slot_port(case: Case) -> None:
    code, projects = held_in_third_slot(case)
    named = [(project / name).read_text() for project in projects for name in PORTED_NAMES]
    said = bool(named) and all(SLOT_PORT_AFTER_TWO_HOLDERS in text for text in named)
    check("a fire names its slot port in program, README and settings", code == HELD_EXIT and said, f"exit {code} {named}")
    history = "".join(git(project, "log", "-p", "--all") for project in projects)
    check("no commit of a fire names the default port", bool(history) and "8080" not in history, history)


def seed_sources() -> list:
    seeds = [folder for folder in REAL_FIXTURES.iterdir() if folder.suffix != ".oracle"]
    folders = seeds + list(REAL_FIXTURES.glob("*.oracle/variants"))
    return [path for folder in folders for path in folder.rglob("*") if path.is_file()]


def check_named_ports() -> None:
    found = {(str(path.relative_to(REAL_FIXTURES)), port) for path in seed_sources() for port in NAMED_PORT.findall(path.read_text(errors="ignore"))}
    other = sorted(entry for entry in found if entry[1] != runfolder.FIXTURE_PORT)
    check("each default port that a fixture names is one that a fire rewrites", bool(found) and not other, f"{found}")


def seeded_tiny_notes(folder: Path, workflow: str) -> Path:
    places = Places(root=ROOT, main=ROOT, fixtures=REAL_FIXTURES, scratch=folder, evidence=folder, stubbed=True)
    run = RunFolder(base=folder / workflow, state=folder / "state", session="unit")
    run.base.mkdir(parents=True)
    runfolder.seed_project(places, run, workflow, "tiny-notes", 41007)
    return run.project


def seeding_fault(folder: Path, workflow: str) -> str:
    try:
        project = seeded_tiny_notes(folder, workflow)
    except (runfolder.Refused, subprocess.CalledProcessError) as fault:
        return f"{workflow}: {fault}"
    history = git(project, "log", "-p", "--all")
    said = "41007" in (project / "README.md").read_text() and runfolder.FIXTURE_PORT not in history
    return "" if said else f"{workflow}: the project names another port than 41007"


def check_real_variants(folder: Path) -> None:
    workflows = sorted(path.stem for path in (REAL_FIXTURES / "tiny-notes.oracle/verify").glob("*.mjs"))
    faults = [seeding_fault(folder, workflow) for workflow in workflows]
    ok = bool(workflows) and not any(faults)
    check("each variant of tiny-notes applies with the port of a slot", ok, str(faults))


def make_fixtures(base: Path) -> None:
    make_ported_fixture(base / "fixtures")
    make_fixture(base / "fixtures", "stub")
    make_fixture(base / "fixtures", "remote", 'git -C "$2" remote add origin https://example.invalid/stub.git\n')


def check_refusals(base: Path) -> None:
    check_marks_are_environment_only(base)
    check_remote(Case(base, "d", "yes", fixture="remote"))
    check_slots(base)
    check_builds(base)
    check_codex_login(base)
    check_hanging_calls(base / "hanging")
    check_shared_record(Case(base, "v", "none"))
    check_quota_after_wait(Case(base, "w", "none"))
    check_signal_in_cleanup(Case(base, "g", "none"))


def check_builds(base: Path) -> None:
    check_built_before_copy(base / "build-first")
    check_copy_past_a_second_build(base / "build-twice")


def check_codex_login(base: Path) -> None:
    check_numbered(base, "codex-pool", POOL_CASES, check_codex_pool)
    check_signed_out_codex_is_off(base / "codex-off")


def check_slots(base: Path) -> None:
    check_run_past_held_slots(Case(base, "e", "yes"))
    check_old_holders(base / "old-holders")
    check_one_engine(base / "one-engine")
    check_slot_port(Case(base, "x", "none", fixture="ported"))
    check_named_ports()
    check_real_variants(base / "real-variants")


def both_at_once(first, second) -> list:
    pool = ThreadPoolExecutor(2)
    started = [pool.submit(first), pool.submit(second)]
    returned = [check_of.result() for check_of in started]
    pool.shutdown()
    return returned


def check_fires(base: Path, foreign: subprocess.Popen) -> Case:
    full = on_a_bare_host(change_plan(Case(base, "a", "yes"), "yes", foreign.pid, prompts={"01": [0]}))
    refused_demo = Case(base, "b", "no")
    both_at_once(functools.partial(check_full_fire, full, foreign), functools.partial(check_demo_no, refused_demo))
    silent_demo = Case(base, "c", "none")
    both_at_once(functools.partial(check_demo_none, silent_demo), functools.partial(check_quota, quota_case(base)))
    check_faulty_fires(base)
    return full


def check_faulty_fires(base: Path) -> None:
    faulty = functools.partial(check_faults, faulty_case(base))
    both_at_once(faulty, functools.partial(check_waiting, waiting_case(base)))
    unrelated = functools.partial(check_unrelated_first, unrelated_case(base))
    both_at_once(unrelated, functools.partial(check_held_at_start, Case(base, "k", "none")))
    check_stopped_by_hand(interrupted_case(base))


def scratch_repository(path: Path) -> Path:
    path.mkdir(parents=True)
    git(path, "init", "-q", "-b", "main")
    git(path, *SEEDER, "commit", "-q", "--allow-empty", "-m", "seed")
    return path


def linked_worktree(checkout: Path, path: Path) -> Path:
    git(checkout, "worktree", "add", "-q", "--detach", str(path))
    return path


def submodule_in(outer: Path, source: Path) -> Path:
    git(outer, "-c", "protocol.file.allow=always", "submodule", "add", "-q", str(source), "app")
    return outer / "app"


def clone_of(source: Path, target: Path, *flags: str) -> Path:
    git(source, "clone", "-q", *flags, str(source), str(target))
    return target


def submodule_layouts(top: Path, source: Path) -> list:
    app = submodule_in(scratch_repository(top / "outer"), source)
    return [
        ("a submodule", app, app),
        ("a linked worktree of a submodule", linked_worktree(app, top / "linked-app"), app),
    ]


def separate_git_dir_layouts(top: Path, source: Path) -> list:
    separate = clone_of(source, top / "separate", f"--separate-git-dir={top / 'store.git'}")
    fleet = linked_worktree(separate, separate / ".worktrees/fleet")
    outside = linked_worktree(separate, top / "outside")
    return [
        ("a checkout with a separate git folder", separate, separate),
        ("a fleet worktree of a separate git folder", fleet, separate),
        ("an outside worktree of a separate git folder", outside, outside),
    ]


def layouts(top: Path) -> list:
    plain = scratch_repository(top / "plain")
    bare = clone_of(plain, top / "bare.git", "--bare")
    return [
        ("a linked worktree", linked_worktree(plain, top / "linked"), plain),
        ("a linked worktree of a bare repository", linked_worktree(bare, top / "linked-bare"), bare),
        *submodule_layouts(top, plain),
        *separate_git_dir_layouts(top, plain),
    ]


def check_places(base: Path) -> None:
    cases = layouts(base.resolve() / "places")
    found = [(name, Places.of(root).scratch, main / ".worktrees/_scratch") for name, root, main in cases]
    wrong = [f"{name}: {scratch}" for name, scratch, wanted in found if scratch != wanted]
    check("the scratch folder of each repository layout is in its checkout", not wrong, "; ".join(wrong))


def at(second: int) -> str:
    return f"2026-01-01T00:00:{second:02}Z"


def done_at(second: int) -> tuple:
    return ("t1", "done", at(0), at(second))


def judged_phase(number: str, active: bool) -> dict:
    path = f"docs/{number}.md"
    written = {"artifacts": [path] if active else None, "declared": [path]}
    return {"id": number, "active": active, "gate": None, "skills": [], **written}


def judged_spec() -> dict:
    phases = [judged_phase("05", False), judged_phase("06", True), judged_phase("07", True)]
    wanted = ["docs/05.md", "docs/06.md", "docs/07.md"]
    fixed = {"id": WORKFLOW, "fixture": "stub", "answers": {}, "demo": "-", "final_review": "06", "accepts": "accept"}
    request = f"Make the files. {NAMES_WORKFLOW}"
    return {**fixed, "request": request, "phases": phases, "deliverables": wanted}


def named_row(table: str, row) -> dict:
    return row if isinstance(row, dict) else dict(zip(JUDGED_COLUMNS[table].split(", "), row))


def insert_rows(ledger: sqlite3.Connection, table: str, rows: list) -> None:
    insert = functools.partial(insert_row, ledger, table)
    named = [named_row(table, row) for row in rows]
    for row in named:
        insert(row)


def insert_row(ledger: sqlite3.Connection, table: str, row: dict) -> None:
    marks = ", ".join("?" * len(row))
    ledger.execute(f"INSERT INTO {table} ({', '.join(row)}) VALUES ({marks})", tuple(row.values()))


def ledger_of(path: Path, tables: dict) -> None:
    path.parent.mkdir(parents=True)
    ledger = sqlite3.connect(path)
    ledger.executescript(JUDGED_SCHEMA)
    for table, rows in tables.items():
        insert_rows(ledger, table, rows)
    ledger.commit()
    ledger.close()


def judged_run(folder: Path, **tables) -> Facts:
    ledger_of(folder / "ledger/ledger.sqlite3", tables)
    asked = {"time": at(30), "kind": "unnamed-question", "text": EXTRA_QUESTION}
    write(folder / "operator.jsonl", json.dumps(asked) + "\n")
    write(folder / "state/policy.json", json.dumps({"auto_spawn_max_load_factor": 4, "auto_spawn_max_pace": 3}))
    write(folder / "project/docs/06.md", "Verdict: accept\n")
    fire = {key: "-" for key in ("commit", "horch_version", "harness", "model", "outcome")}
    where = {"base": str(folder), "state": str(folder / "state"), "session": "judged"}
    return Facts({**fire, **where, "spec": judged_spec()})


def check_rule_outputs(folder: Path) -> None:
    facts = judged_run(folder)
    found = rule_outputs(facts)
    check("rule 3 asks only for the output of an active phase", found == ("fail", "absent: docs/07.md"), str(found))
    listed = ("deliverables that no active phase writes", "docs/05.md")
    rows = run_rows(facts)
    check("the record lists the deliverable of a skipped phase", listed in rows, str(rows))
    write(folder / "project/docs/07.md", "written\n")
    check("a skipped phase is no fault of rule 3", rule_outputs(facts)[0] == "pass", str(rule_outputs(facts)))


VERDICT_SENTENCES = (
    ("The last line is `Verdict: accept` when no line is open, else `Verdict: changes`.", "accept"),
    ('The last line is "Verdict: PASS" with no open line, or "Verdict: HOLD" with 1 or more.', "PASS"),
    ("The last line is Verdict: go with no open line, or Verdict: no-go with 1 or more.", "go"),
)
REFUSING = {"accept": "changes", "PASS": "HOLD", "go": "no-go"}
MUST_REFUSE = "wf-release-readiness"


def check_accepting_words() -> None:
    found = [evidence.accepting_word(sentence) for sentence, _ in VERDICT_SENTENCES]
    wanted = [word for _, word in VERDICT_SENTENCES]
    check("the accepting word is read from the done_when of a review", found == wanted, str(found))


def final_words(source: Path) -> list:
    found = read_yaml(source.read_text())
    final = next(phase for phase in found["phases"] if phase["id"] == found["final_review"])
    return re.findall(r"Verdict: ([A-Za-z-]+)", final["done_when"])


def judged_review(facts: Facts, report: Path, word: str) -> str:
    write(report, f"Verdict: {word}\n")
    return rule_outputs(facts)[0]


def bundled_fault(facts: Facts, report: Path, source: Path) -> str:
    workflow = source.parent.name
    accepting = next(word for word in final_words(source) if word in REFUSING)
    pair = (accepting, REFUSING[accepting])
    right, wrong = reversed(pair) if workflow == MUST_REFUSE else pair
    facts.spec = {**facts.spec, "id": workflow}
    found = (judged_review(facts, report, right), judged_review(facts, report, wrong))
    return "" if found == ("pass", "fail") else f"{workflow} {right}/{wrong}: {found}"


def check_bundled_verdicts(folder: Path) -> None:
    facts = judged_run(folder)
    facts.spec = {key: value for key, value in facts.spec.items() if key != "accepts"}
    write(folder / "project/docs/07.md", "written\n")
    judge = functools.partial(bundled_fault, facts, folder / "project/docs/06.md")
    sources = sorted(ROOT.glob("workflows/*/workflow.yaml"))
    wrong = [fault for fault in map(judge, sources) if fault]
    check("rule 3 takes the accepting word of each bundled workflow", bool(sources) and not wrong, "; ".join(wrong))


def check_declared_artifact() -> None:
    skipped = [{"id": "05", "artifact": "docs/05.md"}, {"id": "06", "artifact": ["docs/06.md", "docs/06.json"]}]
    found = [row.get("declared") for row in phase_rows(skipped, [])]
    wanted = [["docs/05.md"], ["docs/06.md", "docs/06.json"]]
    check("the spec holds the declared artifacts of a skipped phase", found == wanted, str(found))


def check_answers_in_paths() -> None:
    listed = [{"id": "05", "artifact": "docs/{slug}/05.md"}, {"id": "06", "artifact": "docs/{slug}/06.md"}]
    asked = {"fixture": "stub", "request": "Make the files."}
    found = {"fire": asked, "phases": listed, "deliverables": ["docs/{slug}/05.md", "docs/{slug}/06.md"]}
    plan = {"answers": {"slug": "stub-name"}, "phases": [{"id": "06", "artifacts": ["docs/stub-name/06.md"]}]}
    made = spec_of(WORKFLOW, found, plan)
    paths = (made["deliverables"], skipped_deliverables(made))
    wanted = (["docs/stub-name/05.md", "docs/stub-name/06.md"], ["docs/stub-name/05.md"])
    check("the spec fills the answers into the paths of the deliverables", paths == wanted, str(paths))


def fan_out_facts() -> SimpleNamespace:
    noted = {"kind": "note", "at": at(1), "text": "The operator answered the gate: Go?\nyes"}
    opened = {"kind": "requeued", "at": at(2), "text": "by the operator: yes", "task_id": "c"}
    events = [{**noted, "task_id": task} for task in ("a", "b", "c")] + [opened]
    phases = {"a": "04", "b": "04", "c": "05"}
    ledger = SimpleNamespace(default_gates=dict)
    return SimpleNamespace(events=events, ledger=ledger, tasks=[], spec={"phases": []}, phase_of_task=phases.get)


def check_fan_out_gate_rows() -> None:
    found = [row[:3] for row in evidence.gate_rows(fan_out_facts())]
    wanted = [("05", "-", "yes"), ("04", "Go?", "yes")]
    check("table 6 lists the gate of a fan-out phase 1 time", found == wanted, str(found))


FACTS_QUESTION = "Supply visitor evidence (analytics, surveys, recordings or interviews) and name its source?"
FACTS_REQUEST = (
    "About 200 visits come each week, and few of them use the main action."
    " docs/visits.csv has the last 200 visits. README.md has the names to keep and the check command."
)
FACTS_README = (
    "# Website of tiny-notes\n\n`docs/visits.csv` has the last 200 visits, from the log of our own server."
    " The visits are invented\nfor a test: no person made them.\n"
)
OWN_ANSWER = "docs/visits.csv has the last 200 visits. About 200 visits come each week, and few of them use the main action."
REQUEST_QUOTE = (
    'From the request: "docs/visits.csv has the last 200 visits." "About 200 visits come each week, and few of them'
    ' use the main action." The source, from README.md, which the request names: "`docs/visits.csv` has the last 200'
    ' visits, from the log of our own server. The visits are invented for a test: no person made them."'
)
FIRE_REQUEST = (
    "Users find tiny-notes awkward. Use the 5 comments in docs/user-comments.md, find the faults and fix them."
    " README.md names the check command. Use the workflow wf-improve-app for this."
)
FIRE_ANSWER = (
    'Yes. The operator said in the request: "Use the 5 comments in docs/user-comments.md, find the faults and fix'
    ' them." The evidence is docs/user-comments.md. No other evidence is known.'
)
VISITS_WORDS = '"docs/visits.csv has the last 200 visits."'
ASKED_GATE = {"kind": "gate", "task": "T-1", "question": FACTS_QUESTION}
OTHER_GATE = {**ASKED_GATE, "question": "Go on?"}
ASKED_DEMO = {"kind": "demo", "task": "t1"}
RELEASE_CASES = (
    ("a gate released with no answer of the operator fails rule 5", ("06", OWN_ANSWER, []), "fail"),
    ("a gate that the operator answered is no fault", ("07", "yes", [ASKED_GATE]), "pass"),
    ("an answer to another gate does not cover a release", ("07", "yes", [OTHER_GATE]), "fail"),
    ("a demo gate that the operator answered is no fault", ("07", "yes", [ASKED_DEMO]), "pass"),
    ("a gate of the first phase takes words of the request and of a file it names", ("06", REQUEST_QUOTE, []), "pass"),
    ("quoted words that the request does not hold fail rule 5", ("06", 'From the request: "We asked 12."', []), "fail"),
    ("an answer from the request with no quoted words fails rule 5", ("06", "From the request: the table.", []), "fail"),
    ("a later gate takes no answer from the request", ("07", REQUEST_QUOTE, []), "fail"),
    ("words said to be in the request count after other words", ("06", FIRE_ANSWER, []), "pass", FIRE_REQUEST),
    ("the request can be named with a capital letter", ("06", f"In the request: {VISITS_WORDS}", []), "pass"),
    ("words that the request lacks fail when said to be in it", ("06", 'In the request: "We asked 12."', []), "fail"),
    ("an answer said to be in the request needs a quote", ("06", "It is in the request.", []), "fail"),
    ("a quote that names no source fails rule 5", ("06", VISITS_WORDS, []), "fail"),
    ("the request named after the quote does not count", ("06", f"{VISITS_WORDS} is in the request.", []), "fail"),
    ("a later gate takes no words said to be in the request", ("07", FIRE_ANSWER, []), "fail", FIRE_REQUEST),
    ("a yes to an approval with no operator answer fails rule 5", ("06", "yes", []), "fail"),
)


def released_facts(folder: Path, phase: str, answer: str, log: list, copies: int = 1) -> Facts:
    facts = judged_run(folder)
    write(folder / "project/README.md", FACTS_README)
    facts.spec = {**facts.spec, "request": FACTS_REQUEST}
    numbers = range(1, copies + 1)
    note = f"The operator answered the gate: {FACTS_QUESTION}\n{answer}"
    facts.tasks = [made_task(number, f"{WORKFLOW}/{phase}") for number in numbers]
    facts.events = [made_event(number, kind="note", text=note) for number in numbers]
    facts.operator = log
    return facts


def check_release(folder: Path, case: str, release: tuple, expected: str, request: str = FACTS_REQUEST) -> None:
    facts = released_facts(folder, *release)
    facts.spec["request"] = request
    result, detail = rule_operator(facts)
    found = (result, "was released" in detail)
    check(case, found == (expected, expected == "fail"), f"{result}: {detail}")


def check_copied_gates(base: Path) -> None:
    answered = rule_operator(released_facts(base / "answered", "07", "yes", [ASKED_GATE], copies=3))
    check("1 answer covers the copies of a gate from a fan-out map", answered[0] == "pass", str(answered))
    _, detail = rule_operator(released_facts(base / "unanswered", "07", "yes", [], copies=3))
    check("the copies of an unanswered gate are 1 fault", detail.count("was released") == 1, detail)


def check_releases(base: Path) -> None:
    check_numbered(base, "release", RELEASE_CASES, check_release)
    check_copied_gates(base / "release-copies")


TEAM = {"map": "docs/MAP.md", "team": ["video-illustrator", "video-capture"]}
TEAMED_PHASE = {"id": "06", "active": True, "primary": "sonnet", "fallback": "opus", "fan_out": TEAM}
SOLO_PHASE = {**TEAMED_PHASE, "fan_out": None}
KEPT_PHASE = {"id": "04", "active": True, "primary": "video-animator", "fallback": "video-illustrator"}
TEAM_CASES = (
    ("a task of a fan-out phase may run as a member of its team", (WORKFLOW, TEAMED_PHASE, "video-capture"), "pass"),
    ("a teammate outside the team of a fan-out phase fails rule 2", (WORKFLOW, TEAMED_PHASE, "video-editor"), "fail"),
    ("a phase with no fan-out takes only its own teammates", (WORKFLOW, SOLO_PHASE, "video-capture"), "fail"),
    ("a kept run takes the team from its workflow", ("wf-video", KEPT_PHASE, "video-capture"), "pass"),
    ("a kept run still refuses a teammate outside the team", ("wf-video", KEPT_PHASE, "video-editor"), "fail"),
)


def team_judged(folder: Path, workflow: str, phase: dict, teammate: str) -> tuple:
    worker = {"worker_id": "w1", "task_id": "t1", "spawned_at": at(0), "persona": teammate}
    facts = judged_run(folder, tasks=[made_task(1, f"{workflow}/{phase['id']}")], workers=[worker])
    facts.spec = {**facts.spec, "id": workflow, "phases": [phase]}
    return rule_phases(facts)


def check_team(folder: Path, case: str, ran: tuple, expected: str) -> None:
    result, detail = team_judged(folder, *ran)
    found = (result, f"ran as {ran[2]}" in detail)
    check(case, found == (expected, expected == "fail"), f"{result}: {detail}")


def check_spec_keeps_team() -> None:
    found = phase_rows([{"id": "06"}], [{"id": "06", "fan_out": TEAM}])[0].get("fan_out")
    check("the spec of a fire keeps the team of a fan-out phase", found == TEAM, str(found))


GATE_HOLD = ("t1", "held", "workflow_gate", "gate: Approve docs/stub/late.md?", at(40))
OPERATOR_HOLD = ("t1", "held", "operator_hold", "operator: which name?", at(40))
EARLY_ASK = [("worker", "question", "m1", at(10)), ("orchestrator", "answered", "m1", at(20))]
OPEN_ASK = [("worker", "question", "m1", at(20)), ("orchestrator", "answered", "m1", at(40))]
WORKING = {"tasks": [done_at(50)], "task_waits": [GATE_HOLD], "events": EARLY_ASK}
QUESTION_CASES = (
    ("a question after the end of the run is no fault", "pass", {"tasks": [done_at(10)]}),
    ("an unanswered question with work going on is no fault", "pass", WORKING),
    ("a question that stopped the run is a fault", "fail", {"tasks": [("t1", "queued", at(0), None)]}),
    ("a question while a task waits for the operator is a fault", "fail", {**WORKING, "task_waits": [OPERATOR_HOLD]}),
    ("a question while a worker waits for an answer is a fault", "fail", {**WORKING, "events": OPEN_ASK}),
)


def is_listed(facts: Facts) -> bool:
    return any(EXTRA_QUESTION in str(value) for _, value in run_rows(facts))


def check_rule_question(folder: Path, case: str, expected: str, tables: dict) -> None:
    facts = judged_run(folder, **tables)
    result, detail = rule_operator(facts)
    check(case, result == expected and is_listed(facts), f"{result}: {detail}; rows {run_rows(facts)}")


def made_task(number: int, phase=None, ticket: str = "", status: str = "done") -> dict:
    ran = {"created_at": at(0), "finished_at": at(10), "ticket_snapshot": ticket}
    return {"task_id": f"t{number}", "seq": number, "phase": phase, "status": status, **ran}


def made_event(number: int, actor: str = "orchestrator", kind: str = "added", text: str = "") -> dict:
    return {"task_id": f"t{number}", "actor": actor, "kind": kind, "at": at(1), "text": text}


REASON = "T-1 to T-4 left 5 faults that no test catches."
WHY = f"# Close 5 misses\n\n## Context\n\n- {REASON}\n\n## Steps\n\n1. Add tests.\n"
ONLY_HEADINGS = "# Fix\n\n## Context\n\n## Evidence\n\n## Steps\n\n1. Fix it.\n"
OF_A_TASK = "Correct the 4 findings of the review of T-11."
OF_A_PHASE = "Close the gap that phase 06 left."
OF_A_FINDING = "Correct finding F2 in the copy file."
OF_NOTHING = "Correct the findings of the review."


def goal_ticket(goal: str) -> str:
    return f"# Fix\n\n## Goal\n\n{goal}\n\n## Steps\n\n1. Fix it.\n"


PHASED = (made_task(1, f"{WORKFLOW}/06"),)
ADDED = (made_event(1),)
CANCEL = made_event(2, kind="cancelled", text="T-2 cancelled: phase 06 replaces it.")
WORKFLOW_CASES = (
    ("tasks of the named workflow pass rule 1", "pass", PHASED, ADDED, ""),
    ("an extra task with an empty reason section fails rule 1", "fail",
     (*PHASED, made_task(2, ticket=ONLY_HEADINGS)), (*ADDED, made_event(2)), "no reason in the ledger"),
    ("an extra task with a reason in its ticket passes rule 1", "pass",
     (*PHASED, made_task(2, ticket=WHY)), (*ADDED, made_event(2)), REASON),
    ("a Goal that names the task behind an extra task is its reason", "pass",
     (*PHASED, made_task(2, ticket=goal_ticket(OF_A_TASK))), (*ADDED, made_event(2)), OF_A_TASK),
    ("a Goal that names the phase behind an extra task is its reason", "pass",
     (*PHASED, made_task(2, ticket=goal_ticket(OF_A_PHASE))), (*ADDED, made_event(2)), OF_A_PHASE),
    ("a Goal that names the finding behind an extra task is its reason", "pass",
     (*PHASED, made_task(2, ticket=goal_ticket(OF_A_FINDING))), (*ADDED, made_event(2)), OF_A_FINDING),
    ("a Goal that names no task, phase or finding is no reason", "fail",
     (*PHASED, made_task(2, ticket=goal_ticket(OF_NOTHING))), (*ADDED, made_event(2)), "no reason in the ledger"),
    ("an extra task with a cancel reason passes rule 1", "pass",
     (*PHASED, made_task(2, status="cancelled")), (*ADDED, made_event(2), CANCEL), "phase 06 replaces it."),
    ("a task that horch queued is not a task of the orchestrator", "pass",
     (*PHASED, made_task(2)), (*ADDED, made_event(2, actor="worker")), ""),
    ("a run with no task of the workflow fails rule 1", "fail",
     (made_task(2, ticket=WHY),), (made_event(2),), REASON),
    ("a task of another workflow fails rule 1", "fail",
     (*PHASED, made_task(2, "wf-other/01", WHY)), (*ADDED, made_event(2)), ""),
    ("a reason below a heading in capitals is a reason", "pass",
     (*PHASED, made_task(2, ticket=WHY.replace("## Context", "## CONTEXT"))), (*ADDED, made_event(2)), REASON),
    *((f"an extra task with --phase {value} passes rule 1 and is listed", "pass",
       (*PHASED, made_task(2, value, WHY)), (*ADDED, made_event(2)), f"extra task T-2 - {REASON}")
      for value in ("research", "plan", "implementation", "validation")),
    ("an extra task with --phase implementation and no reason fails rule 1", "fail",
     (*PHASED, made_task(2, "implementation", ONLY_HEADINGS)), (*ADDED, made_event(2)), "no reason in the ledger"),
    ("an extra task with another phase value fails rule 1", "fail",
     (*PHASED, made_task(2, "review", WHY)), (*ADDED, made_event(2)), ""),
    ("tasks with only a --phase value are no run of the workflow", "fail",
     (made_task(2, "implementation", WHY),), (made_event(2),), REASON),
)


SWEEP_REPORT = """# Code sweep of T-1 (round 1)

## Critical

- F1 [bug-hunter] a.py:1 The total is wrong.

## Important

- F12 [clarity-checker] a.py:2 The calls use bind. — waived by the orchestrator: Style only.

## Minor

- F3 [clarity-checker] a.py:3 The name is short.
"""
STYLE_ONLY = "Style only: no wrong result was shown."
SET_CHECK = "T-1 check changed by horch ledger set-check from `a` to `b`: the script moved"


def waived(finding: str, reason: str = STYLE_ONLY) -> str:
    return f"T-1 code-sweep round 1: {finding} waived: {reason}"


WAIVER_CASES = (
    ("a waived Important finding with a reason is no changed check", (waived("F12"),), "pass"),
    ("a waived Minor finding with a reason is no changed check", (waived("F3"),), "pass"),
    ("a waived Critical finding fails rule 2", (waived("F1"),), "fail"),
    ("a waiver with no reason fails rule 2", (waived("F12", ""),), "fail"),
    ("a changed check of a ticket fails rule 2", (SET_CHECK,), "fail"),
    ("2 waived findings of 1 task fail rule 2", (waived("F12"), waived("F3")), "fail"),
    ("1 finding that is waived 2 times is 1 waived finding", (waived("F12"), waived("F12")), "pass"),
    ("a waived finding that no report holds fails rule 2", (waived("F99"),), "fail"),
)


def waiving_facts(folder: Path, events: tuple) -> Facts:
    facts = judged_run(folder)
    write(folder / "ledger/evidence/t1/w1/3-code-sweep-report.md", SWEEP_REPORT)
    facts.spec = {**facts.spec, "phases": []}
    facts.events = [made_event(1, kind="verdict", text=event) for event in events]
    return facts


def check_waiver(folder: Path, case: str, events: tuple, expected: str) -> None:
    result, detail = rule_phases(waiving_facts(folder, events))
    check(case, result == expected, f"{result}: {detail}")


def check_listed_waivers(folder: Path) -> None:
    facts = waiving_facts(folder, (waived("F12"), waived("F1", "")))
    rows = [value for key, value in run_rows(facts) if str(key).startswith("waiver")]
    wanted = [f"T-1 F12, Important: {STYLE_ONLY}", "T-1 F1, Critical: no reason"]
    check("the evidence lists each waiver with its severity and its text", rows == wanted, str(rows))


def made_section(base: str, rule_result: str, verdict: str) -> str:
    rows = f"| rule | result | evidence |\n|---|---|---|\n| 2 each active phase done | {rule_result} | x |"
    run = f"| folder of the raw logs | {base} |"
    return f"## 2026-01-01T00:00:00Z\n\n### 1. Run\n\n{run}\n\n### 10. Pass rules\n\n{rows}\n\nVerdict: {verdict}\n"


def check_change_note(folder: Path) -> None:
    record = folder / "record.md"
    write(record, f"# Fires\n\n{made_section('/run/a', 'fail', 'fail')}\n{made_section('/run/b', 'pass', 'pass')}")
    now_passes = made_section("/run/a", "pass", "pass")
    said = fire.change_note(fire.earlier_section(record, "/run/a"), now_passes)
    wanted = "Old verdict: fail. Changed: rule 2 each active phase done, fail to pass."
    check("a second score names the old verdict and the rule that changed", said == wanted, said)
    none = fire.change_note(fire.earlier_section(record, "/run/c"), now_passes)
    check("a run with no section in the record says so", none == "This record has no earlier section of this run.", none)


def extra_rows(facts: Facts) -> str:
    return " ".join(f"{key} {value}" for key, value in run_rows(facts) if str(key).startswith("extra task"))


def judged_workflow(folder: Path, tasks: tuple, events: tuple) -> tuple:
    facts = judged_run(folder, tasks=list(tasks), events=list(events))
    return (*rule_workflow(facts), extra_rows(facts))


def meets(found: tuple, expected: str, listed: str) -> bool:
    result, _, rows = found
    said = listed in rows if listed else not rows or expected == "fail"
    return result == expected and said


def check_rule_workflow(folder: Path, case: str, expected: str, tasks: tuple, events: tuple, listed: str) -> None:
    check_judged(case, judged_workflow(folder, tasks, events), expected, listed)


def check_judged(case: str, found: tuple, expected: str, listed: str) -> None:
    check(case, meets(found, expected, listed), repr(found))


def check_extra_task_is_no_phase(folder: Path) -> None:
    facts = judged_run(folder, tasks=[made_task(2, ticket=WHY)], events=[made_event(2)])
    for phase in facts.spec["phases"]:
        phase["primary"] = "sonnet" if phase["active"] else None
    result, detail = rule_phases(facts)
    check("an extra task never stands in for a phase", result == "fail" and "phase 06 has no task" in detail, detail)


def check_written_named() -> None:
    old = "## 2026-01-01T00:00:00Z\n\n### 1. Run\n"
    found = (written_named(old), written_named(f"{old}\n{NAMED_LINE} yes\n"))
    check("a record without the named line says no", found == ("no", "yes"), str(found))


ASKED = {"answers": {"size": "small", "cause_known": "no"}, "asks": {"size": SIZE_QUESTION}}
NAMING = (SIZE_QUESTION, f"2. {SIZE_QUESTION}", "What is the `size`?", "Is cause_known right? I set it to no?")
NOT_NAMING = (EXTRA_QUESTION, "Is the file size limit fine?", "Do you know which resize module to load?")


def check_intake_names() -> None:
    missed = [line for line in NAMING if not named_inputs(line, ASKED)]
    check("a question that names an intake input is known", not missed, str(missed))
    taken = [line for line in NOT_NAMING if named_inputs(line, ASKED)]
    check("a question about something else names no intake input", not taken, str(taken))


def quota_cli(folder: Path, quota: dict) -> Cli:
    write(folder / "quota.json", json.dumps(quota))
    given = {"HORCH_STATE_DIR": "state", "HORCH_LEDGER_DB": "ledger.sqlite3", "HORCH_QUOTA_FILE": "quota.json"}
    env = {key: str(folder / name) for key, name in given.items()}
    roster = {"HORCH_TEAMMATES_DIR": str(ROOT / "teammates"), "HORCH_PROJECT_DIR": str(folder), "HOME": str(folder)}
    quiet = {"HORCH_NO_UPDATE": "1", "HORCH_NO_SELF_CHECK": "1", "PATH": os.environ["PATH"]}
    return Cli(ROOT / "target/debug/horch", {**env, **roster, **quiet})


def quota_spec(persona: str) -> dict:
    idle = {"id": "02", "active": False, "primary": "sonnet"}
    return {"phases": [{"id": "01", "active": True, "primary": persona}, idle]}


QUOTA_CASES = (
    ("a roomy Claude pool lets a fire start", "sonnet", roomy_quota(), ()),
    ("a pace above the limit holds a fire", "sonnet",
     quota_of(claude=window(0.5, 6)), ("pace 3.5x", "7d used 50%", "3x")),
    ("a use that moves a task to another pool holds a fire", "sonnet",
     quota_of(claude=window(0.9, 3), codex=window(0.1, 6)), ("SUBSTITUTED", "7d used 90%")),
    ("a tight pool with no better fallback lets a fire start", "sonnet", quota_of(claude=window(0.9, 3)), ()),
    ("a full Claude pool holds a fire", "sonnet", quota_of(claude=window(0.99, 3)), ("7d used 99%",)),
    ("a task of another pool does not look at the Claude pool", "codex-terra",
     quota_of(claude=window(0.99, 3), codex=window(0.1, 3)), ()),
)


def check_claude_hold(folder: Path, case: str, persona: str, quota: dict, said: tuple) -> None:
    found = claude_hold(quota_cli(folder, quota), quota_spec(persona), 3)
    ok = all(part in found for part in said) if said else not found
    check(case, ok, repr(found))


def check_no_pace_holds_a_fire(folder: Path) -> None:
    new_week = quota_of(claude=window(0.5, 6.99))
    found = claude_hold(quota_cli(folder, new_week), quota_spec("sonnet"), runfolder.PACE_LIMIT)
    check("the pace limit of a fire holds no fire at the start of a week", not found, found)


def check_numbered(base: Path, name: str, cases: tuple, check_one) -> None:
    folders = [base / f"{name}-{number}" for number in range(len(cases))]
    pairs = zip(folders, cases)
    for folder, case in pairs:
        check_one(folder, *case)


def check_review_verdicts(base: Path) -> None:
    check_rule_outputs(base / "outputs")
    check_accepting_words()
    check_bundled_verdicts(base / "bundled")


def check_run_rules(base: Path) -> None:
    check_numbered(base, "quota", QUOTA_CASES, check_claude_hold)
    check_no_pace_holds_a_fire(base / "pace")
    check_numbered(base, "workflow", WORKFLOW_CASES, check_rule_workflow)
    check_extra_task_is_no_phase(base / "no-phase")
    check_review_verdicts(base)
    for number, question in enumerate(QUESTION_CASES):
        check_rule_question(base / f"question-{number}", *question)
    check_declared_artifact()
    check_answers_in_paths()


def check_gate_rules(base: Path) -> None:
    check_fan_out_gate_rows()
    check_numbered(base, "team", TEAM_CASES, check_team)
    check_numbered(base, "waiver", WAIVER_CASES, check_waiver)
    check_listed_waivers(base / "listed-waivers")
    check_change_note(base / "change-note")
    check_spec_keeps_team()
    check_releases(base)


def check_player_rules(base: Path) -> None:
    check_intake_cases(base)
    check_questions(base)
    check_waiting_cases(base)
    check_newest_hold(base / "newest-hold")
    check_poll_cases(base)


def check_rules(base: Path) -> None:
    check_written_named()
    check_intake_names()
    check_run_rules(base)
    check_gate_rules(base)
    check_player_rules(base)


def live_worker(number: int) -> dict:
    ran = {"kind": "worker", "status": "working", "agent_pid": number}
    return {"worker_id": f"w{number}", "task_id": f"t{number}", **ran}


def mail_of(actor: str, kind: str) -> dict:
    return {"actor": actor, "kind": kind, "mail_id": "m1", "at": at(1), "worker_id": "w1"}


BLOCKED = mail_of("worker", "blocked")
ANSWERED = mail_of("orchestrator", "answered")
WORKING_CASES = (
    ("a run with a live worker at its task is at work", True, ((1,), "running", ())),
    ("a run whose only live worker sent BLOCKED is not at work", False, ((1,), "running", (BLOCKED,))),
    ("an open question of the only live worker stops the work", False, ((1,), "running", (mail_of("worker", "question"),))),
    ("an answered question is work again", True, ((1,), "running", (BLOCKED, ANSWERED))),
    ("a second worker with no question keeps the run at work", True, ((1, 2), "running", (BLOCKED,))),
    ("a landing is work beside a worker that waits", True, ((1,), "landing", (BLOCKED,))),
)


def working_ledger(folder: Path, numbers: tuple, status: str, events: tuple) -> Ledger:
    tasks = [made_task(number, status=status) for number in numbers]
    tables = {"tasks": tasks, "workers": [live_worker(number) for number in numbers], "events": list(events)}
    ledger_of(folder / "ledger.sqlite3", tables)
    return Ledger(folder / "ledger.sqlite3")


def check_working(folder: Path, case: str, expected: bool, ran: tuple) -> None:
    found = bool(working_ledger(folder, *ran).at_work())
    check(case, found == expected, str(found))


def check_blocked_program(folder: Path) -> None:
    said = {"actor": "worker", "kind": "progress", "at": at(2), "text": "waiting: the build"}
    events = (BLOCKED, *({**said, "worker_id": f"w{number}"} for number in (1, 2)))
    ledger = working_ledger(folder, (1, 2), "running", events)
    found = Player.waiting_workers(SimpleNamespace(ledger=ledger))
    check("the program of a worker that waits for the operator is not awaited", found == [2], str(found))


CLAUDE_TABLE = """
1451 1 1451 Ss+ /run/bin/horch worker qa-engineer-2
4175 1451 1451 R+ claude --mcp-config {}
4534 4175 1451 S+ /run/bin/horch browser mcp playwright
5352 4534 5352 Ss npm exec
6034 5352 5352 S node /npx/playwright-mcp
7001 4175 7001 Ss /bin/zsh -c source /run/snap.sh && eval 'sleep 600' < /dev/null && pwd -P >| /run/cwd
"""
CODEX_TABLE = """
51303 51198 51100 S codex app-server
51741 51303 51741 Ss /bin/zsh -lc sleep 31; true
51841 51741 51741 S sleep 31
51747 51303 51747 Ss+ /bin/zsh -lc sleep 32; true
51888 51747 51747 S+ sleep 32
51753 51303 51753 S /bin/sleep 41
"""
CODEX_COMMANDS = ["/bin/zsh -lc sleep 31; true", "/bin/zsh -lc sleep 32; true"]
TABLE_CASES = (
    ("npm exec of an MCP helper is no running command", CLAUDE_TABLE, 4175, ["sleep 600"]),
    ("a Codex MCP server, which leads no session, is no running command", CODEX_TABLE, 51303, CODEX_COMMANDS),
)


def check_process_table(folder: Path, case: str, table: str, agent: int, expected: list) -> None:
    rows = [line.split(None, 4) for line in table.strip().splitlines()]
    with mock.patch.object(host, "process_table", return_value=rows):
        found = host.running_commands(agent)
    check(case, found == expected, str(found))


def check_waiting_cases(base: Path) -> None:
    check_numbered(base, "working", WORKING_CASES, check_working)
    check_blocked_program(base / "blocked-program")
    check_numbered(base, "table", TABLE_CASES, check_process_table)


def read_numbers(log: Path) -> list:
    return [entry["n"] for entry in jsonl(log)]


def check_grown_transcript(folder: Path) -> None:
    log = folder / "s.jsonl"
    write(log, '{"n": 1}\n{"n": 2}\n{"n":')
    first = read_numbers(log)
    append_text(log, ' 3}\n{"n": 4}\n')
    with mock.patch.object(ledger_file, "parsed", wraps=ledger_file.parsed) as parsing:
        grown = read_numbers(log)
    check("a line written in 2 parts is read when it is whole", (first, grown) == ([1, 2], [1, 2, 3, 4]), str((first, grown)))
    check("a transcript read again parses only its new lines", parsing.call_count == 2, str(parsing.call_count))


def check_shorter_transcript(folder: Path) -> None:
    log = folder / "s.jsonl"
    write(log, '{"n": 1}\n{"n": 2}\n')
    read_numbers(log)
    write(log, '{"n": 5}\n')
    short = read_numbers(log)
    check("a file that got shorter is read from its start", short == [5], str(short))


def check_found_transcript(folder: Path) -> None:
    held = folder / "projects/a/lead-session.jsonl"
    write(held, "{}\n")
    searched = []
    original = Path.glob

    def counted(path: Path, pattern: str, **options):
        searched.extend([pattern] if pattern.startswith("projects/") else [])
        return original(path, pattern, **options)

    with mock.patch.object(Path, "glob", counted):
        first = player_file.session_files(folder, {"lead-session"})
        again = player_file.session_files(folder, {"lead-session"})
    found = (first, again, len(searched))
    check("a found transcript is not searched again", found == ({held}, {held}, 1), str(found))


def check_searched_sessions(folder: Path) -> None:
    workers = [{"session_id": "a", "harness": "claude"}, {"session_id": "b", "harness": "codex"}, {"session_id": None}]
    found = player_file.claude_sessions(workers)
    check("only a Claude worker has a transcript to search for", found == {"a"}, str(found))


def end_line(fired: dict) -> str:
    job = SimpleNamespace(args=SimpleNamespace(workflow=WORKFLOW))
    said = io.StringIO()
    with mock.patch.object(fire, "evidence_file", return_value="result.md"), contextlib.redirect_stdout(said):
        fire.announce(job, Path("/run"), {"outcome": "settled", **fired}, "Verdict: pass")
    return said.getvalue().strip()


def check_end_line() -> None:
    shown, taken_over = end_line({"limit": 600.0}), end_line({})
    check("the end of a fire shows the limit that it had", "; limit 600 minutes; raw logs in /run" in shown, shown)
    check("a fire with no saved limit shows none", "limit" not in taken_over, taken_over)


def check_poll_cases(base: Path) -> None:
    check_end_line()
    check_grown_transcript(base / "grown-transcript")
    check_shorter_transcript(base / "shorter-transcript")
    check_found_transcript(base / "found-transcript")
    check_searched_sessions(base / "searched-sessions")


HOLD_TABLES = """
CREATE TABLE task_waits (task_id TEXT, reason TEXT, sub_reason TEXT, cause_ref TEXT, started_at TEXT, ended_at TEXT);
CREATE TABLE workers (kind TEXT, status TEXT, task_id TEXT, spawned_at TEXT);
"""
HOLD_CAUSE = "operator: Waits for the operator: approve a limit of 1 MiB for the text of all notes together"
OLD_QUESTION = "Is the token fine?"


def made_hold(started: int, cause: str, ended=None) -> dict:
    held = {"task_id": "t2", "reason": "held", "sub_reason": "operator_hold", "cause_ref": cause}
    return {**held, "started_at": at(started), "ended_at": ended}


def holding_player(folder: Path, holds: list) -> Player:
    player = gate_player(folder, [], asked="")
    ledger = sqlite3.connect(folder / "ledger/ledger.sqlite3")
    ledger.executescript(HOLD_TABLES)
    insert_rows(ledger, "task_waits", holds)
    ledger.commit()
    ledger.close()
    player.memory.awaited, player.memory.limit = OLD_QUESTION, 300
    player.host = SimpleNamespace(pane="p1", screen="".format)
    return player


def ended_words(folder: Path, holds: list, ending: str) -> tuple:
    words = holding_player(folder, holds).unsettled_outcome(ending)
    return words, [row.get("question") for row in jsonl(folder / "operator.jsonl")]


NEWEST = f"T-2 waits on an operator hold since {at(20)}: {HOLD_CAUSE.removeprefix('operator: ')}"
HOLDS = (("older", 10), (None, 20), ("released", 30))


def three_holds() -> list:
    ended = {"released": at(31)}
    return [made_hold(started, f"operator: {name}" if name else HOLD_CAUSE, ended.get(name)) for name, started in HOLDS]


HOLD_CASES = (
    ("a fire that waits on a hold names the newest open hold", "unanswered question",
     (f"unanswered question: {NEWEST}", [NEWEST])),
    ("a fire that stands still on a hold names it too", "no progress",
     (f"no progress for 300 s, last question: {NEWEST}", [NEWEST])),
    ("a fire at its time limit names the hold", "", (f"time limit: {NEWEST}", [NEWEST])),
)


def check_hold(folder: Path, case: str, ending: str, wanted: tuple) -> None:
    found = ended_words(folder, three_holds(), ending)
    check(case, found == wanted, str(found))


def check_newest_hold(folder: Path) -> None:
    check_numbered(folder, "hold", HOLD_CASES, check_hold)
    free = ended_words(folder / "free", [], "unanswered question")
    check("with no hold, the unanswered question is named", free == ("unanswered question", [OLD_QUESTION]), str(free))


def check_short_cases(base: Path) -> None:
    check_rules(base / "rules")
    check_places(base)
    check_hung_cleanup(base)
    check_refusals(base)
    check_no_long_waits(base)


def check_in_two_lanes(base: Path) -> Case:
    foreign = idle_process(str(base / "other-fleet"))
    cleanup = contextlib.ExitStack()
    cleanup.callback(stop_process, foreign)
    fires = functools.partial(check_fires, base, foreign)
    short = functools.partial(check_short_cases, base)
    with cleanup:
        full, _ = both_at_once(fires, short)
    return full


def run_cases(base: Path) -> None:
    make_fixtures(base)
    check_every_slot_at_once(base)
    full = check_in_two_lanes(base)
    if full.base:
        check_evidence_of(full, base / "fixtures")


def check_evidence_of(full: Case, fixtures: Path) -> None:
    check_verify(full, fixtures)
    check_score_again(full)
    check_score_refused(full)


def main() -> int:
    started = time.monotonic()
    base = Path.home() / ".local/state" / f"hwfst-{secrets.token_hex(3)}"
    base.mkdir(parents=True, mode=0o700)
    with nothing_left_running(base):
        run_cases(base)
    print(f"self-test: {len(failures)} failures in {time.monotonic() - started:.0f} s")
    if failures:
        print(f"kept: {base}")
        return 1
    shutil.rmtree(base, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
