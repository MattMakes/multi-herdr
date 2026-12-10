from __future__ import annotations

import json
import sys

from ..task import TaskError
from . import authority, capabilities, compare_versions, state

HELP = "compare 2 acquired versions of an outside app: inventory, import graph, web captures and other records"


def _positive(text: str) -> int:
    value = int(text)
    if value < 1:
        raise ValueError(text)
    return value


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder of the new version")
    p.add_argument("--old", required=True, help="the contaminated task folder of the old version")
    p.add_argument("--max-read-bytes", type=_positive, default=compare_versions.DEFAULT_MAX_READ_BYTES,
                   help="the largest input file that the compare reads; a larger one is unknown")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _sides(args) -> tuple[compare_versions.Side, compare_versions.Side]:
    new, old = state.load(args.task), state.load(args.old)
    if new.c.resolve() == old.c.resolve() or new.id == old.id:
        raise TaskError("refused: --task and --old name the same task; give 2 acquired versions")
    return (compare_versions.Side(new, args.max_read_bytes, "new"),
            compare_versions.Side(old, args.max_read_bytes, "old"))


def _brief(new: compare_versions.Side, doc: dict) -> str:
    return capabilities.brief({"artifact": str(new.t.c / compare_versions.OWN), "old_task_id": doc["old_task_id"],
                               **doc["summary"]})


def _schema_failure(path, doc: dict) -> str | None:
    try:
        state.validate(path, doc, compare_versions.KIND)
    except state.SchemaFailure as e:
        return str(e)
    return None


def _summary_line(s: dict) -> str:
    return (f"recreate compare-versions: {s['files_added']} added, {s['files_removed']} removed, "
            f"{s['files_changed']} changed, {s['unknown']} unknown")


def _publish(new: compare_versions.Side, doc: dict, full: bool) -> int:
    path = new.t.c / compare_versions.OWN
    failure = _schema_failure(path, doc)
    if failure:
        print(f"recreate compare-versions: internal error: {failure}", file=sys.stderr)
        return 1
    authority.record(new.t, path, doc)
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(new, doc))
    print(_summary_line(doc["summary"]), file=sys.stderr)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        new, old = _sides(args)
        return _publish(new, compare_versions.compare(new, old), args.json)
