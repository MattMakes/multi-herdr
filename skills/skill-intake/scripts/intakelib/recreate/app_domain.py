from __future__ import annotations

import fnmatch
import secrets
from pathlib import Path

from .. import domain, evidence, schema
from ..task import Task, TaskError, is_within, now, write_json

CHECK = "domain-snapshot"
SHOWN = 50
SCAFFOLD = "scaffold"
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
}
SET_KEYS = {("writer", None): "contract", ("writer", SCAFFOLD): "scaffold", ("reviewer", SCAFFOLD): "scaffold-review"}
CONTROLLER_FILES = ("task.json", "roles.jsonl", "roles.lock", "inventory.json", "fingerprints.json",
                    "asset-manifest.json", "asset-slots.json", "capabilities.json", "graph.json",
                    "gate1-packet.json", "gate1-decision.json", "report.md", "report.json")
CONTROLLER = tuple(f"C/{name}" for name in CONTROLLER_FILES) + (
    "C/sweep/acquire.jsonl", "C/sweep/app-triage.json", "C/runs/r-*/**", "C/units/*/verify.json",
    "D/quarantine-cr/*", "K/handoff/**",
    "K/context.json", "K/contract-record.json", "K/units/*/fixes.json")
ADDED_ONLY = ("C/briefs/**", "D/briefs/**", "K/briefs/**", "C/units/*/briefs/*", "D/units/*/briefs/*",
              "K/units/*/briefs/*", "C/snapshots/*", "C/contaminated/incidents/*", "C/units/*/incidents/*")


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
    return matches_any(path, sets) or matches_any(path, CONTROLLER) or added


def scoped_sets(task: Task, worker: dict, siblings: list[dict]) -> tuple[str, ...]:
    return write_set(task, worker) + tuple(p for s in siblings for p in write_set(task, s))


def outside(sets: tuple[str, ...], before: dict, after: dict) -> list[tuple[str, str]]:
    return [(c, p) for c, p in domain.changes(before, after) if not _allowed(c, p, sets)]


def _own_sides(worker: dict) -> set[str]:
    return {p[0] for p in WRITE_SETS[set_key(worker["role"], worker.get("unit"))]}


def split(worker: dict, found: list[tuple[str, str]]) -> tuple[list, list]:
    own = _own_sides(worker) if worker.get("unit") else set()
    unit = [(c, p) for c, p in found if p[0] in own]
    return unit, [(c, p) for c, p in found if p[0] not in own]


def _notes(found: list[tuple[str, str]], what: str) -> str:
    shown = [f"{c} {evidence.escape(p)}" for c, p in found[:SHOWN]]
    more = f"; {len(found) - SHOWN} more" if len(found) > SHOWN else ""
    return f"{len(found)} write(s) {what}: " + "; ".join(shown) + more


def _record(folder: Path, worker: dict, found: list[tuple[str, str]], what: str) -> dict:
    incident = {"incident_id": "inc-" + secrets.token_hex(4), "detected": now(),
                "artifact": f"role {worker['role']} ({worker['id']})", "checks": [CHECK],
                "action": "escalated-to-user", "notes": _notes(found, what)}
    errors = schema.validate(incident, schema.load_schema("incident"))
    if errors:
        raise TaskError("the incident record is invalid: " + "; ".join(errors[:3]))
    write_json(folder / f"{incident['incident_id']}.json", incident)
    return incident


def _buckets(task: Task, worker: dict, found: list[tuple[str, str]]) -> list[tuple[Path, list, str]]:
    unit_found, task_found = split(worker, found)
    unit = worker.get("unit") or ""
    return [(task.c / "units" / unit / "incidents", unit_found, f"outside the write set of unit {unit}"),
            (task.c / "contaminated" / "incidents", task_found, f"outside the write set of the {worker['role']}")]


def check(task: Task, worker: dict, siblings: list[dict], before: dict, after: dict) -> list[dict]:
    found = outside(scoped_sets(task, worker, siblings), before, after)
    return [_record(folder, worker, part, what) for folder, part, what in _buckets(task, worker, found) if part]


def missing_snapshot(task: Task, worker: dict) -> dict:
    found = [("missing", f"C/snapshots/{worker['id']}.json")]
    return _record(task.c / "contaminated" / "incidents", worker, found, "of the controller snapshot")
