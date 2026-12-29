import contextlib
import json
import os
import re
import secrets
import shutil
import signal
import subprocess
import sys
from pathlib import Path

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "workflow")]

import selftest
from fire import DEFAULT_LIMIT_MINUTES
from host import environments, wait_until
from ledger import jsonl
from recall import recall
from selftest import ANSWERING_TURN, EARLIER_TURN, HELD_QUESTION, NAMED_REPLY, REWORDED, WORKFLOW, Case, at
from selftest import change_plan, check, failures, finished, gate_player, make_fixture, runs_of, said, write

GATE = "Approve docs/stub/late.md and docs/stub/interviews/after-kill.md?"
AFTER_KILL = "docs/stub/interviews/after-kill.md"
KILL_WAIT_SECS = 240
STOP_WAIT_SECS = 30
OLD_LIMIT, NEW_LIMIT, THIRD_LIMIT = (str(DEFAULT_LIMIT_MINUTES + extra) for extra in range(3))
CI_JOB_WITHOUT_BINARIES = "scripts"
STUB_PROGRAMS = [selftest.ROOT / "target/debug" / name for name in ("horch", "fake-herdr")]
ASKED = EARLIER_TURN + ANSWERING_TURN
ANSWERED = ASKED + [said(25, "user", NAMED_REPLY), said(26, "assistant", "I go on.")]
GATE_ENTRY = {"kind": "gate", "task": "T-2", "question": HELD_QUESTION, "text": "yes", "delivered": True}
QUESTION_ENTRY = {"kind": "unnamed-question", "text": REWORDED}
MEMORY_CASES = (
    ("an open gate is answered after a takeover", ASKED, [], [NAMED_REPLY], ["gate-question", "gate"]),
    ("a gate in the log is not answered again", ANSWERED, [GATE_ENTRY], [], ["gate"]),
    ("a gate reply that was typed and not logged is logged and not typed again", ANSWERED, [], [], ["gate"]),
    ("a question in the log is not logged again", ASKED, [QUESTION_ENTRY, GATE_ENTRY], [], ["unnamed-question", "gate"]),
)


def main() -> int:
    base = Path.home() / ".local/state" / f"hwfst-{secrets.token_hex(3)}"
    base.mkdir(parents=True, mode=0o700)
    try:
        for number, case in enumerate(MEMORY_CASES):
            check_memory(base / f"memory-{number}", *case)
        check_with_the_stub(base)
    finally:
        clean_up(base)
    print(f"resume test: {len(failures)} failures")
    return 1 if failures else 0


def clean_up(base: Path) -> None:
    wait_until(lambda: stop_started(base), STOP_WAIT_SECS, 0.2)
    shutil.rmtree(base, ignore_errors=True)


def stop_started(base: Path) -> bool:
    marks = (f" HOME={base}/", f" HORCH_STATE_DIR={base}/")
    started = [pid for pid, env in environments().items() if any(mark in env for mark in marks)]
    for pid in started:
        with contextlib.suppress(ProcessLookupError):
            os.kill(pid, signal.SIGKILL)
    return not started


def check_with_the_stub(base: Path) -> None:
    absent = [str(program) for program in STUB_PROGRAMS if not program.is_file()]
    unbuilt = f"{', '.join(absent)} is absent"
    if absent and os.environ.get("GITHUB_JOB") == CI_JOB_WITHOUT_BINARIES:
        print(f"SKIP the fire with the stub: {unbuilt}, and the CI job {CI_JOB_WITHOUT_BINARIES} builds no binaries")
        return
    check("the programs of the stub are built", not absent, f"{unbuilt}; run cargo build --workspace --bins")
    if not absent:
        make_fixture(base / "fixtures", "stub")
        check_killed_between_two_gates(two_gate_case(base))


def check_memory(folder: Path, name: str, transcript: list, log: list, sent: list, logged: list) -> None:
    player = gate_player(folder, transcript)
    write(folder / "operator.jsonl", "".join(f"{json.dumps({'time': at(30), **entry})}\n" for entry in log))
    recall(player)
    player.hear_orchestrator()
    player.answer_waiting()
    found = [entry["kind"] for entry in jsonl(folder / "operator.jsonl")]
    check(name, player.host.sent == sent and found == logged, f"typed {player.host.sent}, logged {found}")


def two_gate_case(base: Path) -> Case:
    case = change_plan(Case(base, "r", "no"), "no")
    plan = json.loads((case.folder / "plan.json").read_text())
    plan["phases"][1]["gate"] = f"operator: {GATE}"
    write(case.folder / "plan.json", json.dumps(plan))
    spec = json.loads((case.folder / "spec.json").read_text())
    spec["phases"][0].update(skills=[], artifacts=["docs/stub/01.md", "docs/stub/late.md", AFTER_KILL])
    spec["phases"][1]["gate"] = {"ask": GATE}
    write(case.folder / "spec.json", json.dumps(spec))
    return case


def check_killed_between_two_gates(case: Case) -> None:
    killed = case.start(WORKFLOW, "--trial", "--limit", "6")
    wait_until(lambda: killed.poll() is not None or "demo" in kinds(case), KILL_WAIT_SECS, 0.1)
    case.base = runs_of(case)[0]
    refused(case, "a run whose script still lives is refused", "still lives", NEW_LIMIT)
    killed.send_signal(signal.SIGKILL)
    killed.communicate()
    between = "demo" in kinds(case) and "gate" not in kinds(case)
    check("the script is killed after the first gate and before the second", between, str(kinds(case)))
    low = f"is not above the old limit {OLD_LIMIT}"
    refused(case, "a limit that is not above the old limit is refused", low, OLD_LIMIT)
    resumed = start_resume(case, NEW_LIMIT)
    wait_until(lambda: resumed.poll() is not None or "script-replaced" in kinds(case), KILL_WAIT_SECS, 0.1)
    refused(case, "a second new script for 1 run is refused", "still lives", THIRD_LIMIT)
    write(case.base / "project" / AFTER_KILL, "after\n")
    done = finished(resumed)
    case.output = done.stdout
    check_resumed_end(case, done.returncode)
    refused(case, "a run with a fire.json is refused", "the run has ended", NEW_LIMIT)
    (case.base / "fire.json").rename(case.base / "ended.json")
    refused(case, "a run with no process left is refused", "no process of", "999")


def check_resumed_end(case: Case, code: int) -> None:
    shown = selftest.report_of(case)
    seen = kinds(case)
    check("the resumed fire ends with Verdict: pass", code == 0, shown)
    once = {kind: seen.count(kind) for kind in ("request", "answers", "demo", "gate")}
    check("each text is typed 1 time", set(once.values()) == {1}, f"{once}\n{shown}")
    check("the second gate is answered after the takeover", seen.index("gate") > seen.index("script-replaced"), str(seen))
    raised = f"limit raised from {OLD_LIMIT} to {NEW_LIMIT} minutes"
    said = rf"the script was replaced after \d+ minutes, {raised}; no other operator action"
    check("the evidence says that the script was replaced", bool(re.search(said, case.record())), shown)
    check("no process of the run is left", not selftest.processes_of(case), str(selftest.processes_of(case)))
    locks = list(case.folder.glob("scratch/live-workflow-slots/slot-*"))
    check("the slot is free again", not locks, str(locks))


def kinds(case: Case) -> list:
    return [entry["kind"] for run in runs_of(case) for entry in jsonl(run / "operator.jsonl")]


def start_resume(case: Case, limit: str) -> subprocess.Popen:
    command = [sys.executable, str(HERE / "resume.py"), str(case.base), "--limit", limit]
    piped = {"stdout": subprocess.PIPE, "stderr": subprocess.STDOUT, "text": True}
    return subprocess.Popen(command, env=case.env, **piped)


def refused(case: Case, name: str, says: str, limit: str) -> None:
    before = kinds(case)
    done = finished(start_resume(case, limit))
    ok = done.returncode == 1 and done.stdout.startswith("REFUSED") and says in done.stdout
    check(name, ok and kinds(case)[: len(before)] == before, f"exit {done.returncode}: {done.stdout[-1500:]}")


if __name__ == "__main__":
    sys.exit(main())
