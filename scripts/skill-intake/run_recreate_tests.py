#!/usr/bin/env python3
from __future__ import annotations

import argparse
import fnmatch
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
RAN = re.compile(r"^Ran (\d+) tests? in ", re.MULTILINE)
SLOWEST = 15


@dataclass
class Outcome:
    name: str
    seconds: float
    tests: int
    reason: str
    output: str


class Groups:
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.live: set[int] = set()
        self.stopped = False

    def add(self, pid: int) -> None:
        with self.lock:
            self.live.add(pid)
            if self.stopped:
                kill_group(pid)

    def remove(self, pid: int) -> None:
        with self.lock:
            self.live.discard(pid)

    def stop(self) -> None:
        with self.lock:
            self.stopped = True
            for pid in self.live:
                kill_group(pid)


def kill_group(pid: int) -> None:
    try:
        os.killpg(pid, signal.SIGKILL)
    except (ProcessLookupError, PermissionError):
        pass


def test_files(start: Path, pattern: str) -> list[str]:
    names: set[str] = set()
    for folder, dirs, files in os.walk(start):
        dirs[:] = sorted(d for d in dirs if (Path(folder) / d / "__init__.py").is_file())
        names.update(f for f in files if MODULE_NAME.match(f) and fnmatch.fnmatch(f, pattern))
    return sorted(names)


def verdict(code: int | None, tests: int, timeout: float) -> str:
    if code is None:
        return f"time limit {timeout:g} s"
    if code < 0:
        return f"signal {signal.Signals(-code).name}"
    if code != 0 or tests == 0:
        return f"exit {code}" + (", 0 tests" if tests == 0 else "")
    return ""


def run_file(name: str, start: Path, work: Path, timeout: float, groups: Groups) -> Outcome:
    tmp = work / "tmp"
    tmp.mkdir(parents=True)
    log = work / "output.log"
    env = dict(os.environ, TMPDIR=str(tmp))
    argv = [sys.executable, "-B", "-m", "unittest", "discover", "-s", str(start), "-p", name]
    began = time.monotonic()
    with log.open("wb") as out:
        proc = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT, env=env, start_new_session=True)
        groups.add(proc.pid)
        try:
            code: int | None = proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            code = None
        kill_group(proc.pid)
        groups.remove(proc.pid)
        proc.wait()
    seconds = time.monotonic() - began
    output = log.read_text(errors="replace")
    counts = RAN.findall(output)
    tests = int(counts[-1]) if counts else 0
    return Outcome(name, seconds, tests, verdict(code, tests, timeout), output)


def run_all(names: list[str], start: Path, jobs: int, timeout: float, base: Path) -> list[Outcome]:
    groups = Groups()
    outcomes: list[Outcome] = []
    pool = ThreadPoolExecutor(max_workers=jobs)
    try:
        futures = [pool.submit(run_file, n, start, base / n, timeout, groups) for n in names]
        for future in as_completed(futures):
            outcome = future.result()
            outcomes.append(outcome)
            state = f"FAIL {outcome.name} ({outcome.reason})" if outcome.reason else f"PASS {outcome.name}"
            print(f"{state} {outcome.tests} tests {outcome.seconds:.1f} s", flush=True)
    finally:
        pool.shutdown(wait=False, cancel_futures=True)
        groups.stop()
        pool.shutdown(wait=True)
    return outcomes


def report(outcomes: list[Outcome], jobs: int, seconds: float) -> bool:
    failed = sorted((o for o in outcomes if o.reason), key=lambda o: o.name)
    for o in failed:
        print(f"\n===== {o.name} ({o.reason}): full output =====\n{o.output}", flush=True)
    print("\nSlowest files:")
    for o in sorted(outcomes, key=lambda o: -o.seconds)[:SLOWEST]:
        print(f"  {o.seconds:7.1f} s {o.name}")
    total = sum(o.tests for o in outcomes)
    status = "FAIL" if failed else "PASS"
    print(f"RESULT: {status} {len(outcomes)} files, {total} tests, {seconds:.1f} s, jobs {jobs}", flush=True)
    return not failed


def main() -> int:
    parser = argparse.ArgumentParser(description="Run each test file of the app-recreate suite in its own process.")
    parser.add_argument("--start", type=Path, default=DEFAULT_START)
    parser.add_argument("--pattern", default="test_*.py")
    parser.add_argument("--jobs", type=int, default=os.cpu_count() or 1)
    parser.add_argument("--timeout", type=float, default=900.0, help="seconds per file")
    args = parser.parse_args()
    if args.jobs < 1 or args.timeout <= 0:
        parser.error("--jobs and --timeout must be positive")
    start = args.start.resolve()
    names = test_files(start, args.pattern)
    if not names:
        print(f"RESULT: FAIL no file in {start} matches {args.pattern}")
        return 1
    began = time.monotonic()
    base = Path(tempfile.mkdtemp(prefix="recreate-tests-"))
    try:
        outcomes = run_all(names, start, args.jobs, args.timeout, base)
    finally:
        shutil.rmtree(base, ignore_errors=True)
    return 0 if report(outcomes, args.jobs, time.monotonic() - began) else 1


if __name__ == "__main__":
    sys.exit(main())
