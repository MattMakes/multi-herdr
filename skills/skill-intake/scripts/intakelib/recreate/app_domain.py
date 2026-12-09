from __future__ import annotations

import fnmatch
import json
import os
import secrets
from dataclasses import dataclass
from pathlib import Path

from .. import domain, evidence, schema
from ..task import Task, TaskError, is_within, now, write_json
from . import authority, state

CHECK = "domain-snapshot"
SHOWN = 50
INCIDENT_LIMIT = 1 << 20
SCAFFOLD = "scaffold"
STANDIN = "standin"
RESERVED = (SCAFFOLD, STANDIN)
LETTERS = {"contaminated": "C", "drafts": "D", "clean": "K"}
WRITE_SETS = {
    "observer": ("C/runs/{run}.json", "C/runs/{run}/**"),
    "auditor": ("C/sweep/audit.jsonl", "C/sweep/opaque/**"),
    "analyst": ("D/drafts/{unit}/**",),
    "sanitizer": ("D/drafts/{unit}/**",),
    "contract": ("K/contract.json",),
    "scaffold": ("K/out/**", "K/units/{unit}/report.json"),
    "scaffold-review": ("K/units/{unit}/review.json",),
    "writer": ("K/units/{unit}/out/**", "K/units/{unit}/report.json"),
    "reviewer": ("K/units/{unit}/out/**", "K/units/{unit}/review.json"),
    "standin-sanitizer": ("D/standin/**",),
}
SET_KEYS = {("writer", None): "contract", ("writer", SCAFFOLD): "scaffold", ("reviewer", SCAFFOLD): "scaffold-review",
            ("sanitizer", STANDIN): "standin-sanitizer"}
GATE_FILES = ("inventory.json", "fingerprints.json", "asset-manifest.json", "asset-slots.json", "capabilities.json",
              "graph.json", "gate1-packet.json")
GATE_RECORDS = tuple(f"C/{name}" for name in GATE_FILES) + (
    "C/units/*/verify.json", "K/handoff/**", "K/context.json", "K/contract-record.json", "K/units/*/fixes.json",
    "K/standin/bundle.json")
CONTROLLER = ("C/task.json", "C/report.md", "C/report.json", "C/sweep/acquire.jsonl", "C/sweep/app-triage.json",
              "C/runs/r-*/**")
ADDED_ONLY = ("C/briefs/**", "D/briefs/**", "K/briefs/**", "C/units/*/briefs/*", "D/units/*/briefs/*",
              "K/units/*/briefs/*", "C/contaminated/incidents/*", "C/units/*/incidents/*", "D/quarantine-cr/*")
ROOTS = {letter: side for side, letter in LETTERS.items()}


def _segments(parts: list[str], pats: list[str]) -> bool:
    return all(fnmatch.fnmatchcase(p, q) for p, q in zip(parts, pats))


def matches(path: str, pattern: str) -> bool:
    parts, pats = path.split("/"), pattern.split("/")
    if pats[-1] == "**":
        return len(parts) >= len(pats) and _segments(parts, pats[:-1])
    return len(parts) == len(pats) and _segments(parts, pats)


def matches_any(path: str, patterns) -> bool:
    return any(matches(path, p) for p in patterns)


def set_key(role: str, unit: str | None) -> str:
    return SET_KEYS.get((role, unit), role)


def out_prefix(unit: str) -> str:
    return "out/" if unit == SCAFFOLD else f"units/{unit}/out/"


def contained(path: str, prefix: str) -> bool:
    rest = path[len(prefix):].split("/") if path.startswith(prefix) else [""]
    return all(part not in ("", ".", "..") for part in rest)


def relative(task: Task, path: Path) -> str | None:
    for side, letter in LETTERS.items():
        root = task.root(side)
        if is_within(path, root) and path != root:
            return letter + "/" + path.relative_to(root).as_posix()
    return None


def write_set(task: Task, worker: dict) -> tuple[str, ...]:
    templates = WRITE_SETS[set_key(worker["role"], worker.get("unit"))]
    own = tuple(t.format(unit=worker.get("unit"), run=worker.get("run_id")) for t in templates)
    status = relative(task, Path(worker["status_file"]))
    return own + ((status,) if status else ())


def _allowed(change: str, path: str, sets: tuple[str, ...]) -> bool:
    added = change == "added" and matches_any(path, ADDED_ONLY)
    judged_by_authority = matches_any(path, GATE_RECORDS)
    return matches_any(path, sets) or matches_any(path, CONTROLLER) or added or judged_by_authority


def absolute(task: Task, rel: str) -> Path:
    letter, _, rest = rel.partition("/")
    return task.root(ROOTS[letter]) / rest


def _intact(task: Task, rel: str) -> bool:
    try:
        authority.check(task, absolute(task, rel))
    except TaskError:
        return False
    return True


def gate_writes(task: Task, after: dict) -> list[tuple[str, str]]:
    present = {p for p in after["files"] if matches_any(p, GATE_RECORDS)}
    paths = sorted(present | set(authority.recorded(task)))
    return [("untrusted", p) for p in paths if not _intact(task, p)]


def _own_sides(worker: dict) -> set[str]:
    return {p[0] for p in WRITE_SETS[set_key(worker["role"], worker.get("unit"))]}


def own_digests(task: Task, worker: dict, after: dict) -> dict[str, str]:
    own = write_set(task, worker)
    return {p: d for p, d in sorted(after["files"].items()) if matches_any(p, own)}


def _sibling_wrote(task: Task, sibling: dict, path: str, after: dict) -> bool:
    if not matches_any(path, write_set(task, sibling)):
        return False
    if sibling.get("ended_at") is None:
        return True
    ended = sibling.get("own_sha256")
    return isinstance(ended, dict) and ended.get(path) == after["files"].get(path)


@dataclass(frozen=True)
class Scope:
    task: Task
    worker: dict
    siblings: list[dict]
    claims: frozenset
    after: dict

    def overlap(self) -> bool:
        return any(_own_sides(s) & _own_sides(self.worker) for s in self.siblings)

    def allows(self, change: str, path: str) -> bool:
        if matches_any(path, write_set(self.task, self.worker)):
            return path in self.claims or not self.overlap()
        if any(_sibling_wrote(self.task, s, path, self.after) for s in self.siblings):
            return True
        return _allowed(change, path, ())


def outside(scope: Scope, before: dict) -> list[tuple[str, str]]:
    return [(c, p) for c, p in domain.changes(before, scope.after) if not scope.allows(c, p)]


def split(worker: dict, found: list[tuple[str, str]]) -> tuple[list, list]:
    own = _own_sides(worker) if worker.get("unit") else set()
    unit = [(c, p) for c, p in found if p[0] in own]
    return unit, [(c, p) for c, p in found if p[0] not in own]


def _notes(found: list[tuple[str, str]], what: str) -> str:
    shown = [f"{c} {evidence.escape(p)}" for c, p in found[:SHOWN]]
    more = f"; {len(found) - SHOWN} more" if len(found) > SHOWN else ""
    return f"{len(found)} write(s) {what}: " + "; ".join(shown) + more


def incident_folders(task: Task, unit: str | None) -> tuple[Path, Path]:
    authority_root = state.authority_root(task) / "incidents"
    if unit:
        return authority_root / "units" / unit, task.c / "units" / unit / "incidents"
    return authority_root / "task", _incidents(task)


def _record(task: Task, unit: str | None, worker: dict, found: list[tuple[str, str]], what: str) -> dict:
    incident = {"incident_id": "inc-" + secrets.token_hex(4), "detected": now(),
                "artifact": f"role {worker['role']} ({worker['id']})", "checks": [CHECK],
                "action": "escalated-to-user", "notes": _notes(found, what)}
    errors = schema.validate(incident, schema.load_schema("incident"))
    if errors:
        raise TaskError("the incident record is invalid: " + "; ".join(errors[:3]))
    for folder in incident_folders(task, unit):
        write_json(folder / f"{incident['incident_id']}.json", incident)
    return incident


def _incidents(task: Task) -> Path:
    return task.c / "contaminated" / "incidents"


def _role_buckets(worker: dict, found: list[tuple[str, str]]) -> list[tuple[str | None, list, str]]:
    unit_found, task_found = split(worker, found)
    unit = worker.get("unit") or ""
    return [(unit, unit_found, f"outside the write set of unit {unit}, or not listed by its role while a sibling ran"),
            (None, task_found, f"outside the write set of the {worker['role']}")]


def _buckets(task: Task, worker: dict, found: list[tuple[str, str]], after: dict) -> list[tuple[str | None, list, str]]:
    gate = (None, gate_writes(task, after), "that differ from the authority record of a gate")
    return _role_buckets(worker, found) + [gate]


def _write(task: Task, worker: dict, buckets: list[tuple[str | None, list, str]]) -> list[dict]:
    return [_record(task, unit, worker, part, what) for unit, part, what in buckets if part]


def check(task: Task, worker: dict, siblings: list[dict], before: dict, after: dict,
          claims: frozenset = frozenset()) -> list[dict]:
    return _write(task, worker, _buckets(task, worker, outside(Scope(task, worker, siblings, claims, after), before), after))


def _incident_doc(path: Path):
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as f:
        body = f.read(INCIDENT_LIMIT + 1)
    return json.loads(body) if len(body) <= INCIDENT_LIMIT else None


def _halting(path: Path) -> bool:
    try:
        doc = _incident_doc(path)
    except (OSError, ValueError, RecursionError):
        return True
    checks = doc.get("checks") if isinstance(doc, dict) else None
    return not isinstance(checks, list) or CHECK in checks


def _odd(folder: Path) -> bool:
    return folder.is_symlink() or (folder.exists() and not folder.is_dir())


def _entries(folder: Path) -> list[Path]:
    return sorted(folder.iterdir()) if folder.is_dir() and not folder.is_symlink() else []


def _copy_halts(folder: Path) -> bool:
    return any(_halting(p) for p in _entries(folder) if p.suffix == ".json")


def halted(task: Task) -> bool:
    recorded, copy = incident_folders(task, None)
    return _odd(recorded) or bool(_entries(recorded)) or _odd(copy) or _copy_halts(copy)


def unit_incident(task: Task, unit: str) -> bool:
    return any(_odd(folder) or bool(_entries(folder)) for folder in incident_folders(task, unit))


def missing_snapshot(task: Task, worker: dict) -> dict:
    found = [("missing", f"A/snapshots/{worker['id']}.json")]
    return _record(task, None, worker, found, "of the controller snapshot")
