from __future__ import annotations

import fcntl
import os
import stat
import tempfile
import threading
from collections import Counter
from contextlib import contextmanager
from pathlib import Path

from .. import schema, task
from ..task import BaseRefused, Task, TaskError

SKILL = "app-recreate"
SUBDIRS = {
    "contaminated": ("quarantine", "sweep", "runs", "units", "briefs", "status"),
    "drafts": ("drafts", "units", "briefs", "status"),
    "clean": ("handoff", "units", "out", "briefs", "status"),
}
AUTHORITY = "authority"
OPERATOR = "operator"
AUTHORITY_SUBDIRS = ("digests", "snapshots")
CAPABILITY_IDS = "capability-ids.json"
TRANSITION_LOCK = "capabilities.lock"
BASE_SECRET = "clean-id-secret"
SECRET_BYTES = 32
SECRET_MODE = 0o600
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


def _plain_folder(folder: Path) -> None:
    if folder.is_symlink() or (folder.exists() and not folder.is_dir()):
        raise TaskError(f"refused: {folder} is not a plain folder")


def confined_parent(root: Path) -> Path:
    parent = root.parent
    base = parent.parent
    _plain_folder(base)
    base.mkdir(parents=True, exist_ok=True)
    _plain_folder(parent)
    parent.mkdir(mode=0o700, exist_ok=True)
    if parent.resolve() != base.resolve() / parent.name:
        raise TaskError(f"refused: {parent} resolves outside the state base {base}")
    return parent


def _make_side(root: Path, subdirs: tuple[str, ...]) -> None:
    confined_parent(root)
    root.mkdir(mode=0o700)
    os.chmod(root, 0o700)
    for sub in subdirs:
        (root / sub).mkdir()


def authority_root(t: Task) -> Path:
    return t.base / AUTHORITY / t.id


def operator_root(t: Task) -> Path:
    return t.base / OPERATOR / t.id


def private_root(root: Path) -> Path:
    _plain_folder(root)
    confined_parent(root)
    root.mkdir(mode=0o700, exist_ok=True)
    os.chmod(root, 0o700)
    return root


_HELD = threading.local()


def _held() -> set:
    return _HELD.__dict__.setdefault("locks", set())


def _lock_identity(fd: int) -> tuple[int, int]:
    info = os.fstat(fd)
    return info.st_dev, info.st_ino


@contextmanager
def _exclusive(fd: int):
    ident = _lock_identity(fd)
    if ident in _held():
        yield
        return
    fcntl.flock(fd, fcntl.LOCK_EX)
    _held().add(ident)
    try:
        yield
    finally:
        _held().discard(ident)


@contextmanager
def transition(t: Task):
    fd = os.open(private_root(authority_root(t)) / TRANSITION_LOCK, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        with _exclusive(fd):
            yield
    finally:
        os.close(fd)


capability_lock = transition


def _id_map_path(t: Task) -> Path:
    return private_root(authority_root(t)) / CAPABILITY_IDS


def _secret_problem(info: os.stat_result) -> str | None:
    if not stat.S_ISREG(info.st_mode):
        return "is not a regular file"
    if stat.S_IMODE(info.st_mode) != SECRET_MODE:
        return f"has mode {stat.S_IMODE(info.st_mode):o}, not {SECRET_MODE:o}"
    return None if info.st_size == SECRET_BYTES else f"has {info.st_size} bytes, not {SECRET_BYTES}"


def _open_secret(path: Path) -> int:
    try:
        return os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    except OSError as e:
        raise TaskError(f"refused: cannot open the clean id secret {path} ({e.strerror})") from None


def _read_secret(path: Path) -> bytes:
    with os.fdopen(_open_secret(path), "rb") as f:
        problem = _secret_problem(os.fstat(f.fileno()))
        try:
            secret = f.read(SECRET_BYTES + 1)
        except OSError as e:
            raise TaskError(f"refused: cannot read the clean id secret {path} ({e.strerror})") from None
    if problem or len(secret) != SECRET_BYTES:
        raise TaskError(f"refused: the clean id secret {path} {problem or 'changed while it was read'}; "
                        "restore it from a copy, or remove it only when no internal app holds its clean ids")
    return secret


def _publish_secret(path: Path) -> None:
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=".secret-")
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(os.urandom(SECRET_BYTES))
        os.link(tmp, path)
    except FileExistsError:
        pass
    finally:
        os.unlink(tmp)


def _base_secret(t: Task) -> bytes:
    path = private_root(authority_root(t)).parent / BASE_SECRET
    if not os.path.lexists(path):
        _publish_secret(path)
    return _read_secret(path)


def id_secret(t: Task) -> bytes:
    path = _id_map_path(t)
    if path.is_file():
        return bytes.fromhex(task.read_json(path)["secret"])
    secret = _base_secret(t)
    task.write_json(path, {"secret": secret.hex(), "ids": {}})
    return secret


def shared_clean_ids(capabilities: list) -> list[str]:
    seen = Counter(c.get("clean_id") for c in capabilities if isinstance(c, dict) and c.get("clean_id"))
    return sorted(str(i) for i, n in seen.items() if n > 1)


def record_clean_ids(t: Task, doc: dict) -> None:
    shared = shared_clean_ids(doc["capabilities"])
    if shared:
        raise TaskError(f"refused: 2 capabilities share the clean id {', '.join(shared)}; "
                        "give each capability its own id with recreate curate")
    ids = {c["clean_id"]: c["capability_id"] for c in doc["capabilities"] if c.get("clean_id")}
    task.write_json(_id_map_path(t), {"secret": id_secret(t).hex(), "ids": dict(sorted(ids.items()))})


def _outside_read_roots(base: Path) -> None:
    from . import runner

    real = Path(os.path.realpath(base))
    roots = sorted({Path(os.path.realpath(r)) for r in (*runner.MAC_READ, *runner.LINUX_READ)})
    inside = next((r for r in roots if task.is_within(real, r)), None)
    if inside:
        raise BaseRefused(f"refused --base {base}: it is inside {inside}, a read root of every observed program; "
                          "put the state base outside it")


def create(base: Path) -> Task:
    task.check_base(base)
    _outside_read_roots(base)
    t = Task(base, {"task_id": task.new_id(), "skill": SKILL, "created": task.now(), "phase": "created"})
    for side, subdirs in SUBDIRS.items():
        _make_side(t.root(side), subdirs)
    _make_side(authority_root(t), AUTHORITY_SUBDIRS)
    task.write_json(t.c / task.MANIFEST, t.manifest)
    return t


def load(task_dir: str) -> Task:
    t = task.load(task_dir)
    if t.manifest.get("skill") != SKILL:
        raise TaskError(f"not an {SKILL} task: {t.c}")
    return t


def locate(task_dir: str) -> Task:
    c = task.resolve(task_dir)
    t = Task(c.parent.parent, {"task_id": c.name, "skill": SKILL})
    if c.parent.name != "contaminated" or not authority_root(t).is_dir():
        raise TaskError(f"not an {SKILL} task: {c} is not a contaminated side root with an authority root")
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


def validate(path: Path, data: dict, kind: str) -> dict:
    errors = schema.validate(data, load_schema(kind))
    if errors:
        raise SchemaFailure(f"{path.name} fails {kind}.schema.json: {'; '.join(errors[:5])}")
    return data
