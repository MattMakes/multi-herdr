from __future__ import annotations

import json
import sys

from .. import task
from ..task import TaskError
from . import authority, capabilities, contracts, state

HELP = "list the declared API contracts (OpenAPI 3.x JSON, GraphQL SDL) and propose capability rules"
RECORD = "contracts.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _require(t: task.Task, name: str, hint: str) -> dict:
    path = t.c / name
    if not path.is_file():
        raise TaskError(f"no {path.name} in {path.parent}; {hint}")
    return json.loads(authority.check(t, path))


def _analyzed(t: task.Task) -> tuple[dict, dict | None]:
    inventory = _require(t, "inventory.json", "run recreate acquire first")
    listing = _require(t, "capabilities.json", "run recreate capabilities first")
    ids = [cap["capability_id"] for cap in listing["capabilities"]]
    try:
        doc, edits = contracts.analyze(t.c / "quarantine" / "src", inventory["files"], ids)
    except contracts.SourceChanged as e:
        raise TaskError(f"refused: {e}") from None
    return {**doc, "task_id": t.id}, edits


def _schema_failure(t: task.Task, doc: dict, edits: dict | None) -> str | None:
    try:
        state.validate(t.c / RECORD, doc, "contracts")
        if edits:
            state.validate(t.c / contracts.EDITS_FILE, edits, "capability-edits")
    except state.SchemaFailure as e:
        return str(e)
    return None


def _write(t: task.Task, doc: dict, edits: dict | None) -> str | None:
    failure = _schema_failure(t, doc, edits)
    if failure:
        return failure
    authority.record(t, t.c / contracts.EDITS_FILE, edits)
    authority.record(t, t.c / RECORD, doc)
    return None


def _brief(t: task.Task, doc: dict) -> str:
    edits = doc["proposals"]["edits_file"]
    return capabilities.brief({"artifact": str(t.c / RECORD), "edits": str(t.c / edits) if edits else None,
                               "unknowns": len(doc["unknowns"]), "truncated": doc["truncated"], **doc["summary"]})


def _summary_line(s: dict) -> str:
    return (f"recreate contracts: {s['documents']} documents ({s['read']} read), {s['openapi_operations']} OpenAPI "
            f"operations, {s['graphql_operations']} GraphQL operations, {s['proposed_edits']} proposed edits")


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(t, doc))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        doc, edits = _analyzed(t)
        failure = _write(t, doc, edits)
    if failure:
        print(f"recreate contracts: internal error: {failure}", file=sys.stderr)
        return 1
    return _publish(t, doc, args.json)
