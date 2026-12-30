import contextlib
import functools
import os
import signal
import subprocess
import sys
from pathlib import Path

import host
from host import environments, wait_until

MARK = "HORCH_SELFTEST"


def nothing_left_running(base: Path) -> contextlib.ExitStack:
    command = [sys.executable, "-B", __file__, str(base)]
    pipes = {"stdin": subprocess.PIPE, "stdout": subprocess.PIPE}
    reaper = subprocess.Popen(command, start_new_session=True, **pipes)
    os.environ[MARK] = str(base)
    cleanup = contextlib.ExitStack()
    cleanup.callback(reaper.communicate)
    return cleanup


def reap_outside_the_process_tree(base: Path) -> int:
    if os.fork():
        return 0
    return reap(base)


def end_processes_of(base: Path) -> None:
    signal_processes_of(base, signal.SIGTERM)
    wait_until(functools.partial(nothing_runs_under, base), host.STOP_WAIT_SECS)
    wait_until(functools.partial(kill_finds_nothing, base), host.STOP_WAIT_SECS)


def nothing_runs_under(base: Path) -> bool:
    return not processes_under(base)


def kill_finds_nothing(base: Path) -> bool:
    return not signal_processes_of(base, signal.SIGKILL)


def signal_processes_of(base: Path, sent: int) -> list:
    found = processes_under(base)
    for pid in found:
        host.signal_process(pid, sent)
    return found


def processes_under(base: Path) -> list:
    marks = (f" {MARK}={base} ", f" HORCH_STATE_DIR={base}/")
    return [pid for pid, env in environments().items() if any(mark in env for mark in marks)]


def reap(base: Path) -> int:
    sys.stdin.read()
    end_processes_of(base)
    return 0


if __name__ == "__main__":
    sys.exit(reap_outside_the_process_tree(Path(sys.argv[1])))
