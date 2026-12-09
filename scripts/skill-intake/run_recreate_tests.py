#!/usr/bin/env python3
from __future__ import annotations

import argparse
import fnmatch
import functools
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
DEFAULT_START = REPO / "tests" / "skills" / "app-recreate"
MODULE_NAME = re.compile(r"[_a-z]\w*\.py$", re.IGNORECASE)
CREDENTIAL = re.compile(r"(?:^|_)(?:API_?KEY|KEYS?|TOKENS?|SECRETS?|PASSWORD|PASSWD|CREDENTIALS?|AUTH)(?:_|$)", re.IGNORECASE)
RAN = re.compile(r"^Ran (\d+) tests? in ", re.MULTILINE)
SIGNALS = {-s.value: s.name for s in signal.Signals}
SLOWEST = 15
MAX_TIMEOUT = 86400
LOG = "output.log"


@dataclass
class Outcome:
    name: str
    seconds: float
    tests: int
    reason: str
    output: str


class Children:
    def __init__(self, timeout: float) -> None:
        self.timeout = timeout
        self.live: set[int] = set()
        self.stopped = threading.Event()

    def run(self, argv: list[str], work: Path) -> int:
        proc = start_child(argv, work)
        self.live.add(proc.pid)
        timer = threading.Timer(0 if self.stopped.is_set() else self.timeout, kill_group, (proc.pid,))
        timer.start()
        code = proc.wait()
        timer.cancel()
        kill_group(proc.pid)
        self.live.discard(proc.pid)
        return code

    def stop(self) -> None:
        self.stopped.set()
        pids = tuple(self.live)
        for pid in pids:
            kill_group(pid)


def kill_group(pid: int) -> None:
    try:
        os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def package(folder: str, name: str) -> bool:
    return (Path(folder) / name / "__init__.py").is_file()


def test_files(start: Path, pattern: str) -> list[str]:
    names: set[str] = set()
    for folder, dirs, files in os.walk(start):
        dirs[:] = [d for d in dirs if package(folder, d)]
        names.update(f for f in files if MODULE_NAME.match(f) and fnmatch.fnmatch(f, pattern))
    return sorted(names)


def verdict(code: int, tests: int, seconds: float, timeout: float) -> str:
    reasons = [
        (seconds >= timeout, f"time limit {timeout:g} s"),
        (code < 0, f"signal {SIGNALS.get(code, code)}"),
        (code >= 0 and tests == 0, f"exit {code}, 0 tests"),
        (code > 0, f"exit {code}"),
    ]
    return next((text for hit, text in reasons if hit), "")


def unittest_argv(start: Path, name: str) -> list[str]:
    return [sys.executable, "-B", "-m", "unittest", "discover", "-s", str(start), "-p", name]


def credential_name(name: str) -> bool:
    return CREDENTIAL.search(name) is not None


def child_environment(tmp: Path) -> dict[str, str]:
    env = {name: os.environ[name] for name in [n for n in os.environ if not credential_name(n)]}
    env["TMPDIR"] = str(tmp)
    return env


def start_child(argv: list[str], work: Path) -> subprocess.Popen[bytes]:
    tmp = work / "tmp"
    tmp.mkdir(parents=True)
    env = child_environment(tmp)
    with (work / LOG).open("wb") as out:
        return subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT, env=env, start_new_session=True)


def count_tests(output: str) -> int:
    counts = RAN.findall(output)
    return int(counts[-1]) if counts else 0


def judge(name: str, code: int, seconds: float, output: str, timeout: float) -> Outcome:
    tests = count_tests(output)
    return Outcome(name, seconds, tests, verdict(code, tests, seconds, timeout), output)


def read_log(work: Path) -> str:
    return (work / LOG).read_text(errors="replace")


def run_file(name: str, start: Path, base: Path, children: Children) -> Outcome:
    began = time.monotonic()
    code = children.run(unittest_argv(start, name), base / name)
    return judge(name, code, time.monotonic() - began, read_log(base / name), children.timeout)


def announce(outcome: Outcome) -> Outcome:
    state = f"FAIL {outcome.name} ({outcome.reason})" if outcome.reason else f"PASS {outcome.name}"
    print(f"{state} {outcome.tests} tests {outcome.seconds:.1f} s", flush=True)
    return outcome


def close(pool: ThreadPoolExecutor, children: Children) -> None:
    pool.shutdown(wait=False, cancel_futures=True)
    children.stop()
    pool.shutdown(wait=True)


def run_all(names: list[str], jobs: int, job: functools.partial[Outcome], children: Children) -> list[Outcome]:
    pool = ThreadPoolExecutor(max_workers=jobs)
    try:
        futures = [pool.submit(job, name) for name in names]
        return [announce(future.result()) for future in as_completed(futures)]
    finally:
        close(pool, children)


def print_failures(outcomes: list[Outcome]) -> None:
    for o in sorted(outcomes, key=lambda o: o.name):
        print(f"\n===== {o.name} ({o.reason}): full output =====\n{o.output}", flush=True)


def print_slowest(outcomes: list[Outcome]) -> None:
    print("\nSlowest files:")
    for o in sorted(outcomes, key=lambda o: -o.seconds)[:SLOWEST]:
        print(f"  {o.seconds:7.1f} s {o.name}")


def result_line(outcomes: list[Outcome], passed: bool, jobs: int, seconds: float) -> str:
    status = "PASS" if passed else "FAIL"
    total = sum(o.tests for o in outcomes)
    return f"RESULT: {status} {len(outcomes)} files, {total} tests, {seconds:.1f} s, jobs {jobs}"


def report(outcomes: list[Outcome], jobs: int, seconds: float) -> bool:
    failed = [o for o in outcomes if o.reason]
    print_failures(failed)
    print_slowest(outcomes)
    print(result_line(outcomes, not failed, jobs, seconds), flush=True)
    return not failed


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Run each test file of the app-recreate suite in its own process.")
    parser.add_argument("--start", type=Path, default=DEFAULT_START)
    parser.add_argument("--pattern", default="test_*.py")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    parser.add_argument("--timeout", type=float, default=900.0, help="seconds per file")
    args = parser.parse_args()
    if args.jobs < 1 or not 0 < args.timeout <= MAX_TIMEOUT:
        parser.error(f"--jobs must be positive and --timeout must be above 0 and at most {MAX_TIMEOUT} s")
    return args


def terminate(signum: int, frame: object) -> None:
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    raise SystemExit(128 + signum)


def run_suite(names: list[str], args: argparse.Namespace) -> list[Outcome]:
    base = Path(tempfile.mkdtemp(prefix="recreate-tests-"))
    children = Children(args.timeout)
    job = functools.partial(run_file, start=args.start.resolve(), base=base, children=children)
    try:
        return run_all(names, args.jobs, job, children)
    finally:
        shutil.rmtree(base, ignore_errors=True)


def main() -> int:
    args = parse_args()
    signal.signal(signal.SIGTERM, terminate)
    names =test_files(args.start.resolve(), args.pattern)
    if not names:
        print(f"RESULT: FAIL no file in {args.start} matches {args.pattern}")
        return 1
    began = time.monotonic()
    outcomes = run_suite(names, args)
    return 0 if report(outcomes, args.jobs, time.monotonic() - began) else 1


if __name__ == "__main__":
    sys.exit(main())
