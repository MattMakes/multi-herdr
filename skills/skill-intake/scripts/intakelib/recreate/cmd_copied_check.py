from __future__ import annotations

import json
import sys
from pathlib import Path

from .. import task
from . import app_roles, copied_text, gate2, state

HELP = ("check the clean files of 1 unit for text copied from the outside source, with the references of GATE 2; "
        "print a diagnostic result and write no file")
EXIT_PASS = 0
EXIT_FAIL = 3
EXIT_UNVERIFIED = 13
EXITS = {gate2.PASS: EXIT_PASS, gate2.FAIL: EXIT_FAIL, gate2.NOT_RUN: EXIT_UNVERIFIED}
OVERRIDES = (
    ("--code-similarity", "code_similarity", float),
    ("--prose-similarity", "prose_similarity", float),
    ("--min-tokens", "min_tokens", int),
    ("--line-run", "line_run", int),
    ("--data-run", "data_run", int),
)


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task dir that acquire printed")
    p.add_argument("--unit", required=True,
                   help=f"the unit id: K/units/<unit>/out/, or {gate2.SCAFFOLD} for the shared scaffold K/out/")
    p.add_argument("--config", help="a JSON file of limits; a flag below overrides the same limit")
    for flag, dest, kind in OVERRIDES:
        p.add_argument(flag, dest=dest, type=kind, default=None)


def read_config(path: str | None) -> dict:
    if path is None:
        return {}
    try:
        data = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        raise task.TaskError(f"cannot read --config {path}: {e}") from e
    if not isinstance(data, dict):
        raise task.TaskError(f"--config {path} must hold a JSON object")
    return data


def limits_of(args) -> copied_text.Limits:
    flags = {dest: getattr(args, dest) for _, dest, _ in OVERRIDES}
    try:
        return copied_text.Limits.build(read_config(args.config), flags)
    except (TypeError, ValueError) as e:
        raise task.TaskError(f"bad limits: {e}") from e


def load(t: task.Task, unit_id: str) -> gate2.Unit:
    if unit_id != gate2.SCAFFOLD and not app_roles.CLEAN_ID.fullmatch(unit_id):
        raise task.TaskError(f"bad unit id {unit_id!r}: use a clean id u-<12 hex digits> or {gate2.SCAFFOLD}")
    unit = gate2.load_unit(t, unit_id)
    if not unit.tree.real:
        raise task.TaskError(f"unit {unit_id} has no clean folder: K/{unit.tree.prefix} is missing, "
                             "a symlink or not a folder")
    return unit


def sources(refs: gate2.References) -> dict:
    return {"text": refs.kinds[gate2.TEXT], "binary": refs.kinds[gate2.BINARY], "not_compared": refs.gaps}


def result(unit: gate2.Unit, refs: gate2.References, check: gate2.Check) -> dict:
    return {"status": check.status, "files_checked": len(unit.tree.texts()),
            "unchecked": sorted([*unit.tree.problems, *unit.tree.binary()]), "references": sources(refs),
            "counts": dict(sorted(check.counts.items())), "fixes": gate2.fix_list([check]),
            "notes": [gate2.line(n) for n in check.notes[:gate2.NOTES_SHOWN]]}


def check_unit(t: task.Task, unit_id: str, limits: copied_text.Limits) -> dict:
    refs = gate2.References(t, limits)
    with state.transition(t):
        unit = load(t, unit_id)
        refs.index()
        check = gate2.check_copied(unit, refs)
    return {"task": t.id, "unit": unit_id, "limits": limits.as_dict(), **result(unit, refs, check)}


def summary(doc: dict) -> str:
    files = len({f["file"] for f in doc["fixes"]})
    return (f"recreate copied-check: unit {doc['unit']} {doc['status']}: {len(doc['fixes'])} fix entries in "
            f"{files} files, {len(doc['unchecked'])} files not checked; no file written")


def run(args) -> int:
    limits = limits_of(args)
    doc = check_unit(state.load(args.task), args.unit, limits)
    print(json.dumps(doc))
    print(summary(doc), file=sys.stderr)
    return EXITS[doc["status"]]
