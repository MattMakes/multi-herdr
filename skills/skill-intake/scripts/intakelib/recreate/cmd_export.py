from __future__ import annotations

import json
import sys

from .. import task
from . import export, state

HELP = "export the GATE-2-passed units to a standalone internal git repository, or stage them for the operator"
EXIT = {export.EXPORTED: 0, export.STAGED: 3}
FAILURES = ((export.IntegrityFailure, 5, "integrity failure"), (export.IntegrationFailed, 6, "integration failure"),
            (export.GitFailed, 1, "git failed"), (task.TaskError, 2, "refused"))
UNTESTED = ("not-tested", "unverified")


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task dir that acquire printed")
    p.add_argument("--dest", help="the destination folder (default: destination_path of GATE 1)")


def _summary(doc: dict) -> dict:
    keys = ("status", "task_id", "destination", "units", "capabilities", "commit", "branch", "unchanged", "command")
    return {**{k: doc[k] for k in keys}, "files": len(doc["files"]), "removed": len(doc["removed"]),
            "integration": doc["integration"]["status"], "stage": doc["staged"]}


def _report(doc: dict) -> None:
    print(json.dumps(_summary(doc), indent=2))
    if doc["status"] == export.STAGED:
        print(f"recreate export: {doc['destination']} is not writable here; the verified export is staged in "
              f"{doc['staged']}. Run this command outside the sandbox:", file=sys.stderr)
        print(doc["command"], file=sys.stderr)
        return
    if doc["integration"]["status"] in UNTESTED:
        print(f"recreate export: the exported tree is not tested: {doc['integration']['note']}", file=sys.stderr)
    print(f"recreate export: exported {len(doc['units'])} unit(s) to {doc['destination']} on branch "
          f"{doc['branch']} at {doc['commit']}", file=sys.stderr)


def _failure(e: task.TaskError) -> int:
    code, label = next((code, label) for kind, code, label in FAILURES if isinstance(e, kind))
    print(f"recreate export: {label}: {e}", file=sys.stderr)
    return code


def run(args) -> int:
    try:
        doc = export.run(state.load(args.task), args.dest)
    except task.TaskError as e:
        return _failure(e)
    _report(doc)
    return EXIT[doc["status"]]
