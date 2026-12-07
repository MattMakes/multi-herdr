from __future__ import annotations

import json
import sys

from .. import evidence
from ..task import Task
from . import app_handoff, app_scan

HELP = "move sanitizer-approved unit specs of build capabilities from D/drafts/<unit>/ to K/handoff/<unit>/"


def add_arguments(parser) -> None:
    parser.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")
    parser.add_argument("drafts", nargs="+", help="draft files, each in D/drafts/<unit>/")


def summary(t: Task, done: list[str], failures: list[str]) -> dict:
    context = t.k / "context.json"
    return {"handed_off": done, "rejected": failures, "package": str(t.k / "handoff" / "package.json"),
            "context": str(context) if context.is_file() else None}


def run(args) -> int:
    t = app_scan.load_task(args.task)
    done, failures = app_handoff.handoff(t, args.drafts)
    failures = [evidence.escape(f) for f in failures]
    print(json.dumps(summary(t, done, failures), indent=2, ensure_ascii=True))
    lines = [f"handed off {u}" for u in done] + [f"REJECTED {f}" for f in failures]
    print("\n".join(lines), file=sys.stderr)
    return 1 if failures else 0
