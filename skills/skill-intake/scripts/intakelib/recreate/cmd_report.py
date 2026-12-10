from __future__ import annotations

import json
import sys

from . import app_report, state

HELP = "write the final report C/report.json and C/report.md: the outcome of every capability"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task dir that acquire printed")


def run(args) -> int:
    t = state.load(args.task)
    doc = app_report.write(t)
    print(json.dumps({"task": t.id, "report": str(t.c / app_report.JSON_NAME),
                      "markdown": str(t.c / app_report.MARKDOWN_NAME), "final": doc["final"],
                      "counts": doc["counts"]}))
    counts = ", ".join(f"{n} {k}" for k, n in doc["counts"].items())
    print(f"recreate report: {counts}; final: {'yes' if doc['final'] else 'no'}", file=sys.stderr)
    return 0
