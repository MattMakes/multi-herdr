"""Review binding: GATE 2 judges only what a reviewer run judged.

`intake role-result` of a done reviewer run adds a `review` record to its end
line in C/roles.jsonl: the K-relative review file of the run, a sha256 per
skill it judged, and the sha256 of K/persona.md (null when there is none).
The hash of a skill covers every file under K/out/<skill>/ and the review
file, from the domain snapshot taken after the run, so the reviewer's own
edits are in it.

GATE 2 takes a new domain snapshot and, for each output skill, compares the
hash of the last done reviewer run that judged it. K/persona.md, which every
writer shares, is bound to the last done reviewer run of the task. Only an
end line that closes a reviewer start line counts; a hash in any other file
is not read.
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

from . import evidence
from .task import Task

LOG = "roles.jsonl"
PERSONA = "K/persona.md"


def digest(files: dict[str, str], skill: str, review: str) -> str:
    """sha256 over the sorted (path, sha256) pairs of K/out/<skill>/ and K/<review>."""
    prefix, own = f"K/out/{skill}/", f"K/{review}"
    h = hashlib.sha256()
    for path, sha in sorted(files.items()):
        if path.startswith(prefix) or path == own:
            h.update(f"{path}\0{sha}\n".encode())
    return h.hexdigest()


def record(t: Task, snapshot: dict, skills: list[str], review: Path) -> dict:
    """The `review` record of a done reviewer run that judged `skills` and wrote `review`."""
    rel = review.relative_to(t.k).as_posix()
    files = snapshot["files"]
    return {"review": {"file": rel, "skills": {s: digest(files, s, rel) for s in skills},
                       "persona": files.get(PERSONA)}}


def bound(t: Task) -> list[dict]:
    """The review records of the done reviewer runs, in log order."""
    path = t.c / LOG
    lines = [json.loads(ln) for ln in path.read_text(encoding="utf-8").splitlines() if ln.strip()] \
        if path.is_file() else []
    starts = {ln["id"] for ln in lines if ln.get("kind") == "start" and ln.get("role") == "reviewer"}
    return [ln["review"] for ln in lines
            if ln.get("kind") == "end" and ln.get("state") == "done" and ln.get("id") in starts and "review" in ln]


def problems(t: Task, snapshot: dict, skills: list[str], covered: set[str]) -> list[str]:
    """Each output skill, and K/persona.md, whose content differs from what a reviewer run judged.
    `covered` names the skills that a review file covers."""
    records = bound(t)
    files = snapshot["files"]
    found = [p for s in skills if (p := _skill_problem(files, s, records, s in covered))]
    return found + _persona_problem(files, records)


def _skill_problem(files: dict[str, str], skill: str, records: list[dict], covered: bool) -> str | None:
    shown = evidence.escape(skill)
    last = next((r for r in reversed(records) if skill in r["skills"]), None)
    if last is None:
        return f"{shown}: no reviewer run recorded a hash" if covered else f"{shown}: no review covers it"
    return None if last["skills"][skill] == digest(files, skill, last["file"]) else f"{shown}: changed after its review"


def _persona_problem(files: dict[str, str], records: list[dict]) -> list[str]:
    if PERSONA not in files:
        return []
    if not records or records[-1]["persona"] is None:
        return [f"{PERSONA}: no reviewer run recorded a hash"]
    return [] if records[-1]["persona"] == files[PERSONA] else [f"{PERSONA}: changed after the last review"]
