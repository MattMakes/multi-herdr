from __future__ import annotations

import fcntl
import hashlib
import json
import os
import secrets
import shutil
import stat
import subprocess
import tempfile
import threading
from collections import Counter
from contextlib import contextmanager
from dataclasses import dataclass, field
from pathlib import Path

from .. import evidence, sandbox, schema, sweep
from ..scan import strings_of
from ..task import Task, TaskError, is_within, now
from . import app_domain, app_handoff, app_roles, app_scan, app_triage, cmd_standin, cmd_status, copied_text, gate1
from . import authority, runner, standin, state

MAX_FIX_ITERATIONS = 3
PASSED, FAILED, BLOCKED, NEEDS_FIX, UNVERIFIED = "passed", "failed", "blocked", "needs-fix", "unverified"
PASS, FAIL, NOT_RUN = "pass", "fail", "unverified"
HANDOFF, COVERAGE, EXECUTION = "handoff-integrity", "reviewer-coverage", "sandbox-execution"
SECURITY, COPIED, DOMAIN = "security-resweep", "copied-text", "domain-snapshot"
RECORD = "verify.json"
SCAFFOLD = app_domain.SCAFFOLD
FIXES = "fixes.json"
FILE_LIMIT = 1_000_000
REFERENCE_LIMIT = 8 << 20
TAIL = 4000
NOTES_SHOWN = 50
DEFAULT_TIMEOUT = 300.0
STANDIN_ENV = "RECREATE_STANDIN_URL"
WEB_SEAMS = frozenset({"http"})
BLOCKING_SEVERITIES = frozenset({"critical", "high"})
UNCHECKED = ("data-run", "CT-UNCHECKED")
SPEC_SKIP = frozenset({"example_payloads", "scenarios", "unit", "spec_id"})
PASS_ENV = ("PATH", "LANG", "LC_ALL", "TERM")
HIDDEN_SIDES = ("contaminated", "drafts")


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
    found = _read_entry(path)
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

    def owns(self, rel: str) -> bool:
        return rel.startswith(app_domain.out_prefix(self.unit_id))


def _place(check: Check, unit: Unit, entry: dict, what: str) -> None:
    if unit.owns(entry["file"]):
        check.fixes.append(entry)
    check.fail(f"{what} in {entry['file']} lines {entry['lines'][0]}-{entry['lines'][1]}")


def _reference_text(path: Path) -> str | None:
    try:
        if path.is_symlink() or not path.is_file() or path.stat().st_size > REFERENCE_LIMIT:
            return None
        return sweep.read_text(path)
    except OSError:
        return None


class References:
    def __init__(self, t: Task, limits: copied_text.Limits) -> None:
        self.t = t
        self.limits = limits
        self.skipped = 0
        self._index: copied_text.Index | None = None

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
            text = _reference_text(path)
            self.skipped += text is None
            found += [(f"outside-{len(found)}{path.suffix}", text)] if text is not None else []
        return found

    def _specs(self) -> list[tuple[str, str]]:
        found = []
        for item in package_items(self.t).values():
            spec = read_spec(self.t, item)
            if isinstance(spec, dict):
                prose = strings_of({k: v for k, v in spec.items() if k not in SPEC_SKIP})
                found.append((f"spec-{len(found)}.txt", "\n".join(prose)))
        return found


def package_items(t: Task) -> dict[str, dict]:
    package = app_handoff.read_package(t)
    items = package.get("items") if isinstance(package, dict) else None
    good = [i for i in items if isinstance(i, dict)] if isinstance(items, list) else []
    return {i["unit_id"]: i for i in good if isinstance(i.get("unit_id"), str)}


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


def read_spec(t: Task, item: dict):
    body = _spec_bytes(t, item)
    try:
        return json.loads(body) if body is not None else None
    except ValueError:
        return None


def _handoff_problem(unit_id: str, item: dict, body: bytes | None, refusal: str | None) -> str | None:
    if body is None:
        return refusal or f"unit {unit_id} has no readable handed-off spec in K/handoff/"
    if hashlib.sha256(body).hexdigest() != item.get("sha256"):
        return f"the handed-off spec of unit {unit_id} changed after handoff"
    return None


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


REVIEW_RULES = (
    (_bad_shape, "K/units/<unit>/review.json is missing or fails unit-report.schema.json"),
    (_other_unit, "review.json is not the reviewer report of this unit"),
    (_other_spec, "review.json names another spec"),
    (_not_passed, "the reviewer verdict is not pass"),
)


def _review_problem(unit: Unit, review) -> str | None:
    return next((message for rule, message in REVIEW_RULES if rule(unit, review)), None)


def required_items(spec: dict) -> list[str]:
    behaviors = [b.get("behavior_id") for b in spec.get("behaviors") or [] if isinstance(b, dict)]
    scenarios = [s.get("scenario_id") for s in spec.get("scenarios") or [] if isinstance(s, dict)]
    return [i for i in behaviors + scenarios if isinstance(i, str)]


def _passed_items(review: dict) -> set[str]:
    verdicts = {v["item"]: v["result"] for v in review.get("verdicts") or []}
    scenarios = {s["id"]: s["result"] for s in review.get("scenarios") or []}
    failed = {i for i, r in scenarios.items() if r != "pass"}
    return {i for i, r in verdicts.items() if r == "pass"} - failed


def check_coverage(t: Task, unit: Unit) -> Check:
    check = Check(COVERAGE)
    review = app_roles.read_doc(t.k / "units" / unit.unit_id / "review.json", t.k)
    problem = _review_problem(unit, review)
    if problem:
        check.fail(problem)
        return check
    unit.review = review
    _missing_verdicts(check, unit.spec or {}, review)
    return check


def _missing_verdicts(check: Check, spec: dict, review: dict) -> None:
    passed = _passed_items(review)
    for item in required_items(spec):
        if item not in passed:
            check.fail(f"no reviewer pass verdict for {item}")


def hidden_paths(t: Task) -> list[str]:
    home = Path.home()
    sides = [base / side for base in {t.base, state.default_base()} for side in HIDDEN_SIDES]
    paths = sides + [home / d for d in sandbox.CREDENTIAL_DIRS]
    return sorted({os.path.realpath(p) for p in paths if p.exists()})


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


def seatbelt_argv(argv: list[str], tmp: str, hidden: list[str], port: int | None) -> list[str]:
    profile = sandbox.profile(hidden, [tmp])
    if port is not None:
        profile += f'(allow network-outbound (remote ip "localhost:{int(port)}"))\n'
    return [sandbox.SANDBOX_EXEC, "-p", profile, *argv]


def bwrap_argv(argv: list[str], cwd: str, tmp: str, hidden: list[str]) -> list[str]:
    cmd = [shutil.which("bwrap") or "bwrap", "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc",
           "--unshare-net", "--unshare-pid", "--die-with-parent", "--new-session"]
    for path in hidden:
        cmd += ["--tmpfs", path] if os.path.isdir(path) else ["--ro-bind", "/dev/null", path]
    return cmd + ["--bind", tmp, tmp, "--chdir", cwd, "--"] + argv


@dataclass
class Exec:
    t: Task
    kind: str
    cwd: Path
    timeout: float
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

    def wrap(self, argv: list[str], tmp: str) -> list[str]:
        hidden = hidden_paths(self.t)
        if self.kind == "sandbox-exec":
            return seatbelt_argv(argv, tmp, hidden, self.port)
        return bwrap_argv(argv, str(self.cwd), tmp, hidden)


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


def _status(code: int | None, clean: bool) -> str:
    if code is None:
        return "timeout"
    return PASS if code == 0 and clean else FAIL


def _launch(ex: Exec, argv: list[str], tmp: str, log: Path) -> tuple[str, int | None, str]:
    with open(log, "wb") as out:
        try:
            proc = subprocess.Popen(ex.wrap(argv, tmp), cwd=ex.cwd, env=ex.env(tmp), stdin=subprocess.DEVNULL,
                                    stdout=out, stderr=subprocess.STDOUT, start_new_session=True, close_fds=True)
        except OSError as e:
            return FAIL, 127, f"{type(e).__name__}: {e}"
        code, clean = _wait(proc, ex)
    tail = _tail(log) if clean else _tail(log) + "\n[a process of the run survived the cleanup]"
    return _status(code, clean), code, tail


def run_record(argv: list[str], outcome: tuple[str, int | None, str], kind: str | None, standin_on: bool) -> dict:
    return {"argv": [str(a)[:4096] for a in argv], "status": outcome[0], "exit_code": outcome[1],
            "sandbox": kind, "standin": standin_on, "output_tail": outcome[2][-TAIL:]}


def refused_runs(t: Task, unit: Unit, kind: str | None) -> list[dict]:
    found = ((argv, refused_argv(t, list(argv), unit.tree.root)) for argv in _argvs(unit.review))
    return [run_record(argv, ("refused", None, why), kind, False) for argv, why in found if why]


def run_sandboxed(ex: Exec, argv: list[str]) -> dict:
    tmp = os.path.realpath(tempfile.mkdtemp(prefix="recreate-verify-"))
    logs = Path(tempfile.mkdtemp(prefix="recreate-verify-log-"))
    try:
        outcome = _launch(ex, argv, tmp, logs / "output.log")
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
        shutil.rmtree(logs, ignore_errors=True)
    return run_record(argv, outcome, ex.kind, ex.port is not None)


def is_web(spec: dict | None) -> bool:
    seams = (spec or {}).get("test_seams") or []
    return any(isinstance(s, dict) and s.get("kind") in WEB_SEAMS for s in seams)


def load_standin(t: Task) -> dict | None:
    try:
        data = json.loads(app_roles.read_plain(t.k / "standin" / "bundle.json", t.k))
    except (app_scan.ArtifactError, TaskError, ValueError):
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
    check.fail("a recorded test command points into the contaminated or drafts side; nothing ran")
    return check


def _no_sandbox(kind: str | None, web: bool, check: Check) -> Check | None:
    if kind is None:
        return _unverified(check, runner.REFUSAL)
    if web and kind != "sandbox-exec":
        return _unverified(check, "the bwrap sandbox cannot reach a loopback stand-in with the network off")
    return None


def _stop_early(t: Task, unit: Unit, kind: str | None, need: tuple[bool, dict | None]) -> Check | None:
    check = Check(EXECUTION, runs=[])
    blocker = _execution_blocker(unit, need)
    if blocker:
        check.fail(blocker)
        return check
    return _refused(t, unit, kind, check) or _no_sandbox(kind, need[0], check)


def _run_all(ex: Exec, unit: Unit) -> Check:
    check = Check(EXECUTION, runs=[run_sandboxed(ex, list(argv)) for argv in _argvs(unit.review)])
    for run in check.runs:
        if run["status"] != PASS:
            check.fail(f"the test command {' '.join(run['argv'])[:120]} ends {run['status']}")
    return check


def standin_need(t: Task, unit: Unit) -> tuple[bool, dict | None]:
    web = is_web(unit.spec)
    return web, load_standin(t) if web else None


def check_execution(run: Run, unit: Unit) -> Check:
    need = standin_need(run.t, unit)
    stop = _stop_early(run.t, unit, run.sandbox_kind(), need)
    if stop:
        return stop
    with standin_server(need[1]) as port:
        return _run_all(Exec(run.t, run.sandbox_kind(), unit.tree.root, run.timeout, port), unit)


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


def _scan(check: Check, unit: Unit, tree: Tree) -> None:
    if not tree.real:
        return
    result = app_triage.scan_app_tree(tree.root)
    for finding in result["findings"]:
        _security_finding(check, unit, tree.prefix, finding)
    for rel in result["unscanned"]:
        check.fail(f"{tree.prefix}{rel} is too large to scan")


def check_security(unit: Unit) -> Check:
    check = Check(SECURITY, counts={})
    for tree in (unit.tree, unit.scaffold):
        _scan(check, unit, tree)
    return check


def _unchecked(check: Check, unit: Unit, rel: str, why: str) -> None:
    bump(check.counts, UNCHECKED[0])
    _place(check, unit, fix_entry(rel, (1, 1), *UNCHECKED), f"a file the check cannot read ({why})")


def _copied_tree(check: Check, unit: Unit, tree: Tree, index: copied_text.Index) -> None:
    for rel, why in sorted(tree.problems.items()):
        _unchecked(check, unit, rel, why)
    for rel in tree.binary():
        _unchecked(check, unit, rel, "binary data")
    for f in index.check(tree.texts()):
        bump(check.counts, f.check_kind)
        _place(check, unit, fix_entry(f.file, (f.start, f.end), f.check_kind, f.rule_id), f.check_kind)


def check_copied(unit: Unit, refs: References) -> Check:
    check = Check(COPIED, counts={})
    index = refs.index()
    for tree in (unit.tree, unit.scaffold):
        _copied_tree(check, unit, tree, index)
    if refs.skipped:
        check.notes.append(f"{refs.skipped} outside file(s) over 8 MiB or unreadable were not compared")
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


def read_graph(t: Task) -> Graph:
    doc = app_roles.read_doc(t.c / "graph.json", t.c)
    units = doc.get("units") if isinstance(doc, dict) else None
    nodes = units.get("nodes") if isinstance(units, dict) else None
    if not isinstance(nodes, list):
        raise TaskError("no readable C/graph.json with unit nodes; run recreate graph first")
    pairs = [p for p in map(_node_deps, nodes) if p]
    return Graph({cap: [*deps, SCAFFOLD] for cap, deps in pairs if cap != SCAFFOLD})


def read_record(t: Task, unit: str) -> dict | None:
    doc = app_roles.trusted_doc(t, t.c / "units" / unit / RECORD)
    if not isinstance(doc, dict) or schema.validate(doc, state.load_schema("unit-verify")):
        return None
    return doc if doc["unit_id"] == unit else None


Verdict = tuple[str, int, list[str]]


def _terminal(checks: list[Check], done: int) -> Verdict | None:
    if any(c.status == FAIL and not c.fixable for c in checks):
        return FAILED, done, ["a check failed that no fix round can repair"]
    return None


def _retry(checks: list[Check], done: int) -> Verdict | None:
    if not any(c.status == FAIL for c in checks):
        return None
    if done >= MAX_FIX_ITERATIONS:
        return FAILED, done, [f"the unit still fails after {MAX_FIX_ITERATIONS} fix iterations"]
    return NEEDS_FIX, done + 1, [f"fix iteration {done + 1} of {MAX_FIX_ITERATIONS}"]


def _not_run(checks: list[Check], done: int) -> Verdict | None:
    if any(c.status == NOT_RUN for c in checks):
        return UNVERIFIED, done, ["no OS sandbox ran the test commands"]
    return None


VERDICT_RULES = (_terminal, _retry, _not_run)


def decide(checks: list[Check], done: int) -> Verdict:
    found = (rule(checks, done) for rule in VERDICT_RULES)
    return next((v for v in found if v), (PASSED, done, []))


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


def save(t: Task, doc: dict) -> None:
    path = t.c / "units" / doc["unit_id"] / RECORD
    authority.record(t, path, state.validate(path, doc, "unit-verify"))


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

    def status(self, unit: str) -> str | None:
        doc = self.results.get(unit) or read_record(self.t, unit)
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
    checks.append(check_execution(run, unit))
    return checks


def done_of(prior: dict | None) -> int:
    return prior["fix_iterations"] if prior else 0


def _blocked(run: Run, unit: Unit, upstream: list[str], prior: dict | None) -> dict:
    note = [f"blocked: upstream unit {', '.join(upstream)} failed GATE 2"]
    return record(run.t, unit, (BLOCKED, done_of(prior), note), [], upstream)


def _shape(unit: Unit) -> tuple:
    return unit.tree.digests(), unit.scaffold.digests(), unit.tree.problems, unit.scaffold.problems


def check_stable(t: Task, unit: Unit, checks: list[Check]) -> None:
    if _shape(load_unit(t, unit.unit_id)) != _shape(unit):
        copied = next(c for c in checks if c.name == COPIED)
        copied.fail("the clean files changed while GATE 2 checked them")


def verify_unit(run: Run, unit_id: str, items: dict[str, dict]) -> dict:
    prior = read_record(run.t, unit_id)
    if prior and prior["status"] in (FAILED, BLOCKED):
        return prior
    unit = load_unit(run.t, unit_id)
    upstream = run.failed_upstream(unit_id)
    return _blocked(run, unit, upstream, prior) if upstream else _checked(run, unit, items, prior)


def _checked(run: Run, unit: Unit, items: dict[str, dict], prior: dict | None) -> dict:
    checks = evaluate(run, unit, items)
    check_stable(run.t, unit, checks)
    verdict = decide(checks, done_of(prior))
    write_fixes(run.t, unit.unit_id, verdict[0], checks)
    return record(run.t, unit, verdict, checks)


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
    build = [SCAFFOLD, *app_roles.build_units(gate1.require_gate1_approved(t))]
    with task_lock(t):
        run = Run(t, build, read_graph(t), References(t, limits), timeout)
        verify_chosen(run, asked)
        propagate(run)
    return run.results


def verify_chosen(run: Run, asked: list[str] | None) -> None:
    items = package_items(run.t)
    for unit_id in choose(run.build, ready_units(run.t, items), asked):
        run.results[unit_id] = verify_unit(run, unit_id, items)
        save(run.t, run.results[unit_id])


def summary_counts(results: dict[str, dict]) -> dict[str, int]:
    return dict(sorted(Counter(doc["status"] for doc in results.values()).items()))
