"""The domain snapshot (spec 6.10): a sha256 of every file in each side root,
taken before and after each role. A file that a role added, changed or removed
outside its write set (spec 6.3, 6.6) is a domain incident, and an incident
fails GATE 2.

`take` makes a snapshot. `compare` checks 2 snapshots against a role's write
set and records an incident in C/contaminated/incidents/. A writer or reviewer
run with --spec writes only K/out/<its skill>/ of K/out/. Ticket 12 calls them
around each role (`intake spawn` before, `intake role-result` after).
"""

from __future__ import annotations

import fnmatch
import hashlib
import os
import secrets

from . import evidence
from .task import SIDES, Task, now, write_json

SHORT = {"contaminated": "C", "drafts": "D", "clean": "K"}
CHECK = "domain-snapshot"

WRITE_SETS = {
    "auditor": ("C/sweep/audit.jsonl", "C/sweep/opaque/*.md", "C/status/auditor-*.json"),
    "analyst": ("D/drafts/*", "D/status/analyst-*.json"),
    "sanitizer": ("D/drafts/*", "D/quarantine-cr/*", "D/status/sanitizer-*.json"),
    "writer": ("K/out/*", "K/report.json", "K/persona.md", "K/verify-log/*", "K/status/writer-*.json"),
    "reviewer": ("K/out/*", "K/review.json", "K/verify-log/*", "K/status/reviewer-*.json"),
}
CONTROLLER = ("C/task.json", "C/roles.jsonl", "C/briefs/*", "D/briefs/*", "K/briefs/*",
              "C/contaminated/snapshots/*")


def take(task: Task) -> dict:
    """{"taken", "files": {"<C|D|K>/<rel>": sha256}} over every file of the 3 side roots.
    Symlinks are recorded by their target text, never followed."""
    files = {}
    for side in SIDES:
        root = task.root(side)
        for d, dirs, names in os.walk(root, followlinks=False):
            dirs.sort()
            for name in sorted(names + [x for x in dirs if os.path.islink(os.path.join(d, x))]):
                p = os.path.join(d, name)
                rel = SHORT[side] + "/" + os.path.relpath(p, root).replace(os.sep, "/")
                if os.path.islink(p):
                    files[rel] = "link:" + hashlib.sha256(os.readlink(p).encode()).hexdigest()
                elif os.path.isfile(p):
                    files[rel] = _sha256(p)
    return {"taken": now(), "files": files}


def _sha256(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def _allowed(path: str, patterns) -> bool:
    return any(fnmatch.fnmatchcase(path, pat) for pat in patterns)


def changes(before: dict, after: dict) -> list[tuple[str, str]]:
    """[(change, path)] with change in added, changed, removed; sorted by path."""
    a, b = before["files"], after["files"]
    out = [("added", p) for p in b if p not in a]
    out += [("removed", p) for p in a if p not in b]
    out += [("changed", p) for p in a if p in b and a[p] != b[p]]
    return sorted(out, key=lambda c: c[1])


def compare(task: Task, role: str, before: dict, after: dict, run: tuple[str, ...] = (),
            skills: tuple[str, ...] | None = None) -> dict | None:
    """Check the changes between 2 snapshots against `role`'s write set and `run`,
    the exact extra files of this 1 run (a K/reports/<skill>.json or a
    K/reviews/<skill>.json). `skills`, for a run with --spec, narrows K/out/ to
    K/out/<skill>/ of each skill. Return None when every change is in the write set
    (or the controller's set). Else write an incident and return it."""
    return _record(task, role, _outside(before, after, write_set(role, skills), run))


def write_set(role: str, skills: tuple[str, ...] | None) -> tuple[str, ...]:
    """The write set of `role`, with K/out/* narrowed to the folders of `skills` when it is not None."""
    if role not in WRITE_SETS:
        raise ValueError(f"unknown role {role!r}; known: {', '.join(WRITE_SETS)}")
    if skills is None:
        return WRITE_SETS[role]
    return tuple(p for p in WRITE_SETS[role] if p != "K/out/*") + tuple(f"K/out/{s}/*" for s in skills)


def _outside(before: dict, after: dict, own: tuple[str, ...], run: tuple[str, ...]) -> list[tuple[str, str]]:
    """The changes that neither the write set `own`, the controller's set nor `run` allows."""
    allowed = own + CONTROLLER
    return [ch for ch in changes(before, after) if ch[1] not in run and not _allowed(ch[1], allowed)]


def _notes(role: str, outside: list[tuple[str, str]]) -> str:
    shown = "; ".join(f"{c} {evidence.escape(p)}" for c, p in outside[:50])
    more = f"; {len(outside) - 50} more" if len(outside) > 50 else ""
    return f"{len(outside)} write(s) outside the {role} write set: {shown}{more}"


def _record(task: Task, role: str, outside: list[tuple[str, str]]) -> dict | None:
    """Write and return the incident for the changes of `role` outside its write set; None for no change."""
    if not outside:
        return None
    inc_id = "inc-" + secrets.token_hex(4)
    incident = {"incident_id": inc_id, "detected": now(), "artifact": f"role {role}",
                "checks": [CHECK], "action": "escalated-to-user", "notes": _notes(role, outside)}
    write_json(task.c / "contaminated" / "incidents" / f"{inc_id}.json", incident)
    return incident
