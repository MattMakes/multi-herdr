from __future__ import annotations

import json

from . import cmd_status, state

HELP = "print only the next runnable actions of a task: operator steps first, then units in wave order"


def add_arguments(p) -> None:
    cmd_status.add_arguments(p)


def run(args) -> int:
    t = state.load(args.task)
    print(json.dumps({"task": str(t.c), "next": cmd_status.report(t)["next"]}, indent=2))
    return 0
