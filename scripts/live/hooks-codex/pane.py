"""Run a command in a pty until the screen shows an ending.

    pane.py <raw output file> <command> [argument ...]

It prints the screen as text. When the folder of the output file has the file
expected-runs, it then also waits until the hook run log has that many lines.
"""

import contextlib
import fcntl
import os
import pathlib
import pty
import re
import select
import signal
import struct
import sys
import termios
import time

ENDINGS = ("FAKE MODEL ANSWER", "Trust all and continue")
CURSOR_QUESTION, CURSOR_ANSWER = b"\x1b[6n", b"\x1b[%d;1R"
DEVICE_QUESTION, DEVICE_ANSWER = b"\x1b[c", b"\x1b[?1;2c"
CONTROL = re.compile(r"\x1b\[[0-9;?<>=]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b.|[\x00-\x09\x0b-\x1f]")
WAIT_SECS = 40


def main():
    raw_file, *command = sys.argv[1:]
    pid, terminal = start(command)
    raw = read_until_ending(terminal, pathlib.Path(raw_file).parent)
    with open(raw_file, "wb") as out:
        out.write(raw)
    print(plain(raw))
    stop(pid, terminal)


def start(command):
    pid, terminal = pty.fork()
    if pid == 0:
        os.execvp(command[0], command)
    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 400, 0, 0))
    return pid, terminal


def stop(pid, terminal):
    with contextlib.suppress(OSError):
        os.killpg(pid, signal.SIGKILL)
    os.close(terminal)
    os.waitpid(pid, 0)


def read_until_ending(terminal, world):
    raw = b""
    chunk = b""
    end = time.monotonic() + WAIT_SECS
    while chunk is not None and time.monotonic() < end:
        raw += chunk
        chunk = read_chunk(terminal, raw, world)
    return raw


def read_chunk(terminal, raw, world):
    ready, _, _ = select.select([terminal], [], [], 0.2)
    chunk = None if shows_ending(raw) and hooks_ran(world) else b""
    if ready:
        chunk = read_or_none(terminal)
    answer_questions(terminal, chunk or b"", raw)
    return chunk


def read_or_none(terminal):
    chunk = None
    with contextlib.suppress(OSError):
        chunk = os.read(terminal, 65536)
    return chunk


def shows_ending(raw):
    screen = plain(raw)
    return any(ending in screen for ending in ENDINGS)


def hooks_ran(world):
    expected = world / "expected-runs"
    logs = world.glob("state/telemetry/hook-runs-*.jsonl")
    lines = sum(len(log.read_text().splitlines()) for log in logs)
    return not expected.exists() or lines >= int(expected.read_text())


def answer_questions(terminal, chunk, raw):
    row = (raw + chunk).count(b"\n") + 1
    known = {CURSOR_QUESTION: CURSOR_ANSWER % row, DEVICE_QUESTION: DEVICE_ANSWER}
    answers = b"".join(answer for question, answer in known.items() if question in chunk)
    if answers:
        os.write(terminal, answers)


def plain(raw):
    return CONTROL.sub(" ", raw.decode("utf-8", "replace"))


main()
