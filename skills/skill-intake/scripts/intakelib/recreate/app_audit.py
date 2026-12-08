from __future__ import annotations

import hashlib
import json
import os
import re
import stat
from pathlib import Path

from .. import evidence, sweep, task
from . import acquire_app

LOG = "sweep/audit.jsonl"
LOG_BYTES = 4 * 1024 * 1024
TEXT_MAX = 400
RULE = re.compile(r"AUD-[0-9]{2}")
RANK = {s: i for i, s in enumerate(sweep.SEVERITIES)}
SHAPES = {"finding": ({"kind", "rule", "severity", "note", "malicious"}, {"file", "line"}),
          "raise": ({"kind", "target", "severity", "reason"}, set())}


class AuditError(task.TaskError):
    pass


def _line_problem(n: int, why: str) -> AuditError:
    return AuditError(f"{LOG} line {n}: {why}; correct or remove the line, then run recreate triage again")


def _read(path: Path) -> bytes:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    except OSError as e:
        raise AuditError(f"{LOG} cannot be read ({e.strerror}); it must be a regular file, not a symlink") from e
    with os.fdopen(fd, "rb") as f:
        if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
            raise AuditError(f"{LOG} is not a regular file")
        data = f.read(LOG_BYTES + 1)
    if len(data) > LOG_BYTES:
        raise AuditError(f"{LOG} is larger than {LOG_BYTES} bytes")
    return data


def _text(data: bytes) -> str:
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError as e:
        raise AuditError(f"{LOG} is not UTF-8 text") from e


def _short_text(value) -> bool:
    return isinstance(value, str) and 0 < len(value) <= TEXT_MAX


def _count(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 1


def _shape_problem(row: dict) -> str | None:
    required, optional = SHAPES[row["kind"]]
    missing = sorted(required - set(row))
    extra = sorted(set(row) - required - optional)
    if missing:
        return f"it has no {', '.join(missing)}"
    return f"it has the unknown key {', '.join(extra)}" if extra else None


def _finding_problem(row: dict, by_id: dict[str, dict]) -> str | None:
    checks = (
        (RULE.fullmatch(str(row["rule"])) is not None, "rule is not AUD-NN"),
        (_short_text(row["note"]), f"note is not text of 1 to {TEXT_MAX} characters"),
        (isinstance(row["malicious"], bool), "malicious is not true or false"),
        ("file" not in row or _short_text(row["file"]), f"file is not text of 1 to {TEXT_MAX} characters"),
        ("line" not in row or _count(row["line"]), "line is not a whole number of 1 or more"),
    )
    return next((why for ok, why in checks if not ok), None)


def _raise_problem(row: dict, by_id: dict[str, dict]) -> str | None:
    target = by_id.get(row["target"]) if isinstance(row["target"], str) else None
    if target is None:
        return "target names no finding of the scanner"
    if not _short_text(row["reason"]):
        return f"reason is not text of 1 to {TEXT_MAX} characters"
    if RANK[row["severity"]] > RANK[target["severity"]]:
        return f"it lowers the severity of {row['target']}; an auditor can only raise a severity"
    return None


PROBLEMS = {"finding": _finding_problem, "raise": _raise_problem}


def _row_problem(row, by_id: dict[str, dict]) -> str | None:
    if not isinstance(row, dict):
        return "it is not a JSON object"
    if row.get("kind") not in SHAPES:
        return "kind is not finding or raise"
    shape = _shape_problem(row)
    if shape:
        return shape
    if row["severity"] not in RANK:
        return f"severity is not one of {', '.join(sweep.SEVERITIES)}"
    return PROBLEMS[row["kind"]](row, by_id)


def _finding_entry(row: dict, n: int, by_id: dict[str, dict]) -> dict:
    file = row.get("file")
    return {"entry": n, "kind": "finding", "rule": row["rule"], "severity": row["severity"],
            "malicious": row["malicious"], "note": evidence.escape(row["note"]),
            "file": evidence.escape(file) if file else None, "role": acquire_app.role(file) if file else None,
            "line": row.get("line")}


def _raise_entry(row: dict, n: int, by_id: dict[str, dict]) -> dict:
    target = by_id[row["target"]]
    return {"entry": n, "kind": "raise", "target": row["target"], "severity": row["severity"],
            "malicious": target["malicious"], "reason": evidence.escape(row["reason"]), "file": target["file"],
            "role": target["role"], "line": target["line"]}


ENTRIES = {"finding": _finding_entry, "raise": _raise_entry}


def _parse(raw: str, n: int):
    try:
        return json.loads(raw)
    except (ValueError, RecursionError) as e:
        raise _line_problem(n, "it is not JSON") from e


def _entry(raw: str, n: int, by_id: dict[str, dict]) -> dict:
    row = _parse(raw, n)
    problem = _row_problem(row, by_id)
    if problem:
        raise _line_problem(n, problem)
    return ENTRIES[row["kind"]](row, n, by_id)


def read(c: Path, findings: list[dict]) -> dict:
    path = c / LOG
    if not path.exists() and not path.is_symlink():
        return {"log": LOG, "present": False, "sha256": None, "entries": []}
    data = _read(path)
    by_id = {f["id"]: f for f in findings}
    lines = enumerate(_text(data).splitlines(), 1)
    entries = [_entry(raw, n, by_id) for n, raw in lines if raw.strip()]
    return {"log": LOG, "present": True, "sha256": hashlib.sha256(data).hexdigest(), "entries": entries}


def reasons(audit: dict) -> list[str]:
    lines = [str(e["entry"]) for e in audit["entries"] if e["kind"] == "finding" and e["malicious"]]
    return [f"malicious auditor finding: {LOG} line {', '.join(lines)}"] if lines else []
