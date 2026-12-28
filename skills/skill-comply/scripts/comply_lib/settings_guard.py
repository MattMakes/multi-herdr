import json
import os
import time
from pathlib import Path

from comply_lib.text import catching, explaining, require, system_reason

COPY_NAME = "claude-settings.copy.json"
LOOKS = 5
PAUSE_SECONDS = 0.2
LEAST_SHARE = 0.5
UNUSABLE = "{}: the settings of Claude Code are absent, empty or damaged. No subject started"
LOST = (
    "{settings}: the settings of Claude Code lost data during the runs. All runs stop. Keys lost: {keys}. Size: {before} bytes before, {after} now. "
    "The file as it was before the runs is in {copy}. This script restores nothing: tell the operator"
)


class SettingsGuard:
    def __init__(self, folder):
        self.path = Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home()) / ".claude.json"
        self.copy = folder / COPY_NAME

    def start(self):
        if self.copy.exists():
            self.finish()
        content = read_bytes(self.path)
        require(top_keys(content), UNUSABLE.format(self.path))
        explaining(OSError, self.copy, system_reason)(write_private)(self.copy, content)

    def check(self):
        before = self.copy.read_bytes()
        looks = (self.look(number) for number in range(LOOKS))
        found = next((now for now in looks if is_whole(before, now)), None)
        now = read_bytes(self.path) if found is None else found
        lost = ", ".join(sorted(top_keys(before) - top_keys(now))) or "none"
        require(found is not None, LOST.format(settings=self.path, keys=lost, before=len(before), after=len(now), copy=self.copy))

    def look(self, number):
        if number:
            time.sleep(PAUSE_SECONDS)
        return read_bytes(self.path)

    def finish(self):
        self.check()
        self.copy.unlink()


def is_whole(before, now):
    return top_keys(before) <= top_keys(now) and len(now) >= len(before) * LEAST_SHARE


def read_bytes(path):
    return catching(OSError)(path.read_bytes)() or b""


def top_keys(content):
    data = catching(ValueError)(json.loads)(content)
    return set(data) if isinstance(data, dict) else set()


def write_private(path, content):
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as file:
        file.write(content)
