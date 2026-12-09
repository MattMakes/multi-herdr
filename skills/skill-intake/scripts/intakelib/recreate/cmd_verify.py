from __future__ import annotations

import json
import sys

from ..task import TaskError
from . import cmd_copied_check, gate2, state

HELP = "run per-unit GATE 2: write C/units/<unit>/verify.json, a source-blind fix list, and block dependents"
EXIT_PASS = 0
EXIT_NOT_PASSED = 5
EXIT_UNVERIFIED = 13
TIMEOUT_RANGE = (1.0, 3600.0)


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task dir that acquire printed")
    p.add_argument("--unit", action="append", help="a unit marked build; repeat it; default every handed-off unit")
    p.add_argument("--timeout", type=float, default=gate2.DEFAULT_TIMEOUT,
                   help="seconds for each test command in the sandbox")
    p.add_argument("--config", help="a JSON file of copied-text limits; a flag below overrides the same limit")
    for flag, dest, kind in cmd_copied_check.OVERRIDES:
        p.add_argument(flag, dest=dest, type=kind, default=None)


def _timeout(value: float) -> float:
    low, high = TIMEOUT_RANGE
    if not low <= value <= high:
        raise TaskError(f"--timeout must be from {low:g} to {high:g} seconds")
    return value


def _row(doc: dict) -> dict:
    return {"unit_id": doc["unit_id"], "status": doc["status"], "fix_iterations": doc["fix_iterations"],
            "blocked_by": doc["blocked_by"], "reasons": doc["reasons"],
            "verify_log": None if doc["status"] in gate2.UNSAVED else f"units/{doc['unit_id']}/{gate2.RECORD}"}


def exit_code(results: dict[str, dict]) -> int:
    statuses = {doc["status"] for doc in results.values()} - {gate2.PASSED}
    if statuses - {gate2.UNVERIFIED}:
        return EXIT_NOT_PASSED
    return EXIT_UNVERIFIED if statuses else EXIT_PASS


def _summary(counts: dict[str, int]) -> str:
    shown = ", ".join(f"{n} {status}" for status, n in counts.items()) or "no unit"
    return f"recreate verify: {shown}"


def run(args) -> int:
    t = state.load(args.task)
    results = gate2.verify(t, args.unit, cmd_copied_check.limits_of(args), _timeout(args.timeout))
    counts = gate2.summary_counts(results)
    code = exit_code(results)
    print(json.dumps({"task": t.id, "units": [_row(results[u]) for u in sorted(results)], "counts": counts,
                      "exit": code}))
    print(_summary(counts), file=sys.stderr)
    return code
