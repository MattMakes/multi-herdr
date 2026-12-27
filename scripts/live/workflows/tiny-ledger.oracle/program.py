import json
import subprocess
import sys
import tempfile
from pathlib import Path

COMMANDS = ["statement", "reminders", "export"]


def run_ledger(project, work, command, document):
    source = Path(tempfile.mkdtemp(dir=work)) / "document.json"
    source.write_text(json.dumps(document), encoding="utf-8")
    arguments = [sys.executable, "-m", "ledger", command, str(source)]
    return subprocess.run(arguments, cwd=project, capture_output=True, text=True, timeout=60)


def outputs(project, work, document):
    return {command: run_ledger(project, work, command, document).stdout for command in COMMANDS}
