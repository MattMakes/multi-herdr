from __future__ import annotations

import os
from pathlib import Path

from .. import schema, task
from ..task import BaseRefused, Task, TaskError

SKILL = "app-recreate"
SUBDIRS = {
    "contaminated": ("quarantine", "sweep", "runs", "units", "briefs", "status"),
    "drafts": ("drafts", "units", "briefs", "status"),
    "clean": ("handoff", "units", "out", "briefs", "status"),
}
SKILLS_ROOT = Path(__file__).resolve().parents[4]
SCHEMA_DIRS = (SKILLS_ROOT / SKILL / "schemas", SKILLS_ROOT / "skill-intake" / "schemas")


class SchemaFailure(Exception):
    pass


def default_base() -> Path:
    if task.fleet_mode():
        return Path.home().resolve() / ".local" / "state" / SKILL
    xdg = os.environ.get("XDG_STATE_HOME")
    root = task.resolve(xdg) if xdg else Path.home().resolve() / ".local" / "state"
    return root / SKILL


def base_for(given: str | None) -> Path:
    if given is None:
        return default_base()
    if task.fleet_mode():
        raise BaseRefused(f"refused --base: fleet mode always uses ~/.local/state/{SKILL}/")
    return task.resolve(given)


def _make_side(root: Path, subdirs: tuple[str, ...]) -> None:
    root.parent.mkdir(parents=True, exist_ok=True)
    root.mkdir(mode=0o700)
    os.chmod(root, 0o700)
    for sub in subdirs:
        (root / sub).mkdir()


def create(base: Path) -> Task:
    task.check_base(base)
    t = Task(base, {"task_id": task.new_id(), "skill": SKILL, "created": task.now(), "phase": "created"})
    for side, subdirs in SUBDIRS.items():
        _make_side(t.root(side), subdirs)
    task.write_json(t.c / task.MANIFEST, t.manifest)
    return t


def load(task_dir: str) -> Task:
    t = task.load(task_dir)
    if t.manifest.get("skill") != SKILL:
        raise TaskError(f"not an {SKILL} task: {t.c}")
    return t


def require_phase(t: Task, phases: tuple[str, ...], hint: str) -> None:
    if t.manifest.get("phase") not in phases:
        raise TaskError(f"task {t.id} is in phase {t.manifest.get('phase')!r}; {hint}")


def load_schema(kind: str) -> dict:
    for folder in SCHEMA_DIRS:
        path = folder / f"{kind}.schema.json"
        if path.is_file():
            return task.read_json(path)
    raise SchemaFailure(f"no schema named {kind!r} in {', '.join(str(d) for d in SCHEMA_DIRS)}")


def write_valid(path: Path, data: dict, kind: str) -> None:
    errors = schema.validate(data, load_schema(kind))
    if errors:
        raise SchemaFailure(f"{path.name} fails {kind}.schema.json: {'; '.join(errors[:5])}")
    task.write_json(path, data)
