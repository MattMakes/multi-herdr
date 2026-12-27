import json
import subprocess
import sys
import tempfile

COMMANDS = ["statement", "reminders", "export"]


def run_ledger(project, work, command, document):
    text = json.dumps(document)
    with tempfile.NamedTemporaryFile("w", dir=work, suffix=".json", encoding="utf-8") as source:
        print(text, file=source, flush=True)
        arguments = [sys.executable, "-m", "ledger", command, source.name]
        run = subprocess.run(arguments, cwd=project, capture_output=True, text=True, timeout=60)
    return run


def outputs(project, work, document):
    return {command: run_ledger(project, work, command, document).stdout for command in COMMANDS}
