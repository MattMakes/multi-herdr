from __future__ import annotations

import hashlib
import json
import os
import re
import stat
from pathlib import Path

from .. import evidence, sweep, task
from . import acquire_app, app_scan

FOLDER, NAME = "sweep", "audit.jsonl"
LOG = f"{FOLDER}/{NAME}"
LOG_BYTES = 4 * 1024 * 1024
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
TEXT_MAX = 400
RULE = re.compile(r"AUD-[0-9]{2}")
RANK = {s: i for i, s in enumerate(sweep.SEVERITIES)}
SHAPES = {"finding": ({"kind", "rule", "severity", "note", "malicious"}, {"file", "line"}),
          "raise": ({"kind", "target", "severity", "reason"}, set())}


class AuditError(task.TaskError):
    pass


class _RepeatedKey(Exception):
    pass


def _line_problem(n: int, why: str) -> AuditError:
    return AuditError(f"{LOG} line {n}: {why}; correct or remove the line, then run recreate triage again")


def _unreadable(e: OSError) -> AuditError:
    return AuditError(f"{LOG} cannot be read ({e.strerror}); {FOLDER} must be a plain folder and {LOG} a regular "
                      "file, not a symlink")


def _open_at(name, flags: int, dir_fd: int | None = None) -> int | None:
    try:
        return os.open(name, flags, dir_fd=dir_fd)
    except FileNotFoundError:
        return None
    except OSError as e:
        raise _unreadable(e) from None


def _open(c: Path) -> int | None:
    folder = _open_at(c / FOLDER, DIR_FLAGS)
    if folder is None:
        return None
    try:
        return _open_at(NAME, FILE_FLAGS, folder)
    finally:
        os.close(folder)


def _capped(data: bytes) -> bytes:
    if len(data) > LOG_BYTES:
        raise AuditError(f"{LOG} is larger than {LOG_BYTES} bytes")
    return data


def _read(c: Path) -> bytes | None:
    fd = _open(c)
    if fd is None:
        return None
    with os.fdopen(fd, "rb") as f:
        if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
            raise AuditError(f"{LOG} is not a regular file")
        try:
            return _capped(f.read(LOG_BYTES + 1))
        except OSError as e:
            raise _unreadable(e) from None


def digest(c: Path) -> str | None:
    data = _read(c)
    return None if data is None else hashlib.sha256(data).hexdigest()


def _text(data: bytes) -> str:
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError as e:
        raise AuditError(f"{LOG} is not UTF-8 text") from e


def _short_text(value) -> bool:
    return isinstance(value, str) and 0 < len(value) <= TEXT_MAX


def _count(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 1


def _first_problem(checks: tuple[tuple[bool, str], ...]) -> str | None:
    return next((why for ok, why in checks if not ok), None)


def _finding_problem(row: dict, by_id: dict[str, dict]) -> str | None:
    return _first_problem((
        (RULE.fullmatch(str(row["rule"])) is not None, "rule is not AUD-NN"),
        (_short_text(row["note"]), f"note is not text of 1 to {TEXT_MAX} characters"),
        (isinstance(row["malicious"], bool), "malicious is not true or false"),
        ("file" not in row or _short_text(row["file"]), f"file is not text of 1 to {TEXT_MAX} characters"),
        ("line" not in row or _count(row["line"]), "line is not a whole number of 1 or more"),
    ))


def _raise_problem(row: dict, by_id: dict[str, dict]) -> str | None:
    target = by_id.get(row["target"]) if isinstance(row["target"], str) else None
    if target is None:
        return "target names no finding of the scanner"
    return _first_problem((
        (_short_text(row["reason"]), f"reason is not text of 1 to {TEXT_MAX} characters"),
        (RANK[row["severity"]] <= RANK[target["severity"]],
         f"it lowers the severity of {row['target']}; an auditor can only raise a severity"),
    ))


PROBLEMS = {"finding": _finding_problem, "raise": _raise_problem}


def _not_object(row, by_id: dict[str, dict]) -> str | None:
    return None if isinstance(row, dict) else "it is not a JSON object"


def _bad_kind(row: dict, by_id: dict[str, dict]) -> str | None:
    kind = row.get("kind")
    return None if isinstance(kind, str) and kind in SHAPES else "kind is not finding or raise"


def _bad_keys(row: dict, by_id: dict[str, dict]) -> str | None:
    required, optional = SHAPES[row["kind"]]
    missing = sorted(required - set(row))
    extra = sorted(evidence.escape(k) for k in set(row) - required - optional)
    return _first_problem(((not missing, f"it has no {', '.join(missing)}"),
                           (not extra, f"it has the unknown key {', '.join(extra)}")))


def _bad_severity(row: dict, by_id: dict[str, dict]) -> str | None:
    severity = row["severity"]
    usable = isinstance(severity, str) and severity in RANK
    return None if usable else f"severity is not one of {', '.join(sweep.SEVERITIES)}"


def _kind_problem(row: dict, by_id: dict[str, dict]) -> str | None:
    return PROBLEMS[row["kind"]](row, by_id)


ROW_RULES = (_not_object, _bad_kind, _bad_keys, _bad_severity, _kind_problem)


def _row_problem(row, by_id: dict[str, dict]) -> str | None:
    return next(filter(None, (rule(row, by_id) for rule in ROW_RULES)), None)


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


def _unique(pairs: list[tuple[str, object]]) -> dict:
    row: dict = {}
    for key, value in pairs:
        if key in row:
            raise _RepeatedKey(evidence.escape(key))
        row[key] = value
    return row


def _parse(raw: str, n: int):
    try:
        row = json.loads(raw, object_pairs_hook=_unique)
        app_scan.require_shallow(row)
        return row
    except _RepeatedKey as e:
        raise _line_problem(n, f"it repeats the key {e}") from None
    except (ValueError, RecursionError) as e:
        raise _line_problem(n, "it is not JSON") from e


def _entry(raw: str, n: int, by_id: dict[str, dict]) -> dict:
    row = _parse(raw, n)
    problem = _row_problem(row, by_id)
    if problem:
        raise _line_problem(n, problem)
    return ENTRIES[row["kind"]](row, n, by_id)


def read(c: Path, findings: list[dict]) -> dict:
    data = _read(c)
    if data is None:
        return {"log": LOG, "present": False, "sha256": None, "entries": []}
    by_id = {f["id"]: f for f in findings}
    lines = enumerate(_text(data).split("\n"), 1)
    entries = [_entry(raw, n, by_id) for n, raw in lines if raw.strip()]
    return {"log": LOG, "present": True, "sha256": hashlib.sha256(data).hexdigest(), "entries": entries}


def _malicious_lines(audit: dict) -> list[str]:
    return [str(e["entry"]) for e in audit["entries"] if e["kind"] == "finding" and e["malicious"]]


def malicious(audit: dict) -> int:
    return len(_malicious_lines(audit))


def reasons(audit: dict) -> list[str]:
    lines = _malicious_lines(audit)
    return [f"malicious auditor finding: {LOG} line {', '.join(lines)}"] if lines else []
