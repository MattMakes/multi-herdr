import json
import os
import re
import secrets
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from host import environments

ROOT = Path(__file__).resolve().parents[3]
SCRIPT = ROOT / "scripts/live/workflow.sh"
WORKFLOW = "wf-stub"
SEED = """#!/bin/sh
set -eu
cd "$2"
git init -q -b main
git add .
git -c user.name=seed -c user.email=seed@example.invalid commit -qm seed
"""
VERIFY = """#!/bin/sh
for file in docs/stub/01.md docs/stub/02.md; do
  if [ ! -f "$2/$file" ]; then
    echo "ORACLE made: fail $file is absent"
    exit 1
  fi
done
echo "ORACLE made: pass"
"""
failures = []


def check(case: str, ok: bool, detail: str = "") -> None:
    print(f"{'PASS' if ok else 'FAIL'} {case}" + ("" if ok else f": {detail}"), flush=True)
    if not ok:
        failures.append(case)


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
    operator = oracle / "operator" / WORKFLOW
    write(operator / "replies.txt", "02=yes, build it\n")
    write(operator / "files/02/docs/stub/interviews/one.md", "interview\n")


def spec(fixture: str, demo: str) -> dict:
    wait = 5 if demo == "none" else 120
    ask = "Create a demo video of the changes?"
    phase = {"active": True, "reason": "active", "primary": "sonnet", "fallback": "opus", "skills": [], "step": None}
    return {
        "id": WORKFLOW,
        "fixture": fixture,
        "request": "Make the stub files.",
        "answers": {"size": "small"},
        "demo": demo,
        "toolchain": [],
        "phases": [
            {**phase, "id": "01", "title": "Write", "skills": ["ui-prop-tester"],
             "artifacts": ["docs/stub/01.md", "docs/stub/late.md"], "gate": None},
            {**phase, "id": "02", "title": "Build", "artifacts": ["docs/stub/02.md"],
             "gate": {"ask": "Approve docs/stub/late.md?"}},
            {**phase, "id": "13", "title": "Demo", "artifacts": ["docs/demo/README.md"], "step": "demo",
             "gate": {"ask": ask, "default": "yes", "timeout_s": wait}},
        ],
        "final_review": "02",
        "deliverables": [],
    }


def stub_plan(demo: str, foreign: int) -> dict:
    wait = 5 if demo == "none" else 120
    demo_gate = f"operator (default yes after {wait}s): Create a demo video of the changes?"
    return {
        "workflow": WORKFLOW,
        "late": "docs/stub/late.md",
        "expected": ["docs/stub/late.md", "docs/stub/interviews/one.md"],
        "foreign_pid": foreign,
        "phases": [
            {"id": "01", "owns": "docs/stub/01.md", "after": "", "wave": 1, "gate": "none"},
            {"id": "02", "owns": "docs/stub/02.md", "after": "01", "wave": 2,
             "gate": "operator: Approve docs/stub/late.md?"},
            {"id": "13", "owns": "docs/demo/README.md", "after": "01", "wave": 2, "gate": demo_gate},
        ],
    }


class Case:
    def __init__(self, base: Path, name: str, demo: str, fixture: str = "stub", foreign: int = 0):
        self.folder = base / name
        self.home = self.folder / "h"
        write(self.home / ".gitconfig", "[user]\n\tname = stub\n\temail = stub@example.invalid\n[commit]\n\tgpgsign = false\n")
        write(self.folder / "spec.json", json.dumps(spec(fixture, demo)))
        write(self.folder / "plan.json", json.dumps(stub_plan(demo, foreign)))
        real = Path.home()
        self.env = {
            **os.environ,
            "HOME": str(self.home),
            "CARGO_HOME": os.environ.get("CARGO_HOME") or str(real / ".cargo"),
            "RUSTUP_HOME": os.environ.get("RUSTUP_HOME") or str(real / ".rustup"),
            "LIVE_WORKFLOW_SPEC": str(self.folder / "spec.json"),
            "LIVE_WORKFLOW_FIXTURES": str(base / "fixtures"),
            "LIVE_WORKFLOW_SCRATCH": str(self.folder / "scratch"),
            "LIVE_WORKFLOW_EVIDENCE": str(self.folder / "evidence"),
            "LIVE_WORKFLOW_POLL": "0.5",
            "LIVE_WORKFLOW_QUIET": "3",
            "HORCH_HERDR_BIN": str(ROOT / "target/debug/fake-herdr"),
            "HORCH_CLAUDE_BIN": str(ROOT / "scripts/live/workflow/stub.py"),
            "HORCH_FAKE_LOG": str(self.folder / "fake.log"),
            "HORCH_FAKE_SCENARIO": "exec",
            "CLAUDE_CONFIG_DIR": str(self.home / ".claude"),
            "STUB_PLAN": str(self.folder / "plan.json"),
        }
        self.evidence = self.folder / "evidence/trial.md"
        self.base = None
        self.output = ""

    def script(self, *args: str) -> subprocess.CompletedProcess:
        return subprocess.run(["bash", str(SCRIPT), *args], env=self.env, capture_output=True, text=True, timeout=170)

    def fire(self) -> int:
        done = self.script(WORKFLOW, "--trial", "--limit", "1.5")
        self.output = done.stdout + done.stderr
        found = re.search(r"raw logs in (\S+)", self.output)
        self.base = Path(found[1]) if found else None
        return done.returncode

    def log(self, name: str) -> str:
        path = self.folder / name
        return path.read_text() if path.is_file() else ""

    def operator(self) -> list:
        path = self.base / "operator.jsonl" if self.base else None
        return [json.loads(line) for line in path.read_text().splitlines()] if path and path.is_file() else []

    def kinds(self) -> list:
        return [entry["kind"] for entry in self.operator()]

    def left_processes(self) -> list:
        state = json.loads((self.base / "fire.json").read_text())["state"]
        return [pid for pid, env in environments().items() if f" HORCH_STATE_DIR={state} " in env]


def report_of(case: Case) -> str:
    text = case.evidence.read_text() if case.evidence.is_file() else ""
    return f"{case.output[-2000:]}\n{text[-3000:]}\n{case.log('stub.log')}"


def check_full_fire(case: Case, foreign: subprocess.Popen) -> None:
    code = case.fire()
    check("a fire with a stub ends with Verdict: pass", code == 0, report_of(case))
    if not case.base:
        return
    log = case.log("stub.log")
    check("a question is answered from fire.answers", "answers: My answers to your questions. size: small." in log, log)
    check("demo: yes is answered yes", "demo answer: Yes." in log, log)
    reply = re.search(r"gate answer: (.*) files: (\{.*\})", log)
    check("a gate with no default gets the line of replies.txt", bool(reply) and reply[1] == "yes, build it", log)
    present = json.loads(reply[2]) if reply else {}
    check("the gate is answered only after its file exists", present.get("docs/stub/late.md") is True, log)
    check("a supplied file in a sub-folder is copied first", present.get("docs/stub/interviews/one.md") is True, log)
    seen = [entry["value"] for entry in case.operator() if entry["kind"] == "env"]
    tester = str(ROOT / "target/debug/ui-prop-tester")
    check("each worker sees UI_PROP_TESTER_BIN", bool(seen) and set(seen) == {tester}, str(seen))
    check("a live process of another fleet is not stopped", foreign.poll() is None, "the process ended")
    left = case.left_processes()
    check("no process of the fire is left", not left, str(left))


def verify_fails(case: Case, name: str, text: str, says: str) -> None:
    true_text = case.evidence.read_text()
    case.evidence.write_text(text)
    done = case.script("--verify", WORKFLOW, "--trial")
    case.evidence.write_text(true_text)
    check(name, done.returncode == 1 and says in done.stdout, done.stdout + done.stderr)


def check_verify(case: Case, fixtures: Path) -> None:
    done = case.script("--verify", WORKFLOW, "--trial")
    check("--verify accepts the true evidence", done.returncode == 0, done.stdout + done.stderr)
    true_text = case.evidence.read_text()
    typed = true_text + "\n## 2030-01-01T00:00:00Z\n\nVerdict: pass\n"
    verify_fails(case, "--verify fails on a typed verdict only", typed, "names no run folder")
    changed = re.sub(r"(\| T-1 \| 01 \| sonnet \|) \d+", r"\1 7", true_text)
    verify_fails(case, "--verify fails on a changed row", changed, "Tasks is not equal")
    absent = re.sub(r"(?s)### \d+\. Hooks.*?(?=### )", "", true_text)
    verify_fails(case, "--verify fails on an absent table", absent, "Hooks is absent")
    oracle = fixtures / "stub.oracle/verify.sh"
    oracle.write_text("#!/bin/sh\necho 'ORACLE made: fail planted'\nexit 1\n")
    verify_fails(case, "--verify fails on a failing oracle", true_text, "verify.sh fails")
    oracle.write_text(VERIFY)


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


def check_remote(case: Case) -> None:
    code = case.fire()
    ok = code == 1 and "has a remote" in case.output
    check("a fixture with a remote is refused", ok, f"exit {code}: {case.output}")


def check_third_run(case: Case) -> None:
    slots = case.folder / "scratch/live-workflow-slots"
    for name, held in (("slot-1", "wf-first"), ("slot-2", "wf-second")):
        write(slots / name, json.dumps({"pid": os.getpid(), "id": held}))
    code = case.fire()
    ok = code == 4 and "wf-first" in case.output and "wf-second" in case.output
    check("a third run is refused", ok, f"exit {code}: {case.output}")


def idle_process(state: str) -> subprocess.Popen:
    env = {"HORCH_STATE_DIR": state}
    return subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"], env=env)


def check_marks_are_environment_only(base: Path) -> None:
    mark = f"HORCH_STATE_DIR={base}/probe"
    named = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(30)", mark])
    owner = idle_process(f"{base}/probe")
    time.sleep(0.5)
    found = {pid for pid, env in environments().items() if f" {mark} " in env}
    check("the stop mark matches the environment, not the arguments", found == {owner.pid}, f"{found}")
    for process in (named, owner):
        process.terminate()
        process.wait()


def make_fixtures(base: Path) -> None:
    make_fixture(base / "fixtures", "stub")
    make_fixture(base / "fixtures", "remote", "git remote add origin https://example.invalid/stub.git\n")


def run_cases(base: Path) -> None:
    make_fixtures(base)
    check_marks_are_environment_only(base)
    foreign = idle_process(str(base / "other-fleet"))
    try:
        full = Case(base, "a", "yes", foreign=foreign.pid)
        check_remote(Case(base, "d", "yes", fixture="remote"))
        check_third_run(Case(base, "e", "yes"))
        with ThreadPoolExecutor(2) as pool:
            first = pool.submit(check_full_fire, full, foreign)
            second = pool.submit(check_demo_no, Case(base, "b", "no"))
            first.result()
            second.result()
        check_demo_none(Case(base, "c", "none"))
        if full.base:
            check_verify(full, base / "fixtures")
    finally:
        foreign.terminate()
        foreign.wait()


def main() -> int:
    started = time.monotonic()
    base = Path.home() / ".local/state" / f"hwfst-{secrets.token_hex(3)}"
    base.mkdir(parents=True, mode=0o700)
    run_cases(base)
    print(f"self-test: {len(failures)} failures in {time.monotonic() - started:.0f} s")
    if failures:
        print(f"kept: {base}")
        return 1
    shutil.rmtree(base, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
