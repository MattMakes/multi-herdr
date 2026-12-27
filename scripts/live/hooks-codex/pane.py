import fcntl
import os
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
    raw_file, folder, *command = sys.argv[1:]
    pid, terminal = pty.fork()
    if pid == 0:
        os.chdir(folder)
        os.execvp(command[0], command)
    fcntl.ioctl(terminal, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 400, 0, 0))
    raw = read_until_ending(terminal)
    with open(raw_file, "wb") as out:
        out.write(raw)
    print(plain(raw))
    if os.waitpid(pid, os.WNOHANG) == (0, 0):
        os.killpg(pid, signal.SIGKILL)
        os.waitpid(pid, 0)
    os.close(terminal)


def read_until_ending(terminal):
    raw = b""
    end = time.monotonic() + WAIT_SECS
    while time.monotonic() < end:
        ready, _, _ = select.select([terminal], [], [], 0.2)
        if not ready:
            if any(ending in plain(raw) for ending in ENDINGS):
                break
            continue
        try:
            chunk = os.read(terminal, 65536)
        except OSError:
            break
        raw += chunk
        if CURSOR_QUESTION in chunk:
            os.write(terminal, CURSOR_ANSWER % (raw.count(b"\n") + 1))
        if DEVICE_QUESTION in chunk:
            os.write(terminal, DEVICE_ANSWER)
    return raw


def plain(raw):
    return CONTROL.sub(" ", raw.decode("utf-8", "replace"))


main()
