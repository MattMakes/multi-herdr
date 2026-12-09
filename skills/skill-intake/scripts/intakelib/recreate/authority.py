from __future__ import annotations

import hashlib
import json
import os
import stat
from contextlib import contextmanager
from pathlib import Path
from typing import NamedTuple

from .. import evidence
from ..task import Task, TaskError, is_within, now
from . import state

LETTERS = {"contaminated": "C", "drafts": "D", "clean": "K"}
OPERATOR = "O"
DIGESTS = "digests"
SUFFIX = ".json"
TEMP = ".tmp-"
PREVIOUS = "previous"
OPEN_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
WRITE_FLAGS = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
MAX_BYTES = 1 << 28


class AuthorityRefused(TaskError):
    pass


class Place(NamedTuple):
    base: Path
    root: tuple[str, ...]
    parts: tuple[str, ...]
    rel: str


class Trusted(NamedTuple):
    body: bytes
    doc: dict
    sha256: str


def _sides(t: Task) -> list[tuple[tuple[str, ...], str]]:
    return [((side, t.id), letter) for side, letter in LETTERS.items()]


def _below(path: Path, root: Path) -> tuple[str, ...] | None:
    if path == root or not is_within(path, root):
        return None
    parts = path.relative_to(root).parts
    return None if ".." in parts else parts


def _place(t: Task, path: Path, roots: list[tuple[tuple[str, ...], str]]) -> Place:
    for root, letter in roots:
        parts = _below(path, t.base.joinpath(*root))
        if parts:
            return Place(t.base, root, parts, f"{letter}/{'/'.join(parts)}")
    raise AuthorityRefused(f"refused: {path} is not a file in a trusted root of its task")


def _operator(t: Task, path: Path) -> Place | None:
    root = state.operator_root(t)
    return _place(t, path, [((state.OPERATOR, t.id), OPERATOR)]) if is_within(path, root) else None


def _entry(t: Task, rel: str) -> Place:
    *folders, name = rel.split("/")
    parts = (DIGESTS, *folders, f"{name}{SUFFIX}")
    return Place(t.base, (), (state.AUTHORITY, t.id, *parts), f"A/{'/'.join(parts)}")


def _encode(data) -> bytes:
    if isinstance(data, bytes):
        return data
    return (json.dumps(data, indent=2, ensure_ascii=False) + "\n").encode("utf-8")


def _sha256(body: bytes) -> str:
    return hashlib.sha256(body).hexdigest()


def _open_dir(name, place: Place, fd: int | None = None) -> int:
    try:
        return os.open(name, DIR_FLAGS, dir_fd=fd)
    except FileNotFoundError:
        raise
    except OSError as e:
        raise AuthorityRefused(f"refused: {place.rel}: {name} is not a plain folder ({e.strerror})") from None


def _make_dir(name: str, fd: int) -> None:
    try:
        os.mkdir(name, 0o700, dir_fd=fd)
    except FileExistsError:
        pass


def _steps(place: Place, create: bool) -> list[tuple[str, bool]]:
    return [(name, False) for name in place.root] + [(name, create) for name in place.parts[:-1]]


@contextmanager
def _parent(place: Place, create: bool = False):
    fd = _open_dir(place.base, place)
    try:
        for name, make in _steps(place, create):
            if make:
                _make_dir(name, fd)
            step = _open_dir(name, place, fd)
            os.close(fd)
            fd = step
        yield fd
    finally:
        os.close(fd)


def _replace(place: Place, body: bytes) -> None:
    with _parent(place, create=True) as fd:
        tmp = f"{TEMP}{os.urandom(8).hex()}"
        with os.fdopen(os.open(tmp, WRITE_FLAGS, 0o600, dir_fd=fd), "wb") as f:
            f.write(body)
        os.replace(tmp, place.parts[-1], src_dir_fd=fd, dst_dir_fd=fd)


def _remove(place: Place) -> None:
    try:
        with _parent(place) as fd:
            os.unlink(place.parts[-1], dir_fd=fd)
    except FileNotFoundError:
        pass


def _forget(place: Place, entry: Place) -> None:
    _remove(place)
    _remove(entry)


def _write_entry(entry: Place, rel: str, digest: str, previous: str | None) -> None:
    doc = {"path": rel, "sha256": digest, "recorded": now()}
    _replace(entry, _encode({**doc, PREVIOUS: previous} if previous else doc))


def _prior(t: Task, place: Place) -> str | None:
    try:
        return _sha256(_verified(t, place, retry=True))
    except AuthorityRefused:
        return None


def _limited(place: Place, body: bytes) -> bytes:
    if len(body) > MAX_BYTES:
        raise AuthorityRefused(f"refused: {place.rel} would be larger than {MAX_BYTES} bytes, the limit of the "
                               "reader; the last recorded file stays")
    return body


def record(t: Task, path: Path, data) -> str | None:
    place = _place(t, path, _sides(t))
    entry = _entry(t, place.rel)
    if data is None:
        return _forget(place, entry)
    body = _limited(place, _encode(data))
    digest = _sha256(body)
    _write_entry(entry, place.rel, digest, _prior(t, place))
    _replace(place, body)
    _write_entry(entry, place.rel, digest, None)
    return digest


def _entry_body(t: Task, rel: str) -> bytes:
    entry = _entry(t, rel)
    if not os.path.lexists(entry.base.joinpath(*entry.root, *entry.parts)):
        raise AuthorityRefused(f"refused: {rel} has no record in the authority root; "
                               "only a recreate step writes a trusted file")
    return _read(entry)


def _entry_doc(t: Task, rel: str) -> dict:
    try:
        doc = json.loads(_entry_body(t, rel))
    except ValueError as e:
        raise AuthorityRefused(f"refused: the authority record of {rel} is not readable ({e})") from None
    if not isinstance(doc, dict) or not isinstance(doc.get("sha256"), str):
        raise AuthorityRefused(f"refused: the authority record of {rel} holds no sha256")
    return doc


def _expected(t: Task, rel: str, retry: bool) -> set[str]:
    doc = _entry_doc(t, rel)
    if PREVIOUS not in doc:
        return {doc["sha256"]}
    if not retry:
        raise AuthorityRefused(f"refused: the record of {rel} was interrupted; "
                               "run again the recreate step that writes it")
    return {doc["sha256"], doc[PREVIOUS]}


def _open_file(fd: int, place: Place) -> int:
    try:
        return os.open(place.parts[-1], OPEN_FLAGS, dir_fd=fd)
    except OSError as e:
        raise AuthorityRefused(f"refused: {place.rel} is missing or not a plain file ({e.strerror})") from None


def _read_at(fd: int, place: Place) -> bytes:
    with os.fdopen(_open_file(fd, place), "rb") as f:
        if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
            raise AuthorityRefused(f"refused: {place.rel} is not a regular file")
        body = f.read(MAX_BYTES + 1)
    if len(body) > MAX_BYTES:
        raise AuthorityRefused(f"refused: {place.rel} is larger than {MAX_BYTES} bytes")
    return body


def _read(place: Place) -> bytes:
    try:
        with _parent(place) as fd:
            return _read_at(fd, place)
    except AuthorityRefused:
        raise
    except OSError as e:
        raise AuthorityRefused(f"refused: {place.rel} is missing or cannot be read ({e.strerror})") from None


def _verified(t: Task, place: Place, retry: bool = False) -> bytes:
    expected = _expected(t, place.rel, retry)
    body = _read(place)
    if _sha256(body) not in expected:
        raise AuthorityRefused(f"refused: {place.rel} changed after the recreate step that recorded it; "
                               "its sha256 differs from the authority record")
    return body


def check(t: Task, path: Path, retry: bool = False) -> bytes:
    return _verified(t, _place(t, path, _sides(t)), retry)


def _unique(pairs: list[tuple[str, object]]) -> dict:
    out: dict = {}
    for key, value in pairs:
        if key in out:
            raise AuthorityRefused(f"refused: the file repeats the key {evidence.escape(key)}")
        out[key] = value
    return out


def _object(rel: str, body: bytes) -> dict:
    try:
        doc = json.loads(body, object_pairs_hook=_unique)
    except (ValueError, RecursionError) as e:
        raise AuthorityRefused(f"refused: {rel} is not valid JSON ({e})") from None
    if not isinstance(doc, dict):
        raise AuthorityRefused(f"refused: {rel} is not a JSON object")
    return doc


def _checked(t: Task, path: Path, retry: bool) -> tuple[str, bytes]:
    place = _operator(t, path)
    if place:
        return place.rel, _read(place)
    place = _place(t, path, _sides(t))
    return place.rel, _verified(t, place, retry)


def trusted(t: Task, path: Path, retry: bool = False) -> Trusted:
    rel, body = _checked(t, path, retry)
    return Trusted(body, _object(rel, body), _sha256(body))


def recorded(t: Task) -> list[str]:
    root = state.authority_root(t) / DIGESTS
    entries = (p for p in root.rglob(f"*{SUFFIX}") if p.is_file() and not p.name.startswith(TEMP))
    return sorted(p.relative_to(root).as_posix()[:-len(SUFFIX)] for p in entries)
