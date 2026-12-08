from __future__ import annotations

import hashlib
import json
import os
import stat
import tempfile
from pathlib import Path

from ..task import Task, TaskError, is_within, now, write_json
from . import state

LETTERS = {"contaminated": "C", "drafts": "D", "clean": "K"}
DIGESTS = "digests"
SUFFIX = ".json"
TEMP = ".tmp-"
OPEN_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
MAX_BYTES = 1 << 28


class AuthorityRefused(TaskError):
    pass


def _relative(t: Task, path: Path) -> str:
    for side, letter in LETTERS.items():
        root = t.root(side)
        if is_within(path, root) and path != root and ".." not in path.relative_to(root).parts:
            return f"{letter}/{path.relative_to(root).as_posix()}"
    raise AuthorityRefused(f"refused: {path} is not a file in a side root of task {t.id}")


def _entry(t: Task, rel: str) -> Path:
    return state.authority_root(t) / DIGESTS / f"{rel}{SUFFIX}"


def _encode(data) -> bytes:
    if isinstance(data, bytes):
        return data
    return (json.dumps(data, indent=2, ensure_ascii=False) + "\n").encode("utf-8")


def _replace(path: Path, body: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=TEMP)
    with os.fdopen(fd, "wb") as f:
        f.write(body)
    os.replace(tmp, path)


def _sha256(body: bytes) -> str:
    return hashlib.sha256(body).hexdigest()


def _forget(path: Path, entry: Path) -> None:
    path.unlink(missing_ok=True)
    entry.unlink(missing_ok=True)


def record(t: Task, path: Path, data) -> str | None:
    rel = _relative(t, path)
    entry = _entry(t, rel)
    if data is None:
        _forget(path, entry)
        return None
    body = _encode(data)
    _replace(path, body)
    digest = _sha256(body)
    write_json(entry, {"path": rel, "sha256": digest, "recorded": now()})
    return digest


def _entry_doc(t: Task, rel: str):
    try:
        return json.loads(_entry(t, rel).read_text(encoding="utf-8"))
    except FileNotFoundError:
        raise AuthorityRefused(f"refused: {rel} has no record in the authority root; "
                               "only a recreate step writes a trusted file") from None
    except (OSError, ValueError) as e:
        raise AuthorityRefused(f"refused: the authority record of {rel} is not readable ({e})") from None


def _expected(t: Task, rel: str) -> str:
    doc = _entry_doc(t, rel)
    digest = doc.get("sha256") if isinstance(doc, dict) else None
    if not isinstance(digest, str):
        raise AuthorityRefused(f"refused: the authority record of {rel} holds no sha256")
    return digest


def _open(path: Path, rel: str) -> int:
    try:
        return os.open(path, OPEN_FLAGS)
    except OSError as e:
        raise AuthorityRefused(f"refused: {rel} is missing or not a plain file ({e.strerror})") from None


def _read(path: Path, rel: str) -> bytes:
    with os.fdopen(_open(path, rel), "rb") as f:
        if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
            raise AuthorityRefused(f"refused: {rel} is not a regular file")
        body = f.read(MAX_BYTES + 1)
    if len(body) > MAX_BYTES:
        raise AuthorityRefused(f"refused: {rel} is larger than {MAX_BYTES} bytes")
    return body


def check(t: Task, path: Path) -> bytes:
    rel = _relative(t, path)
    expected = _expected(t, rel)
    body = _read(path, rel)
    if _sha256(body) != expected:
        raise AuthorityRefused(f"refused: {rel} changed after the recreate step that recorded it; "
                               "its sha256 differs from the authority record")
    return body


def recorded(t: Task) -> list[str]:
    root = state.authority_root(t) / DIGESTS
    entries = (p for p in root.rglob(f"*{SUFFIX}") if p.is_file() and not p.name.startswith(TEMP))
    return sorted(p.relative_to(root).as_posix()[:-len(SUFFIX)] for p in entries)
