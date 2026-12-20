from __future__ import annotations

import base64
import binascii
import codecs
import fcntl
import hashlib
import html
import json
import math
import os
import re
import stat
import unicodedata
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from urllib.parse import unquote

from .. import evidence, index, schema
from ..scan import STRUCTURAL, Finding, passed
from ..task import Task, TaskError, is_within, now, write_json
from . import authority, state

MAX_ARTIFACT_BYTES = 1_000_000
MAX_DEPTH = 64
DECODE_ROUNDS = 3
DECODE_BUDGET = 4 * MAX_ARTIFACT_BYTES
PUBLIC_NAMES = "public-names.json"
MAX_PUBLIC_NAMES = 500
MAX_PUBLIC_NAME = 200
PATH_PUNCTUATION = ".@+/-"
EDGE_CHARS = "'\"()[]{}<>,;:!?."
MAX_NAMED_GAPS = 20
MIN_NAME = 4
READ_CHUNK = 65536
PROSE_RULES = tuple(STRUCTURAL)
DATA_RULES = ("code-fence", "diff", "decompiler")
DATA_PATHS = (("example_payloads", "data"), ("scenarios", "steps", "input"), ("scenarios", "expect", "value"))
ARCHIVE_SUFFIXES = (".tar.gz", ".tgz", ".tar", ".zip", ".skill", ".git")
SOURCE_IDS = ("commit", "archive_sha256")
REDACTION_KINDS = ("secret", "private-key", "header", "userinfo", "token", "suppressed")
SCANS = "scans"
SPEC_FILE = "spec.json"
OPEN_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | getattr(os, "O_NONBLOCK", 0)
BASE64_RE = re.compile(r"[A-Za-z0-9+/_-]{24,}={0,2}")
SLASHES_RE = re.compile(r"/(?:\.?/)+")
BLANKS_RE = re.compile(r"\s+")
REDACTED_RE = re.compile(r"(?:(?:bearer|basic)[ \t]+)?\[REDACTED:(?:" + "|".join(REDACTION_KINDS) + r")\]", re.I)
SURROGATE_RE = re.compile("[\ud800-\udfff]")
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
class SourcePaths:
    trie: tuple[dict, set]
    top: frozenset[str]
    firsts: dict[str, tuple[int, ...]]
    head: int
    tail: int
    runs: re.Pattern


@dataclass(frozen=True)
class Wall:
    paths: tuple[str, ...]
    names: re.Pattern | None
    source: SourcePaths
    inventory: bool
    coverage: str | None
    identifiers: frozenset[str] | None
    shingles: frozenset[str] | None

    def problems(self) -> list[tuple[str, str]]:
        found = [] if self.inventory else [("inventory", "no valid C/inventory.json; the source-path and "
                                                          "source-name checks cannot run")]
        if self.identifiers is None:
            return found + [("fingerprints", "no valid C/fingerprints.json; the identifier and verbatim checks "
                                             "cannot run")]
        return found + ([("fingerprints", self.coverage)] if self.coverage else [])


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


def code_shaped(name: str) -> bool:
    return index.is_distinctive(name) or "-" in name.strip("-")


def _inventory_paths(inventory: dict) -> list[str]:
    files = (f.get("path") for f in _field(inventory, "files", list) if isinstance(f, dict))
    return [p for p in files if isinstance(p, str)]


def _folder_names(inventory: dict) -> set[str]:
    folders = (part for p in _inventory_paths(inventory) for part in PurePosixPath(p).parts[:-1])
    return {part for part in folders if code_shaped(part)}


def _capability_id(item) -> str:
    cid = item.get("capability_id") if isinstance(item, dict) else None
    return cid if isinstance(cid, str) and code_shaped(cid) else ""


def _capability_names(listing: dict) -> set[str]:
    return set(map(_capability_id, _field(listing, "capabilities", list))) - {""}


def _names_pattern(names: set[str]) -> re.Pattern | None:
    found = sorted({n.lower() for n in names if len(n) >= MIN_NAME}, key=lambda n: (-len(n), n))
    if not found:
        return None
    return re.compile(r"(?<![a-z0-9])(?:" + "|".join(map(re.escape, found)) + r")(?![a-z0-9])")


def _local_input(inventory: dict) -> list[str]:
    raw = _field(_field(inventory, "source", dict), "input", str).rstrip("/")
    return [raw] if raw.startswith("/") else []


def _forbidden_paths(task: Task, inventory: dict) -> tuple[str, ...]:
    roots = [task.c, task.d, task.base / "contaminated", task.base / "drafts"]
    found = [str(p) for p in roots] + [f"contaminated/{task.id}", f"drafts/{task.id}"] + _local_input(inventory)
    return tuple(sorted({p.lower() for p in found}))


def _trusted_or_empty(task: Task, name: str) -> dict:
    path = task.c / name
    if not path.exists() and not path.is_symlink():
        return {}
    try:
        data = json.loads(authority.check(task, path))
    except (ValueError, RecursionError):
        return {}
    return data if isinstance(data, dict) else {}


def _fingerprints(fp: dict) -> tuple[frozenset[str] | None, frozenset[str] | None]:
    idents, prints = fp.get("identifiers"), fp.get("shingles")
    if not isinstance(idents, list) or not isinstance(prints, list):
        return None, None
    return frozenset(str(i).casefold() for i in idents), frozenset(str(s) for s in prints)


def path_key(raw: str) -> str:
    text = unicodedata.normalize("NFKC", raw).lower().replace("\\", "/")
    return BLANKS_RE.sub(" ", SLASHES_RE.sub("/", text)).strip("/ ")


def _listed_paths(inventory: dict, fp: dict) -> dict[str, str]:
    raws = [p for p in [*_inventory_paths(inventory), *_field(fp, "paths", list)] if isinstance(p, str)]
    return {raw: key for raw in raws if (key := path_key(raw))}


def _extra_char(ch: str) -> bool:
    return not (ch.isalnum() or ch == "_" or ch.isspace() or ch in PATH_PUNCTUATION)


def _run_pattern(keys: set[str]) -> re.Pattern:
    extra = "".join(sorted({ch for key in keys for ch in key if _extra_char(ch)}))
    word = r"[\w" + re.escape(PATH_PUNCTUATION + extra) + "]"
    return re.compile(rf"{word}+(?:[ \t]+{word}+)*")


def _top_name(raw: str, key: str) -> bool:
    words = unicodedata.normalize("NFKC", raw).split()
    return "/" not in key and ("." in key or any(map(code_shaped, words)))


def _trie(keys) -> tuple[dict, set]:
    root: tuple[dict, set] = ({}, set())
    for key in keys:
        *head, last = key.split("/")
        node = root
        for part in head:
            node = node[0].setdefault(part, ({}, set()))
        node[1].add(last)
    return root


def _first_words(names) -> dict[str, tuple[int, ...]]:
    found: dict[str, set[int]] = {}
    for name in names:
        words = name.split(" ")
        found.setdefault(words[0].strip(EDGE_CHARS), set()).add(len(words))
    return {first: tuple(sorted(counts)) for first, counts in found.items()}


def _most_words(parts) -> int:
    return max((part.count(" ") + 1 for part in parts), default=1)


def source_paths(inventory: dict, fp: dict) -> SourcePaths:
    listed = _listed_paths(inventory, fp)
    nested = {k for k in listed.values() if "/" in k}
    top = frozenset(k for raw, k in listed.items() if _top_name(raw, k))
    head, tail = _most_words(k.split("/")[0] for k in nested), _most_words(k.rsplit("/", 1)[1] for k in nested)
    return SourcePaths(_trie(nested), top, _first_words(top), head, tail, _run_pattern(set(listed.values())))


def _inventory_ok(inventory: dict) -> bool:
    return isinstance(inventory.get("files"), list) and isinstance(inventory.get("source"), dict)


def _gaps(coverage: dict) -> str:
    omitted = [o for o in _field(coverage, "omitted", list) if isinstance(o, dict)]
    named = ", ".join(f"{o.get('path')} ({o.get('reason')})" for o in omitted[:MAX_NAMED_GAPS])
    more = f" and {len(omitted) - MAX_NAMED_GAPS} more" if len(omitted) > MAX_NAMED_GAPS else ""
    parts = [f"it omits {named}{more}"] if omitted else []
    parts += ["its identifier or shingle list is truncated"] if coverage.get("truncated") else []
    return "; ".join(parts) or "coverage.complete is not true"


def coverage_problem(fp: dict) -> str | None:
    coverage = fp.get("coverage")
    if not isinstance(coverage, dict):
        return "C/fingerprints.json has no coverage record; run recreate acquire again"
    if coverage.get("complete") is True:
        return None
    return f"C/fingerprints.json does not cover the whole source: {_gaps(coverage)}"


def _named(items: list[str]) -> str:
    more = f" and {len(items) - MAX_NAMED_GAPS} more" if len(items) > MAX_NAMED_GAPS else ""
    return ", ".join(evidence.escape(i) for i in items[:MAX_NAMED_GAPS]) + more


def _capture_ids(task: Task) -> set[str]:
    from .web_observe import CAPTURE_RECORD
    return {m.group(1) for m in map(CAPTURE_RECORD.match, authority.recorded(task)) if m}


def _unwalled_captures(fp: dict, ids: set[str]) -> str | None:
    merged = set(_field(_field(fp, "coverage", dict), "fingerprinted", list))
    lost = sorted(i for i in ids if f"runs/{i}/capture.json" not in merged)
    return (f"C/fingerprints.json does not hold the fingerprints of capture {_named(lost)}; run any recreate web "
            "command again to merge them") if lost else None


def _capture_folders(runs: Path) -> set[Path]:
    from .web_observe import CAPTURE_PREFIX
    return set(runs.glob(f"{CAPTURE_PREFIX}*")) | {p.parent for p in runs.glob("*/scripts")}


def _holds_files(folder: Path) -> bool:
    return any(p.is_symlink() or not p.is_dir() for p in folder.rglob("*"))


def _orphan_folders(task: Task, ids: set[str]) -> str | None:
    folders = sorted(f"C/runs/{p.name}/" for p in _capture_folders(task.c / "runs")
                     if p.name not in ids and _holds_files(p))
    return (f"{_named(folders)} holds files of no recorded web capture, and the wall has no fingerprints for "
            "them; remove each folder named") if folders else None


def _capture_problem(task: Task, fp: dict) -> str | None:
    ids = _capture_ids(task)
    return "; ".join(filter(None, (_unwalled_captures(fp, ids), _orphan_folders(task, ids)))) or None


def load_wall(task: Task) -> Wall:
    inventory = _trusted_or_empty(task, "inventory.json")
    fp = _trusted_or_empty(task, "fingerprints.json")
    listing = _trusted_or_empty(task, "capabilities.json")
    names = _names_pattern(_source_names(inventory) | _folder_names(inventory) | _capability_names(listing))
    return Wall(_forbidden_paths(task, inventory), names, source_paths(inventory, fp), _inventory_ok(inventory),
                coverage_problem(fp) or _capture_problem(task, fp), *_fingerprints(fp))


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


def _base64_forms(text: str) -> list[str]:
    blobs, budget = [], MAX_ARTIFACT_BYTES
    for m in BASE64_RE.finditer(text):
        budget -= len(m.group(0))
        if budget < 0:
            break
        blobs.append(m.group(0))
    return [t for t in map(_base64_text, blobs) if t is not None]


def _decoded_once(text: str) -> list[str]:
    forms = [unquote(text)] if "%" in text else []
    forms += [html.unescape(text)] if "&" in text else []
    return forms + _base64_forms(text)


class Decoder:
    def __init__(self, text: str) -> None:
        self.seen = {text}
        self.budget = DECODE_BUDGET

    def keep(self, form: str) -> bool:
        if form in self.seen or len(form) > self.budget:
            return False
        self.seen.add(form)
        self.budget -= len(form)
        return True

    def next_round(self, frontier: list[str]) -> list[str]:
        raw = (form for text in frontier for form in _decoded_once(text) if len(form) <= self.budget)
        return [form for form in map(normal, raw) if self.keep(form)]


def decoded_forms(text: str) -> list[str]:
    decoder, frontier, forms = Decoder(text), [text], []
    for _ in range(DECODE_ROUNDS):
        frontier = decoder.next_round(frontier)
        forms += frontier
    return forms


def _allowed(names: set[str]) -> frozenset[str]:
    return frozenset(x.casefold() for x in names)


def _contract_name(item) -> str:
    return item.get("name") if isinstance(item, dict) and isinstance(item.get("name"), str) else ""


def public_names(spec) -> set[str]:
    contract = spec.get("public_contract") if isinstance(spec, dict) else None
    return set(map(_contract_name, contract)) - {""} if isinstance(contract, list) else set()


def _heads(segment: str, most: int) -> set[str]:
    words = segment.rsplit(" ", most)[-most:]
    found = set()
    for n in range(1, len(words) + 1):
        head = " ".join(words[-n:])
        found.update((head, head.lstrip(EDGE_CHARS)))
    return found


def _tails(segment: str, most: int) -> set[str]:
    words = segment.split(" ", most)[:most]
    found = set()
    for n in range(1, len(words) + 1):
        tail = " ".join(words[:n])
        found.update((tail.rstrip("."), tail.rstrip(EDGE_CHARS)))
    return found


def _walk(segments: list[str], at: int, node: tuple, most: int) -> bool:
    for index in range(at, len(segments)):
        segment = segments[index]
        if node[1] and not node[1].isdisjoint(_tails(segment, most)):
            return True
        node = node[0].get(segment)
        if node is None:
            return False
    return False


def _nested_hit(segments: list[str], source: SourcePaths) -> bool:
    for at in range(len(segments) - 1):
        nodes = filter(None, map(source.trie[0].get, _heads(segments[at], source.head)))
        if any(_walk(segments, at + 1, node, source.tail) for node in nodes):
            return True
    return False


def _top_window(window: str, source: SourcePaths) -> bool:
    return "/" not in window and not source.top.isdisjoint((window.rstrip("."), window.strip(EDGE_CHARS)))


def _top_hit(words: list[str], source: SourcePaths) -> bool:
    for at, word in enumerate(words):
        counts = source.firsts.get(word.strip(EDGE_CHARS), ())
        if any(_top_window(" ".join(words[at:at + n]), source) for n in counts):
            return True
    return False


def _run_hit(run: str, source: SourcePaths) -> bool:
    run = BLANKS_RE.sub(" ", run)
    return _top_hit(run.split(" "), source) or _nested_hit(run.split("/"), source)


def _sensitive(key: str) -> bool:
    folded = NON_LETTER_RE.sub("", normal(key).lower())
    return folded.endswith(SENSITIVE_KEYS)


def redacted(text: str) -> bool:
    return REDACTED_RE.fullmatch(text.strip()) is not None


def _plain_value(value) -> bool:
    if isinstance(value, str):
        return bool(value.strip()) and not redacted(value)
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _unredacted(value) -> bool:
    return any(_plain_value(v) for v in _nodes(value))


def _header_leak(text: str) -> str | None:
    for m in HEADER_RE.finditer(text):
        if not redacted(m.group(2)):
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
    def __init__(self, wall: Wall, allowed: frozenset[str], public: frozenset[str] = frozenset(),
                 waiting: frozenset[str] = frozenset()) -> None:
        self.wall = wall
        self.allowed = allowed
        self.public = public
        self.waiting = waiting
        self.found: dict[str, Finding] = {}

    def add(self, check: str, detail: str) -> None:
        self.found.setdefault(check, Finding(check, detail, "block"))

    def _rel_path_hit(self, lowered: str) -> bool:
        source = self.wall.source
        return any(_run_hit(run, source) for run in source.runs.findall(lowered))

    def paths(self, text: str) -> None:
        lowered = SLASHES_RE.sub("/", text.lower().replace("\\", "/"))
        if any(p in lowered for p in self.wall.paths):
            self.add("source-path", "contains a path of the contaminated or drafts side")
        elif self._rel_path_hit(lowered):
            self.add("source-path", "contains a relative path of a source file")

    def names(self, text: str) -> None:
        if self.wall.names is not None and self.wall.names.search(text.lower()):
            self.add("source-name", "mentions a name, revision id, capability id or folder name of the source")

    def secrets(self, text: str, data: bool) -> None:
        if any(rx.search(text) for rx in SECRET_RES):
            self.add("secret", "contains a credential pattern that is not redacted")
        header = _header_leak(text) if data else None
        if header:
            self.add("secret", f"the {header} header value is not redacted")

    def identifiers(self, text: str) -> None:
        known = self.wall.identifiers or frozenset()
        words = {w for w in index.IDENT_RE.findall(text) if w.casefold() in known}
        leaked = sorted(w for w in words if w.casefold() not in self.allowed and w not in self.public)
        if leaked:
            self.add("identifiers", f"{len(leaked)} source identifier(s): {', '.join(leaked[:8])}{self.hint(leaked)}")

    def hint(self, leaked: list[str]) -> str:
        waiting = [w for w in leaked if w in self.waiting]
        if not waiting:
            return ""
        return (f"; O/{PUBLIC_NAMES} does not list the public_contract name(s) {', '.join(waiting[:8])}; "
                "the operator adds each exact name to its public_names list")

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
        for form in (text, *decoded_forms(text)):
            self.rules(form, rules)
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
        for check, detail in self.wall.problems():
            self.add(check, detail)
        return list(self.found.values())


def _public_name(value) -> bool:
    return isinstance(value, str) and 1 <= len(value) <= MAX_PUBLIC_NAME


def _too_many(names: list) -> str | None:
    return f"it lists more than {MAX_PUBLIC_NAMES} names" if len(names) > MAX_PUBLIC_NAMES else None


def _bad_length(names: list) -> str | None:
    valid = all(map(_public_name, names))
    return None if valid else f"each name must be a string of 1 to {MAX_PUBLIC_NAME} characters"


def _repeated_name(names: list) -> str | None:
    return "it lists a name 2 times" if len(set(names)) != len(names) else None


NAME_RULES = (_too_many, _bad_length, _repeated_name)


def _names_problem(doc: dict) -> str | None:
    names = doc.get("public_names")
    if set(doc) != {"public_names"} or not isinstance(names, list):
        return "it must be a JSON object with 1 key, public_names, that holds a list"
    return next((p for p in (rule(names) for rule in NAME_RULES) if p), None)


def _approval_doc(task: Task) -> dict:
    path = state.operator_root(task) / PUBLIC_NAMES
    return authority.trusted(task, path).doc if os.path.lexists(path) else {"public_names": []}


def approved_public_names(task: Task) -> tuple[frozenset[str], str | None]:
    try:
        doc = _approval_doc(task)
    except TaskError as e:
        return frozenset(), f"O/{PUBLIC_NAMES} is damaged ({e})"
    problem = _names_problem(doc)
    damaged = (frozenset(), f"O/{PUBLIC_NAMES} is damaged: {problem}")
    return damaged if problem else (frozenset(doc["public_names"]), None)


def _scan_for(task: Task, declared: set[str], allowed=frozenset()) -> Scan:
    approved, problem = approved_public_names(task)
    scan = Scan(load_wall(task), _allowed(set(allowed)), frozenset(declared & approved),
                frozenset(declared - approved))
    if problem:
        scan.add("public-names", problem)
    return scan


def scan_clean_text(text: str, task: Task, allowed=frozenset(), public=frozenset()) -> list[Finding]:
    scan = _scan_for(task, set(public), allowed)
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
    scan = _scan_for(task, public_names(spec))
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


def require_shallow(doc) -> None:
    stack = [(doc, 1)]
    while stack:
        item, depth = stack.pop()
        if depth > MAX_DEPTH:
            raise ValueError(f"the document nests deeper than {MAX_DEPTH} levels")
        children = item.values() if isinstance(item, dict) else item if isinstance(item, list) else ()
        stack.extend((child, depth + 1) for child in children)


def _decode(raw: bytes, name: str) -> str:
    if raw.startswith(codecs.BOM_UTF8):
        raise NotJson(f"{name} starts with a UTF-8 byte order mark; write UTF-8 JSON with no byte order mark")
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError as e:
        raise ArtifactError(f"{name} is not UTF-8") from e


def _texts(data):
    for value in _nodes(data):
        if isinstance(value, str):
            yield value
        elif isinstance(value, dict):
            yield from value


def _checked(data, name: str):
    try:
        require_shallow(data)
    except ValueError:
        raise ArtifactError(f"{name} nests deeper than {MAX_DEPTH} levels") from None
    if any(SURROGATE_RE.search(s) for s in _texts(data)):
        raise ArtifactError(f"{name} holds a string with a lone surrogate, which is not Unicode text")
    return data


def _finite(text: str) -> float:
    value = float(text)
    if not math.isfinite(value):
        raise ValueError(f"the number {text[:24]} is not finite")
    return value


def _no_constant(text: str):
    raise ValueError(f"{text} is not a JSON number")


def _unique_members(pairs: list[tuple[str, object]]) -> dict:
    members = dict(pairs)
    if len(members) != len(pairs):
        raise ArtifactError("a JSON object repeats the key of a member; a repeated key hides a value")
    return members


def parse_json(raw: bytes, name: str):
    try:
        data = json.loads(_decode(raw, name), parse_float=_finite, parse_constant=_no_constant,
                          object_pairs_hook=_unique_members)
    except RecursionError as e:
        raise ArtifactError(f"{name} nests deeper than {MAX_DEPTH} levels") from e
    except json.JSONDecodeError as e:
        raise NotJson(f"{name} is not JSON ({e.msg})") from e
    except ValueError as e:
        raise ArtifactError(f"{name} holds a number that is not supported ({e})") from e
    return _checked(data, name)


def _draft_spec(task: Task, path: Path) -> bool:
    return path.name == SPEC_FILE and _draft_rel(task, path) is not None


def _scan_json(data, task: Task, spec: bool) -> list[Finding]:
    spec = spec or is_unit_spec(data)
    invalid = spec and bool(schema.validate(data, state.load_schema("app-unit-spec")))
    if spec and not invalid:
        return scan_spec(data, task)
    scan = _scan_for(task, set())
    if invalid:
        scan.add("schema", "the unit spec does not match app-unit-spec.schema.json; handoff refuses it")
    scan.text("\n".join(scan.data_strings(data)), PROSE_RULES, False)
    return scan.findings()


def _scan_raw(raw: bytes, path: Path, task: Task) -> list[Finding]:
    try:
        return _scan_json(parse_json(raw, path.name), task, _draft_spec(task, path))
    except NotJson:
        return scan_clean_text(raw.decode("utf-8"), task)
    except ArtifactError as e:
        return [Finding("malformed", str(e), "block")]


def _draft_rel(task: Task, path: Path) -> str | None:
    return f"D/drafts/{path.parent.name}/{path.name}" if path.parent.parent == task.d / "drafts" else None


def _scan_record_path(task: Task, rel: str) -> Path:
    return state.authority_root(task) / SCANS / f"{rel}.json"


def _record_scan(task: Task, path: Path, raw: bytes, findings: list[Finding]) -> None:
    rel = _draft_rel(task, path)
    if rel is None:
        return
    blocked = sorted({f.check for f in findings if f.severity == "block"})
    write_json(_scan_record_path(task, rel), {"path": rel, "sha256": hashlib.sha256(raw).hexdigest(),
                                              "passed": passed(findings), "checks": blocked, "scanned": now()})


def scan_unit_artifact(path: Path, task: Task) -> list[Finding]:
    raw = read_artifact(path, task, (task.d, task.k))
    findings = _scan_raw(raw, path, task)
    _record_scan(task, path, raw, findings)
    return findings


def _scan_doc(task: Task, rel: str) -> dict:
    try:
        doc = json.loads(_scan_record_path(task, rel).read_bytes())
    except (OSError, ValueError):
        return {}
    return doc if isinstance(doc, dict) else {}


def _scan_result(task: Task, path: Path) -> bool | None:
    try:
        raw = read_artifact(path, task, (task.d / "drafts",))
    except (ArtifactError, TaskError):
        return None
    doc = _scan_doc(task, f"D/drafts/{path.parent.name}/{path.name}")
    result = doc.get("passed")
    current = doc.get("sha256") == hashlib.sha256(raw).hexdigest()
    return result if current and isinstance(result, bool) else None


def _draft_files(task: Task, unit: str) -> list[Path]:
    folder = task.d / "drafts" / unit
    if folder.is_symlink() or not folder.is_dir():
        return []
    return sorted(folder.iterdir())


def draft_scan_passed(task: Task, unit: str) -> bool:
    entries = _draft_files(task, unit)
    return bool(entries) and all(_scan_result(task, p) is True for p in entries)


def draft_scan_rejected(task: Task, unit: str) -> bool:
    return any(_scan_result(task, p) is False for p in _draft_files(task, unit))
