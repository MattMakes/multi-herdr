from __future__ import annotations

import hashlib
import json
import os
import re
import stat
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple

from .. import evidence, task
from ..task import Task, TaskError
from . import app_scan, authority, state

STAGES = ("acquire", "capabilities", "graph", "triage", "status", "next")
MAX_PLAN_BYTES = 64 * 1024
MAX_JOURNEYS = 16
MAX_EXIT = 255
MAX_TIMEOUT = 3600
NAME = re.compile(r"[a-z0-9][a-z0-9-]{0,39}")
PLAN_KEYS = frozenset({"schema_version", "journeys"})
JOURNEY_KEYS = frozenset({"name", "source", "expect"})
REFUSAL = "changed after the recreate step that recorded it"
RECREATE = state.SKILLS_ROOT / "app-recreate" / "scripts" / "recreate.py"
HEX = re.compile(rb"(?<![0-9a-f])[0-9a-f]{64}(?![0-9a-f])")
TIME = re.compile(rb"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?(?:[+-]\d\d:\d\d|Z)")
NO_TASK = "acquire printed no task_dir of a task in the state base"
SAME_BYTES = "the earlier record equals the current record, or no earlier record was read"
OPEN_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
PUT_FLAGS = os.O_WRONLY | os.O_TRUNC | os.O_NOFOLLOW


class Journey(NamedTuple):
    name: str
    source: Path
    expect: dict[str, int]


class Probe(NamedTuple):
    kind: str
    record: str
    stage: str
    origin: str | None


PROBES = (Probe("tamper", "inventory.json", "capabilities", None),
          Probe("tamper", "capabilities.json", "graph", None),
          Probe("tamper", "graph.json", "triage", None),
          Probe("stale", "capabilities.json", "triage", "capabilities"),
          Probe("stale", "task.json", "triage", "acquire"))


class Outcome(NamedTuple):
    code: int | None
    stdout: str
    detail: str


class Context(NamedTuple):
    base: Path
    base_args: list[str]
    timeout: int


class Walk(NamedTuple):
    journey: Journey
    ctx: Context
    probes: bool


class Swap(NamedTuple):
    path: Path
    current: bytes
    bad: bytes


@dataclass
class Run:
    task: Task | None = None
    stages: list[dict] = field(default_factory=list)
    probes: list[dict] = field(default_factory=list)
    snapshots: dict[str, bytes] = field(default_factory=dict)


def _refuse(text: str) -> TaskError:
    return TaskError(f"refused --journeys: {text}")


def _open_plan(path: Path) -> int:
    try:
        return os.open(path, OPEN_FLAGS)
    except OSError as e:
        raise _refuse(f"{evidence.escape(str(path))} cannot be opened as a plain file ({e.strerror})") from None


def read_plan(path: Path) -> bytes:
    with os.fdopen(_open_plan(path), "rb") as f:
        if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
            raise _refuse(f"{evidence.escape(str(path))} is not a regular file")
        body = f.read(MAX_PLAN_BYTES + 1)
    if len(body) > MAX_PLAN_BYTES:
        raise _refuse(f"the file is larger than {MAX_PLAN_BYTES} bytes")
    return body


def _parsed(body: bytes) -> dict:
    try:
        doc = app_scan.parse_json(body, "the journeys file")
        app_scan.require_shallow(doc)
    except (app_scan.ArtifactError, ValueError) as e:
        raise _refuse(str(e)) from None
    if not isinstance(doc, dict):
        raise _refuse("the journeys file is not a JSON object")
    return doc


def _keys(doc: dict, allowed: frozenset, required: frozenset, where: str) -> None:
    unknown = sorted(set(doc) - allowed)
    missing = sorted(required - set(doc))
    if unknown or missing:
        raise _refuse(f"{where} has an unknown key {unknown} or misses a key {missing}")


def _is_int(value) -> bool:
    return type(value) is int


def _name(value) -> str:
    if not isinstance(value, str) or not NAME.fullmatch(value):
        raise _refuse("a name is 1 to 40 of a-z, 0-9 and -, and starts with a letter or a digit")
    return value


def _source(value) -> Path:
    if not isinstance(value, str) or not Path(value).is_absolute():
        raise _refuse("a source must be an absolute path to a local folder or archive")
    path = Path(value)
    if not path.exists():
        raise _refuse(f"the source {evidence.escape(value)} does not exist")
    return path


def _exit_code(stage: str, value) -> int:
    if stage not in STAGES:
        raise _refuse(f"unknown stage {evidence.escape(str(stage))}; the stages are {', '.join(STAGES)}")
    if not _is_int(value) or not 0 <= value <= MAX_EXIT:
        raise _refuse(f"the expected exit code of {stage} must be an integer from 0 to {MAX_EXIT}")
    return value


def _ordered(expect: dict[str, int]) -> dict[str, int]:
    stop = next((s for s in STAGES if expect.get(s, 0)), None)
    late = [s for s in STAGES[STAGES.index(stop) + 1:] if s in expect] if stop else []
    if late:
        raise _refuse(f"{', '.join(late)} has an expected exit code after the expected non-zero exit of {stop}")
    return expect


def _expect(value) -> dict[str, int]:
    if not isinstance(value, dict):
        raise _refuse("expect must be an object of stage names and exit codes")
    return _ordered({str(stage): _exit_code(stage, code) for stage, code in value.items()})


def _journey(item) -> Journey:
    if not isinstance(item, dict):
        raise _refuse("each journey must be an object")
    _keys(item, JOURNEY_KEYS, frozenset({"name", "source"}), "a journey key list")
    return Journey(_name(item["name"]), _source(item["source"]), _expect(item.get("expect", {})))


def _journey_list(doc: dict) -> list:
    _keys(doc, PLAN_KEYS, PLAN_KEYS, "the journeys file")
    if not _is_int(doc["schema_version"]) or doc["schema_version"] != 1:
        raise _refuse("schema_version must be 1")
    items = doc["journeys"]
    if not isinstance(items, list) or not 1 <= len(items) <= MAX_JOURNEYS:
        raise _refuse(f"journeys must be a list of 1 to {MAX_JOURNEYS} journeys")
    return items


def load_plan(path: Path) -> tuple[list[Journey], str]:
    body = read_plan(path)
    journeys = [_journey(item) for item in _journey_list(_parsed(body))]
    names = [j.name for j in journeys]
    if len(set(names)) != len(names):
        raise _refuse("2 journeys have the same name")
    return journeys, hashlib.sha256(body).hexdigest()


def check_timeout(value: int) -> int:
    if not 1 <= value <= MAX_TIMEOUT:
        raise TaskError(f"refused --timeout {value}: give 1 to {MAX_TIMEOUT} seconds")
    return value


def check_sources(journeys: list[Journey], base: Path) -> None:
    for j in journeys:
        if task.overlaps(j.source, base):
            raise _refuse(f"the source of {j.name} and the state base overlap")


def _last_line(text: str) -> str:
    lines = [line for line in text.splitlines() if line.strip()]
    return evidence.escape(lines[-1]) if lines else ""


def run_stage(stage: str, args: list[str], timeout: int) -> Outcome:
    argv = [sys.executable, "-I", "-B", str(RECREATE), stage, *args]
    try:
        r = subprocess.run(argv, stdin=subprocess.DEVNULL, capture_output=True, text=True, errors="replace",
                           timeout=timeout)
    except subprocess.TimeoutExpired:
        return Outcome(None, "", f"{stage} timed out after {timeout} s")
    except OSError as e:
        return Outcome(None, "", evidence.escape(f"{stage} did not start ({e.strerror})"))
    return Outcome(r.returncode, r.stdout, _last_line(r.stderr))


def judge_probe(outcome: Outcome, rel: str) -> str:
    named = f"{rel} {REFUSAL}" in outcome.detail
    return "pass" if outcome.code == 2 and named else "fail"


def _expected(j: Journey) -> list[int | None]:
    out: list[int | None] = []
    stopped = False
    for stage in STAGES:
        out.append(None if stopped else j.expect.get(stage, 0))
        stopped = stopped or bool(out[-1])
    return out


def _stage_row(stage: str, expected: int | None, outcome: Outcome | None) -> dict:
    if outcome is None:
        return {"stage": stage, "expected": expected, "exit": None, "result": "not-run", "detail": None}
    ok = outcome.code == expected
    return {"stage": stage, "expected": expected, "exit": outcome.code, "result": "pass" if ok else "fail",
            "detail": None if ok else outcome.detail}


def _acquired_task(outcome: Outcome, ctx: Context) -> Task | None:
    try:
        t = state.load(json.loads(outcome.stdout)["task_dir"])
    except (ValueError, KeyError, TypeError, TaskError):
        return None
    return t if t.base == ctx.base else None


def _stage_args(stage: str, run: Run, walk: Walk) -> list[str]:
    if stage == "acquire":
        return [str(walk.journey.source), *walk.ctx.base_args]
    return ["--task", str(run.task.c)]


def _put(path: Path, body: bytes) -> None:
    with os.fdopen(os.open(path, PUT_FLAGS), "wb") as f:
        f.write(body)


def _probe_row(probe: Probe, result: str, code: int | None, detail: str | None) -> dict:
    return {"kind": probe.kind, "path": f"C/{probe.record}", "stage": probe.stage, "result": result,
            "exit": code, "detail": detail}


def _judged_row(probe: Probe, outcome: Outcome) -> dict:
    result = judge_probe(outcome, f"C/{probe.record}")
    return _probe_row(probe, result, outcome.code, None if result == "pass" else outcome.detail)


def _bad_bytes(probe: Probe, run: Run, current: bytes) -> bytes | None:
    if probe.kind == "tamper":
        return current + b" "
    stale = run.snapshots.get(f"{probe.origin}/{probe.record}")
    return None if stale is None or stale == current else stale


def _swap(probe: Probe, run: Run) -> Swap | None:
    path = run.task.c / probe.record
    current = authority.check(run.task, path)
    bad = _bad_bytes(probe, run, current)
    return None if bad is None else Swap(path, current, bad)


def _under(swap: Swap, stage: str, args: list[str], timeout: int) -> Outcome:
    _put(swap.path, swap.bad)
    try:
        return run_stage(stage, args, timeout)
    finally:
        _put(swap.path, swap.current)


def run_probe(probe: Probe, run: Run, walk: Walk) -> dict:
    try:
        swap = _swap(probe, run)
    except TaskError as e:
        return _probe_row(probe, "fail", None, evidence.escape(f"before the probe: {e}"))
    if swap is None:
        return _probe_row(probe, "unknown", None, SAME_BYTES)
    return _judged_row(probe, _under(swap, probe.stage, _stage_args(probe.stage, run, walk), walk.ctx.timeout))


def _snapshot(stage: str, run: Run) -> None:
    for probe in [p for p in PROBES if p.origin == stage]:
        try:
            run.snapshots[f"{stage}/{probe.record}"] = authority.check(run.task, run.task.c / probe.record)
        except TaskError:
            continue


def _after_acquire(outcome: Outcome, run: Run, walk: Walk) -> Outcome:
    run.task = _acquired_task(outcome, walk.ctx)
    return outcome if run.task or outcome.code else Outcome(None, "", NO_TASK)


def _probes_before(stage: str, run: Run, walk: Walk) -> None:
    if walk.probes and run.task is not None:
        run.probes += [run_probe(p, run, walk) for p in PROBES if p.stage == stage]


def _step(stage: str, run: Run, walk: Walk) -> Outcome:
    _probes_before(stage, run, walk)
    outcome = run_stage(stage, _stage_args(stage, run, walk), walk.ctx.timeout)
    outcome = _after_acquire(outcome, run, walk) if stage == "acquire" else outcome
    if walk.probes and outcome.code == 0:
        _snapshot(stage, run)
    return outcome


def _going(run: Run) -> bool:
    return not run.stages or (run.stages[-1]["exit"] == 0 and run.stages[-1]["expected"] == 0)


def run_once(walk: Walk) -> Run:
    run = Run()
    for stage, expected in zip(STAGES, _expected(walk.journey)):
        outcome = _step(stage, run, walk) if _going(run) else None
        run.stages.append(_stage_row(stage, expected, outcome))
    return run


def _probe_rows(run: Run) -> list[dict]:
    done = {(p["kind"], p["path"], p["stage"]): p for p in run.probes}
    return [done.get((p.kind, f"C/{p.record}", p.stage)) or _probe_row(p, "not-run", None, None) for p in PROBES]


def _root(t: Task, rel: str) -> Path:
    letter, rest = rel.split("/", 1)
    return {"C": t.c, "D": t.d, "K": t.k}[letter] / rest


def _bodies(t: Task) -> dict[str, bytes]:
    with state.transition(t):
        return {rel: authority.check(t, _root(t, rel)) for rel in authority.recorded(t)}


def normalize(body: bytes, digests: dict[str, str], t: Task) -> bytes:
    body = HEX.sub(lambda m: f"<sha256 {digests[m.group().decode()]}>".encode()
                   if m.group().decode() in digests else m.group(), body)
    body = body.replace(str(t.base).encode(), b"<base>").replace(t.id.encode(), b"<task>")
    return TIME.sub(b"<time>", body)


def _sha256(body: bytes) -> str:
    return hashlib.sha256(body).hexdigest()


def fingerprint(t: Task) -> dict[str, str]:
    bodies = _bodies(t)
    digests = {_sha256(body): rel for rel, body in bodies.items()}
    return {rel: _sha256(normalize(body, digests, t)) for rel, body in bodies.items()}


def _unknown(reason: str) -> dict:
    return {"result": "unknown", "reason": reason, "records": [], "differences": []}


def _missing(first: Task | None, second: Task | None) -> str | None:
    gone = [str(n) for n, t in ((1, first), (2, second)) if t is None]
    return f"run {' and run '.join(gone)} made no task" if gone else None


def _compare(a: dict[str, str], b: dict[str, str]) -> dict:
    differences = sorted(rel for rel in set(a) | set(b) if a.get(rel) != b.get(rel))
    return {"result": "fail" if differences else "pass", "reason": None, "differences": differences,
            "records": [{"path": rel, "sha256": a[rel]} for rel in sorted(a)]}


def determinism(first: Task | None, second: Task | None) -> dict:
    missing = _missing(first, second)
    if missing:
        return _unknown(missing)
    try:
        return _compare(fingerprint(first), fingerprint(second))
    except TaskError as e:
        return _unknown(evidence.escape(str(e)))


def _passed(runs: list[Run], probes: list[dict], det: dict) -> bool:
    stages_ok = all(s["result"] != "fail" for run in runs for s in run.stages)
    probes_ok = all(p["result"] in ("pass", "not-run") for p in probes)
    return stages_ok and probes_ok and det["result"] == "pass"


def run_journey(j: Journey, ctx: Context) -> dict:
    runs = [run_once(Walk(j, ctx, False)), run_once(Walk(j, ctx, True))]
    probes = _probe_rows(runs[1])
    det = determinism(runs[0].task, runs[1].task)
    return {"name": j.name, "source": evidence.escape(str(j.source)), "passed": _passed(runs, probes, det),
            "runs": [{"task_id": r.task.id if r.task else None, "stages": r.stages} for r in runs],
            "determinism": det, "probes": probes}


def _count(rows: list[dict], good: str = "pass") -> str:
    ran = [r for r in rows if r["result"] != "not-run"]
    return f"{sum(1 for r in ran if r['result'] == good)}/{len(ran)}"


def summary_line(item: dict) -> str:
    stages = [s for run in item["runs"] for s in run["stages"]]
    verdict = "pass" if item["passed"] else "FAIL"
    return (f"recreate readiness: {item['name']} {verdict}: stages {_count(stages)}, "
            f"determinism {item['determinism']['result']}, probes {_count(item['probes'])}")
