from __future__ import annotations

import json
import sys
from pathlib import Path

from .. import task
from . import authority, cmd_acquire, readiness, state

HELP = ("run the analysis steps 2 times on each journey of a journeys file, compare the records of the 2 runs "
        "and check that a changed or stale record is refused")
RECORD = "readiness.json"
DEFAULT_TIMEOUT = 900
EXIT_FAILED = 5


def add_arguments(p) -> None:
    p.add_argument("--journeys", required=True, help="the JSON journeys file: names, local sources, expected exits")
    p.add_argument("--base", help="the state base (not in fleet mode)")
    p.add_argument("--timeout", type=int, default=DEFAULT_TIMEOUT, help="seconds for each stage, 1 to 3600")


def _context(args, base: Path) -> readiness.Context:
    return readiness.Context(base, [] if args.base is None else ["--base", str(base)],
                             readiness.check_timeout(args.timeout))


def _document(t: task.Task, digest: str, ctx: readiness.Context, items: list[dict]) -> dict:
    return {"schema_version": 1, "task_id": t.id, "created": task.now(), "journeys_sha256": digest,
            "timeout": ctx.timeout, "passed": all(i["passed"] for i in items), "journeys": items}


def _publish(t: task.Task, doc: dict) -> int:
    path = t.c / RECORD
    try:
        state.validate(path, doc, "readiness")
    except state.SchemaFailure as e:
        print(f"recreate readiness: internal error: {e}", file=sys.stderr)
        return 1
    with state.transition(t):
        authority.record(t, path, doc)
    for item in doc["journeys"]:
        print(readiness.summary_line(item), file=sys.stderr)
    print(json.dumps({"task_dir": str(t.c), "record": str(path), "passed": doc["passed"],
                      "journeys": {i["name"]: i["passed"] for i in doc["journeys"]}}, indent=2, sort_keys=True))
    return 0 if doc["passed"] else EXIT_FAILED


def run(args) -> int:
    journeys, digest = readiness.load_plan(Path(args.journeys))
    base = state.base_for(args.base)
    ctx = _context(args, base)
    readiness.check_sources(journeys, base)
    t = state.create(base)
    cmd_acquire.set_phase(t, "readiness")
    items = [readiness.run_journey(j, ctx) for j in journeys]
    return _publish(t, _document(t, digest, ctx, items))
