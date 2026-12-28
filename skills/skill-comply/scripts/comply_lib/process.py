import ctypes
import math
import os
import signal
import subprocess
import sys
import tempfile
import threading
import time
from dataclasses import dataclass
from functools import partial
from pathlib import Path

from comply_lib.text import catching, json_object

LOOK_SECONDS = 0.01
READ_SECONDS = 0.2


@dataclass
class Process:
    stdout: str
    stderr: str
    exit_code: int
    timed_out: bool
    seconds: float
    wait_ended: bool = False

    @property
    def has_failed(self):
        return self.exit_code != 0 and not self.wait_ended


class Agent:
    def __init__(self, command, folder, env, content):
        pipe = subprocess.PIPE
        with file_with(content) as prompt:
            self.process = subprocess.Popen(command, cwd=folder, env=env, stdin=prompt, stdout=pipe, stderr=pipe, start_new_session=True)
        self.groups, self.is_over = {self.process.pid}, threading.Event()
        self.watcher = threading.Thread(target=self.watch, daemon=True)
        self.watcher.start()

    def watch(self):
        pauses = iter(partial(self.is_over.wait, LOOK_SECONDS), True)
        for _ in pauses:
            self.look()
        self.look()

    def look(self):
        found = {group for member in descendants(self.process.pid) if (group := catching(ProcessLookupError)(os.getpgid)(member))}
        self.groups = {group for group in self.groups | found if exists(group)}

    def stop(self):
        self.is_over.set()
        self.watcher.join()
        for group in self.groups:
            send(group, signal.SIGKILL)

    def __enter__(self):
        return self

    def __exit__(self, *_error):
        self.stop()

    def run(self, timeout, wait):
        began, answer = time.monotonic(), Answer(wait)
        with self:
            output = self.read(began + timeout, answer)
        is_answered = answer.limit < math.inf
        out, err = (text.decode("utf-8", "replace") for text in output or self.rest())
        return Process(out, err, self.process.returncode, not output and not is_answered, time.monotonic() - began, not output and is_answered)

    def read(self, limit, answer):
        output = self.read_part(answer)
        while not output and time.monotonic() < min(limit, answer.limit):
            output = self.read_part(answer)
        return output

    def read_part(self, answer):
        late = catching(subprocess.TimeoutExpired)
        output = late(self.process.communicate)(timeout=READ_SECONDS)
        answer.read(late.error and late.error.output or b"")
        return output

    def rest(self):
        late = catching(subprocess.TimeoutExpired)
        output = late(self.process.communicate)(timeout=10)
        return output or (late.error.output or b"", late.error.stderr or b"")


def file_with(content):
    file = tempfile.TemporaryFile()
    file.write(content)
    file.seek(0)
    return file


def descendants(leader):
    found = [leader]
    for member in found:
        found += children(member)
    return found


def children(parent):
    return children_on_mac(parent) if sys.platform == "darwin" else children_on_linux(parent)


def children_on_mac(parent):
    room = (ctypes.c_int * 1024)()
    count = ctypes.CDLL(None).proc_listchildpids(parent, room, ctypes.sizeof(room))
    return room[:max(count, 0)]


def children_on_linux(parent):
    lists = Path(f"/proc/{parent}/task").glob("*/children")
    return [int(child) for path in lists for child in (catching(OSError)(path.read_text)() or "").split()]


def send(group, number):
    sending = catching(ProcessLookupError, PermissionError)
    sending(os.killpg)(group, number)
    return sending.error


def exists(group):
    return not isinstance(send(group, 0), ProcessLookupError)


class Answer:
    def __init__(self, wait):
        self.wait, self.place, self.limit = wait, 0, math.inf

    def read(self, output):
        end = output.rfind(b"\n") + 1
        for line in output[self.place:end].splitlines():
            self.follow(json_object(line))
        self.place = max(self.place, end)

    def follow(self, message):
        is_answer = message.get("type") == "result"
        limit = time.monotonic() + self.wait if is_answer else math.inf
        self.limit = limit if is_answer or starts_turn(message) else self.limit


def starts_turn(message):
    is_own_message = message.get("type") == "assistant" and not message.get("parent_tool_use_id")
    return is_own_message or message.get("subtype") == "init"
