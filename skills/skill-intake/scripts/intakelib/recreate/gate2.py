from __future__ import annotations

import hashlib
import http.client
import json
import os
import re
import resource
import secrets
import select
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
from collections import Counter
from contextlib import contextmanager
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from typing import NamedTuple

from .. import evidence, index, sandbox, schema, sweep
from ..scan import strings_of
from ..task import Task, TaskError, is_within, now
from . import app_domain, app_handoff, app_roles, app_scan, app_triage, cmd_standin, copied_text, gate1
from . import authority, runner, scenario_compare, standin, standin_probe, state
from .web_observe import CAPTURE_RECORD

MAX_FIX_ITERATIONS = 3
PASSED, FAILED, BLOCKED, NEEDS_FIX, UNVERIFIED = "passed", "failed", "blocked", "needs-fix", "unverified"
WAITING, ERROR = "waiting", "error"
UNSAVED = frozenset({WAITING, ERROR})
PASS, FAIL, NOT_RUN, SKIPPED = "pass", "fail", "unverified", "skipped"
HANDOFF, COVERAGE, EXECUTION = "handoff-integrity", "reviewer-coverage", "sandbox-execution"
SECURITY, COPIED, DOMAIN = "security-resweep", "copied-text", "domain-snapshot"
REPLAY = "standin-replay"
REPLAY_STATES = ("passed", "failed", "incomplete")
REPLAY_ERRORS = (TaskError, OSError, http.client.HTTPException)
NOT_MEASURED = "fidelity: not measured"
PROBE_REL = f"C/{standin_probe.RECORD_REL}"
FIDELITY_WORDS = {standin_probe.DIFFERS: "answers {} otherwise than the live app",
                  standin_probe.NOT_SERVED: "does not serve {}", "partial": "does not serve every probe request of {}"}
SCENARIOS_SHOWN = 200
MISSING_SHOWN = 50
PREREQUISITES = (HANDOFF, DOMAIN, SECURITY)
RECORD = "verify.json"
SCAFFOLD = app_domain.SCAFFOLD
FIXES = "fixes.json"
FILE_LIMIT = 1_000_000
PATH_LIMIT = 1024
TREE_LIMIT = 256 << 20
TREE_FILES = 20_000
RESULTS_ENV = "RECREATE_RESULTS"
RESULTS_DIR = "results"
RESULTS_FILE = "results.jsonl"
RESULTS_LIMIT = 1 << 20
RESULT_VALUES = ("pass", "fail")
EXEC_MODE, PLAIN_MODE = "100755", "100644"
REFERENCE_LIMIT = 8 << 20
REFERENCE_BUDGET = 64 << 20
OUTPUT_LIMIT = 64 << 20
RECORD_LIMIT = authority.MAX_BYTES
TAIL = 4000
NOTES_SHOWN = 50
DEFAULT_TIMEOUT = 300.0
STANDIN_ENV = "RECREATE_STANDIN_URL"
BLOCKING_SEVERITIES = frozenset({"critical", "high"})
UNCHECKED = ("data-run", "CT-UNCHECKED")
SPEC_SKIP = frozenset({"example_payloads", "scenarios", "unit", "spec_id"})
PASS_ENV = ("PATH", "LANG", "LC_ALL", "TERM")
HIDDEN_SIDES = ("contaminated", "drafts", state.AUTHORITY, state.OPERATOR)
ZERO_TESTS = re.compile(r"\bRan 0 tests\b|\brunning 0 tests\b|\bno test files\b|\bcollected 0 items\b|^# tests 0$",
                        re.M)
MAC_READS = ("/usr", "/bin", "/sbin", "/System", "/Library", "/Applications/Xcode.app", "/private/etc",
             "/private/var/db", "/private/var/select", "/opt/homebrew", "/dev")
LINUX_READS = ("/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/opt")
BWRAP_FLAGS = ("--dev", "/dev", "--proc", "/proc", "--unshare-net", "--unshare-pid", "--die-with-parent",
               "--new-session")
RUN_MARKS = ("mark-deny", "mark-allow")
TOOLCHAINS = "toolchains.json"
CREDENTIAL_PLACES = (*sandbox.CREDENTIAL_DIRS, ".cargo", ".gem", ".git-credentials", ".config", ".local/state")
CREDENTIAL_NAMES = frozenset({".netrc", ".npmrc", ".pypirc", ".git-credentials", "credentials", "credentials.toml",
                              "credentials.json", "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"})
REAP_GRACE = 5.0
SURVIVOR_MARK = "[a process of the run survived the cleanup]"
ZERO_MARK = "[the test command ran 0 tests]"
OUTPUT_MARK = f"[the output reached the {OUTPUT_LIMIT >> 20} MiB limit]"
WAIT_REASON = f"waits for unit {SCAFFOLD} to pass GATE 2 with the current files of K/out/"
UPSTREAM_REASON = "waits for upstream unit {} to pass GATE 2 with its current files"
INTAKE_SCRIPTS = Path(__file__).resolve().parents[2]
BUNDLE_FILE = "standin-bundle.json"
STANDIN_LAUNCH = ("import sys; sys.path.insert(0, sys.argv[1]); from intakelib.recreate import gate2; "
                  "sys.exit(gate2.serve_and_run(sys.argv[2], sys.argv[3:]))")


def line(text: str) -> str:
    return evidence.escape(text)


@dataclass
class Check:
    name: str
    status: str = PASS
    fixable: bool = True
    notes: list[str] = field(default_factory=list)
    fixes: list[dict] = field(default_factory=list)
    counts: dict | None = None
    runs: list[dict] | None = None
    scenarios: list[dict] | None = None
    actionable: bool = False

    def fail(self, note: str, fixable: bool = True, waits: bool = False) -> None:
        self.status = FAIL
        self.fixable = self.fixable and fixable
        self.actionable = self.actionable or not waits
        self.notes.append(note)

    def doc(self) -> dict:
        out = {"check": self.name, "status": self.status, "fixable": self.fixable,
               "notes": [line(n) for n in self.notes[:NOTES_SHOWN]]}
        if self.counts is not None:
            out["counts"] = dict(sorted(self.counts.items()))
        if self.runs is not None:
            out["runs"] = self.runs
        if self.scenarios is not None:
            out["scenarios"] = self.scenarios
        return out


@dataclass
class Tree:
    root: Path
    prefix: str
    files: dict[str, bytes] = field(default_factory=dict)
    problems: dict[str, str] = field(default_factory=dict)
    real: bool = False
    executable: set[str] = field(default_factory=set)
    size: int = 0

    def rel(self, path: str) -> str:
        return self.prefix + Path(path).relative_to(self.root).as_posix()

    def full(self) -> str | None:
        if len(self.files) + len(self.problems) >= TREE_FILES:
            return f"over the limit of {TREE_FILES} files in 1 tree"
        return None

    def keep(self, rel: str, data: bytes, executable: bool) -> None:
        if self.size + len(data) > TREE_LIMIT:
            self.problems[rel] = f"over the limit of {TREE_LIMIT >> 20} MiB for 1 tree"
            return
        self.size += len(data)
        self.files[rel] = data
        if executable:
            self.executable.add(rel)

    def mode(self, rel: str) -> str:
        return EXEC_MODE if rel in self.executable else PLAIN_MODE

    def texts(self) -> list[tuple[str, str]]:
        found = ((rel, sweep.as_text(data)) for rel, data in self.files.items())
        return [(rel, text) for rel, text in found if text is not None]

    def binary(self) -> list[str]:
        return [rel for rel, data in self.files.items() if sweep.as_text(data) is None]

    def digests(self) -> dict[str, str]:
        return {rel: hashlib.sha256(data).hexdigest() for rel, data in self.files.items()}


class Entry(NamedTuple):
    data: bytes
    executable: bool


def _open_entry(fd: int) -> Entry | str:
    with os.fdopen(fd, "rb") as f:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode):
            return "not a regular file"
        if info.st_size > FILE_LIMIT:
            return "larger than the check limit"
        data = f.read(FILE_LIMIT + 1)
    return "larger than the check limit" if len(data) > FILE_LIMIT else Entry(data, git_mode(info.st_mode) == EXEC_MODE)


def git_mode(st_mode: int) -> str:
    return EXEC_MODE if st_mode & stat.S_IXUSR else PLAIN_MODE


def _read_entry(path: Path) -> Entry | str:
    try:
        fd = os.open(path, app_scan.OPEN_FLAGS)
    except OSError:
        return "a symlink or a file that cannot open"
    return _open_entry(fd)


def _entry_of(tree: Tree, rel: str, path: Path) -> Entry | str:
    if len(rel) > PATH_LIMIT:
        return f"a path longer than {PATH_LIMIT} characters"
    return _read_entry(path)


def _add_entry(tree: Tree, path: Path) -> None:
    rel = tree.rel(str(path))
    found = _entry_of(tree, rel, path)
    if isinstance(found, str):
        tree.problems[rel] = found
    else:
        tree.keep(rel, found.data, found.executable)


def _walk_into(tree: Tree, folder: str, dirs: list[str], names: list[str]) -> None:
    links = [os.path.join(folder, d) for d in sorted(dirs) if os.path.islink(os.path.join(folder, d))]
    for path in [*links, *(os.path.join(folder, n) for n in sorted(names))]:
        if tree.full():
            return
        if path in links:
            tree.problems[tree.rel(path)] = "a symlink"
        else:
            _add_entry(tree, Path(path))


def _overflow_row(tree: Tree) -> bool:
    found = tree.full()
    if found:
        tree.problems[tree.prefix.rstrip("/")] = found
    return bool(found)


def _walk_error(tree: Tree):
    def note(error: OSError) -> None:
        inside = error.filename and os.path.normpath(error.filename) != os.path.normpath(tree.root)
        where = tree.rel(error.filename) if inside else tree.prefix.rstrip("/")
        tree.problems[where] = f"a folder that cannot be read ({error.strerror})"
    return note


def _real_folder(k: Path, rel: str) -> bool:
    path = k / rel
    expected = os.path.join(os.path.realpath(k), rel)
    return path.is_dir() and not path.is_symlink() and os.path.realpath(path) == expected


def _fill(tree: Tree, k: Path, rel: str) -> None:
    if not _real_folder(k, rel):
        tree.problems[rel] = "the folder is a symlink or is not a real folder"
        return
    tree.real = True
    for folder, dirs, names in os.walk(tree.root, onerror=_walk_error(tree), followlinks=False):
        _walk_into(tree, folder, dirs, names)
        if _overflow_row(tree):
            return


def read_tree(k: Path, rel: str) -> Tree:
    tree = Tree(k / rel, rel + "/")
    if os.path.lexists(tree.root):
        _fill(tree, k, rel)
    return tree


def fix_entry(rel: str, lines: tuple[int, int], kind: str, rule: str) -> dict:
    return {"file": rel, "lines": [max(lines[0], 1), max(lines[1], lines[0], 1)], "check_kind": kind,
            "rule_id": rule}


@dataclass
class Unit:
    unit_id: str
    tree: Tree
    scaffold: Tree
    spec: dict | None = None
    review: dict | None = None
    snap: Path | None = None
    upstream: list[Tree] = field(default_factory=list)
    contract: str | None = None

    def owns(self, rel: str) -> bool:
        return rel.startswith(app_domain.out_prefix(self.unit_id))

    def trees(self) -> list[Tree]:
        return [*self.upstream, self.scaffold, self.tree]

    def files(self) -> dict[str, bytes]:
        return {rel: data for tree in self.trees() for rel, data in tree.files.items()}

    def executable(self) -> set[str]:
        return {rel for tree in self.trees() for rel in tree.executable}


def _write_snapshot(root: Path, files: dict[str, bytes], executable: set[str]) -> None:
    for rel, data in files.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        target.chmod(0o555 if rel in executable else 0o444)


def _seal(root: Path, mode: int) -> None:
    for folder, _, _ in os.walk(root):
        os.chmod(folder, mode)


@contextmanager
def snapshot(unit: Unit):
    root = Path(os.path.realpath(tempfile.mkdtemp(prefix="recreate-snapshot-")))
    try:
        _write_snapshot(root, unit.files(), unit.executable())
        (root / unit.tree.prefix).mkdir(parents=True, exist_ok=True)
        _seal(root, 0o555)
        unit.snap = root
        yield root
    finally:
        _seal(root, 0o700)
        shutil.rmtree(root, ignore_errors=True)


def snapshot_files(root: Path) -> dict[str, bytes]:
    return {rel: path.read_bytes() for rel, path in sweep.walk(root)}


def _place(check: Check, unit: Unit, entry: dict, what: str) -> None:
    if unit.owns(entry["file"]):
        check.fixes.append(entry)
    check.fail(f"{what} in {entry['file']} lines {entry['lines'][0]}-{entry['lines'][1]}")


GAP, BINARY, TEXT = "gap", "binary", "text"


class Reference(NamedTuple):
    kind: str
    text: str | None
    size: int


class Source(NamedTuple):
    root: Path
    rel: str
    sha256: str | None
    suffix: str


def _read_source(src: Source, room: int) -> bytes | None:
    if src.sha256 is None or room <= 0:
        return None
    try:
        data = runner.read_under(src.root, src.rel, min(REFERENCE_LIMIT, room))
    except (TaskError, OSError):
        return None
    return data if hashlib.sha256(data).hexdigest() == src.sha256 else None


def _reference(src: Source, room: int) -> Reference:
    data = _read_source(src, room)
    if data is None:
        return Reference(GAP, None, 0)
    text = sweep.as_text(data)
    return Reference(BINARY, None, len(data)) if text is None else Reference(TEXT, text, len(data))


def _clean_rel(rel) -> bool:
    return isinstance(rel, str) and bool(rel) and not rel.startswith("/") and ".." not in rel.split("/")


def _inventory_row(src: Path, row) -> Source | None:
    if not isinstance(row, dict) or not _clean_rel(row.get("path")):
        return None
    digest = row.get("sha256")
    return Source(src, row["path"], digest if isinstance(digest, str) else None, Path(row["path"]).suffix)


def _script_row(c: Path, capture_id: str, row) -> Source | None:
    path = row.get("path") if isinstance(row, dict) else None
    if not _clean_rel(path) or not path.startswith(f"runs/{capture_id}/scripts/"):
        return None
    digest = row.get("sha256")
    return Source(c, path, digest if isinstance(digest, str) else None, Path(path).suffix)


def _original_row(c: Path, capture_id: str, row) -> Source | None:
    found = _script_row(c, capture_id, row)
    name = row.get("name") if found else None
    return found._replace(suffix=PurePosixPath(name).suffix) if isinstance(name, str) else None


def _originals(row) -> list:
    kept = row.get("originals", []) if isinstance(row, dict) else []
    return kept if isinstance(kept, list) else [None]


def _capture_rows(t: Task, rel: str) -> list:
    try:
        doc = _trusted_doc(t, rel)
    except TaskError:
        return [None]
    rows = doc.get("scripts") if isinstance(doc, dict) else None
    return rows if isinstance(rows, list) else [None]


def _capture_sources(c: Path, capture_id: str, rows: list) -> list[Source | None]:
    scripts = [_script_row(c, capture_id, row) for row in rows]
    return scripts + [_original_row(c, capture_id, o) for row in rows for o in _originals(row)]


def captured_scripts(t: Task) -> list[Source | None]:
    found: list[Source | None] = []
    for rel in authority.recorded(t):
        match = CAPTURE_RECORD.match(rel)
        if match:
            found += _capture_sources(t.c, match.group(1), _capture_rows(t, rel))
    return found


def _recorded(t: Task, rel: str) -> bool:
    return rel in authority.recorded(t)


def _trusted_doc(t: Task, rel: str) -> dict | None:
    if not _recorded(t, rel):
        return None
    return authority.trusted(t, t.c / rel.split("/", 1)[1]).doc


class References:
    def __init__(self, t: Task, limits: copied_text.Limits) -> None:
        self.t = t
        self.limits = limits
        self.kinds: Counter = Counter()
        self.used = 0
        self.shingles: set[str] = set()
        self.unmatched = 0
        self.full = 0
        self._index: copied_text.Index | None = None

    @property
    def gaps(self) -> int:
        return self.kinds[GAP] + self.full + (1 if self.unmatched else 0)

    def index(self) -> copied_text.Index:
        if self._index is None:
            sources = self._sources()
            prints = _trusted_doc(self.t, "C/fingerprints.json")
            if not sources and prints is None:
                raise TaskError("no outside source to compare: C/inventory.json and C/fingerprints.json have no "
                                "record in the authority root")
            self._index = copied_text.Index([], self.limits)
            self._add(self._read(sources) + self._specs())
            self._match(prints)
        return self._index

    def _sources(self) -> list[Source]:
        inventory = _trusted_doc(self.t, "C/inventory.json")
        rows = inventory.get("files") if isinstance(inventory, dict) else None
        src = self.t.c / "quarantine" / "src"
        found = [_inventory_row(src, row) for row in rows] if isinstance(rows, list) else []
        found += captured_scripts(self.t)
        self.kinds[GAP] += found.count(None)
        return [s for s in found if s]

    def _read(self, sources: list[Source]) -> list[tuple[str, str]]:
        found = []
        for src in sources:
            ref = _reference(src, REFERENCE_BUDGET - self.used)
            self.kinds[ref.kind] += 1
            self.used += ref.size
            if ref.text is not None:
                found.append((f"outside-{len(found)}{src.suffix}", ref.text))
                self.shingles |= index.shingles(ref.text)
        return found

    def _specs(self) -> list[tuple[str, str]]:
        found = []
        for item in package_items(self.t).values():
            spec = read_spec(self.t, item)
            if isinstance(spec, dict):
                prose = "\n".join(strings_of({k: v for k, v in spec.items() if k not in SPEC_SKIP}))
                found += self._budget(f"spec-{len(found)}.txt", prose)
        return found

    def _budget(self, name: str, text: str) -> list[tuple[str, str]]:
        size = len(text.encode("utf-8"))
        if self.used + size > REFERENCE_BUDGET:
            self.kinds[GAP] += 1
            return []
        self.used += size
        return [(name, text)]

    def _add(self, refs: list[tuple[str, str]]) -> None:
        for name, text in refs:
            if not self._index.add(name, text):
                self.full += 1

    def _match(self, prints: dict | None) -> None:
        trusted = prints.get("shingles") if isinstance(prints, dict) else None
        wanted = {s for s in trusted if isinstance(s, str)} if isinstance(trusted, list) else set()
        self.unmatched = len(wanted - self.shingles)

    def notes(self) -> list[str]:
        rules = [(self.kinds[GAP], f"{self.kinds[GAP]} outside file(s) were not compared: missing, changed after "
                  f"their record, over {REFERENCE_LIMIT >> 20} MiB, over the {REFERENCE_BUDGET >> 20} MiB budget "
                  "or unreadable"),
                 (self.full, f"{self.full} outside file(s) were not compared: the comparison index is full"),
                 (self.unmatched, f"{self.unmatched} fingerprint(s) of the trusted C/fingerprints.json are in no "
                  "outside file that GATE 2 read; an outside file is missing"),
                 (self.kinds[BINARY], f"{self.kinds[BINARY]} binary outside file(s) have no text to compare")]
        return [note for count, note in rules if count]


def _capability(item: dict) -> str:
    cap = item.get("capability_id")
    return cap if isinstance(cap, str) else item["unit_id"]


def package_items(t: Task) -> dict[str, dict]:
    package = app_handoff.read_package(t)
    items = package.get("items") if isinstance(package, dict) else None
    good = [i for i in items if isinstance(i, dict)] if isinstance(items, list) else []
    return {_capability(i): i for i in good if isinstance(i.get("unit_id"), str)}


def _trusted_spec(t: Task, item: dict) -> tuple[bytes | None, str | None]:
    name = item.get("file")
    if not isinstance(name, str):
        return None, None
    try:
        return authority.check(t, t.k / "handoff" / name), None
    except TaskError as e:
        return None, str(e)


def _spec_bytes(t: Task, item: dict) -> bytes | None:
    return _trusted_spec(t, item)[0]


def _parsed(body: bytes | None):
    try:
        return app_scan.parse_json(body, "spec.json") if body is not None else None
    except app_scan.ArtifactError:
        return None


def read_spec(t: Task, item: dict):
    return _parsed(_spec_bytes(t, item))


def _renamed(unit_id: str, item: dict, body: bytes | None, refusal: str | None) -> str | None:
    if item and item.get("unit_id") != unit_id:
        return f"capability {unit_id} was handed off as unit {item.get('unit_id')}; GATE 2 needs 1 id for both"
    return None


def _unread(unit_id: str, item: dict, body: bytes | None, refusal: str | None) -> str | None:
    if body is None:
        return refusal or f"unit {unit_id} has no readable handed-off spec in K/handoff/"
    return None


def _changed(unit_id: str, item: dict, body: bytes | None, refusal: str | None) -> str | None:
    if hashlib.sha256(body).hexdigest() != item.get("sha256"):
        return f"the handed-off spec of unit {unit_id} changed after handoff"
    return None


def _not_object(unit_id: str, item: dict, body: bytes | None, refusal: str | None) -> str | None:
    return None if isinstance(_parsed(body), dict) else f"the handed-off spec of unit {unit_id} is not a JSON object"


HANDOFF_RULES = (_renamed, _unread, _changed, _not_object)


def _handoff_problem(unit_id: str, item: dict, body: bytes | None, refusal: str | None) -> str | None:
    found = (rule(unit_id, item, body, refusal) for rule in HANDOFF_RULES)
    return next((problem for problem in found if problem), None)


def check_handoff(t: Task, unit: Unit, items: dict[str, dict]) -> Check:
    check = Check(HANDOFF)
    item = items.get(unit.unit_id) or {}
    body, refusal = _trusted_spec(t, item)
    problem = _handoff_problem(unit.unit_id, item, body, refusal)
    if problem:
        check.fail(problem, fixable=False)
    else:
        unit.spec = _parsed(body)
    return check


def unit_handoff(t: Task, unit: Unit, items: dict[str, dict]) -> Check:
    return Check(HANDOFF) if unit.unit_id == SCAFFOLD else check_handoff(t, unit, items)


def _bad_shape(unit: Unit, review) -> bool:
    return not isinstance(review, dict) or bool(schema.validate(review, state.load_schema("unit-report")))


def _other_unit(unit: Unit, review: dict) -> bool:
    return review["role"] != "reviewer" or review["unit"] != unit.unit_id


def _other_spec(unit: Unit, review: dict) -> bool:
    return unit.spec is not None and review["spec_id"] != unit.spec.get("spec_id")


def _not_passed(unit: Unit, review: dict) -> bool:
    return review.get("verdict") != "pass"


REVIEW = "review.json"
UNBOUND_REVIEW = ("review.json is not the report of the last done reviewer of this unit, "
                  "or the clean files, the handed-off spec or the recorded contract changed after that review")
REVIEW_RULES = (
    (_bad_shape, "K/units/<unit>/review.json is missing or fails unit-report.schema.json"),
    (_other_unit, "review.json is not the reviewer report of this unit"),
    (_other_spec, "review.json names another spec"),
    (_not_passed, "the reviewer verdict is not pass"),
)


def _review_problem(unit: Unit, review) -> str | None:
    return next((message for rule, message in REVIEW_RULES if rule(unit, review)), None)


def _ids(rows, key: str) -> list[str]:
    return [r.get(key) for r in rows or [] if isinstance(r, dict) and isinstance(r.get(key), str)]


def _passes(rows, key: str) -> set[str]:
    results = [(r[key], r["result"]) for r in rows or []]
    return {i for i, r in results if r == "pass"} - {i for i, r in results if r != "pass"}


def missing_items(spec: dict, review: dict) -> list[str]:
    verdicts = _passes(review.get("verdicts"), "item")
    scenarios = _passes(review.get("scenarios"), "id")
    behaviors = [b for b in _ids(spec.get("behaviors"), "behavior_id") if b not in verdicts]
    return behaviors + [s for s in _ids(spec.get("scenarios"), "scenario_id") if not {s} <= verdicts & scenarios]


def review_bytes(t: Task, unit_id: str) -> bytes | None:
    try:
        return app_roles.read_plain(t.k / "units" / unit_id / REVIEW, t.k)
    except app_scan.ArtifactError:
        return None


def parsed_review(data: bytes | None):
    try:
        return None if data is None else app_scan.parse_json(data, REVIEW)
    except app_scan.ArtifactError:
        return None


def captured_tree(tree: Tree) -> str | None:
    if tree.problems:
        return None
    rows = sorted([rel[len(tree.prefix):], hashlib.sha256(data).hexdigest()] for rel, data in tree.files.items())
    return app_roles.sha256(json.dumps(rows).encode())


def review_bound(t: Task, unit: Unit, data: bytes | None) -> bool:
    if unit.contract is None or not app_roles.review_bound(t, unit.unit_id, data):
        return False
    last = app_roles.current_review(t, unit.unit_id)
    return last is not None and last.get("tree_sha256") == captured_tree(unit.tree)


def read_review(t: Task, unit: Unit) -> tuple[object, str | None]:
    data = review_bytes(t, unit.unit_id)
    review = parsed_review(data)
    problem = _review_problem(unit, review)
    return review, problem or (None if review_bound(t, unit, data) else UNBOUND_REVIEW)


def check_coverage(t: Task, unit: Unit) -> Check:
    check = Check(COVERAGE)
    review, problem = read_review(t, unit)
    if problem:
        check.fail(problem, waits=True)
        return check
    unit.review = review
    for item in missing_items(unit.spec or {}, review):
        check.fail(f"no reviewer pass result for {item} in verdicts and scenarios")
    return check


def source_input(t: Task) -> list[Path]:
    try:
        doc = _trusted_doc(t, "C/inventory.json")
    except TaskError:
        return []
    source = doc.get("source") if isinstance(doc, dict) else None
    given = source.get("input") if isinstance(source, dict) else None
    return [Path(given)] if isinstance(given, str) and os.path.isabs(given) else []


def hidden_paths(t: Task) -> list[str]:
    home = Path.home()
    sides = [base / side for base in {t.base, state.default_base()} for side in HIDDEN_SIDES]
    paths = sides + [home / d for d in sandbox.CREDENTIAL_DIRS] + source_input(t)
    return sorted({os.path.realpath(p) for p in paths if p.exists()})


def system_reads() -> tuple[str, ...]:
    return MAC_READS if sys.platform == "darwin" else LINUX_READS


def _parts(arg: str) -> list[str]:
    return [arg] + arg.split("=")[1:]


def _points_inside(part: str, base: Path, roots: list[Path]) -> bool:
    if "/" not in part:
        return False
    path = Path(os.path.realpath(os.path.join(base, os.path.expanduser(part))))
    return any(is_within(path, r) for r in roots)


def refused_argv(t: Task, argv: list[str], cwd: Path) -> str | None:
    roots = [Path(os.path.realpath(t.base / side)) for side in HIDDEN_SIDES]
    for arg in argv:
        if "\0" in arg or any(_points_inside(p, cwd, roots) for p in _parts(arg)):
            return "the argument points into the contaminated, drafts, authority or operator root"
    return None


def _not_plain(root: str, hidden: list[str]) -> bool:
    return not os.path.isabs(root) or os.path.normpath(root) != root or os.path.realpath(root) != root


def _not_folder(root: str, hidden: list[str]) -> bool:
    return not os.path.isdir(root)


def _holds_home(root: str, hidden: list[str]) -> bool:
    return is_within(Path(os.path.realpath(Path.home())), Path(root))


def _near(root: str, paths) -> bool:
    return any(is_within(Path(p), Path(root)) or is_within(Path(root), Path(p)) for p in paths)


def _near_hidden(root: str, hidden: list[str]) -> bool:
    return _near(root, hidden)


def _near_credentials(root: str, hidden: list[str]) -> bool:
    home = Path(os.path.realpath(Path.home()))
    return _near(root, [home / place for place in CREDENTIAL_PLACES])


def _empty_file(path: str) -> bool:
    try:
        info = os.lstat(path)
    except OSError:
        return False
    return stat.S_ISREG(info.st_mode) and info.st_size == 0


def _holds_credential_file(root: str, hidden: list[str]) -> bool:
    errors: list[OSError] = []
    for folder, dirs, names in os.walk(root, onerror=errors.append, followlinks=False):
        found = CREDENTIAL_NAMES.intersection([*dirs, *names])
        if not all(_empty_file(os.path.join(folder, name)) for name in found):
            return True
    return bool(errors)


ROOT_RULES = (
    (_not_plain, "is not an absolute real path without symlinks, . or .. parts"),
    (_not_folder, "is not a folder"),
    (_holds_home, "is the home folder or holds it"),
    (_near_hidden, "holds a hidden folder or a state base, or is inside one"),
    (_near_credentials, f"holds or is inside a place that can hold credentials ({', '.join(CREDENTIAL_PLACES)})"),
    (_holds_credential_file, "holds a credential file that is not an empty regular file, or a folder that cannot "
                             "be read"),
)


def _root_problem(root: str, hidden: list[str]) -> str | None:
    return next((why for rule, why in ROOT_RULES if rule(root, hidden)), None)


def _toolchain_list(t: Task) -> list[str]:
    path = state.operator_root(t) / TOOLCHAINS
    if not os.path.lexists(path):
        return []
    roots = authority.trusted(t, path).doc.get("read_roots")
    if not isinstance(roots, list) or not all(isinstance(r, str) for r in roots):
        raise TaskError(f"refused: O/{TOOLCHAINS} has no read_roots list of strings; the operator must fix it")
    return roots


def _refuse_root(root: str, hidden: list[str]) -> None:
    problem = _root_problem(root, hidden)
    if problem:
        raise TaskError(f"refused: O/{TOOLCHAINS} names a folder that {problem}; the operator must fix it. "
                        f"The folder: {line(root)}")


def toolchain_roots(t: Task) -> list[str]:
    roots = _toolchain_list(t)
    bases = [os.path.realpath(b) for b in {t.base, state.default_base()} if b.exists()]
    hidden = [*hidden_paths(t), *bases] if roots else []
    for root in roots:
        _refuse_root(root, hidden)
    return sorted(set(roots))


def run_path(granted: list[str]) -> str:
    roots = [os.path.realpath(r) for r in [*system_reads(), *granted]]
    dirs = (d for d in os.environ.get("PATH", "").split(os.pathsep) if os.path.isabs(d))
    return os.pathsep.join(dict.fromkeys(d for d in dirs if _under_any(os.path.realpath(d), roots)))


def _program(name: str, cwd: Path, granted: list[str]) -> str | None:
    found = os.path.join(cwd, name) if "/" in name else shutil.which(name, path=run_path(granted))
    return os.path.realpath(found) if found else None


def refused_program(argv: list[str], cwd: Path, clean: list[Path], granted: list[str]) -> str | None:
    path = _program(argv[0], cwd, granted)
    allowed = [os.path.realpath(r) for r in [*clean, *system_reads(), *granted]]
    if path and os.path.isfile(path) and _under_any(path, allowed):
        return None
    return (f"the program is outside the clean files and the system folders on PATH ({', '.join(system_reads())}); "
            f"GATE 2 grants no other runtime unless the operator lists its folder in O/{TOOLCHAINS} read_roots")


def _q(path: str) -> str:
    return '"' + path.replace("\\", "\\\\").replace('"', '\\"') + '"'


def mark_rules(marks: tuple[str, str]) -> list[str]:
    return [f"(allow file-read-data (literal {_q(marks[1])}))", f"(deny file-read-data (literal {_q(marks[0])}))"]


def _read_rules(reads: list[str], hidden: list[str], tmp: str, marks: tuple[str, str]) -> list[str]:
    allowed = " ".join(f"(subpath {_q(p)})" for p in [*system_reads(), *reads, tmp])
    return [f'(deny file-read* (require-not (require-any {allowed} (literal "/"))))', "(allow file-read-metadata)",
            *(f"(deny file-read* (subpath {_q(p)}))" for p in hidden), *mark_rules(marks)]


def _write_rule(tmp: str) -> str:
    return f'(deny file-write* (require-not (require-any (subpath {_q(tmp)}) (subpath "/dev"))))'


def _loopback_rules(port: int | None) -> list[str]:
    return [] if port is None else [f'(allow network-outbound (remote ip "localhost:{int(port)}"))']


def verify_profile(reads: list[str], hidden: list[str], tmp: str, port: int | None, marks: tuple[str, str]) -> str:
    rules = ["(version 1)", "(allow default)", "(deny network*)", *_read_rules(reads, hidden, tmp, marks),
             _write_rule(tmp), *_loopback_rules(port)]
    return "\n".join(rules) + "\n"


def seatbelt_argv(argv: list[str], tmp: str, reads: list[str], hidden: list[str], port: int | None,
                  marks: tuple[str, str]) -> list[str]:
    return [sandbox.SANDBOX_EXEC, "-p", verify_profile(reads, hidden, tmp, port, marks), *argv]


def _under_any(path: str, roots: list[str]) -> bool:
    return any(is_within(Path(path), Path(r)) for r in roots)


def _mask(path: str) -> list[str]:
    return ["--tmpfs", path] if os.path.isdir(path) else ["--ro-bind", "/dev/null", path]


def _mounts(reads: list[str], hidden: list[str]) -> list[str]:
    roots = [p for p in [*LINUX_READS, *reads] if os.path.exists(p)]
    binds = [arg for path in roots for arg in ("--ro-bind", path, path)]
    return binds + [arg for path in hidden if _under_any(path, roots) for arg in _mask(path)]


def bwrap_argv(argv: list[str], cwd: str, tmp: str, reads: list[str], hidden: list[str]) -> list[str]:
    head = [shutil.which("bwrap") or "bwrap", *BWRAP_FLAGS]
    return head + _mounts(reads, hidden) + ["--bind", tmp, tmp, "--remount-ro", "/", "--chdir", cwd, "--", *argv]


def standin_argv(tmp: str, argv: list[str]) -> list[str]:
    return [sys.executable, "-I", "-B", "-c", STANDIN_LAUNCH, str(INTAKE_SCRIPTS), os.path.join(tmp, BUNDLE_FILE), *argv]


def serve_and_run(bundle_file: str, argv: list[str]) -> int:
    bundle = json.loads(Path(bundle_file).read_text(encoding="utf-8"))
    with standin_server(bundle) as port:
        env = {**os.environ, STANDIN_ENV: f"http://{cmd_standin.HOST}:{port}"}
        return subprocess.run(argv, env=env, stdin=subprocess.DEVNULL, check=False).returncode


@dataclass
class Exec:
    t: Task
    kind: str
    cwd: Path
    timeout: float
    root: Path
    bundle: dict | None = None
    port: int | None = None
    token: str = field(default_factory=lambda: "v-" + secrets.token_hex(8))
    granted: list[str] = field(init=False)

    def __post_init__(self) -> None:
        self.granted = toolchain_roots(self.t)

    def env(self, tmp: str) -> dict:
        env = {k: os.environ[k] for k in PASS_ENV if k in os.environ}
        env.update(PATH=run_path(self.granted), HOME=tmp, TMPDIR=tmp, XDG_CACHE_HOME=f"{tmp}/cache", PIP_NO_INDEX="1",
                   npm_config_offline="true", PYTHONDONTWRITEBYTECODE="1")
        env[runner.RUN_ID_ENV] = self.token
        env[RESULTS_ENV] = os.path.join(tmp, RESULTS_DIR, RESULTS_FILE)
        if self.port is not None:
            env[STANDIN_ENV] = f"http://{cmd_standin.HOST}:{self.port}"
        return env

    def launched(self) -> bool:
        return self.kind != "sandbox-exec" and self.bundle is not None

    def reads(self) -> list[str]:
        launcher = [os.path.realpath(INTAKE_SCRIPTS)] if self.launched() else []
        return [str(self.root), *launcher, *self.granted]

    def wrap(self, argv: list[str], tmp: str, marks: tuple[str, str]) -> list[str]:
        hidden = hidden_paths(self.t)
        if self.kind == "sandbox-exec":
            return seatbelt_argv(argv, tmp, self.reads(), hidden, self.port, marks)
        inner = standin_argv(tmp, argv) if self.launched() else argv
        return bwrap_argv(inner, str(self.cwd), tmp, self.reads(), hidden)

    def prepare(self, tmp: str) -> None:
        folder = os.path.join(tmp, RESULTS_DIR)
        _clear(folder)
        os.mkdir(folder, 0o700)
        os.close(os.open(os.path.join(folder, RESULTS_FILE), os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600))
        if self.launched():
            Path(tmp, BUNDLE_FILE).write_text(json.dumps(self.bundle), encoding="utf-8")


def _clear(path: str) -> None:
    if os.path.islink(path) or os.path.isfile(path):
        os.unlink(path)
    elif os.path.isdir(path):
        shutil.rmtree(path)


def _kqueue_ended(pid: int, seconds: float) -> bool:
    queue = select.kqueue()
    event = select.kevent(pid, select.KQ_FILTER_PROC, select.KQ_EV_ADD | select.KQ_EV_ONESHOT, select.KQ_NOTE_EXIT)
    try:
        return bool(queue.control([event], 1, seconds))
    except ProcessLookupError:
        return True
    finally:
        queue.close()


def _waitid_ended(pid: int) -> bool:
    try:
        return os.waitid(os.P_PID, pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is not None
    except ChildProcessError:
        return True


def _poll_ended(pid: int, seconds: float) -> bool:
    deadline = time.monotonic() + seconds
    while not _waitid_ended(pid):
        if time.monotonic() >= deadline:
            return False
        time.sleep(0.02)
    return True


def ended(proc: subprocess.Popen, seconds: float) -> bool:
    if hasattr(select, "kqueue"):
        return _kqueue_ended(proc.pid, seconds)
    return _poll_ended(proc.pid, seconds)


def _reap(proc: subprocess.Popen) -> int | None:
    try:
        return proc.wait(timeout=REAP_GRACE)
    except subprocess.TimeoutExpired:
        return None


def _wait(proc: subprocess.Popen, ex: Exec, marks: tuple[str, str]) -> tuple[int | None, bool]:
    done = ended(proc, ex.timeout)
    cleanup = runner.teardown(proc, marks)
    code = _reap(proc)
    return (code if done else None), cleanup["status"] != "failed" and code is not None


def run_marks(folder: Path) -> tuple[str, str]:
    real = os.path.realpath(folder)
    marks = (os.path.join(real, RUN_MARKS[0]), os.path.join(real, RUN_MARKS[1]))
    for mark in marks:
        os.close(os.open(mark, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600))
    return marks


def _tail(path: Path) -> str:
    with open(path, "rb") as f:
        f.seek(max(f.seek(0, os.SEEK_END) - TAIL, 0))
        return f.read().decode("utf-8", "replace")[-TAIL:]


def _status(code: int | None, clean: bool, tail: str) -> str:
    if code is None:
        return "timeout"
    return PASS if code == 0 and clean and not ZERO_TESTS.search(tail) else FAIL


def _cap_output() -> None:
    resource.setrlimit(resource.RLIMIT_FSIZE, (OUTPUT_LIMIT, OUTPUT_LIMIT))


def _active_marks(log: Path, code: int | None, clean: bool, tail: str) -> list[str]:
    rules = [(SURVIVOR_MARK, not clean), (ZERO_MARK, code == 0 and bool(ZERO_TESTS.search(tail))),
             (OUTPUT_MARK, log.stat().st_size >= OUTPUT_LIMIT)]
    return [mark for mark, on in rules if on]


def _marks(log: Path, code: int | None, clean: bool, tail: str) -> str:
    marks = _active_marks(log, code, clean, tail)
    return "\n".join([tail[-TAIL // 2:] if marks else tail, *marks])


def _start(ex: Exec, argv: list[str], tmp: str, out, marks: tuple[str, str]) -> subprocess.Popen:
    return subprocess.Popen(ex.wrap(argv, tmp, marks), cwd=ex.cwd, env=ex.env(tmp), stdin=subprocess.DEVNULL, stdout=out,
                            stderr=subprocess.STDOUT, start_new_session=True, close_fds=True, preexec_fn=_cap_output)


def _started(ex: Exec, argv: list[str], tmp: str, log: Path) -> tuple[int | None, bool] | str:
    marks = run_marks(log.parent)
    with open(log, "wb") as out:
        try:
            proc = _start(ex, argv, tmp, out, marks)
        except OSError as e:
            return f"{type(e).__name__}: {e}"
        return _wait(proc, ex, marks)


def _launch(ex: Exec, argv: list[str], tmp: str, log: Path) -> tuple[str, int | None, str]:
    ex.granted = toolchain_roots(ex.t)
    ex.prepare(tmp)
    with standin_server(ex.bundle if ex.kind == "sandbox-exec" else None) as port:
        ex.port = port
        ended = _started(ex, argv, tmp, log)
    if isinstance(ended, str):
        return FAIL, 127, ended
    tail = _tail(log)
    return _status(*ended, tail), ended[0], _marks(log, *ended, tail)


def run_record(argv: list[str], outcome: tuple[str, int | None, str], kind: str | None, standin_on: bool) -> dict:
    return {"argv": [str(a)[:4096] for a in argv], "status": outcome[0], "exit_code": outcome[1],
            "sandbox": kind, "standin": standin_on, "output_tail": outcome[2][-TAIL:]}


def _refusal(t: Task, unit: Unit, argv: list[str]) -> str | None:
    clean = [unit.tree.root, unit.scaffold.root]
    return refused_argv(t, argv, unit.tree.root) or refused_program(argv, unit.tree.root, clean, toolchain_roots(t))


def refused_runs(t: Task, unit: Unit, kind: str | None) -> list[dict]:
    found = ((argv, _refusal(t, unit, list(argv))) for argv in _argvs(unit.review))
    return [run_record(argv, ("refused", None, why), kind, False) for argv, why in found if why]


class Reported(NamedTuple):
    found: dict[str, str]
    lines: int
    problems: list[str]


def _result_of(raw: bytes) -> tuple[str, str] | None:
    try:
        doc = app_scan.parse_json(raw, "a result line")
    except app_scan.ArtifactError:
        return None
    shaped = isinstance(doc, dict) and set(doc) == {"id", "result"} and isinstance(doc["id"], str)
    return (doc["id"], doc["result"]) if shaped and doc["result"] in RESULT_VALUES else None


def _merge(found: dict[str, str], problems: list[str], item: str, result: str) -> None:
    if found.setdefault(item, result) != result:
        problems.append(f"the result lines give 2 results for {item[:64]}")


def parse_results(body: bytes) -> Reported:
    found: dict[str, str] = {}
    problems: list[str] = []
    rows = [r for r in body.splitlines() if r.strip()]
    for n, raw in enumerate(rows, 1):
        pair = _result_of(raw)
        if pair is None:
            problems.append(f"result line {n} is not a JSON object with only an id and a result pass or fail")
        else:
            _merge(found, problems, *pair)
    return Reported(found, len(rows), problems)


def read_results(tmp: str) -> Reported:
    try:
        body = runner.read_under(Path(tmp, RESULTS_DIR), RESULTS_FILE, RESULTS_LIMIT)
    except (TaskError, OSError) as e:
        return Reported({}, 0, [f"the result file of {RESULTS_ENV} cannot be read: {e}"])
    return parse_results(body)


def run_sandboxed(ex: Exec, argv: list[str]) -> tuple[dict, Reported]:
    tmp = os.path.realpath(tempfile.mkdtemp(prefix="recreate-verify-"))
    logs = Path(tempfile.mkdtemp(prefix="recreate-verify-log-"))
    try:
        outcome = _launch(ex, argv, tmp, logs / "output.log")
        reported = read_results(tmp)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
        shutil.rmtree(logs, ignore_errors=True)
    return run_record(argv, outcome, ex.kind, ex.bundle is not None), reported


def is_web(spec: dict | None) -> bool:
    return app_roles.replayed(spec)


def load_standin(t: Task) -> dict | None:
    try:
        data = authority.trusted(t, t.k / standin.BUNDLE_REL).doc
    except TaskError:
        return None
    return data if isinstance(data, dict) and not standin.schema_errors(data) else None


@contextmanager
def standin_server(bundle: dict | None):
    if bundle is None:
        yield None
        return
    server = cmd_standin.make_server(bundle, True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        yield server.server_address[1]
    finally:
        server.shutdown()
        server.server_close()


def _argvs(review: dict | None) -> list[list[str]]:
    return [v["argv"] for v in (review or {}).get("verification") or []]


def _no_review(unit: Unit, need: tuple[bool, dict | None]) -> bool:
    return unit.review is None


def _no_command(unit: Unit, need: tuple[bool, dict | None]) -> bool:
    return not _argvs(unit.review)


def _no_folder(unit: Unit, need: tuple[bool, dict | None]) -> bool:
    return not unit.tree.real


def _no_standin(need: tuple[bool, dict | None]) -> bool:
    return need[0] and need[1] is None


BLOCKERS = (
    (_no_review, "no valid reviewer report names a test command", True),
    (_no_command, "the reviewer report records no test command", True),
    (_no_folder, "K/units/<unit>/out/ is missing or is not a real folder", False),
)
NO_BUNDLE = "the web unit needs a published K/standin/bundle.json; nothing ran"


def _execution_blocker(unit: Unit, need: tuple[bool, dict | None]) -> tuple[str, bool] | None:
    return next(((message, waits) for rule, message, waits in BLOCKERS if rule(unit, need)), None)


def _unverified(check: Check, note: str) -> Check:
    check.status = NOT_RUN
    check.notes.append(note)
    return check


def _refused(t: Task, unit: Unit, kind: str | None, check: Check) -> Check | None:
    check.runs = refused_runs(t, unit, kind)
    if not check.runs:
        return None
    check.fail("a recorded test command was refused; nothing ran")
    return check


def _no_sandbox(kind: str | None, check: Check) -> Check | None:
    return _unverified(check, runner.REFUSAL) if kind is None else None


def _no_bundle(need: tuple[bool, dict | None], check: Check) -> Check | None:
    return _unverified(check, NO_BUNDLE) if _no_standin(need) else None


def _stop_early(t: Task, unit: Unit, kind: str | None, need: tuple[bool, dict | None]) -> Check | None:
    check = Check(EXECUTION, runs=[])
    blocker = _execution_blocker(unit, need)
    if blocker:
        check.fail(blocker[0], waits=blocker[1])
        return check
    return _refused(t, unit, kind, check) or _no_bundle(need, check) or _no_sandbox(kind, check)


def required_ids(unit: Unit) -> list[str]:
    if unit.unit_id == SCAFFOLD:
        return [SCAFFOLD]
    spec = unit.spec or {}
    return _ids(spec.get("behaviors"), "behavior_id") + _ids(spec.get("scenarios"), "scenario_id")


def _result_gaps(found: dict[str, str], required: list[str], lines: int) -> list[str]:
    if not lines:
        return [f"the test commands wrote no result line to the file of {RESULTS_ENV}"]
    unknown = sorted(set(found) - set(required))
    out = [f"the result lines name {len(unknown)} unknown id(s): {', '.join(i[:64] for i in unknown[:10])}"
           ] if unknown else []
    out += [f"no result line for {i}" for i in required if i not in found]
    return out + [f"the result line of {i} is fail" for i in required if found.get(i) == "fail"]


def _merged(reports: list[Reported]) -> tuple[dict[str, str], list[str]]:
    found: dict[str, str] = {}
    problems = [p for r in reports for p in r.problems]
    for report in reports:
        for item, result in report.found.items():
            _merge(found, problems, item, result)
    return found, problems


def _result_counts(found: dict[str, str], required: list[str], lines: int) -> dict[str, int]:
    return {"result_lines": lines, "required": len(set(required)),
            "passed": len({i for i in required if found.get(i) == "pass"})}


def _result_problems(required: list[str], reports: list[Reported]) -> tuple[dict[str, int], list[str]]:
    found, problems = _merged(reports)
    lines = sum(r.lines for r in reports)
    return _result_counts(found, required, lines), problems + _result_gaps(found, required, lines)


def check_results(check: Check, required: list[str], reports: list[Reported]) -> None:
    check.counts, problems = _result_problems(required, reports)
    for problem in problems:
        check.fail(problem)


def _run_all(ex: Exec, unit: Unit) -> Check:
    done = [run_sandboxed(ex, list(argv)) for argv in _argvs(unit.review)]
    check = Check(EXECUTION, runs=[run for run, _ in done])
    for run in check.runs:
        if run["status"] != PASS:
            check.fail(f"the test command {' '.join(run['argv'])[:120]} ends {run['status']}")
    check_results(check, required_ids(unit), [reported for _, reported in done])
    return check


def standin_need(t: Task, unit: Unit) -> tuple[bool, dict | None]:
    web = is_web(unit.spec)
    return web, load_standin(t) if web else None


def _snapshot_kept(check: Check, unit: Unit) -> Check:
    if snapshot_files(unit.snap) != unit.files():
        check.fail("the snapshot of the clean files changed during the test run")
    return check


def check_execution(run: Run, unit: Unit, need: tuple[bool, dict | None]) -> Check:
    kind = run.sandbox_kind()
    stop = _stop_early(run.t, unit, kind, need)
    if stop:
        return stop
    ex = Exec(run.t, kind, unit.snap / unit.tree.prefix, run.timeout, unit.snap, need[1])
    return _snapshot_kept(_run_all(ex, unit), unit)


def execution_after(run: Run, unit: Unit, checks: list[Check], need: tuple[bool, dict | None]) -> Check:
    failed = [c.name for c in checks if c.name in PREREQUISITES and c.status == FAIL]
    if not failed:
        return check_execution(run, unit, need)
    return Check(EXECUTION, status=SKIPPED, runs=[], notes=[f"nothing ran: {', '.join(failed)} failed first"])


def _replay_row(result: dict) -> dict:
    gaps = result.get("gaps") or []
    return {"scenario_id": result["scenario_id"], "status": result["status"],
            "missing": result["missing"][:MISSING_SHOWN], "missing_count": len(result["missing"]),
            "excluded": result["excluded"], "gaps": [g for g in gaps if isinstance(g, str)][:MISSING_SHOWN]}


def _passed_last(row: dict) -> bool:
    return row["status"] == "passed"


def _gaps(row: dict) -> str:
    missing = ", ".join(map(str, row["missing"]))
    more = row["missing_count"] - len(row["missing"])
    parts = [f"the replay has no check for step {missing}" + (f" and {more} more" if more else "")
             ] if row["missing_count"] else []
    parts += [f"the evidence has the gap {', '.join(row['gaps'])}"] if row["gaps"] else []
    return "; ".join(parts) or "the replay checks no step of the scenario"


def _replay_note(row: dict) -> str:
    if row["status"] == "failed":
        return f"{row['scenario_id']} failed: the stand-in answers a step with another status, type or body"
    return f"{row['scenario_id']} is incomplete: {_gaps(row)}"


def _replay_counts(rows: list[dict]) -> dict[str, int]:
    counts = {state_: sum(1 for r in rows if r["status"] == state_) for state_ in REPLAY_STATES}
    return {**counts, "listed": min(len(rows), SCENARIOS_SHOWN)}


def _overflow(rows: list[dict]) -> list[str]:
    if len(rows) <= SCENARIOS_SHOWN:
        return []
    return [f"the record lists {SCENARIOS_SHOWN} of {len(rows)} scenarios; counts holds the totals"]


def replay_check(results: list[dict]) -> Check:
    rows = sorted((_replay_row(r) for r in results), key=_passed_last)
    check = Check(REPLAY, counts=_replay_counts(rows), scenarios=rows[:SCENARIOS_SHOWN], notes=_overflow(rows))
    for row in (r for r in rows if r["status"] != "passed"):
        _unverified(check, _replay_note(row))
    return check


def unit_scenarios(bundle: dict, unit_id: str) -> list[dict]:
    return [s for s in bundle["scenarios"] if unit_id in (s.get("units") or [])]


def _replay_refusal(bundle: dict | None, scenarios: list[dict], unit_id: str) -> str | None:
    if bundle is None:
        return "the web unit needs a valid K/standin/bundle.json"
    return None if scenarios else f"no scenario of the stand-in bundle names unit {unit_id}"


def _page_rows(scenarios: list[dict]) -> bool:
    return any(scenario_compare.eligible(row) for s in scenarios for row in s["checks"])


def unit_pages(t: Task, scenarios: list[dict], notes: list[str]) -> scenario_compare.Pages | None:
    if not _page_rows(scenarios):
        return None
    try:
        pages = scenario_compare.page_verdicts(t)
    except (TaskError, OSError) as e:
        notes.append(f"page checks: {str(e).replace(str(t.c), 'C')}")
        return None
    notes.extend(f"page checks skip a record: {r}" for r in pages.refused)
    return pages


def page_counts(results: list[dict]) -> dict[str, int]:
    rows = [p for r in results for p in r["pages"]]
    checked = sum(1 for p in rows if p["state"] == standin.CHECKED)
    return {"pages_checked": checked, "pages_missing": len(rows) - checked}


def unit_endpoints(bundle: dict, scenarios: list[dict]) -> set[str]:
    routes = cmd_standin.Routes(bundle)
    found = (routes.find(s["origin"], s["method"], standin.request_target(s["target"]).path)
             for scenario in scenarios for s in scenario["steps"])
    return {e["endpoint_id"] for e in found if e}


def _input_lost(t: Task, rel: str) -> bool:
    try:
        authority.check(t, t.c / rel)
    except TaskError:
        return True
    return False


def _probe_stale(t: Task, doc: dict, bundle: dict) -> str | None:
    if doc["task_id"] != t.id:
        return "it belongs to another task"
    current = authority.trusted(t, standin.publish_path(t))
    if current.doc != bundle or current.sha256 != doc["bundle_sha256"]:
        return "it measured another K/standin/bundle.json"
    lost = [p["input"] for p in doc["probes"] if _input_lost(t, p["input"])]
    return f"probe input {', '.join(lost)} changed or has no authority record" if lost else None


def _probe_problem(t: Task, doc: dict, bundle: dict) -> str | None:
    errors = schema.validate(doc, state.load_schema(standin_probe.SCHEMA))
    if errors:
        return f"fails {standin_probe.SCHEMA}.schema.json: {'; '.join(errors[:3])}"
    stale = _probe_stale(t, doc, bundle)
    return f"is stale: {stale}" if stale else None


def read_probe(t: Task, bundle: dict) -> dict | None:
    path = standin_probe.record_path(t)
    if not os.path.lexists(path):
        return None
    doc = authority.trusted(t, path).doc
    problem = _probe_problem(t, doc, bundle)
    if problem:
        raise TaskError(f"{PROBE_REL} {problem}")
    return doc


class Fidelity(NamedTuple):
    notes: list[str]
    rows: list[dict]


def _endpoint_name(row: dict) -> str:
    return f"endpoint {row['endpoint_id']} ({row['method']} {row['origin']} {row['template']})"


def _failed(rows: list[dict]) -> list[dict]:
    return [r for r in rows if r["status"] != standin_probe.AGREES]


def _measured(rows: list[dict], used: set[str]) -> list[str]:
    if not rows:
        return [f"{NOT_MEASURED}: the probe record has no endpoint of the unit"]
    failed = _failed(rows)
    if failed:
        return [f"fidelity: the stand-in {FIDELITY_WORDS[r['status']].format(_endpoint_name(r))}" for r in failed]
    return [f"fidelity: measured for {len(rows)} of {len(used)} endpoints of the unit"]


def fidelity(t: Task, bundle: dict, used: set[str]) -> Fidelity:
    try:
        doc = read_probe(t, bundle)
    except (TaskError, OSError) as e:
        return Fidelity([f"{NOT_MEASURED}: {e}"], [])
    if doc is None:
        return Fidelity([NOT_MEASURED], [])
    rows = [r for r in doc["endpoints"] if r["endpoint_id"] in used]
    return Fidelity(_measured(rows, used), rows)


def judge_fidelity(t: Task, bundle: dict, scenarios: list[dict], check: Check) -> Check:
    used = unit_endpoints(bundle, scenarios)
    found = fidelity(t, bundle, used)
    failed = _failed(found.rows)
    check.counts.update(endpoints=len(used), endpoints_measured=len(found.rows), endpoints_failed=len(failed))
    check.notes[:0] = found.notes
    if failed:
        check.status = NOT_RUN
    return check


def paged_check(results: list[dict], notes: list[str]) -> Check:
    check = replay_check(results)
    check.counts.update(page_counts(results))
    check.notes[:0] = notes
    return check


def _replayed(t: Task, bundle: dict, scenarios: list[dict]) -> Check:
    notes: list[str] = []
    try:
        results = cmd_standin.replay_all(bundle, scenarios, unit_pages(t, scenarios, notes))
    except REPLAY_ERRORS as e:
        return _unverified(Check(REPLAY, scenarios=[]), f"the replay stopped: {type(e).__name__}: {e}")
    return judge_fidelity(t, bundle, scenarios, paged_check(results, notes))


def check_replay(t: Task, bundle: dict | None, unit_id: str) -> Check:
    scenarios = unit_scenarios(bundle, unit_id) if bundle else []
    refusal = _replay_refusal(bundle, scenarios, unit_id)
    if refusal:
        return _unverified(Check(REPLAY, scenarios=[]), refusal)
    return _replayed(t, bundle, scenarios)


def replay_checks(t: Task, unit: Unit, need: tuple[bool, dict | None]) -> list[Check]:
    return [check_replay(t, need[1], unit.unit_id)] if need[0] else []


def _blocking(finding: dict) -> bool:
    return finding["class"] == "threat" or finding["malicious"] or finding["severity"] in BLOCKING_SEVERITIES


def bump(counts: dict[str, int], key: str) -> None:
    counts[key] = counts.get(key, 0) + 1


def _security_entry(prefix: str, finding: dict) -> dict:
    return fix_entry(prefix + finding["file"], (finding["line"], finding["line"]), "security-rule", finding["rule"])


def _security_finding(check: Check, unit: Unit, prefix: str, finding: dict) -> None:
    bump(check.counts, finding["severity"])
    if _blocking(finding):
        what = f"security rule {finding['rule']} ({finding['severity']})"
        _place(check, unit, _security_entry(prefix, finding), what)


def check_security(unit: Unit) -> Check:
    check = Check(SECURITY, counts={})
    tree = unit.tree
    if not tree.real:
        return check
    result = app_triage.scan_app_tree(unit.snap / tree.prefix)
    for finding in result["findings"]:
        _security_finding(check, unit, tree.prefix, finding)
    for rel in result["unscanned"]:
        check.fail(f"{tree.prefix}{rel} is too large to scan")
    return check


def _unchecked(check: Check, unit: Unit, rel: str, why: str) -> None:
    bump(check.counts, UNCHECKED[0])
    _place(check, unit, fix_entry(rel, (1, 1), *UNCHECKED), f"a file the check cannot read ({why})")


def _unreadable(check: Check, unit: Unit) -> None:
    for rel, why in sorted(unit.tree.problems.items()):
        _unchecked(check, unit, rel, why)
    for rel in unit.tree.binary():
        _unchecked(check, unit, rel, "binary data")


def _copies(check: Check, unit: Unit, refs: References) -> None:
    for f in refs.index().check(unit.tree.texts()):
        bump(check.counts, f.check_kind)
        _place(check, unit, fix_entry(f.file, (f.start, f.end), f.check_kind, f.rule_id), f.check_kind)


def _coverage(check: Check, refs: References) -> None:
    if refs.gaps and check.status == PASS:
        check.status = NOT_RUN
    check.notes.extend(refs.notes())


def _empty(check: Check, unit: Unit) -> None:
    if not (unit.tree.files or unit.tree.problems):
        check.fail(f"K/{unit.tree.prefix} holds no file to check")


def check_copied(unit: Unit, refs: References) -> Check:
    check = Check(COPIED, counts={})
    _empty(check, unit)
    _unreadable(check, unit)
    _copies(check, unit, refs)
    _coverage(check, refs)
    return check


def check_domain(t: Task, unit: str) -> Check:
    check = Check(DOMAIN)
    if app_domain.unit_incident(t, unit):
        check.fail(f"unit {unit} has an unresolved domain incident", fixable=False)
    if app_domain.halted(t):
        check.fail("the task has an unresolved task-level domain incident", fixable=False)
    return check


@dataclass
class Graph:
    deps: dict[str, list[str]]

    def ancestors(self, unit: str) -> set[str]:
        seen: set[str] = set()
        work = list(self.deps.get(unit, []))
        while work:
            node = work.pop()
            if node not in seen:
                seen.add(node)
                work.extend(self.deps.get(node, []))
        return seen - {unit}


def stored_record(t: Task, unit: str) -> dict | None:
    path = t.c / "units" / unit / RECORD
    if not os.path.lexists(path):
        return None
    doc = app_roles.trusted_doc(t, path)
    if isinstance(doc, dict) and not schema.validate(doc, state.load_schema("unit-verify")) and doc["unit_id"] == unit:
        return doc
    raise TaskError(f"refused: C/units/{unit}/{RECORD} is not a readable GATE 2 record of unit {unit}")


def read_record(t: Task, unit: str) -> dict | None:
    try:
        return stored_record(t, unit)
    except TaskError:
        return None


class Rounds(NamedTuple):
    done: int
    same: bool


Verdict = tuple[str, int, list[str]]


def _terminal(checks: list[Check], rounds: Rounds) -> Verdict | None:
    if any(c.status == FAIL and not c.fixable for c in checks):
        return FAILED, rounds.done, ["a check failed that no fix round can repair"]
    return None


def _retry(checks: list[Check], rounds: Rounds) -> Verdict | None:
    failing = [c for c in checks if c.status == FAIL]
    if not failing:
        return None
    if not any(c.actionable for c in failing):
        return _prerequisite(rounds)
    return _same_round(rounds) if rounds.same else _next_round(rounds)


def _prerequisite(rounds: Rounds) -> Verdict:
    return NEEDS_FIX, rounds.done, ["no fix iteration is spent: GATE 2 waits for a reviewer report of the current "
                                    "inputs"]


def _same_round(rounds: Rounds) -> Verdict:
    return NEEDS_FIX, rounds.done, [f"fix iteration {rounds.done} of {MAX_FIX_ITERATIONS} is still open: "
                                    "the clean files did not change"]


def _next_round(rounds: Rounds) -> Verdict:
    if rounds.done >= MAX_FIX_ITERATIONS:
        return FAILED, rounds.done, [f"the unit still fails after {MAX_FIX_ITERATIONS} fix iterations"]
    return NEEDS_FIX, rounds.done + 1, [f"fix iteration {rounds.done + 1} of {MAX_FIX_ITERATIONS}"]


def _not_run(checks: list[Check], rounds: Rounds) -> Verdict | None:
    if any(c.status == NOT_RUN for c in checks):
        return UNVERIFIED, rounds.done, ["a check could not run in full"]
    return None


VERDICT_RULES = (_terminal, _retry, _not_run)


def decide(checks: list[Check], rounds: Rounds) -> Verdict:
    found = (rule(checks, rounds) for rule in VERDICT_RULES)
    return next((v for v in found if v), (PASSED, rounds.done, []))


def reasons_of(checks: list[Check], extra: list[str]) -> list[str]:
    found = [f"{c.name}: {n}" for c in checks if c.status != PASS for n in c.notes[:5]]
    return [line(r) for r in extra + found][:NOTES_SHOWN]


def tree_rows(tree: Tree) -> list[dict]:
    return [{"path": p, "sha256": d, "mode": tree.mode(p)} for p, d in sorted(tree.digests().items())]


def file_rows(unit: Unit) -> list[dict]:
    rows = {row["path"]: row for tree in (unit.scaffold, unit.tree) for row in tree_rows(tree)}
    return [rows[p] for p in sorted(rows)]


def record(t: Task, unit: Unit, verdict: Verdict, checks: list[Check], blocked_by: list[str] | None = None) -> dict:
    return {"unit_id": unit.unit_id, "status": verdict[0], "task_id": t.id, "verified": now(),
            "files": file_rows(unit), "fix_iterations": verdict[1], "max_fix_iterations": MAX_FIX_ITERATIONS,
            "blocked_by": blocked_by or [], "reasons": reasons_of(checks, verdict[2]),
            "checks": [c.doc() for c in checks]}


def fix_list(checks: list[Check]) -> list[dict]:
    entries = {json.dumps(e, sort_keys=True): e for c in checks for e in c.fixes}
    return [entries[k] for k in sorted(entries)]


def write_fixes(t: Task, unit: str, status: str, checks: list[Check]) -> None:
    path = t.k / "units" / unit / FIXES
    fixes = fix_list(checks) if status == NEEDS_FIX else []
    doc = state.validate(path, {"unit": unit, "fixes": fixes}, "unit-fixes") if fixes else None
    authority.record(t, path, doc)


def valid_record(t: Task, doc: dict) -> dict:
    path = t.c / "units" / doc["unit_id"] / RECORD
    size = len(json.dumps(doc, indent=2, ensure_ascii=False).encode("utf-8"))
    if size >= RECORD_LIMIT:
        raise TaskError(f"the GATE 2 record of unit {doc['unit_id']} has {size} bytes, over the read limit")
    return state.validate(path, doc, "unit-verify")


def save(t: Task, doc: dict) -> None:
    authority.record(t, t.c / "units" / doc["unit_id"] / RECORD, valid_record(t, doc))


@dataclass
class Run:
    t: Task
    build: list[str]
    graph: Graph
    refs: References
    timeout: float
    contract: str | None = None
    layer: dict[str, list[str]] = field(default_factory=dict)
    kind: str | None = None
    probed: bool = False
    results: dict[str, dict] = field(default_factory=dict)

    def depth(self, unit: str) -> tuple[int, int]:
        return len(self.graph.ancestors(unit)), self.build.index(unit)

    def upstream_of(self, unit: str) -> list[str]:
        return sorted(self.graph.ancestors(unit) - {SCAFFOLD})

    def sandbox_kind(self) -> str | None:
        if not self.probed:
            self.kind, self.probed = runner.sandbox_kind(), True
        return self.kind

    def record_of(self, unit: str) -> dict | None:
        return self.results.get(unit) or read_record(self.t, unit)

    def status(self, unit: str) -> str | None:
        doc = self.record_of(unit)
        return doc["status"] if doc else None

    def failed(self) -> set[str]:
        return {u for u in self.build if self.status(u) == FAILED}

    def failed_upstream(self, unit: str) -> list[str]:
        return sorted(self.graph.ancestors(unit) & self.failed())


def load_unit(t: Task, unit: str, scaffold: Tree | None = None) -> Unit:
    scaffold = scaffold or read_tree(t.k, "out")
    if unit == SCAFFOLD:
        return Unit(unit, scaffold, Tree(t.k / "out", "out/"))
    return Unit(unit, read_tree(t.k, f"units/{unit}/out"), scaffold)


def unit_rows(t: Task, unit: str, scaffold: Tree | None = None) -> list[dict] | None:
    loaded = load_unit(t, unit, scaffold)
    return None if any(tree.problems for tree in loaded.trees()) else file_rows(loaded)


def _bound_now(t: Task, unit: str, layer: dict[str, list[str]]) -> bool:
    return app_roles.review_bound(t, unit, review_bytes(t, unit)) and app_roles.fresh_record(t, unit, layer.get(unit, []))


class Passes:
    def __init__(self, t: Task, layer: dict[str, list[str]]) -> None:
        self.t = t
        self.layer = layer
        self.scaffold = read_tree(t.k, "out")
        self.seen: dict[str, bool] = {}

    def own(self, unit: str) -> bool:
        doc = read_record(self.t, unit)
        if not doc or doc["status"] != PASSED or app_domain.unit_incident(self.t, unit):
            return False
        return doc["files"] == unit_rows(self.t, unit, self.scaffold) and _bound_now(self.t, unit, self.layer)

    def current(self, unit: str) -> bool:
        if unit not in self.seen:
            self.seen[unit] = self.own(unit) and all(self.current(d) for d in self.layer.get(unit, []))
        return self.seen[unit]


def evaluate(run: Run, unit: Unit, items: dict[str, dict]) -> list[Check]:
    checks = [unit_handoff(run.t, unit, items), check_domain(run.t, unit.unit_id)]
    unit.contract = run.contract
    checks.append(check_coverage(run.t, unit))
    checks.append(check_security(unit))
    checks.append(check_copied(unit, run.refs))
    need = standin_need(run.t, unit)
    checks.append(execution_after(run, unit, checks, need))
    return checks + replay_checks(run.t, unit, need)


def done_of(prior: dict | None) -> int:
    return prior["fix_iterations"] if prior else 0


def rounds_of(prior: dict | None, unit: Unit) -> Rounds:
    same = bool(prior) and prior["status"] == NEEDS_FIX and prior["files"] == file_rows(unit)
    return Rounds(done_of(prior), same)


def _blocked(run: Run, unit: Unit, upstream: list[str], prior: dict | None) -> dict:
    note = [f"blocked: upstream unit {', '.join(upstream)} failed GATE 2"]
    return record(run.t, unit, (BLOCKED, done_of(prior), note), [], upstream)


def unsaved_row(unit_id: str, status: str, done: int, reason: str) -> dict:
    return {"unit_id": unit_id, "status": status, "fix_iterations": done, "blocked_by": [],
            "reasons": [line(reason)]}


def _scaffold_rows(doc: dict | None) -> list[dict] | None:
    if not doc or doc["status"] not in (PASSED, UNVERIFIED):
        return None
    return doc["files"]


def scaffold_ready(run: Run, unit: Unit) -> bool:
    scaffold = unit.scaffold
    if unit.unit_id == SCAFFOLD or not (scaffold.files or scaffold.problems):
        return True
    return not scaffold.problems and _scaffold_rows(run.record_of(SCAFFOLD)) == tree_rows(scaffold)


def _pinned(run: Run, dep: str, passes: Passes) -> Tree | None:
    tree = read_tree(run.t.k, f"units/{dep}/out")
    if tree.problems or not tree.real or not passes.current(dep):
        return None
    kept = [row for row in run.record_of(dep)["files"] if row["path"].startswith(tree.prefix)]
    return tree if kept == tree_rows(tree) else None


def pin_upstream(run: Run, unit: Unit) -> list[str]:
    passes = Passes(run.t, run.layer)
    pinned = {dep: _pinned(run, dep, passes) for dep in run.upstream_of(unit.unit_id)}
    unit.upstream = [tree for tree in pinned.values() if tree]
    return [dep for dep, tree in pinned.items() if tree is None]


def _shape(trees: list[Tree]) -> dict:
    return {tree.prefix: (tree.digests(), tree.problems, sorted(tree.executable)) for tree in trees}


def check_stable(t: Task, unit: Unit, checks: list[Check]) -> None:
    before = _shape(unit.trees())
    if _shape([read_tree(t.k, prefix.rstrip("/")) for prefix in before]) != before:
        copied = next(c for c in checks if c.name == COPIED)
        copied.fail("the clean files changed while GATE 2 checked them")


def verify_unit(run: Run, unit_id: str, items: dict[str, dict]) -> dict:
    prior = stored_record(run.t, unit_id)
    if prior and prior["status"] in (FAILED, BLOCKED):
        return prior
    return _open_unit(run, load_unit(run.t, unit_id), items, prior)


def _stopped_upstream(run: Run, unit: Unit, prior: dict | None) -> dict | None:
    upstream = run.failed_upstream(unit.unit_id)
    return _blocked(run, unit, upstream, prior) if upstream else None


def _waits(run: Run, unit: Unit, prior: dict | None) -> dict | None:
    if not scaffold_ready(run, unit):
        return unsaved_row(unit.unit_id, WAITING, done_of(prior), WAIT_REASON)
    waiting = pin_upstream(run, unit)
    return unsaved_row(unit.unit_id, WAITING, done_of(prior), UPSTREAM_REASON.format(", ".join(waiting))) \
        if waiting else None


def _open_unit(run: Run, unit: Unit, items: dict[str, dict], prior: dict | None) -> dict:
    return _stopped_upstream(run, unit, prior) or _waits(run, unit, prior) or _checked(run, unit, items, prior)


def _checked(run: Run, unit: Unit, items: dict[str, dict], prior: dict | None) -> dict:
    with snapshot(unit):
        checks = evaluate(run, unit, items)
    check_stable(run.t, unit, checks)
    verdict = decide(checks, rounds_of(prior, unit))
    doc = record(run.t, unit, verdict, checks)
    valid_record(run.t, doc)
    write_fixes(run.t, unit.unit_id, verdict[0], checks)
    return doc


UNIT_ERRORS = (TaskError, state.SchemaFailure, OSError, ValueError)


def _verified(run: Run, unit_id: str, items: dict[str, dict]) -> dict:
    try:
        doc = verify_unit(run, unit_id, items)
        if doc["status"] not in UNSAVED:
            save(run.t, doc)
        return doc
    except UNIT_ERRORS as e:
        return unsaved_row(unit_id, ERROR, 0, f"GATE 2 stopped on this unit and wrote no record: {e}")


def _propagate_unit(run: Run, unit_id: str) -> None:
    upstream = run.failed_upstream(unit_id)
    if not upstream or run.status(unit_id) in (FAILED, BLOCKED):
        return
    doc = _blocked(run, load_unit(run.t, unit_id), upstream, read_record(run.t, unit_id))
    save(run.t, doc)
    write_fixes(run.t, unit_id, BLOCKED, [])
    run.results[unit_id] = doc


def propagate(run: Run) -> None:
    for unit_id in run.build:
        try:
            _propagate_unit(run, unit_id)
        except UNIT_ERRORS as e:
            run.results[unit_id] = unsaved_row(unit_id, ERROR, 0, f"GATE 2 could not block this unit: {e}")


def contract_digest(t: Task, units: list[str]) -> str | None:
    if app_roles.contract_state(t, units) != "recorded":
        return None
    doc = app_roles.trusted_doc(t, t.k / "contract-record.json")
    return doc.get("sha256") if isinstance(doc, dict) else None


def scaffold_written(t: Task) -> bool:
    out = t.k / "out"
    if out.is_symlink() or (out.exists() and not out.is_dir()):
        return True
    return out.is_dir() and any(out.iterdir())


def ready_units(t: Task, items: dict[str, dict]) -> set[str]:
    return set(items) | ({SCAFFOLD} if scaffold_written(t) else set())


def choose(build: list[str], ready: set[str], asked: list[str] | None) -> list[str]:
    if not asked:
        return [u for u in build if u in ready]
    unknown = sorted(set(asked) - set(build))
    if unknown:
        raise TaskError(f"not a unit marked build at GATE 1: {', '.join(unknown)}")
    return [u for u in build if u in asked]


def _new_run(t: Task, limits: copied_text.Limits, timeout: float) -> Run:
    decision = gate1.require_gate1_approved(t)
    build = [SCAFFOLD, *app_roles.build_units(t, decision)]
    layer = app_roles.plan(t, decision)["deps"]
    return Run(t, build, Graph(layer), References(t, limits), timeout, contract_digest(t, build[1:]), layer)


def verify(t: Task, asked: list[str] | None, limits: copied_text.Limits, timeout: float) -> dict[str, dict]:
    with state.transition(t):
        run = _new_run(t, limits, timeout)
        run.refs.index()
        verify_chosen(run, asked)
        propagate(run)
    return run.results


def verify_chosen(run: Run, asked: list[str] | None) -> None:
    items = package_items(run.t)
    for unit_id in sorted(choose(run.build, ready_units(run.t, items), asked), key=run.depth):
        run.results[unit_id] = _verified(run, unit_id, items)


def summary_counts(results: dict[str, dict]) -> dict[str, int]:
    return dict(sorted(Counter(doc["status"] for doc in results.values()).items()))
