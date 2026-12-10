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


def _write(t: task.Task, doc: dict) -> str | None:
    try:
        state.validate(t.c / RECORD, doc, "readiness")
    except state.SchemaFailure as e:
        return str(e)
    with state.transition(t):
        authority.record(t, t.c / RECORD, doc)
    return None


def _report(t: task.Task, doc: dict) -> None:
    for item in doc["journeys"]:
        print(readiness.summary_line(item), file=sys.stderr)
    verdicts = {i["name"]: i["passed"] for i in doc["journeys"]}
    print(json.dumps({"task_dir": str(t.c), "record": str(t.c / RECORD), "passed": doc["passed"],
                      "journeys": verdicts}, indent=2, sort_keys=True))


def _publish(t: task.Task, doc: dict) -> int:
    failure = _write(t, doc)
    if failure:
        print(f"recreate readiness: internal error: {failure}", file=sys.stderr)
        return 1
    _report(t, doc)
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
