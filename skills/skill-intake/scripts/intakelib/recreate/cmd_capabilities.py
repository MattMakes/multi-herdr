from __future__ import annotations

import json
import sys

from .. import task
from ..task import TaskError
from . import acquire_app, app_triage, authority, capabilities, cmd_acquire, state

HELP = "build the capability list C/capabilities.json from an acquired task (features pending, others later)"
PHASES = ("acquired", "capabilities")
OUTPUT = "capabilities.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task_dir that recreate acquire printed")
    p.add_argument("--max-read-bytes", type=int, default=acquire_app.READ_CAP)
    p.add_argument("--json", action="store_true", help="print the full capability list, not the summary")


def _load(task_dir: str) -> task.Task:
    t = app_triage.trust_manifest(state.load(task_dir))
    state.require_phase(t, PHASES, "run recreate acquire first")
    return t


def _build(t: task.Task, read_cap: int) -> dict:
    if read_cap < 1:
        raise TaskError("--max-read-bytes must be 1 or more")
    inv = authority.trusted(t, t.c / "inventory.json").doc
    assets = authority.trusted(t, t.c / "asset-manifest.json").doc
    clean = capabilities.clean_namer(state.id_secret(t))
    return capabilities.build(t.id, t.c / "quarantine" / "src", inv, assets, read_cap, clean)


def decision_text(doc: dict) -> str:
    counts = capabilities.decisions(doc)
    return ", ".join(f"{n} {name}" for name, n in counts.items()) or "no decision"


def _summary(t: task.Task, result: dict, kept: bool) -> str:
    action = f"kept the curated list {t.c / OUTPUT}; run recreate curate to change it" if kept else f"wrote {t.c / OUTPUT}"
    return (f"recreate capabilities: {len(result['capabilities'])} capabilities, "
            f"{len(result['unknowns'])} global unknowns, decisions: {decision_text(result)}; {action}")


def _publish(t: task.Task, result: dict, kept: bool, full: bool) -> int:
    print(_summary(t, result, kept), file=sys.stderr)
    brief = capabilities.brief(capabilities.summary(t.c / OUTPUT, result))
    print(json.dumps(result, indent=2, sort_keys=True) if full else brief)
    return 0


def _curated(t: task.Task) -> dict | None:
    if t.manifest.get("phase") != "capabilities":
        return None
    doc = authority.trusted(t, t.c / OUTPUT, retry=True).doc
    if not doc.get("curation"):
        return None
    authority.record(t, t.c / OUTPUT, doc)
    return doc


def _rebuilt(t: task.Task, read_cap: int) -> dict:
    result = _build(t, read_cap)
    state.validate(t.c / OUTPUT, result, "capability-list")
    state.record_clean_ids(t, result)
    authority.record(t, t.c / OUTPUT, result)
    cmd_acquire.set_phase(t, "capabilities")
    return result


def _written(task_dir: str, read_cap: int) -> tuple[task.Task, dict, bool]:
    with state.transition(state.load(task_dir)):
        t = _load(task_dir)
        kept = _curated(t)
        return t, kept or _rebuilt(t, read_cap), kept is not None


def run(args) -> int:
    try:
        t, result, kept = _written(args.task, args.max_read_bytes)
    except state.SchemaFailure as e:
        print(f"recreate capabilities: internal error: {e}", file=sys.stderr)
        return 1
    return _publish(t, result, kept, args.json)
