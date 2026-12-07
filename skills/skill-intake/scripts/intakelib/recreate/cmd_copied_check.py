from __future__ import annotations

import json
import re
import sys
from collections import Counter
from pathlib import Path

from .. import schema, sweep, task
from . import copied_text

HELP = "check the clean files of 1 unit for text copied from the outside source; write K/units/<unit>/fixes.json"
UNIT_NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9_-]*$")
MAX_BYTES = 1_000_000
FIXES = "fixes.json"
SCHEMA = Path(__file__).resolve().parents[4] / "app-recreate" / "schemas" / "unit-fixes.schema.json"
EXIT_PASS = 0
EXIT_FAIL = 3
OVERRIDES = (
    ("--code-similarity", "code_similarity", float),
    ("--prose-similarity", "prose_similarity", float),
    ("--min-tokens", "min_tokens", int),
    ("--line-run", "line_run", int),
    ("--data-run", "data_run", int),
)


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task dir that acquire printed")
    p.add_argument("--unit", required=True, help="the unit id; its clean files are in K/units/<unit>/out/")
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


def read_tree(root: Path) -> list[tuple[str, str]]:
    out = []
    for rel, p in sweep.walk(root):
        if p.stat().st_size > MAX_BYTES:
            continue
        text = sweep.read_text(p)
        if text is not None:
            out.append((rel, text))
    return out


def unit_dir(t: task.Task, unit: str) -> Path:
    if not UNIT_NAME.match(unit):
        raise task.TaskError(f"bad unit id {unit!r}: use letters, digits, '-' and '_'")
    folder = t.k / "units" / unit
    if not (folder / "out").is_dir():
        raise task.TaskError(f"unit {unit} has no clean files: K/units/{unit}/out/ is missing")
    return folder


def write_fixes(folder: Path, doc: dict) -> None:
    path = folder / FIXES
    if not doc["fixes"]:
        path.unlink(missing_ok=True)
        return
    errors = schema.validate(doc, task.read_json(SCHEMA))
    if errors:
        raise task.TaskError(f"{FIXES} fails unit-fixes.schema.json: {'; '.join(errors[:5])}")
    task.write_json(path, doc)


def source_dir(t: task.Task) -> Path:
    src = t.c / "quarantine" / "src"
    if not src.is_dir():
        raise task.TaskError("the task has no quarantined source; run acquire first")
    return src


def fix_entries(unit: str, found: list[copied_text.Finding]) -> list[dict]:
    prefix = f"units/{unit}/out/"
    return [{"file": prefix + f.file, "lines": [f.start, f.end], "check_kind": f.check_kind, "rule_id": f.rule_id}
            for f in found]


def report(t: task.Task, unit: str, limits: copied_text.Limits, fixes: list[dict], sizes: tuple[int, int]) -> dict:
    return {
        "task": t.id, "unit": unit, "status": "fail" if fixes else "pass", "limits": limits.as_dict(),
        "files_checked": sizes[0], "references_indexed": sizes[1],
        "counts": dict(Counter(f["check_kind"] for f in fixes)),
        "fixes": fixes, "fixes_file": f"units/{unit}/{FIXES}" if fixes else None,
    }


def summary(doc: dict) -> str:
    files = len({f["file"] for f in doc["fixes"]})
    return f"recreate copied-check: unit {doc['unit']} {doc['status']}: {len(doc['fixes'])} fix entries in {files} files"


def findings(t: task.Task, folder: Path, limits: copied_text.Limits) -> tuple[list, tuple[int, int]]:
    references = read_tree(source_dir(t))
    outputs = read_tree(folder / "out")
    return copied_text.Index(references, limits).check(outputs), (len(outputs), len(references))


def check_unit(t: task.Task, unit: str, limits: copied_text.Limits) -> dict:
    folder = unit_dir(t, unit)
    found, sizes = findings(t, folder, limits)
    doc = {"unit": unit, "fixes": fix_entries(unit, found)}
    write_fixes(folder, doc)
    return report(t, unit, limits, doc["fixes"], sizes)


def run(args) -> int:
    limits = limits_of(args)
    doc = check_unit(task.load(args.task), args.unit, limits)
    print(json.dumps(doc))
    print(summary(doc), file=sys.stderr)
    return EXIT_FAIL if doc["fixes"] else EXIT_PASS
