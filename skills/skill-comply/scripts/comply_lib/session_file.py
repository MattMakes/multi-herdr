import os
import re
import shutil
from pathlib import Path

from comply_lib.text import json_object


def sessions_folder():
    return Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude") / "projects"


def closed_to_the_subject():
    places = dict.fromkeys((sessions_folder(), sessions_folder().resolve()))
    return [f"Read(/{place}/**/*.jsonl)" for place in places]


def take_loaded_files(work):
    folder = sessions_folder() / re.sub("[^A-Za-z0-9]", "-", str(work.resolve()))
    text = "\n".join(path.read_text(encoding="utf-8", errors="replace") for path in folder.glob("*.jsonl"))
    shutil.rmtree(folder, ignore_errors=True)
    rows = [row for line in text.split("\n") if (row := json_object(line))]
    return tuple(path for row in rows if (path := loaded_file(row.get("attachment")))) if rows else None


def loaded_file(attachment):
    is_loaded_file = isinstance(attachment, dict) and attachment.get("type") == "nested_memory"
    return str(attachment.get("path") or "") if is_loaded_file else ""
