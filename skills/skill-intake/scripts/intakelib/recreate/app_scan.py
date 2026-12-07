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
READ_CHUNK = 65536
PROSE_RULES = tuple(STRUCTURAL)
DATA_RULES = ("code-fence", "diff", "decompiler")
DATA_PATHS = (("example_payloads", "data"), ("scenarios", "steps", "input"), ("scenarios", "expect", "value"))
ARCHIVE_SUFFIXES = (".tar.gz", ".tgz", ".tar", ".zip", ".skill", ".git")
SOURCE_IDS = ("commit", "archive_sha256")
OPEN_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | getattr(os, "O_NONBLOCK", 0)
BASE64_RE = re.compile(r"[A-Za-z0-9+/_-]{24,}={0,2}")
SLASHES_RE = re.compile(r"/(?:\.?/)+")
PATHLIKE_RE = re.compile(r"(?<![A-Za-z0-9_.@+-])[A-Za-z0-9_.@+-]+(?:/[A-Za-z0-9_.@+-]+)+")
MARKER_RE = re.compile(r"\[REDACTED(?::[^\]\s]{0,64})?\]", re.I)
NON_LETTER_RE = re.compile(r"[^a-z]")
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
    try:
        data = read_json(path)
    except (OSError, ValueError, RecursionError):
        return {}
    return data if isinstance(data, dict) else {}


def _field(data: dict, key: str, kind: type):
    value = data.get(key)
    return value if isinstance(value, kind) else kind()


def _stem(raw: str) -> str:
    name = PurePosixPath(raw.rstrip("/")).name
    for suffix in ARCHIVE_SUFFIXES:
        if name.lower().endswith(suffix):
            return name[: -len(suffix)]
    return name


def _source_names(inventory: dict) -> set[str]:
    src = _field(inventory, "source", dict)
    url_parts = _field(src, "url", str).rstrip("/").split("/")[-2:]
    names = {_stem(p) for p in url_parts}
    names.add(_stem(_field(src, "input", str)))
    names.update(_field(src, key, str) for key in SOURCE_IDS)
    names.add(_field(inventory, "tree_sha256", str))
    return {n.lower() for n in names if len(n) >= MIN_NAME}


def _local_input(inventory: dict) -> list[str]:
    raw = _field(_field(inventory, "source", dict), "input", str).rstrip("/")
    return [raw] if raw.startswith("/") else []


def _forbidden_paths(task: Task, inventory: dict) -> tuple[str, ...]:
    roots = [task.c, task.d, task.base / "contaminated", task.base / "drafts"]
    found = [str(p) for p in roots] + [f"contaminated/{task.id}", f"drafts/{task.id}"] + _local_input(inventory)
    return tuple(sorted({p.lower() for p in found}))


def _fingerprints(task: Task) -> tuple[frozenset[str] | None, frozenset[str] | None]:
    fp = _json_or_empty(task.c / "fingerprints.json")
    idents, prints = fp.get("identifiers"), fp.get("shingles")
    if not isinstance(idents, list) or not isinstance(prints, list):
        return None, None
    return frozenset(str(i).casefold() for i in idents), frozenset(str(s) for s in prints)


def _rel_paths(inventory: dict) -> frozenset[str]:
    paths = (f.get("path") for f in _field(inventory, "files", list) if isinstance(f, dict))
    return frozenset(p.strip("/").lower() for p in paths if isinstance(p, str) and "/" in p.strip("/"))


def _depth(rel: frozenset[str]) -> int:
    return max((p.count("/") + 1 for p in rel), default=0)


def load_wall(task: Task) -> Wall:
    inventory = _json_or_empty(task.c / "inventory.json")
    rel = _rel_paths(inventory)
    names = tuple(sorted(_source_names(inventory)))
    return Wall(_forbidden_paths(task, inventory), names, rel, _depth(rel), *_fingerprints(task))


def normal(text: str) -> str:
    text = unicodedata.normalize("NFKC", text)
    text = "".join(ch for ch in text if unicodedata.category(ch) != "Cf")
    return "\n".join(line for line in text.splitlines() if line.strip())


def _base64_text(blob: str) -> str | None:
    blob = blob.rstrip("=").translate(str.maketrans("-_", "+/"))
    try:
        text = base64.b64decode(blob + "=" * (-len(blob) % 4), validate=True).decode("utf-8")
    except (binascii.Error, ValueError):
        return None
    return text if text and all(ch.isprintable() or ch.isspace() for ch in text) else None


def _unquoted_forms(text: str) -> list[str]:
    forms = [text]
    for _ in range(UNQUOTE_ROUNDS):
        plain = unquote(forms[-1])
        if plain == forms[-1]:
            break
        forms.append(plain)
    return forms[1:]


def _base64_forms(text: str) -> list[str]:
    blobs, budget = [], MAX_ARTIFACT_BYTES
    for m in BASE64_RE.finditer(text):
        budget -= len(m.group(0))
        if budget < 0:
            break
        blobs.append(m.group(0))
    return [normal(t) for t in map(_base64_text, blobs) if t is not None]


def decoded_forms(text: str) -> list[str]:
    forms = _unquoted_forms(text) if "%" in text else []
    if "&" in text:
        forms.append(html.unescape(text))
    return forms + _base64_forms(text)


def _allowed(names: set[str]) -> frozenset[str]:
    words = {w for n in names for w in index.IDENT_RE.findall(n)}
    return frozenset(x.casefold() for x in names | words)


def _contract_name(item) -> str:
    return item.get("name") if isinstance(item, dict) and isinstance(item.get("name"), str) else ""


def public_names(spec) -> set[str]:
    contract = spec.get("public_contract") if isinstance(spec, dict) else None
    return set(map(_contract_name, contract)) - {""} if isinstance(contract, list) else set()


def _sub_paths(token: str, depth: int):
    parts = token.strip("/").split("/")[:MAX_PATH_PARTS]
    for start in range(len(parts)):
        for end in range(start + 2, min(len(parts), start + depth) + 1):
            yield "/".join(parts[start:end])


def _sensitive(key: str) -> bool:
    folded = NON_LETTER_RE.sub("", normal(key).lower())
    return folded.endswith(SENSITIVE_KEYS)


def _unredacted(value) -> bool:
    if isinstance(value, str):
        return bool(value.strip()) and not MARKER_RE.search(value)
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _header_leak(text: str) -> str | None:
    for m in HEADER_RE.finditer(text):
        if not MARKER_RE.search(m.group(2)):
            return m.group(1).lower()
    return None


def _nodes(node):
    stack = [node]
    while stack:
        value = stack.pop()
        yield value
        if isinstance(value, dict):
            stack.extend(value.values())
        elif isinstance(value, list):
            stack.extend(value)


class Scan:
    def __init__(self, wall: Wall, allowed: frozenset[str]) -> None:
        self.wall = wall
        self.allowed = allowed
        self.found: dict[str, Finding] = {}

    def add(self, check: str, detail: str) -> None:
        self.found.setdefault(check, Finding(check, detail, "block"))

    def _rel_path_hit(self, lowered: str) -> bool:
        subs = (s for token in PATHLIKE_RE.findall(lowered) for s in _sub_paths(token, self.wall.rel_depth))
        return any(s in self.wall.rel_paths and s not in self.allowed for s in subs)

    def paths(self, text: str) -> None:
        lowered = SLASHES_RE.sub("/", text.lower().replace("\\", "/"))
        if any(p in lowered for p in self.wall.paths):
            self.add("source-path", "contains a path of the contaminated or drafts side")
        elif self._rel_path_hit(lowered):
            self.add("source-path", "contains a relative path of a source file")

    def names(self, text: str) -> None:
        lowered = text.lower()
        names = (n for n in self.wall.names if n not in self.allowed)
        if any(re.search(rf"(?<![A-Za-z0-9]){re.escape(n)}(?![A-Za-z0-9])", lowered) for n in names):
            self.add("source-name", "mentions a name or revision id of the source")

    def secrets(self, text: str, data: bool) -> None:
        if any(rx.search(text) for rx in SECRET_RES):
            self.add("secret", "contains a credential pattern that is not redacted")
        header = _header_leak(text) if data else None
        if header:
            self.add("secret", f"the {header} header value is not redacted")

    def identifiers(self, text: str) -> None:
        known = self.wall.identifiers or frozenset()
        words = {w for w in index.IDENT_RE.findall(text) if w.casefold() in known}
        leaked = sorted(w for w in words if w.casefold() not in self.allowed)
        if leaked:
            self.add("identifiers", f"{len(leaked)} source identifier(s): {', '.join(leaked[:8])}")

    def verbatim(self, text: str) -> None:
        shared = index.shingles(text) & (self.wall.shingles or frozenset())
        if shared:
            self.add("verbatim", f"{len(shared)} sampled token run(s) shared with the source")

    def rules(self, text: str, rules: tuple[str, ...]) -> None:
        for name in rules:
            if STRUCTURAL[name].search(text):
                self.add(name, f"matched the {name} rule")

    def text(self, text: str, rules: tuple[str, ...], data: bool) -> None:
        text = normal(text)
        self.rules(text, rules)
        for form in (text, *decoded_forms(text)):
            self.paths(form)
            self.names(form)
            self.secrets(form, data)
            self.identifiers(form)
            self.verbatim(form)

    def fields(self, mapping: dict) -> None:
        if any(_sensitive(k) and _unredacted(v) for k, v in mapping.items()):
            self.add("secret", "a credential field of a payload holds a value that is not redacted")

    def data_strings(self, node) -> list[str]:
        found = []
        for value in _nodes(node):
            if isinstance(value, str):
                found.append(value)
            elif isinstance(value, dict):
                found.extend(value)
                self.fields(value)
        return found

    def data(self, node) -> None:
        self.text("\n".join(self.data_strings(node)), DATA_RULES, True)
        self.verbatim(normal(json.dumps(node, ensure_ascii=False)))

    def findings(self) -> list[Finding]:
        if self.wall.identifiers is None:
            self.add("fingerprints", "no valid C/fingerprints.json; the identifier and verbatim checks cannot run")
        return list(self.found.values())


def scan_clean_text(text: str, task: Task, allowed=frozenset()) -> list[Finding]:
    scan = Scan(load_wall(task), _allowed(set(allowed)))
    scan.text(text, PROSE_RULES, False)
    return scan.findings()


def _entries(path: tuple, value) -> list[tuple[tuple, object]]:
    if isinstance(value, dict):
        return [((*path, k), v) for k, v in value.items()]
    if isinstance(value, list):
        return [((*path, i), v) for i, v in enumerate(value)]
    return []


def _is_data(path: tuple) -> bool:
    return tuple(p for p in path if isinstance(p, str)) in DATA_PATHS


def split_spec(spec: dict) -> tuple[list[str], list[object]]:
    prose, data = [], []
    stack: list[tuple[tuple, object]] = [((), spec)]
    while stack:
        path, value = stack.pop()
        if _is_data(path):
            data.append(value)
        elif isinstance(value, str):
            prose.append(value)
        else:
            stack.extend(reversed(_entries(path, value)))
    return prose, data


def scan_spec(spec: dict, task: Task) -> list[Finding]:
    scan = Scan(load_wall(task), _allowed(public_names(spec)))
    prose, data = split_spec(spec)
    scan.text("\n".join(prose), PROSE_RULES, False)
    for node in data:
        scan.data(node)
    return scan.findings()


def is_unit_spec(data) -> bool:
    return isinstance(data, dict) and isinstance(data.get("unit"), dict) and "behaviors" in data


def _fd_path(fd: int) -> Path | None:
    getpath = getattr(fcntl, "F_GETPATH", None)
    try:
        if getpath is not None:
            return Path(os.fsdecode(fcntl.fcntl(fd, getpath, bytes(1024)).split(b"\0", 1)[0]))
        return Path(os.readlink(f"/proc/self/fd/{fd}"))
    except OSError:
        return None


def _inside(path: Path, task: Task, roots: tuple[Path, ...]) -> bool:
    return not is_within(path, task.c) and any(is_within(path, r) for r in roots)


def _open_plain(path: Path) -> int:
    try:
        return os.open(path, OPEN_FLAGS)
    except OSError as e:
        raise ArtifactError(f"cannot open {path.name} as a plain file ({e.strerror})") from e


def _check_open(fd: int, path: Path, task: Task, roots: tuple[Path, ...]) -> None:
    if not stat.S_ISREG(os.fstat(fd).st_mode):
        raise ArtifactError(f"{path.name} is not a regular file")
    real = _fd_path(fd)
    if real is not None and not _inside(real, task, roots):
        raise ArtifactError(f"{path.name} moved outside the allowed roots while it was opened")


def _read_capped(fd: int, name: str) -> bytes:
    chunks, size = [], 0
    chunk = os.read(fd, READ_CHUNK)
    while chunk and size <= MAX_ARTIFACT_BYTES:
        chunks.append(chunk)
        size += len(chunk)
        chunk = os.read(fd, READ_CHUNK)
    if size > MAX_ARTIFACT_BYTES:
        raise ArtifactError(f"{name} is larger than {MAX_ARTIFACT_BYTES} bytes")
    return b"".join(chunks)


def read_artifact(path: Path, task: Task, roots: tuple[Path, ...]) -> bytes:
    if not _inside(path, task, roots):
        raise TaskError(f"refused {path}: it is not in {', '.join(str(r) for r in roots)}")
    fd = _open_plain(path)
    try:
        _check_open(fd, path, task, roots)
        return _read_capped(fd, path.name)
    finally:
        os.close(fd)


def _depth_ok(value) -> bool:
    stack = [(value, 1)]
    while stack:
        item, depth = stack.pop()
        if depth > MAX_DEPTH:
            return False
        children = item.values() if isinstance(item, dict) else item if isinstance(item, list) else ()
        stack.extend((v, depth + 1) for v in children)
    return True


def _decode(raw: bytes, name: str) -> str:
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError as e:
        raise ArtifactError(f"{name} is not UTF-8") from e


def _shallow(data, name: str):
    if not _depth_ok(data):
        raise ArtifactError(f"{name} nests deeper than {MAX_DEPTH} levels")
    return data


def parse_json(raw: bytes, name: str):
    try:
        data = json.loads(_decode(raw, name))
    except RecursionError as e:
        raise ArtifactError(f"{name} nests deeper than {MAX_DEPTH} levels") from e
    except json.JSONDecodeError as e:
        raise NotJson(f"{name} is not JSON ({e.msg})") from e
    return _shallow(data, name)


def _scan_json(data, task: Task) -> list[Finding]:
    if is_unit_spec(data):
        return scan_spec(data, task)
    return scan_clean_text("\n".join(strings_of(data)), task)


def scan_unit_artifact(path: Path, task: Task) -> list[Finding]:
    raw = read_artifact(path, task, (task.d, task.k))
    try:
        return _scan_json(parse_json(raw, path.name), task)
    except NotJson:
        return scan_clean_text(raw.decode("utf-8"), task)
    except ArtifactError as e:
        return [Finding("malformed", str(e), "block")]
