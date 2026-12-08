from __future__ import annotations

import json
import sys
from pathlib import Path

from .. import task
from . import app_triage, authority, capabilities, curate, state

HELP = "apply an analyst's capability edits (merge, split, rename, drop, set) to C/capabilities.json before GATE 1"
OUTPUT = "capabilities.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--edits", required=True, help="the edits file (capability-edits.schema.json)")
    p.add_argument("--json", action="store_true", help="print the full capability list, not the summary")


def _curated(task_dir: str, edits_path: str) -> tuple[task.Task, dict, int]:
    t = state.load(task_dir)
    curate.check_open(t.manifest)
    path = t.c / OUTPUT
    if not path.is_file():
        raise curate.CurateRefused(f"no {OUTPUT} in {t.c}; run recreate capabilities first")
    edits = curate.read_edits(edits_path)
    return t, curate.apply(json.loads(authority.check(t, path)), edits, task.now()), len(edits["edits"])


def _next(c: Path) -> list[str]:
    triage = [f"recreate triage --task {c}"] if (c / app_triage.PACKET).is_file() else []
    return [f"recreate graph --task {c}", *triage]


def _brief(c: Path, doc: dict, applied: int) -> str:
    return capabilities.brief({**capabilities.summary(c / OUTPUT, doc), "applied_edits": applied, "next": _next(c)})


def _written(args) -> tuple[Path, dict, int]:
    t, doc, applied = _curated(args.task, args.edits)
    authority.record(t, t.c / OUTPUT, state.validate(t.c / OUTPUT, doc, "capability-list"))
    return t.c, doc, applied


def _publish(c: Path, doc: dict, applied: int, full: bool) -> int:
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(c, doc, applied))
    print(f"recreate curate: applied {applied} edit(s); run recreate graph again", file=sys.stderr)
    return 0


def run(args) -> int:
    try:
        c, doc, applied = _written(args)
    except task.TaskError as e:
        print(f"recreate curate: refused: {e}", file=sys.stderr)
        return 2
    except state.SchemaFailure as e:
        print(f"recreate curate: internal error: {e}", file=sys.stderr)
        return 1
    return _publish(c, doc, applied, args.json)
