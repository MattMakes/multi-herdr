import json
import sys
import tempfile
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "green-web-app.oracle/lib"))

from checks import run_bounded

COMMANDS = ["statement", "reminders", "export"]
RUN_LIMIT_S = 60


def run_ledger(project, work, command, document):
    source = Path(tempfile.mkdtemp(dir=work)) / "document.json"
    source.write_text(json.dumps(document), encoding="utf-8")
    arguments = [sys.executable, "-m", "ledger", command, str(source)]
    return run_bounded(RUN_LIMIT_S, arguments, cwd=project)


def outputs(project, work, document):
    return {command: run_ledger(project, work, command, document).stdout for command in COMMANDS}
