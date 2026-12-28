"""Run Claude Code in a pty until it ends a turn.

    tui.py <seconds> <done file> <screen file> <command> [argument ...]

The turn has ended when a transcript in config/projects beside the done file
has a turn_duration entry. Claude writes it after the Stop hooks. A second run
of 1 case needs a config folder with no transcript.

Exits 0 when the done file appeared in time, and 1 when it did not.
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

TURN_END = b'"subtype":"turn_duration"'
AFTER_TURN_SECS = 3
STOP_GRACE_SECS = 1
WINDOW = struct.pack("HHHH", 50, 160, 0, 0)
ANSWERS = {
    b"\x1b[6n": b"\x1b[1;1R",
    b"\x1b[c": b"\x1b[?1;2c",
    b"\x1b]11;?": b"\x1b]11;rgb:0000/0000/0000\x07",
}


def answers_to(chunk):
    return b"".join(answer for query, answer in ANSWERS.items() if query in chunk)


def read_chunk(fd):
    ready, _, _ = select.select([fd], [], [], 0.2)
    chunk = None
    with contextlib.suppress(OSError):
        chunk = os.read(fd, 65536) if ready else b""
    answers = answers_to(chunk or b"")
    if answers:
        os.write(fd, answers)
    return chunk


def turn_ended(case_dir):
    transcripts = case_dir.glob("config/projects/*/*.jsonl")
    return any(TURN_END in transcript.read_bytes() for transcript in transcripts)


def end_time(case_dir, end, deadline):
    first_sight = end == deadline and turn_ended(case_dir)
    return min(deadline, time.time() + AFTER_TURN_SECS) if first_sight else end


def read_screen(fd, case_dir, deadline):
    screen = b""
    chunk = b""
    end = deadline
    while chunk is not None and time.time() < end:
        screen += chunk
        chunk = read_chunk(fd)
        end = end_time(case_dir, end, deadline)
    screen += chunk or b""
    return screen


def stop(pid, fd):
    with contextlib.suppress(OSError):
        os.killpg(pid, signal.SIGTERM)
    time.sleep(STOP_GRACE_SECS)
    with contextlib.suppress(OSError):
        os.killpg(pid, signal.SIGKILL)
    os.close(fd)
    os.waitpid(pid, 0)


def plain(screen):
    text = re.sub(rb"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)", b"", screen)
    text = re.sub(rb"\x1b\[\d*C", b" ", text)
    text = re.sub(rb"\x1b\[[0-9;?<>=]*[A-Za-z~]|\x1b.", b"", text)
    return text.decode("utf8", "replace").replace("\r", "\n")


def start(command):
    pid, fd = pty.fork()
    if pid == 0:
        os.execvp(command[0], command)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, WINDOW)
    return pid, fd


def main():
    seconds, done_file, screen_file, *command = sys.argv[1:]
    pid, fd = start(command)
    screen = read_screen(fd, pathlib.Path(done_file).parent, time.time() + float(seconds))
    stop(pid, fd)
    with open(screen_file, "w") as out:
        out.write(plain(screen))
    sys.exit(0 if os.path.exists(done_file) else 1)


main()
