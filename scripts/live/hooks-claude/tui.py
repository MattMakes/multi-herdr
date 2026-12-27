"""Run a command in a pty until the fake model has sent its last reply.

    tui.py <seconds> <done file> <screen file> <command> [argument ...]

Exits 0 when the done file appeared in time, and 1 when it did not.
"""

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

HOOK_GRACE_SECS = 3
ANSWERS = {
    b"\x1b[6n": b"\x1b[1;1R",
    b"\x1b[c": b"\x1b[?1;2c",
    b"\x1b]11;?": b"\x1b]11;rgb:0000/0000/0000\x07",
}


def read_screen(fd, done_file, deadline):
    screen = b""
    end = deadline
    while time.time() < end:
        if end == deadline and os.path.exists(done_file):
            end = min(deadline, time.time() + HOOK_GRACE_SECS)
        if not select.select([fd], [], [], 0.2)[0]:
            continue
        try:
            chunk = os.read(fd, 65536)
        except OSError:
            break
        if not chunk:
            break
        screen += chunk
        for query, answer in ANSWERS.items():
            if query in chunk:
                os.write(fd, answer)
    return screen


def stop(pid):
    for sign in (signal.SIGTERM, signal.SIGKILL):
        try:
            os.killpg(pid, sign)
        except OSError:
            return
        time.sleep(1)


def plain(screen):
    text = re.sub(rb"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)", b"", screen)
    text = re.sub(rb"\x1b\[\d*C", b" ", text)
    text = re.sub(rb"\x1b\[[0-9;?<>=]*[A-Za-z~]|\x1b.", b"", text)
    return text.decode("utf8", "replace").replace("\r", "\n")


def main():
    seconds, done_file, screen_file, *command = sys.argv[1:]
    pid, fd = pty.fork()
    if pid == 0:
        os.execvp(command[0], command)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 50, 160, 0, 0))
    screen = read_screen(fd, done_file, time.time() + float(seconds))
    stop(pid)
    os.close(fd)
    os.waitpid(pid, 0)
    with open(screen_file, "w") as out:
        out.write(plain(screen))
    sys.exit(0 if os.path.exists(done_file) else 1)


main()
