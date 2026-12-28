import json
import os
import time
from functools import partial
from pathlib import Path

from comply_lib.text import ComplyError, catching, explaining, require, system_reason

COPY_NAME = "claude-settings.copy.json"
PAUSES = (0, 0.2, 0.2, 0.2, 0.2)
LEAST_SHARE = 0.5
UNUSABLE = "{}: the settings of Claude Code are absent, empty or damaged. No subject started"
LOST = (
    "{settings}: the settings of Claude Code lost data during the runs. All runs stop. Keys lost: {keys}. Size: {before} bytes before, {after} now. "
    "The file as it was before the runs is in {copy}. This script restores nothing: tell the operator"
)


class SettingsGuard:
    def __init__(self, folder, stop_runs):
        self.path = Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home()) / ".claude.json"
        self.copy, self.stop_runs = folder / COPY_NAME, stop_runs

    def __enter__(self):
        if self.copy.exists():
            self.finish()
        content = read_bytes(self.path)
        require(top_keys(content), UNUSABLE.format(self.path))
        explaining(OSError, self.copy, system_reason)(write_private)(self.copy, content)
        return self

    def __exit__(self, *_error):
        self.stop_runs()
        self.finish()

    def check(self):
        before = self.copy.read_bytes()
        looks = map(partial(read_after, self.path), PAUSES)
        is_kept = any(is_whole(before, now) for now in looks)
        return is_kept or self.report_loss(before, read_bytes(self.path))

    def report_loss(self, before, now):
        self.stop_runs()
        keys = ", ".join(sorted(top_keys(before) - top_keys(now))) or "none"
        raise ComplyError(LOST.format(settings=self.path, keys=keys, before=len(before), after=len(now), copy=self.copy))

    def finish(self):
        self.check()
        self.copy.unlink()


def read_after(path, pause):
    time.sleep(pause)
    return read_bytes(path)


def is_whole(before, now):
    return top_keys(before) <= top_keys(now) and len(now) >= len(before) * LEAST_SHARE


def read_bytes(path):
    return catching(OSError)(path.read_bytes)() or b""


def top_keys(content):
    data = catching(ValueError)(json.loads)(content)
    return set(data) if isinstance(data, dict) else set()


def write_private(path, content):
    path.touch(mode=0o600, exist_ok=False)
    path.write_bytes(content)
