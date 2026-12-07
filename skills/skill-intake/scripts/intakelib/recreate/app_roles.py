from __future__ import annotations

import fcntl
import hashlib
import json
import os
import re
import stat
import subprocess
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

from .. import domain, evidence, schema
from .. import task as tasklib
from ..roles import BAD_RESULT, BRIEF_LEAK, ROLE_ACTIVE, SPAWN_FAILED, SPAWNED, WRONG_MODE, RoleError
from ..task import Task, TaskError, is_within, now, write_json
from . import app_domain, app_scan, gate1, graph, state

ROLES = ("observer", "auditor", "analyst", "sanitizer", "writer", "reviewer")
UNIT_ROLES = ("analyst", "sanitizer", "writer", "reviewer")
BRIEF_SIDE = {"observer": "contaminated", "auditor": "contaminated", "analyst": "contaminated",
              "sanitizer": "drafts", "writer": "clean", "reviewer": "clean"}
STATUS_SIDE = {**BRIEF_SIDE, "analyst": "drafts"}
ID = re.compile(r"[a-z0-9][a-z0-9-]{0,63}")
RUNNER_ID = re.compile(r"r-[0-9a-f]{16}")
CONTROLLER_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,63}")
LOG = "roles.jsonl"
LOCK = "roles.lock"
HORCH_ENV = "APP_RECREATE_HORCH"
SPAWN_TIMEOUT = 300
READ_LIMIT = app_scan.MAX_ARTIFACT_BYTES
LOG_LIMIT = 64 * READ_LIMIT
STATUS_KEYS = {"role", "status", "outputs", "error"}
ERROR_MAX = 200
REPORTS = {"writer": "report.json", "reviewer": "review.json"}
EXCLUSIVE = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
PLACEHOLDER = "unit"


@dataclass(frozen=True)
class Claim:
    role: str
    unit: str | None = None
    run_id: str | None = None
    fix: bool = False

    @property
    def tag(self) -> str:
        if self.unit:
            return f"unit-{self.unit}"
        return f"run-{self.run_id}" if self.run_id else "task"


def read_plain(path: Path, root: Path, limit: int = READ_LIMIT) -> bytes:
    if not is_within(Path(os.path.realpath(path.parent)), root.resolve()):
        raise app_scan.ArtifactError(f"{path.name} is not inside {root}")
    try:
        fd = os.open(path, app_scan.OPEN_FLAGS)
    except OSError as e:
        raise app_scan.ArtifactError(f"cannot open {path.name} as a plain file ({e.strerror})") from e
    with os.fdopen(fd, "rb") as f:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise app_scan.ArtifactError(f"{path.name} is not a regular file")
        data = f.read(limit + 1)
    if len(data) > limit:
        raise app_scan.ArtifactError(f"{path.name} is larger than {limit} bytes")
    return data


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_doc(path: Path, root: Path):
    try:
        return app_scan.parse_json(read_plain(path, root), path.name)
    except app_scan.ArtifactError:
        return None


def _plain(flag: str, value: str | None) -> None:
    if value is not None and not ID.fullmatch(value):
        raise TaskError(f"{flag} must be a plain id ({ID.pattern}): {evidence.escape(value)}")


def _claim_problems(c: Claim) -> list[str]:
    checks = [
        (c.role in ("analyst", "sanitizer", "reviewer") and not c.unit, f"the {c.role} needs --unit"),
        (c.unit is not None and c.role not in UNIT_ROLES, "--unit is for the analyst, sanitizer, writer and reviewer"),
        (c.role == "observer" and not c.run_id, "the observer needs --run-id"),
        (c.run_id is not None and c.role != "observer", "--run-id is for the observer only"),
        (bool(c.run_id and RUNNER_ID.fullmatch(c.run_id)), "--run-id r-<16 hex> is the name of an observe-run folder"),
        (c.fix and not (c.role == "writer" and c.unit), "--fix is for a writer with --unit only"),
    ]
    return [message for bad, message in checks if bad]


def check_claim(c: Claim) -> None:
    if c.role not in ROLES:
        raise TaskError(f"unknown role {c.role!r}; roles: {', '.join(ROLES)}")
    _plain("--unit", c.unit)
    _plain("--run-id", c.run_id)
    problems = _claim_problems(c)
    if problems:
        raise TaskError(problems[0])


def _capability_deps(t: Task) -> dict[str, list[str]]:
    doc = read_doc(t.c / "capabilities.json", t.c)
    caps = doc.get("capabilities") if isinstance(doc, dict) else None
    rows = [c for c in caps if isinstance(c, dict)] if isinstance(caps, list) else []
    return {str(c.get("capability_id")): [d for d in c.get("depends_on") or [] if isinstance(d, str)] for c in rows}


def plan(t: Task, decision: dict) -> dict:
    build = gate1.groups(decision)["build"]
    known = _capability_deps(t)
    edges = {u: {d for d in known.get(u, []) if d in build and d != u} for u in build}
    layer = graph.layers(build, edges)
    return {"units": build, "deps": {u: sorted(layer["deps"][u]) for u in build}, "wave": layer["wave"],
            "waves": layer["waves"]}


def _item_intact(t: Task, item) -> bool:
    if not isinstance(item, dict) or not all(isinstance(item.get(k), str) for k in ("unit_id", "file", "sha256")):
        return False
    try:
        body = read_plain(t.k / "handoff" / item["file"], t.k / "handoff")
    except app_scan.ArtifactError:
        return False
    return sha256(body) == item["sha256"]


def handed_off(t: Task) -> set[str]:
    package = read_doc(t.k / "handoff" / "package.json", t.k)
    items = package.get("items") if isinstance(package, dict) else None
    return {i["unit_id"] for i in items if _item_intact(t, i)} if isinstance(items, list) else set()


def contract_state(t: Task, units: list[str]) -> str:
    try:
        raw = read_plain(t.k / "contract.json", t.k)
    except app_scan.ArtifactError:
        return "missing"
    record = read_doc(t.k / "contract-record.json", t.k)
    if not isinstance(record, dict) or not isinstance(record.get("units"), list):
        return "written"
    fresh = record.get("sha256") == sha256(raw)
    return "recorded" if fresh and sorted(map(str, record["units"])) == sorted(units) else "written"


def _folder(t: Task, side: str, c: Claim, kind: str) -> Path:
    root = t.root(side)
    if c.unit:
        return root / "units" / c.unit / kind
    return root / kind / "runs" / c.run_id if c.run_id else root / kind


def status_file(t: Task, c: Claim, n: int) -> Path:
    return _folder(t, STATUS_SIDE[c.role], c, "status") / f"{c.role}-{n}.json"


def _observer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    runs = t.c / "runs"
    return ([t.c / "quarantine" / "src", t.c / "inventory.json", t.c / "capabilities.json", runs],
            [runs / f"{c.run_id}.json", runs / c.run_id])


def _auditor_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    sweep = t.c / "sweep"
    return [t.c / "quarantine" / "src", sweep, t.c / "inventory.json"], [sweep / "audit.jsonl", sweep / "opaque"]


def _analyst_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    reads = [t.c / "quarantine" / "src", t.c / "inventory.json", t.c / "capabilities.json", t.c / "graph.json",
             t.c / "sweep", t.c / "runs", t.d / "drafts" / c.unit]
    return reads, [t.d / "drafts" / c.unit]


def _sanitizer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    return [t.d / "drafts" / c.unit], [t.d / "drafts" / c.unit]


def _clean_reads(t: Task, c: Claim, deps: list[str]) -> list[Path]:
    units = t.k / "units"
    upstream = [units / d / "out" for d in deps]
    return [t.k / "handoff" / c.unit, t.k / "context.json", t.k / "contract.json", *upstream]


def _writer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    if c.unit is None:
        return [t.k / "handoff", t.k / "context.json"], [t.k / "contract.json"]
    unit = t.k / "units" / c.unit
    fixes = [unit / "fixes.json"] if c.fix else []
    return _clean_reads(t, c, deps) + fixes, [unit / "out", unit / "report.json"]


def _reviewer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    unit = t.k / "units" / c.unit
    return _clean_reads(t, c, deps) + [unit / "out", unit / "report.json"], [unit / "out", unit / "review.json"]


PATHS = {"observer": _observer_paths, "auditor": _auditor_paths, "analyst": _analyst_paths,
         "sanitizer": _sanitizer_paths, "writer": _writer_paths, "reviewer": _reviewer_paths}


def _observer_section(t: Task, c: Claim) -> list[str]:
    plan_path = t.c / "runs" / f"{c.run_id}.json"
    return ["## Observation mode", "", "Mode: brokered. You run nothing: no program, no script, no observe-run.",
            f"Write 1 observation plan as JSON to {plan_path}.",
            "Its keys: argv (required, a list of strings), timeout_seconds, max_output_bytes, allow_loopback, workdir.",
            "The operator runs the plan outside the fleet sandboxes with this command:", "",
            f"    recreate observe-run --task {t.c} --plan {plan_path}", ""]


def _report_section(t: Task, c: Claim) -> list[str]:
    report = t.k / "units" / c.unit / REPORTS[c.role]
    lines = ["## Report", "", f"Write {report} as JSON that fits unit-report.schema.json of app-recreate.",
             f'Set "role" to "{c.role}" and "unit" to "{c.unit}".',
             f"List each file you changed in changed_files, relative to the clean side, as units/{c.unit}/out/<file>."]
    if c.role == "reviewer":
        lines.append('Set "verdict" to "pass" only when every item in "verdicts" is "pass".')
    return lines + [""]


def _fix_section(t: Task, c: Claim) -> list[str]:
    return ["## Fix list", "", f"- {t.k / 'units' / c.unit / 'fixes.json'}", "",
            "Rewrite only the lines that the fix list names, in new words, and keep the behavior.",
            "Change no other line.", ""]


def _contract_section(t: Task, c: Claim) -> list[str]:
    return ["## Contract", "", f"Write the shared contract to {t.k / 'contract.json'}.",
            "It names every handed-off unit in exactly 1 module, in fresh internal names.", ""]


def _sections(t: Task, c: Claim) -> list[str]:
    if c.role == "observer":
        return _observer_section(t, c)
    if c.role in REPORTS and c.unit:
        return _report_section(t, c) + (_fix_section(t, c) if c.fix else [])
    return _contract_section(t, c) if c.role == "writer" else []


def _finish(role: str, status: Path, controller: str | None) -> list[str]:
    if not controller:
        return ["1. Write the status file.", "2. Stop. The controller reads the status file."]
    return ["1. Write the status file.", "2. Inside a ledger run, run horch ledger progress after each step.",
            f'3. Run: horch tell {controller} "[<your role>] DONE: {status}"',
            f'4. Run: horch done "{role} <status> {status}"']


def render(t: Task, c: Claim, n: int, deps: list[str], controller: str | None) -> str:
    reads, writes = PATHS[c.role](t, c, deps)
    status = status_file(t, c, n)
    lines = [f"# Brief {c.role}-{n}", "", f"- Role: {c.role}", f"- Task: {t.id}",
             f"- Controller: {controller or 'none (plain session)'}"]
    lines += [f"- Unit: {c.unit}"] if c.unit else []
    lines += [f"- Run: {c.run_id}"] if c.run_id else []
    lines += ["", "## Read only these paths", ""] + [f"- {p}" for p in reads]
    lines += ["", "## Write only these paths", ""] + [f"- {p}" for p in writes] + [f"- {status}", ""]
    lines += _sections(t, c)
    lines += ["## Status file", "", f"- {status}", "",
              'Write it as JSON with exactly these keys: "role" ("' + c.role + '"), "status" ("ok" or "error"),'
              ' "outputs" (a list of the absolute paths you wrote), "error" (null, or 1 line).',
              "Put no source text in it.", "", "## When you finish", ""]
    return "\n".join(lines + _finish(c.role, status, controller)) + "\n"


def leaks(t: Task, text: str, template: str) -> list[str]:
    problems = [f"names a path outside K: {evidence.escape(p)}"
                for p in re.findall(r"(?<![\w.])/[^\s\"]+", text) if not is_within(Path(p), t.k)]
    own = set(re.findall(r"[A-Za-z0-9_]+", template))
    found = app_scan.scan_clean_text(text, t, own)
    return problems + [f"{f.check}: {evidence.escape(f.detail)}" for f in found if f.severity == "block"]


def _controller() -> str | None:
    name = os.environ.get("HORCH_ROLE") if tasklib.fleet_mode() else None
    if name is not None and not CONTROLLER_NAME.fullmatch(name):
        raise TaskError(f"HORCH_ROLE must be a plain name: {evidence.escape(name)}")
    return name


def _next_number(folder: Path, role: str) -> int:
    names = os.listdir(folder) if folder.is_dir() else []
    used = [int(m.group(1)) for name in names if (m := re.fullmatch(rf"{role}-(\d+)\.md", name))]
    return max(used, default=0) + 1


def _approved_unit(t: Task, c: Claim) -> dict:
    decision = gate1.require_gate1_approved(t)
    if c.unit and decision["capabilities"].get(c.unit) != "build":
        raise TaskError(f"unit {c.unit} is not a capability marked build at GATE 1")
    return decision


def _needs_gate(c: Claim) -> bool:
    return c.role not in ("observer", "auditor")


def _unit_fixes(t: Task, c: Claim) -> None:
    doc = read_doc(t.k / "units" / c.unit / "fixes.json", t.k)
    errors = schema.validate(doc, state.load_schema("unit-fixes")) if isinstance(doc, dict) else ["not JSON"]
    if errors or doc["unit"] != c.unit or not doc["fixes"]:
        raise TaskError(f"--fix needs a valid, non-empty K/units/{c.unit}/fixes.json for this unit")
    if any(not f["file"].startswith(f"units/{c.unit}/out/") or f["lines"][0] > f["lines"][-1] for f in doc["fixes"]):
        raise TaskError(f"--fix: K/units/{c.unit}/fixes.json names a file outside the unit or a bad range")


def _ready_clean(t: Task, c: Claim, decision: dict) -> None:
    units = gate1.groups(decision)["build"]
    if c.unit is None:
        if not handed_off(t):
            raise TaskError("the contract writer needs a handed-off unit; run recreate handoff first")
        return
    if c.unit not in handed_off(t):
        raise TaskError(f"unit {c.unit} is not handed off; run recreate handoff first")
    if contract_state(t, units) != "recorded":
        raise TaskError("the shared contract is not recorded for every build unit; run recreate contract first")


@dataclass(frozen=True)
class Brief:
    claim: Claim
    path: Path
    number: int
    text: str

    @property
    def id(self) -> str:
        return f"{self.claim.role}-{self.number}@{self.claim.tag}"


def compose(t: Task, c: Claim) -> Brief:
    check_claim(c)
    decision = _approved_unit(t, c) if _needs_gate(c) else None
    if c.fix:
        _unit_fixes(t, c)
    deps = plan(t, decision)["deps"].get(c.unit, []) if decision and c.unit else []
    controller = _controller()
    folder = _folder(t, BRIEF_SIDE[c.role], c, "briefs")
    n = _next_number(folder, c.role)
    text = render(t, c, n, deps, controller)
    if BRIEF_SIDE[c.role] == "clean":
        neutral = Claim(c.role, PLACEHOLDER if c.unit else None, None, c.fix)
        problems = leaks(t, text, render(t, neutral, n, [], controller))
        if problems:
            raise RoleError(BRIEF_LEAK, "the clean brief failed the leakage checks: " + "; ".join(problems))
    if decision and BRIEF_SIDE[c.role] == "clean":
        _ready_clean(t, c, decision)
    return Brief(c, folder / f"{c.role}-{n}.md", n, text)


def _safe_folder(t: Task, folder: Path, side: str) -> Path:
    root = t.root(side)
    current = root
    for part in folder.relative_to(root).parts:
        current = current / part
        if current.is_symlink() or (current.exists() and not current.is_dir()):
            raise TaskError(f"refused: {current} is not a plain folder")
        current.mkdir(mode=0o700, exist_ok=True)
    return folder


def publish(t: Task, b: Brief) -> None:
    _safe_folder(t, b.path.parent, BRIEF_SIDE[b.claim.role])
    try:
        fd = os.open(b.path, EXCLUSIVE, 0o600)
    except OSError as e:
        raise TaskError(f"refused: cannot create the brief {b.path} ({e.strerror})") from e
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.write(b.text)


@contextmanager
def locked(t: Task):
    fd = os.open(t.c / LOCK, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def brief(t: Task, c: Claim) -> dict:
    with locked(t):
        b = compose(t, c)
        publish(t, b)
    return {"brief": str(b.path), "status_file": str(status_file(t, c, b.number))}


def _log_lines(t: Task) -> list[dict]:
    path = t.c / LOG
    if not path.exists():
        return []
    try:
        text = read_plain(path, t.c, LOG_LIMIT).decode("utf-8")
        lines = [json.loads(ln) for ln in text.splitlines() if ln.strip()]
    except (app_scan.ArtifactError, ValueError, RecursionError) as e:
        raise TaskError(f"refused: {LOG} is not a JSON lines file: {evidence.escape(str(e))}") from e
    if not all(isinstance(ln, dict) and isinstance(ln.get("id"), str) for ln in lines):
        raise TaskError(f"refused: {LOG} holds a line that is not a role record")
    return lines


def _append(t: Task, line: dict) -> None:
    fd = os.open(t.c / LOG, os.O_WRONLY | os.O_APPEND | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "a", encoding="utf-8") as f:
        f.write(json.dumps(line, ensure_ascii=True) + "\n")


def workers(t: Task) -> list[dict]:
    lines = _log_lines(t)
    ends = {ln["id"]: (i, ln) for i, ln in enumerate(lines) if ln.get("kind") == "end"}
    found = []
    for i, ln in enumerate(lines):
        if ln.get("kind") == "start":
            end_at, end = ends.get(ln["id"], (None, {}))
            found.append({**ln, "state": end.get("state", "running"), "started_at": i, "ended_at": end_at})
    return found


def _contract_clash(w: dict, c: Claim) -> bool:
    clean = ("writer", "reviewer")
    contract = (c.role == "writer" and c.unit is None) or (w["role"] == "writer" and w.get("unit") is None)
    return contract and w["role"] in clean and c.role in clean


def _conflicts(w: dict, c: Claim) -> bool:
    if w["state"] != "running":
        return False
    if _contract_clash(w, c):
        return True
    if c.unit or w.get("unit"):
        return w.get("unit") == c.unit
    return w["role"] == c.role and w.get("run_id") == c.run_id


def require_free(t: Task, c: Claim) -> None:
    busy = next((w for w in workers(t) if _conflicts(w, c)), None)
    if busy:
        raise RoleError(ROLE_ACTIVE, f"refused: {busy['role']} {busy['id']} ({busy.get('worker')}) is active on "
                                     f"the same scope and has no role-result yet")


def snapshot_path(t: Task, worker_id: str) -> Path:
    return t.c / "snapshots" / f"{worker_id}.json"


def horch_argv(role: str, brief_path: Path) -> list[str]:
    binary = os.environ.get(HORCH_ENV) or tasklib.horch_bin()
    return [binary, "spawn", f"intake-{role}", "--exact", f"Read and follow {brief_path} exactly."]


def _run_spawn(role: str, brief_path: Path) -> str | None:
    try:
        r = subprocess.run(horch_argv(role, brief_path), stdin=subprocess.DEVNULL, capture_output=True, text=True,
                           timeout=SPAWN_TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as e:
        raise RoleError(SPAWN_FAILED, f"horch spawn failed: {evidence.escape(str(e))}") from e
    if r.returncode != 0:
        raise RoleError(SPAWN_FAILED, f"horch spawn exited {r.returncode}: {evidence.escape(r.stderr.strip())}")
    m = SPAWNED.search(r.stderr + "\n" + r.stdout)
    return m.group(1) if m else None


def _start_line(t: Task, b: Brief, worker: str | None) -> dict:
    c = b.claim
    return {"kind": "start", "id": b.id, "role": c.role, "unit": c.unit, "run_id": c.run_id, "fix": c.fix,
            "worker": worker, "brief": str(b.path), "status_file": str(status_file(t, c, b.number)),
            "snapshot": str(snapshot_path(t, b.id)), "started": now(), "mode": "fleet"}


def _launch(t: Task, b: Brief) -> dict:
    write_json(snapshot_path(t, b.id), domain.take(t))
    try:
        worker = _run_spawn(b.claim.role, b.path)
    except RoleError as e:
        _append(t, {"kind": "abort", "id": b.id, "brief": str(b.path), "at": now(), "reason": str(e)})
        raise
    line = _start_line(t, b, worker)
    _append(t, line)
    return line


def spawn(t: Task, c: Claim) -> dict:
    if not tasklib.fleet_mode():
        raise RoleError(WRONG_MODE, "refused: recreate spawn runs in fleet mode only")
    with locked(t):
        check_claim(c)
        require_free(t, c)
        b = compose(t, c)
        publish(t, b)
        return _launch(t, b)


def task_of(status: Path) -> Task:
    for folder in status.parents:
        if folder.parent.name in tasklib.SIDES and (folder.parent.parent / "contaminated" / folder.name).is_dir():
            return state.load(str(folder.parent.parent / "contaminated" / folder.name))
    raise RoleError(BAD_RESULT, f"not a status file of an app-recreate task: {status}")


def _running(t: Task, status: Path) -> dict:
    match = [w for w in workers(t) if w["status_file"] == str(status) and w["state"] == "running"]
    if not match:
        raise RoleError(BAD_RESULT, f"no running role in task {t.id} has the status file {status}")
    return match[-1]


def siblings(t: Task, w: dict) -> list[dict]:
    return [s for s in workers(t) if s["id"] != w["id"] and (s["ended_at"] is None or s["ended_at"] > w["started_at"])]


def _key_problems(doc: dict, w: dict) -> list[str]:
    extra, missing = set(doc) - STATUS_KEYS, STATUS_KEYS - set(doc)
    problems = [f"extra field(s): {evidence.escape(', '.join(sorted(extra)))}"] if extra else []
    problems += [f"missing field(s): {', '.join(sorted(missing))}"] if missing else []
    return problems + ([f"role is not {w['role']}"] if doc.get("role") != w["role"] else [])


def _error_problems(doc: dict) -> list[str]:
    status, err = doc.get("status"), doc.get("error")
    checks = [
        (status not in ("ok", "error"), "status is not ok or error"),
        (status == "ok" and err is not None, "error must be null when status is ok"),
        (status == "error" and not (isinstance(err, str) and err.strip()), "error must be 1 line when status is error"),
        (err is not None and not isinstance(err, str), "error is not null or a string"),
        (isinstance(err, str) and (len(err) > ERROR_MAX or "\n" in err or "\r" in err),
         f"error is more than 1 line or over {ERROR_MAX} characters"),
    ]
    return [message for bad, message in checks if bad]


def _output_problems(t: Task, w: dict, outputs) -> list[str]:
    if not isinstance(outputs, list) or not all(isinstance(p, str) for p in outputs):
        return ["outputs is not a list of paths"]
    allowed = app_domain.write_set(t, w)
    bad = [p for p in outputs if not os.path.isabs(p)
           or not app_domain.matches_any(app_domain.relative(t, Path(os.path.normpath(p))) or "", allowed)]
    return [f"output outside the {w['role']} write set: {evidence.escape(p)}" for p in bad]


def status_problems(t: Task, w: dict, doc) -> list[str]:
    if not isinstance(doc, dict):
        return ["the status file is not a JSON object"]
    return _key_problems(doc, w) + _error_problems(doc) + _output_problems(t, w, doc.get("outputs"))


def _verdict_problems(report: dict, role: str) -> list[str]:
    verdict, items = report.get("verdict"), [v["result"] for v in report.get("verdicts", [])]
    checks = [
        (role == "writer" and ("verdict" in report or "verdicts" in report), "a writer report has no verdict"),
        (role == "reviewer" and verdict is None, "a reviewer report needs a verdict"),
        (verdict == "pass" and "fail" in items, "a pass verdict has an item that fails"),
    ]
    return [message for bad, message in checks if bad]


def report_problems(t: Task, w: dict) -> list[str]:
    name = REPORTS[w["role"]]
    report = read_doc(t.k / "units" / w["unit"] / name, t.k)
    if not isinstance(report, dict):
        return [f"K/units/{w['unit']}/{name} is missing or not JSON"]
    errors = schema.validate(report, state.load_schema("unit-report"))
    if errors:
        return [f"{name}: {evidence.escape(errors[0])}"]
    prefix = f"units/{w['unit']}/out/"
    checks = [
        (report["role"] != w["role"], f"{name} role is not {w['role']}"),
        (report["unit"] != w["unit"], f"{name} unit is not {w['unit']}"),
        (any(not f.startswith(prefix) for f in report["changed_files"]), f"{name} names a file outside {prefix}"),
    ]
    return [message for bad, message in checks if bad] + _verdict_problems(report, w["role"])


def _result_problems(t: Task, w: dict, doc) -> list[str]:
    problems = status_problems(t, w, doc)
    if problems or doc.get("status") != "ok":
        return problems
    if w["role"] in REPORTS and w.get("unit"):
        return report_problems(t, w)
    if w["role"] == "writer" and read_doc(t.k / "contract.json", t.k) is None:
        return ["the contract writer wrote no K/contract.json"]
    return []


def _read_status(t: Task, w: dict, path: Path):
    try:
        return app_scan.parse_json(read_plain(path, t.root(STATUS_SIDE[w["role"]])), path.name), []
    except app_scan.ArtifactError as e:
        return None, [f"unreadable status file: {evidence.escape(str(e))}"]


def _domain_problems(t: Task, w: dict) -> tuple[list[dict], list[str]]:
    before = read_doc(snapshot_path(t, w["id"]), t.c)
    if not isinstance(before, dict) or not isinstance(before.get("files"), dict):
        return [], [f"the domain snapshot of {w['id']} is missing or not valid"]
    incidents = app_domain.check(t, w, siblings(t, w), before, domain.take(t))
    return incidents, [f"domain incident {i['incident_id']}: {i['notes']}" for i in incidents]


def _settle(t: Task, path: Path) -> tuple[dict, dict, list[str]]:
    w = _running(t, path)
    incidents, domain_problems = _domain_problems(t, w)
    doc, problems = _read_status(t, w, path)
    problems = (problems or _result_problems(t, w, doc)) + domain_problems
    state_ = "done" if not problems and doc.get("status") == "ok" else "error"
    _append(t, {"kind": "end", "id": w["id"], "state": state_, "at": now(),
                "incidents": [i["incident_id"] for i in incidents]})
    return w, doc, problems


def role_result(raw: str) -> dict:
    path = tasklib.resolve(raw)
    t = task_of(path)
    with locked(t):
        w, doc, problems = _settle(t, path)
    if problems:
        raise RoleError(BAD_RESULT, "bad role result: " + "; ".join(problems))
    return {"id": w["id"], "role": w["role"], "unit": w.get("unit"), "run_id": w.get("run_id"),
            "worker": w.get("worker"), "status": doc["status"], "outputs": doc["outputs"],
            "error": evidence.escape(doc["error"]) if doc["error"] else None}
