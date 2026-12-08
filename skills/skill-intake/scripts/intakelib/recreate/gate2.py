from __future__ import annotations

import fcntl
import hashlib
import http.client
import json
import os
import re
import resource
import secrets
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
from collections import Counter
from contextlib import contextmanager
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple

from .. import evidence, sandbox, schema, sweep
from ..scan import strings_of
from ..task import Task, TaskError, is_within, now
from . import app_domain, app_handoff, app_roles, app_scan, app_triage, cmd_standin, cmd_status, copied_text, gate1
from . import authority, runner, standin, state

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
SCENARIOS_SHOWN = 200
MISSING_SHOWN = 50
PREREQUISITES = (HANDOFF, DOMAIN, SECURITY)
RECORD = "verify.json"
SCAFFOLD = app_domain.SCAFFOLD
FIXES = "fixes.json"
FILE_LIMIT = 1_000_000
PATH_LIMIT = 1024
REFERENCE_LIMIT = 8 << 20
REFERENCE_BUDGET = 64 << 20
OUTPUT_LIMIT = 64 << 20
RECORD_LIMIT = authority.MAX_BYTES
TAIL = 4000
NOTES_SHOWN = 50
DEFAULT_TIMEOUT = 300.0
STANDIN_ENV = "RECREATE_STANDIN_URL"
WEB_SEAMS = frozenset({"http"})
NO_REPLAY = "none"
BLOCKING_SEVERITIES = frozenset({"critical", "high"})
UNCHECKED = ("data-run", "CT-UNCHECKED")
SPEC_SKIP = frozenset({"example_payloads", "scenarios", "unit", "spec_id"})
PASS_ENV = ("PATH", "LANG", "LC_ALL", "TERM")
HIDDEN_SIDES = ("contaminated", "drafts")
ZERO_TESTS = re.compile(r"\bRan 0 tests\b|\brunning 0 tests\b|\bno test files\b|\bcollected 0 items\b|^# tests 0$",
                        re.M)
MAC_READS = ("/usr", "/bin", "/sbin", "/System", "/Library", "/Applications/Xcode.app", "/private/etc",
             "/private/var/db", "/private/var/select", "/opt/homebrew", "/dev")
LINUX_READS = ("/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/opt")
BWRAP_FLAGS = ("--dev", "/dev", "--proc", "/proc", "--unshare-net", "--unshare-pid", "--die-with-parent",
               "--new-session")
SURVIVOR_MARK = "[a process of the run survived the cleanup]"
ZERO_MARK = "[the test command ran 0 tests]"
OUTPUT_MARK = f"[the output reached the {OUTPUT_LIMIT >> 20} MiB limit]"
WAIT_REASON = f"waits for unit {SCAFFOLD} to pass GATE 2 with the current files of K/out/"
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

    def fail(self, note: str, fixable: bool = True) -> None:
        self.status = FAIL
        self.fixable = self.fixable and fixable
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

    def texts(self) -> list[tuple[str, str]]:
        found = ((rel, sweep.as_text(data)) for rel, data in self.files.items())
        return [(rel, text) for rel, text in found if text is not None]

    def binary(self) -> list[str]:
        return [rel for rel, data in self.files.items() if sweep.as_text(data) is None]

    def digests(self) -> dict[str, str]:
        return {rel: hashlib.sha256(data).hexdigest() for rel, data in self.files.items()}


def _read_entry(path: Path) -> bytes | str:
    try:
        fd = os.open(path, app_scan.OPEN_FLAGS)
    except OSError:
        return "a symlink or a file that cannot open"
    with os.fdopen(fd, "rb") as f:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode):
            return "not a regular file"
        return "larger than the check limit" if info.st_size > FILE_LIMIT else f.read(FILE_LIMIT + 1)


def _add_entry(tree: Tree, path: Path) -> None:
    rel = tree.prefix + path.relative_to(tree.root).as_posix()
    found = f"a path longer than {PATH_LIMIT} characters" if len(rel) > PATH_LIMIT else _read_entry(path)
    if isinstance(found, str) or len(found) > FILE_LIMIT:
        tree.problems[rel] = found if isinstance(found, str) else "larger than the check limit"
    else:
        tree.files[rel] = found


def _walk_into(tree: Tree, folder: str, dirs: list[str], names: list[str]) -> None:
    for name in sorted(dirs):
        if os.path.islink(os.path.join(folder, name)):
            tree.problems[tree.prefix + Path(folder, name).relative_to(tree.root).as_posix()] = "a symlink"
    for name in sorted(names):
        _add_entry(tree, Path(folder) / name)


def _real_folder(k: Path, rel: str) -> bool:
    path = k / rel
    expected = os.path.join(os.path.realpath(k), rel)
    return path.is_dir() and not path.is_symlink() and os.path.realpath(path) == expected


def _fill(tree: Tree, k: Path, rel: str) -> None:
    if not _real_folder(k, rel):
        tree.problems[rel] = "the folder is a symlink or is not a real folder"
        return
    tree.real = True
    for folder, dirs, names in os.walk(tree.root, followlinks=False):
        _walk_into(tree, folder, dirs, names)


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

    def owns(self, rel: str) -> bool:
        return rel.startswith(app_domain.out_prefix(self.unit_id))

    def files(self) -> dict[str, bytes]:
        return {**self.scaffold.files, **self.tree.files}


def _write_snapshot(root: Path, files: dict[str, bytes]) -> None:
    for rel, data in files.items():
        target = root / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        target.chmod(0o444)


def _seal(root: Path, mode: int) -> None:
    for folder, _, _ in os.walk(root):
        os.chmod(folder, mode)


@contextmanager
def snapshot(unit: Unit):
    root = Path(os.path.realpath(tempfile.mkdtemp(prefix="recreate-snapshot-")))
    try:
        _write_snapshot(root, unit.files())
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


GAP, BINARY, OTHER, TEXT = "gap", "binary", "other", "text"


class Reference(NamedTuple):
    kind: str
    text: str | None
    size: int


def _size(path: Path) -> int | None:
    return None if path.is_symlink() or not path.is_file() else path.stat().st_size


def _kind(size: int | None, text: str | None, room: int) -> str:
    if size is None:
        return OTHER
    if size > min(REFERENCE_LIMIT, room):
        return GAP
    return BINARY if text is None else TEXT


def _reference(path: Path, room: int) -> Reference:
    try:
        size = _size(path)
        fits = size is not None and size <= min(REFERENCE_LIMIT, room)
        text = sweep.read_text(path) if fits else None
    except OSError:
        return Reference(GAP, None, 0)
    kind = _kind(size, text, room)
    return Reference(kind, text, size) if kind == TEXT else Reference(kind, None, 0)


class References:
    def __init__(self, t: Task, limits: copied_text.Limits) -> None:
        self.t = t
        self.limits = limits
        self.kinds: Counter = Counter()
        self.used = 0
        self._index: copied_text.Index | None = None

    @property
    def gaps(self) -> int:
        return self.kinds[GAP]

    def index(self) -> copied_text.Index:
        if self._index is None:
            outside = self._read(self._source_paths()) + self._read(sorted(self.t.c.glob("runs/*/scripts/*.js")))
            if not outside:
                raise TaskError("no outside source to compare: C/quarantine/src/ and C/runs/*/scripts/ are empty")
            self._index = copied_text.Index(outside + self._specs(), self.limits)
        return self._index

    def _source_paths(self) -> list[Path]:
        src = self.t.c / "quarantine" / "src"
        return [p for _, p in sweep.walk(src)] if src.is_dir() and not src.is_symlink() else []

    def _read(self, paths: list[Path]) -> list[tuple[str, str]]:
        found = []
        for path in paths:
            ref = _reference(path, REFERENCE_BUDGET - self.used)
            self.kinds[ref.kind] += 1
            self.used += ref.size
            found += [(f"outside-{len(found)}{path.suffix}", ref.text)] if ref.text is not None else []
        return found

    def _specs(self) -> list[tuple[str, str]]:
        found = []
        for item in package_items(self.t).values():
            spec = read_spec(self.t, item)
            if isinstance(spec, dict):
                prose = strings_of({k: v for k, v in spec.items() if k not in SPEC_SKIP})
                found.append((f"spec-{len(found)}.txt", "\n".join(prose)))
        return found

    def notes(self) -> list[str]:
        out = [f"{self.gaps} outside file(s) over {REFERENCE_LIMIT >> 20} MiB, over the {REFERENCE_BUDGET >> 20} MiB "
               "budget or unreadable were not compared"] if self.gaps else []
        return out + ([f"{self.kinds[BINARY]} binary outside file(s) have no text to compare"]
                      if self.kinds[BINARY] else [])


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
        return json.loads(body) if body is not None else None
    except ValueError:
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
        unit.spec = json.loads(body)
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
                  "or the clean files changed after that review")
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


def last_review(t: Task, unit_id: str) -> dict | None:
    done = [w for w in app_roles.workers(t) if w.get("unit") == unit_id and w["role"] == "reviewer"]
    return max((w for w in done if w["state"] == "done"), key=lambda w: w["ended_at"], default=None)


def review_bound(t: Task, unit_id: str, data: bytes) -> bool:
    last = last_review(t, unit_id)
    if last is None or last.get("report_sha256") != app_roles.sha256(data):
        return False
    return last.get("tree_sha256") == app_roles.clean_tree(t, unit_id)


def read_review(t: Task, unit: Unit) -> tuple[object, str | None]:
    data = review_bytes(t, unit.unit_id)
    review = parsed_review(data)
    problem = _review_problem(unit, review)
    return review, problem or (None if review_bound(t, unit.unit_id, data) else UNBOUND_REVIEW)


def check_coverage(t: Task, unit: Unit) -> Check:
    check = Check(COVERAGE)
    review, problem = read_review(t, unit)
    if problem:
        check.fail(problem)
        return check
    unit.review = review
    for item in missing_items(unit.spec or {}, review):
        check.fail(f"no reviewer pass result for {item} in verdicts and scenarios")
    return check


def hidden_paths(t: Task) -> list[str]:
    home = Path.home()
    sides = [base / side for base in {t.base, state.default_base()} for side in HIDDEN_SIDES]
    paths = sides + [home / d for d in sandbox.CREDENTIAL_DIRS]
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
            return "the argument points into the contaminated or drafts side"
    return None


def refused_program(argv: list[str], cwd: Path, clean: list[Path]) -> str | None:
    if "/" not in argv[0]:
        return None
    path = Path(os.path.realpath(os.path.join(cwd, argv[0])))
    allowed = [*clean, *(Path(p) for p in system_reads())]
    if any(is_within(path, Path(os.path.realpath(r))) for r in allowed):
        return None
    return "the program path is outside the clean files and the system folders; name a program on PATH"


def _narrow(prefix: str) -> bool:
    home = Path(os.path.realpath(Path.home()))
    return prefix not in ("", "/") and not is_within(home, Path(prefix))


def _prefix_of(path: str) -> str:
    prefix = os.path.dirname(os.path.dirname(path))
    return os.path.realpath(prefix if _narrow(prefix) else path)


def runtime_reads(program: str) -> list[str]:
    found = shutil.which(program) if "/" not in program else None
    if found is None:
        return []
    return sorted({_prefix_of(os.path.abspath(found)), _prefix_of(os.path.realpath(found))})


def _q(path: str) -> str:
    return '"' + path.replace("\\", "\\\\").replace('"', '\\"') + '"'


def verify_profile(reads: list[str], hidden: list[str], tmp: str, port: int | None) -> str:
    allowed = " ".join(f"(subpath {_q(p)})" for p in [*system_reads(), *reads, tmp])
    rules = ["(version 1)", "(allow default)", "(deny network*)",
             f'(deny file-read* (require-not (require-any {allowed} (literal "/"))))',
             "(allow file-read-metadata)",
             *(f"(deny file-read* (subpath {_q(p)}))" for p in hidden),
             f'(deny file-write* (require-not (require-any (subpath {_q(tmp)}) (subpath "/dev"))))']
    if port is not None:
        rules.append(f'(allow network-outbound (remote ip "localhost:{int(port)}"))')
    return "\n".join(rules) + "\n"


def seatbelt_argv(argv: list[str], tmp: str, reads: list[str], hidden: list[str], port: int | None) -> list[str]:
    return [sandbox.SANDBOX_EXEC, "-p", verify_profile(reads, hidden, tmp, port), *argv]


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
    return head + _mounts(reads, hidden) + ["--bind", tmp, tmp, "--chdir", cwd, "--", *argv]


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

    def env(self, tmp: str) -> dict:
        env = {k: os.environ[k] for k in PASS_ENV if k in os.environ}
        env.update(HOME=tmp, TMPDIR=tmp, XDG_CACHE_HOME=f"{tmp}/cache", PIP_NO_INDEX="1",
                   npm_config_offline="true", PYTHONDONTWRITEBYTECODE="1")
        env[runner.RUN_ID_ENV] = self.token
        if self.port is not None:
            env[STANDIN_ENV] = f"http://{cmd_standin.HOST}:{self.port}"
        return env

    def launched(self) -> bool:
        return self.kind != "sandbox-exec" and self.bundle is not None

    def reads(self, argv: list[str]) -> list[str]:
        reads = [str(self.root), *runtime_reads(argv[0])]
        if self.launched():
            reads += [os.path.realpath(INTAKE_SCRIPTS), *runtime_reads(sys.executable)]
        return reads

    def wrap(self, argv: list[str], tmp: str) -> list[str]:
        hidden = hidden_paths(self.t)
        if self.kind == "sandbox-exec":
            return seatbelt_argv(argv, tmp, self.reads(argv), hidden, self.port)
        inner = standin_argv(tmp, argv) if self.launched() else argv
        return bwrap_argv(inner, str(self.cwd), tmp, self.reads(argv), hidden)

    def prepare(self, tmp: str) -> None:
        if self.launched():
            Path(tmp, BUNDLE_FILE).write_text(json.dumps(self.bundle), encoding="utf-8")


def _wait(proc: subprocess.Popen, ex: Exec) -> tuple[int | None, bool]:
    try:
        code = proc.wait(timeout=ex.timeout)
    except subprocess.TimeoutExpired:
        code = None
    cleanup = runner.teardown(proc, ex.token)
    proc.wait()
    return code, cleanup["status"] != "failed"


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


def _start(ex: Exec, argv: list[str], tmp: str, out) -> subprocess.Popen:
    return subprocess.Popen(ex.wrap(argv, tmp), cwd=ex.cwd, env=ex.env(tmp), stdin=subprocess.DEVNULL, stdout=out,
                            stderr=subprocess.STDOUT, start_new_session=True, close_fds=True, preexec_fn=_cap_output)


def _launch(ex: Exec, argv: list[str], tmp: str, log: Path) -> tuple[str, int | None, str]:
    ex.prepare(tmp)
    with open(log, "wb") as out:
        try:
            proc = _start(ex, argv, tmp, out)
        except OSError as e:
            return FAIL, 127, f"{type(e).__name__}: {e}"
        code, clean = _wait(proc, ex)
    tail = _tail(log)
    return _status(code, clean, tail), code, _marks(log, code, clean, tail)


def run_record(argv: list[str], outcome: tuple[str, int | None, str], kind: str | None, standin_on: bool) -> dict:
    return {"argv": [str(a)[:4096] for a in argv], "status": outcome[0], "exit_code": outcome[1],
            "sandbox": kind, "standin": standin_on, "output_tail": outcome[2][-TAIL:]}


def _refusal(t: Task, unit: Unit, argv: list[str]) -> str | None:
    clean = [unit.tree.root, unit.scaffold.root]
    return refused_argv(t, argv, unit.tree.root) or refused_program(argv, unit.tree.root, clean)


def refused_runs(t: Task, unit: Unit, kind: str | None) -> list[dict]:
    found = ((argv, _refusal(t, unit, list(argv))) for argv in _argvs(unit.review))
    return [run_record(argv, ("refused", None, why), kind, False) for argv, why in found if why]


def run_sandboxed(ex: Exec, argv: list[str]) -> dict:
    tmp = os.path.realpath(tempfile.mkdtemp(prefix="recreate-verify-"))
    logs = Path(tempfile.mkdtemp(prefix="recreate-verify-log-"))
    try:
        outcome = _launch(ex, argv, tmp, logs / "output.log")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
        shutil.rmtree(logs, ignore_errors=True)
    return run_record(argv, outcome, ex.kind, ex.bundle is not None)


def is_web(spec: dict | None) -> bool:
    seams = (spec or {}).get("test_seams") or []
    return any(isinstance(s, dict) and s.get("kind") in WEB_SEAMS and s.get("replay") != NO_REPLAY for s in seams)


def load_standin(t: Task) -> dict | None:
    try:
        data = json.loads(authority.check(t, t.k / standin.BUNDLE_REL))
    except (TaskError, ValueError):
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


def _no_standin(unit: Unit, need: tuple[bool, dict | None]) -> bool:
    return need[0] and need[1] is None


BLOCKERS = (
    (_no_review, "no valid reviewer report names a test command"),
    (_no_command, "the reviewer report records no test command"),
    (_no_folder, "K/units/<unit>/out/ is missing or is not a real folder"),
    (_no_standin, "the web unit needs a valid K/standin/bundle.json"),
)


def _execution_blocker(unit: Unit, need: tuple[bool, dict | None]) -> str | None:
    return next((message for rule, message in BLOCKERS if rule(unit, need)), None)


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


def _stop_early(t: Task, unit: Unit, kind: str | None, need: tuple[bool, dict | None]) -> Check | None:
    check = Check(EXECUTION, runs=[])
    blocker = _execution_blocker(unit, need)
    if blocker:
        check.fail(blocker)
        return check
    return _refused(t, unit, kind, check) or _no_sandbox(kind, check)


def _run_all(ex: Exec, unit: Unit) -> Check:
    check = Check(EXECUTION, runs=[run_sandboxed(ex, list(argv)) for argv in _argvs(unit.review)])
    for run in check.runs:
        if run["status"] != PASS:
            check.fail(f"the test command {' '.join(run['argv'])[:120]} ends {run['status']}")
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
    with standin_server(need[1] if kind == "sandbox-exec" else None) as port:
        ex = Exec(run.t, kind, unit.snap / unit.tree.prefix, run.timeout, unit.snap, need[1], port)
        check = _run_all(ex, unit)
    return _snapshot_kept(check, unit)


def execution_after(run: Run, unit: Unit, checks: list[Check], need: tuple[bool, dict | None]) -> Check:
    failed = [c.name for c in checks if c.name in PREREQUISITES and c.status == FAIL]
    if not failed:
        return check_execution(run, unit, need)
    return Check(EXECUTION, status=SKIPPED, runs=[], notes=[f"nothing ran: {', '.join(failed)} failed first"])


def _replay_row(result: dict) -> dict:
    return {"scenario_id": result["scenario_id"], "status": result["status"],
            "missing": result["missing"][:MISSING_SHOWN], "excluded": result["excluded"]}


def _passed_last(row: dict) -> bool:
    return row["status"] == "passed"


def _gaps(row: dict) -> str:
    parts = [f"the replay has no check for step {', '.join(map(str, row['missing']))}"] if row["missing"] else []
    parts += [f"the bundle excludes {row['excluded']} recorded exchange(s)"] if row["excluded"] else []
    return "; ".join(parts) or "the replay checks no step of the scenario"


def _replay_note(row: dict) -> str:
    if row["status"] == "failed":
        return f"{row['scenario_id']} failed: the stand-in answers a step with another status, type or body"
    return f"{row['scenario_id']} is incomplete: {_gaps(row)}"


def replay_check(results: list[dict]) -> Check:
    rows = sorted((_replay_row(r) for r in results), key=_passed_last)
    counts = {state_: sum(1 for r in rows if r["status"] == state_) for state_ in REPLAY_STATES}
    check = Check(REPLAY, counts=counts, scenarios=rows[:SCENARIOS_SHOWN])
    for row in (r for r in rows if r["status"] != "passed"):
        _unverified(check, _replay_note(row))
    return check


def _replay_refusal(bundle: dict | None) -> str | None:
    if bundle is None:
        return "the web unit needs a valid K/standin/bundle.json"
    return None if bundle["scenarios"] else "the stand-in bundle has no scenario to replay"


def check_replay(bundle: dict | None) -> Check:
    refusal = _replay_refusal(bundle)
    if refusal:
        return _unverified(Check(REPLAY, scenarios=[]), refusal)
    try:
        return replay_check(cmd_standin.replay_all(bundle, bundle["scenarios"]))
    except REPLAY_ERRORS as e:
        return _unverified(Check(REPLAY, scenarios=[]), f"the replay stopped: {type(e).__name__}: {e}")


def replay_checks(need: tuple[bool, dict | None]) -> list[Check]:
    return [check_replay(need[1])] if need[0] else []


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


def check_copied(unit: Unit, refs: References) -> Check:
    check = Check(COPIED, counts={})
    _unreadable(check, unit)
    _copies(check, unit, refs)
    _coverage(check, refs)
    return check


def _unit_incidents(t: Task, unit: str) -> bool:
    folder = t.c / "units" / unit / "incidents"
    if folder.is_symlink() or (folder.exists() and not folder.is_dir()):
        return True
    return folder.is_dir() and any(folder.iterdir())


def check_domain(t: Task, unit: str) -> Check:
    check = Check(DOMAIN)
    if _unit_incidents(t, unit):
        check.fail(f"unit {unit} has an unresolved domain incident in C/units/{unit}/incidents/", fixable=False)
    if cmd_status.halted(t):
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


def _node_deps(node) -> tuple[str, list[str]] | None:
    if not isinstance(node, dict) or not isinstance(node.get("capability_id"), str):
        return None
    deps = node.get("depends_on")
    return node["capability_id"], [d for d in deps if isinstance(d, str)] if isinstance(deps, list) else []


def _graph_doc(t: Task) -> dict:
    try:
        doc = json.loads(authority.check(t, t.c / "graph.json"))
    except (TaskError, ValueError) as e:
        raise TaskError(f"no trusted C/graph.json ({e}); run recreate graph first") from e
    if not isinstance(doc, dict):
        raise TaskError("C/graph.json is not a JSON object; run recreate graph first")
    return doc


def _stale_graph(t: Task, doc: dict) -> bool:
    listing = authority.check(t, t.c / "capabilities.json")
    return doc.get("capability_list_sha256") != hashlib.sha256(listing).hexdigest()


def read_graph(t: Task) -> Graph:
    doc = _graph_doc(t)
    if _stale_graph(t, doc):
        raise TaskError("refused: C/graph.json was built from another C/capabilities.json; run recreate graph again")
    known = app_roles.clean_deps(t, dict(p for p in map(_node_deps, _graph_nodes(doc)) if p))
    return Graph({unit: [*deps, SCAFFOLD] for unit, deps in known.items() if unit != SCAFFOLD})


def _graph_nodes(doc: dict) -> list:
    units = doc.get("units")
    nodes = units.get("nodes") if isinstance(units, dict) else None
    if not isinstance(nodes, list):
        raise TaskError("no readable C/graph.json with unit nodes; run recreate graph first")
    return nodes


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
    if not any(c.status == FAIL for c in checks):
        return None
    return _same_round(rounds) if rounds.same else _next_round(rounds)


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


def file_rows(unit: Unit) -> list[dict]:
    digests = {**unit.tree.digests(), **unit.scaffold.digests()}
    return [{"path": p, "sha256": d} for p, d in sorted(digests.items())]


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
    kind: str | None = None
    probed: bool = False
    results: dict[str, dict] = field(default_factory=dict)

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


def load_unit(t: Task, unit: str) -> Unit:
    if unit == SCAFFOLD:
        return Unit(unit, read_tree(t.k, "out"), Tree(t.k / "out", "out/"))
    return Unit(unit, read_tree(t.k, f"units/{unit}/out"), read_tree(t.k, "out"))


def evaluate(run: Run, unit: Unit, items: dict[str, dict]) -> list[Check]:
    checks = [unit_handoff(run.t, unit, items), check_domain(run.t, unit.unit_id)]
    checks.append(check_coverage(run.t, unit))
    checks.append(check_security(unit))
    checks.append(check_copied(unit, run.refs))
    need = standin_need(run.t, unit)
    checks.append(execution_after(run, unit, checks, need))
    return checks + replay_checks(need)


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


def _scaffold_digests(doc: dict | None) -> dict[str, str] | None:
    if not doc or doc["status"] not in (PASSED, UNVERIFIED):
        return None
    return {row["path"]: row["sha256"] for row in doc["files"]}


def scaffold_ready(run: Run, unit: Unit) -> bool:
    if unit.unit_id == SCAFFOLD or not (unit.scaffold.files or unit.scaffold.problems):
        return True
    return _scaffold_digests(run.record_of(SCAFFOLD)) == unit.scaffold.digests()


def _shape(unit: Unit) -> tuple:
    return unit.tree.digests(), unit.scaffold.digests(), unit.tree.problems, unit.scaffold.problems


def check_stable(t: Task, unit: Unit, checks: list[Check]) -> None:
    if _shape(load_unit(t, unit.unit_id)) != _shape(unit):
        copied = next(c for c in checks if c.name == COPIED)
        copied.fail("the clean files changed while GATE 2 checked them")


def verify_unit(run: Run, unit_id: str, items: dict[str, dict]) -> dict:
    prior = stored_record(run.t, unit_id)
    if prior and prior["status"] in (FAILED, BLOCKED):
        return prior
    return _open_unit(run, load_unit(run.t, unit_id), items, prior)


def _open_unit(run: Run, unit: Unit, items: dict[str, dict], prior: dict | None) -> dict:
    upstream = run.failed_upstream(unit.unit_id)
    if upstream:
        return _blocked(run, unit, upstream, prior)
    if not scaffold_ready(run, unit):
        return unsaved_row(unit.unit_id, WAITING, done_of(prior), WAIT_REASON)
    return _checked(run, unit, items, prior)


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


def propagate(run: Run) -> None:
    for unit_id in run.build:
        upstream = run.failed_upstream(unit_id)
        if upstream and run.status(unit_id) not in (FAILED, BLOCKED):
            doc = _blocked(run, load_unit(run.t, unit_id), upstream, read_record(run.t, unit_id))
            write_fixes(run.t, unit_id, BLOCKED, [])
            run.results[unit_id] = doc
            save(run.t, doc)


@contextmanager
def task_lock(t: Task):
    fd = os.open(t.c, os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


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


def verify(t: Task, asked: list[str] | None, limits: copied_text.Limits, timeout: float) -> dict[str, dict]:
    build = [SCAFFOLD, *app_roles.build_units(t, gate1.require_gate1_approved(t))]
    with task_lock(t):
        run = Run(t, build, read_graph(t), References(t, limits), timeout)
        run.refs.index()
        verify_chosen(run, asked)
        propagate(run)
    return run.results


def verify_chosen(run: Run, asked: list[str] | None) -> None:
    items = package_items(run.t)
    for unit_id in choose(run.build, ready_units(run.t, items), asked):
        run.results[unit_id] = _verified(run, unit_id, items)


def summary_counts(results: dict[str, dict]) -> dict[str, int]:
    return dict(sorted(Counter(doc["status"] for doc in results.values()).items()))
