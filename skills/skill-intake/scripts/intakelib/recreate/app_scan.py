from __future__ import annotations

import base64
import binascii
import fcntl
import html
import json
import os
import re
import stat
import unicodedata
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from urllib.parse import unquote

from .. import index
from ..scan import STRUCTURAL, Finding, strings_of
from ..task import Task, TaskError, is_within, load, read_json

SKILL = "app-recreate"
MAX_ARTIFACT_BYTES = 1_000_000
MAX_DEPTH = 64
MAX_PATH_PARTS = 32
MIN_NAME = 4
UNQUOTE_ROUNDS = 3
PROSE_RULES = tuple(STRUCTURAL)
DATA_RULES = ("code-fence", "diff", "decompiler")
DATA_PATHS = (("example_payloads", "data"), ("scenarios", "steps", "input"), ("scenarios", "expect", "value"))
ARCHIVE_SUFFIXES = (".tar.gz", ".tgz", ".tar", ".zip", ".skill", ".git")
BASE64_RE = re.compile(r"[A-Za-z0-9+/_-]{24,}={0,2}")
SLASHES_RE = re.compile(r"/(?:\.?/)+")
PATHLIKE_RE = re.compile(r"(?<![A-Za-z0-9_.@+-])[A-Za-z0-9_.@+-]+(?:/[A-Za-z0-9_.@+-]+)+")
MARKER_RE = re.compile(r"\[REDACTED(?::[^\]\s]{0,64})?\]", re.I)
HEADER_RE = re.compile(
    r"(?im)^[ \t]*(authorization|proxy-authorization|cookie|set-cookie|x-api-key|x-auth-token)[ \t]*:[ \t]*(\S.*)$")
SENSITIVE_KEYS = ("password", "passwd", "passphrase", "secret", "token", "apikey", "authorization", "cookie",
                  "privatekey", "accesskey", "sessionid", "credential", "credentials")
SECRET_RES = (
    re.compile(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----"),
    re.compile(r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
    re.compile(r"\bgh[pousr]_[A-Za-z0-9]{30,}"),
    re.compile(r"\bgithub_pat_[A-Za-z0-9_]{30,}"),
    re.compile(r"\bxox[abposr]-[A-Za-z0-9-]{10,}"),
    re.compile(r"\bsk-[A-Za-z0-9_-]{20,}"),
    re.compile(r"\b[rs]k_(?:live|test)_[A-Za-z0-9]{16,}"),
    re.compile(r"\bAIza[0-9A-Za-z_-]{35}"),
    re.compile(r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}"),
    re.compile(r"\b(?:bearer|basic)\s+(?=[A-Za-z0-9._~+/=-]*\d)[A-Za-z0-9._~+/=-]{16,}", re.I),
    re.compile(r"(?<![A-Za-z0-9+.-])[A-Za-z][A-Za-z0-9+.-]{0,31}://[^\s/:@\[\]]{1,256}:(?!\[REDACTED)"
               r"[^\s/@]{1,256}@", re.I),
)


class ArtifactError(Exception):
    pass


class NotJson(ArtifactError):
    pass


@dataclass(frozen=True)
class Wall:
    paths: tuple[str, ...]
    names: tuple[str, ...]
    rel_paths: frozenset[str]
    rel_depth: int
    identifiers: frozenset[str] | None
    shingles: frozenset[str] | None


def load_task(task_dir: str) -> Task:
    t = load(task_dir)
    if t.manifest.get("skill") != SKILL:
        raise TaskError(f"not an {SKILL} task: {t.c}")
    return t


def _json_or_empty(path: Path) -> dict:
    if not path.is_file():
        return {}
    try:
        data = read_json(path)
    except (OSError, ValueError, RecursionError):
        return {}
    return data if isinstance(data, dict) else {}


def _stem(raw: str) -> str:
    name = PurePosixPath(raw.rstrip("/")).name
    for suffix in ARCHIVE_SUFFIXES:
        if name.lower().endswith(suffix):
            return name[: -len(suffix)]
    return name


def _source_names(inventory: dict) -> set[str]:
    src = inventory.get("source") if isinstance(inventory.get("source"), dict) else {}
    names: set[str] = set()
    url = src.get("url")
    if isinstance(url, str) and url:
        names.update(_stem(p) for p in url.rstrip("/").split("/")[-2:] if p)
    raw = src.get("input")
    if isinstance(raw, str) and raw:
        names.add(_stem(raw))
    for key in ("commit", "archive_sha256"):
        if isinstance(src.get(key), str):
            names.add(src[key])
    if isinstance(inventory.get("tree_sha256"), str):
        names.add(inventory["tree_sha256"])
    return {n.lower() for n in names if len(n) >= MIN_NAME}


def _forbidden_paths(task: Task, inventory: dict) -> tuple[str, ...]:
    paths = [task.c, task.d, task.base / "contaminated", task.base / "drafts"]
    found = [str(p) for p in paths]
    found += [f"contaminated/{task.id}", f"drafts/{task.id}"]
    src = inventory.get("source") if isinstance(inventory.get("source"), dict) else {}
    raw = src.get("input")
    if isinstance(raw, str) and raw.startswith("/") and len(raw.rstrip("/")) > 1:
        found.append(raw.rstrip("/"))
    return tuple(sorted({p.lower() for p in found}))


def _fingerprints(task: Task) -> tuple[frozenset[str] | None, frozenset[str] | None]:
    fp = _json_or_empty(task.c / "fingerprints.json")
    idents, prints = fp.get("identifiers"), fp.get("shingles")
    if not isinstance(idents, list) or not isinstance(prints, list):
        return None, None
    return (frozenset(i.casefold() for i in idents if isinstance(i, str)),
            frozenset(s for s in prints if isinstance(s, str)))


def load_wall(task: Task) -> Wall:
    inventory = _json_or_empty(task.c / "inventory.json")
    files = inventory.get("files") if isinstance(inventory.get("files"), list) else []
    rel = frozenset(f["path"].lower() for f in files
                    if isinstance(f, dict) and isinstance(f.get("path"), str) and "/" in f["path"].strip("/"))
    depth = max((p.strip("/").count("/") + 1 for p in rel), default=0)
    idents, prints = _fingerprints(task)
    return Wall(_forbidden_paths(task, inventory), tuple(sorted(_source_names(inventory))), rel, depth, idents,
                prints)


def normal(text: str) -> str:
    text = unicodedata.normalize("NFKC", text)
    text = "".join(ch for ch in text if unicodedata.category(ch) != "Cf")
    return "\n".join(line for line in text.splitlines() if line.strip())


def _base64_text(blob: str) -> str | None:
    blob = blob.rstrip("=").translate(str.maketrans("-_", "+/"))
    try:
        raw = base64.b64decode(blob + "=" * (-len(blob) % 4), validate=True)
        text = raw.decode("utf-8")
    except (binascii.Error, ValueError):
        return None
    return text if text and all(ch.isprintable() or ch.isspace() for ch in text) else None


def decoded_forms(text: str) -> list[str]:
    forms = []
    plain = text
    for _ in range(UNQUOTE_ROUNDS):
        if "%" not in plain or unquote(plain) == plain:
            break
        plain = unquote(plain)
        forms.append(plain)
    if "&" in text:
        forms.append(html.unescape(text))
    budget = MAX_ARTIFACT_BYTES
    for m in BASE64_RE.finditer(text):
        budget -= len(m.group(0))
        if budget < 0:
            break
        plain = _base64_text(m.group(0))
        if plain is not None:
            forms.append(normal(plain))
    return forms


def _allowed(names: set[str]) -> frozenset[str]:
    words = {w for n in names for w in index.IDENT_RE.findall(n)}
    return frozenset(x.casefold() for x in names | words)


def public_names(spec) -> set[str]:
    if not isinstance(spec, dict) or not isinstance(spec.get("public_contract"), list):
        return set()
    return {c["name"] for c in spec["public_contract"]
            if isinstance(c, dict) and isinstance(c.get("name"), str) and c["name"]}


class _Report:
    def __init__(self) -> None:
        self.found: dict[str, Finding] = {}

    def add(self, check: str, detail: str) -> None:
        self.found.setdefault(check, Finding(check, detail, "block"))


def _check_paths(text: str, wall: Wall, allowed: frozenset[str], out: _Report) -> None:
    lowered = SLASHES_RE.sub("/", text.lower().replace("\\", "/"))
    if any(p in lowered for p in wall.paths):
        out.add("source-path", "contains a path of the contaminated or drafts side")
        return
    for token in PATHLIKE_RE.findall(lowered):
        parts = token.strip("/").split("/")[:MAX_PATH_PARTS]
        for i in range(len(parts)):
            for j in range(i + 2, min(len(parts), i + wall.rel_depth) + 1):
                sub = "/".join(parts[i:j])
                if sub in wall.rel_paths and sub not in allowed:
                    out.add("source-path", "contains a relative path of a source file")
                    return


def _check_names(text: str, wall: Wall, allowed: frozenset[str], out: _Report) -> None:
    lowered = text.lower()
    for name in wall.names:
        if name not in allowed and re.search(rf"(?<![A-Za-z0-9]){re.escape(name)}(?![A-Za-z0-9])", lowered):
            out.add("source-name", "mentions a name or revision id of the source")
            return


def _check_secrets(text: str, data: bool, out: _Report) -> None:
    for rx in SECRET_RES:
        if rx.search(text):
            out.add("secret", "contains a credential pattern that is not redacted")
            return
    if data:
        for m in HEADER_RE.finditer(text):
            if not MARKER_RE.search(m.group(2)):
                out.add("secret", f"the {m.group(1).lower()} header value is not redacted")
                return


def _check_identifiers(text: str, wall: Wall, allowed: frozenset[str], out: _Report) -> None:
    if wall.identifiers is None:
        return
    leaked = sorted({w for w in index.IDENT_RE.findall(text)
                     if w.casefold() in wall.identifiers and w.casefold() not in allowed})
    if leaked:
        out.add("identifiers", f"{len(leaked)} source identifier(s): {', '.join(leaked[:8])}")


def _check_verbatim(text: str, wall: Wall, out: _Report) -> None:
    if wall.shingles is None:
        return
    shared = index.shingles(text) & wall.shingles
    if shared:
        out.add("verbatim", f"{len(shared)} sampled token run(s) shared with the source")


def _check_text(text: str, wall: Wall, allowed: frozenset[str], rules: tuple[str, ...], data: bool,
                out: _Report) -> None:
    text = normal(text)
    for name in rules:
        if STRUCTURAL[name].search(text):
            out.add(name, f"matched the {name} rule")
    for form in (text, *decoded_forms(text)):
        _check_paths(form, wall, allowed, out)
        _check_names(form, wall, allowed, out)
        _check_secrets(form, data, out)
        _check_identifiers(form, wall, allowed, out)
        _check_verbatim(form, wall, out)


def _finish(wall: Wall, out: _Report) -> list[Finding]:
    if wall.identifiers is None:
        out.add("fingerprints", "no valid C/fingerprints.json; the identifier and verbatim checks cannot run")
    return list(out.found.values())


def scan_clean_text(text: str, task: Task, allowed=frozenset()) -> list[Finding]:
    wall = load_wall(task)
    out = _Report()
    _check_text(text, wall, _allowed(set(allowed)), PROSE_RULES, False, out)
    return _finish(wall, out)


def _sensitive(key: str) -> bool:
    folded = re.sub(r"[^a-z]", "", normal(key).lower())
    return any(folded.endswith(s) for s in SENSITIVE_KEYS)


def _unredacted(value) -> bool:
    if isinstance(value, str):
        return bool(value.strip()) and not MARKER_RE.search(value)
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _data_strings(node, out: _Report) -> list[str]:
    found, stack = [], [node]
    while stack:
        value = stack.pop()
        if isinstance(value, str):
            found.append(value)
        elif isinstance(value, list):
            stack.extend(value)
        elif isinstance(value, dict):
            for key, item in value.items():
                found.append(key)
                if _sensitive(key) and _unredacted(item):
                    out.add("secret", "a credential field of a payload holds a value that is not redacted")
                stack.append(item)
    return found


def split_spec(spec: dict) -> tuple[list[str], list[object]]:
    prose, data = [], []
    stack: list[tuple[tuple, object]] = [((), spec)]
    while stack:
        path, value = stack.pop()
        keys = tuple(p for p in path if isinstance(p, str))
        if keys in DATA_PATHS:
            data.append(value)
        elif isinstance(value, str):
            prose.append(value)
        elif isinstance(value, dict):
            stack.extend(((*path, k), v) for k, v in reversed(list(value.items())))
        elif isinstance(value, list):
            stack.extend(((*path, i), v) for i, v in reversed(list(enumerate(value))))
    return prose, data


def scan_spec(spec: dict, task: Task) -> list[Finding]:
    wall = load_wall(task)
    allowed = _allowed(public_names(spec))
    prose, data = split_spec(spec)
    out = _Report()
    _check_text("\n".join(prose), wall, allowed, PROSE_RULES, False, out)
    for node in data:
        _check_text("\n".join(_data_strings(node, out)), wall, allowed, DATA_RULES, True, out)
        _check_verbatim(normal(json.dumps(node, ensure_ascii=False)), wall, out)
    return _finish(wall, out)


def is_unit_spec(data) -> bool:
    return isinstance(data, dict) and isinstance(data.get("unit"), dict) and "behaviors" in data


def _fd_path(fd: int) -> Path | None:
    getpath = getattr(fcntl, "F_GETPATH", None)
    try:
        if getpath is not None:
            raw = fcntl.fcntl(fd, getpath, bytes(1024))
            return Path(os.fsdecode(raw.split(b"\0", 1)[0]))
        return Path(os.readlink(f"/proc/self/fd/{fd}"))
    except OSError:
        return None


def _inside(path: Path, task: Task, roots: tuple[Path, ...]) -> bool:
    return not is_within(path, task.c) and any(is_within(path, r) for r in roots)


def read_artifact(path: Path, task: Task, roots: tuple[Path, ...]) -> bytes:
    if not _inside(path, task, roots):
        raise TaskError(f"refused {path}: it is not in {', '.join(str(r) for r in roots)}")
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | getattr(os, "O_NONBLOCK", 0))
    except OSError as e:
        raise ArtifactError(f"cannot open {path.name} as a plain file ({e.strerror})") from e
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode):
            raise ArtifactError(f"{path.name} is not a regular file")
        real = _fd_path(fd)
        if real is not None and not _inside(real, task, roots):
            raise ArtifactError(f"{path.name} moved outside the allowed roots while it was opened")
        chunks, size = [], 0
        while size <= MAX_ARTIFACT_BYTES:
            chunk = os.read(fd, 65536)
            if not chunk:
                break
            chunks.append(chunk)
            size += len(chunk)
    finally:
        os.close(fd)
    if size > MAX_ARTIFACT_BYTES:
        raise ArtifactError(f"{path.name} is larger than {MAX_ARTIFACT_BYTES} bytes")
    return b"".join(chunks)


def _depth_ok(value) -> bool:
    stack = [(value, 1)]
    while stack:
        item, depth = stack.pop()
        if depth > MAX_DEPTH:
            return False
        if isinstance(item, dict):
            stack.extend((v, depth + 1) for v in item.values())
        elif isinstance(item, list):
            stack.extend((v, depth + 1) for v in item)
    return True


def parse_json(raw: bytes, name: str):
    try:
        data = json.loads(raw.decode("utf-8"))
    except UnicodeDecodeError as e:
        raise ArtifactError(f"{name} is not UTF-8") from e
    except RecursionError as e:
        raise ArtifactError(f"{name} nests deeper than {MAX_DEPTH} levels") from e
    except json.JSONDecodeError as e:
        raise NotJson(f"{name} is not JSON ({e.msg})") from e
    if not _depth_ok(data):
        raise ArtifactError(f"{name} nests deeper than {MAX_DEPTH} levels")
    return data


def scan_unit_artifact(path: Path, task: Task) -> list[Finding]:
    raw = read_artifact(path, task, (task.d, task.k))
    try:
        data = parse_json(raw, path.name)
    except NotJson:
        return scan_clean_text(raw.decode("utf-8"), task)
    except ArtifactError as e:
        return [Finding("malformed", str(e), "block")]
    if is_unit_spec(data):
        return scan_spec(data, task)
    return scan_clean_text("\n".join(strings_of(data)), task)
