from __future__ import annotations

import json
import stat
from dataclasses import dataclass, field
from pathlib import Path

from .. import schema
from ..task import MANIFEST, Task, TaskError
from . import app_domain, app_handoff, app_roles, app_scan, app_triage, authority, export, gate1, gate2, runner, standin, state

HELP = "print the unit states, the dependency waves, the active role workers and the next runnable actions"
MAX_REVIEWS = 3
STOP_STATES = ("failed", "blocked", "incident")
TERMINAL_RECORDS = ("failed", "blocked")
READY_STATES = ("passed",)
GATED_STEPS = ("writer", "fix", "reviewer", "verify")
FINAL_STATES = ("passed", "failed", "blocked", "incident")
VERIFIED_STAGES = {"passed": ("passed", None), "unverified": ("unverified", "verify")}
REPORT = "report.json"
REPORT_MARKDOWN = "report.md"
GATE_STATES = {app_triage.AWAITING: "awaiting", gate1.STOPPED: "stopped"}
NO_UNITS = {"contract": None, "waves": [], "units": []}
CAPABILITIES = "capabilities.json"
GRAPH = "C/graph.json"
OBSERVER_RUN = "obs-1"
RUN_INPUTS = (("scenario.json", "--scenario"), ("capture.json", "--capture"))
AGAIN = "run it again at each new commit of the outside app"
LAUNCH_ERROR = "launch_error"
CLOSE_GAP = "record the scenario again, then rebuild the stand-in"
REPLAY_COUNTS = frozenset(("pages_checked", "pages_missing", "endpoints_measured", "endpoints_failed"))
REPORT_ROWS = ("capabilities", "scaffold")
SECRETS_FILE = "<secrets-file>"
MANIFEST_REL = f"K/{export.STAGE}/{export.MANIFEST}"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")


def action(step: str, unit: str | None, wave: int | None, argv: list[str], actor: str = "controller") -> dict:
    return {"actor": actor, "step": step, "unit": unit, "wave": wave, "argv": ["recreate", *argv]}


def spawn_action(t: Task, role: str, unit: str | None, wave: int | None) -> dict:
    flags = ["--unit", unit] if unit else []
    return action(f"spawn-{role}", unit, wave, ["spawn", role, "--task", str(t.c), *flags])


@dataclass
class Board:
    t: Task
    plan: dict
    workers: list[dict]
    handed: set[str]
    contract: str
    rejected: set[str]
    states: dict[str, str] = field(default_factory=dict)
    records: dict[str, dict | None] = field(default_factory=dict)

    def record(self, unit: str) -> dict | None:
        if unit not in self.records:
            self.records[unit] = gate2.read_record(self.t, unit)
        return self.records[unit]

    def ended(self, unit: str, role: str) -> list[dict]:
        return [w for w in self.workers if w.get("unit") == unit and w["role"] == role and w["state"] == "done"]

    def last(self, unit: str | None, roles: tuple[str, ...]) -> dict | None:
        ended = [w for w in self.workers if w.get("unit") == unit and w["role"] in roles and w["state"] != "running"]
        return max(ended, key=lambda w: w["ended_at"], default=None)

    def running(self, unit: str) -> list[dict]:
        return [w for w in self.workers if w.get("unit") == unit and w["state"] == "running"]

    def rounds(self, unit: str) -> int:
        writers = [w["started_at"] for w in self.workers if w.get("unit") == unit and w["role"] == "writer"]
        since = max(writers, default=-1)
        return sum(1 for w in self.ended(unit, "reviewer") if w["started_at"] > since)


def _draft(t: Task, unit: str) -> bytes | None:
    try:
        return app_roles.read_plain(t.d / "drafts" / unit / "spec.json", t.d / "drafts")
    except app_scan.ArtifactError:
        return None


def _file_sha(path: Path, folder: Path) -> str | None:
    try:
        return app_roles.sha256(app_roles.read_plain(path, folder))
    except app_scan.ArtifactError:
        return None


def _rejected(t: Task) -> set[str]:
    folder = t.d / "quarantine-cr"
    paths = sorted(folder.iterdir()) if folder.is_dir() and not folder.is_symlink() else []
    return {sha for sha in (_file_sha(p, folder) for p in paths) if sha}


def _review_status(draft: bytes) -> str | None:
    try:
        spec = app_scan.parse_json(draft, "spec.json")
    except app_scan.ArtifactError:
        return None
    review = spec.get("review") if isinstance(spec, dict) else None
    return review.get("status") if isinstance(review, dict) else None


def _approved(board: Board, draft: bytes | None) -> bool:
    if draft is None or app_roles.sha256(draft) in board.rejected:
        return False
    return _review_status(draft) == "approved"


def _redraft(board: Board, unit: str) -> tuple[str, str | None]:
    return "pending", "analyst"


def _drafted(board: Board, unit: str) -> tuple[str, str | None]:
    if _draft(board.t, unit) is None:
        return "pending", "analyst"
    if app_scan.draft_scan_passed(board.t, unit):
        return "drafted", "sanitizer"
    return ("drafted", "analyst") if app_scan.draft_scan_rejected(board.t, unit) else ("drafted", "scan")


def _sanitized(board: Board, unit: str) -> tuple[str, str | None]:
    return ("approved", "handoff") if _approved(board, _draft(board.t, unit)) else ("rejected", "analyst")


DRAFT_STEPS = {("analyst", "done"): _drafted, ("analyst", "error"): _redraft,
               ("sanitizer", "done"): _sanitized, ("sanitizer", "error"): _drafted}


def draft_stage(board: Board, unit: str) -> tuple[str, str | None]:
    last = board.last(unit, ("analyst", "sanitizer"))
    step = DRAFT_STEPS.get((last["role"], last["state"]), _redraft) if last else _redraft
    return step(board, unit)


def _has_fixes(t: Task, unit: str) -> bool:
    doc = app_roles.read_doc(t.k / "units" / unit / gate2.FIXES, t.k)
    return isinstance(doc, dict) and isinstance(doc.get("fixes"), list) and bool(doc["fixes"])


def _writer_step(board: Board, unit: str) -> str:
    record = board.record(unit)
    fixing = record is not None and record["status"] == gate2.NEEDS_FIX and _has_fixes(board.t, unit)
    return "fix" if fixing else "writer"


def _deps_ready(board: Board, unit: str) -> bool:
    deps = all(board.states.get(d) in READY_STATES for d in board.plan["deps"][unit])
    return deps and (not _replayed(board.t, unit) or app_roles.standin_published(board.t))


def _deps_stopped(board: Board, unit: str) -> bool:
    return any(board.states.get(d) in STOP_STATES for d in board.plan["deps"][unit])


def _deps_stage(board: Board, unit: str) -> tuple[str, str | None]:
    return "handed-off", _writer_step(board, unit)


def _written(board: Board, unit: str) -> tuple[str, str | None]:
    return "written", "reviewer"


def _upstream_reopened(board: Board, unit: str, record: dict) -> bool:
    return record["status"] == gate2.PASSED and any(board.states.get(d) != "passed" for d in board.plan["deps"][unit])


def _stale(board: Board, unit: str, record: dict) -> bool:
    if not app_roles.fresh_record(board.t, unit, board.plan["deps"][unit]) or _upstream_reopened(board, unit, record):
        return True
    return gate2.unit_rows(board.t, unit) != record["files"]


def _gate2_stage(board: Board, unit: str) -> tuple[str, str | None]:
    record = board.record(unit)
    if record is None or _stale(board, unit, record):
        return "reviewed", "verify"
    if record["status"] == gate2.NEEDS_FIX:
        return "needs-fix", _writer_step(board, unit)
    return VERIFIED_STAGES.get(record["status"], ("reviewed", "verify"))


def _review_bytes(t: Task, unit: str) -> bytes | None:
    try:
        return app_roles.read_plain(t.k / "units" / unit / "review.json", t.k)
    except app_scan.ArtifactError:
        return None


def _review_bound(board: Board, unit: str) -> bool:
    return app_roles.review_bound(board.t, unit, _review_bytes(board.t, unit))


def _review_stage(board: Board, unit: str) -> tuple[str, str | None]:
    if not _review_bound(board, unit):
        return "written", "reviewer"
    review = app_roles.read_doc(board.t.k / "units" / unit / "review.json", board.t.k)
    if isinstance(review, dict) and review.get("verdict") == "pass":
        return _gate2_stage(board, unit)
    return ("failed", None) if board.rounds(unit) >= MAX_REVIEWS else ("review-failed", "reviewer")


CLEAN_STEPS = {("writer", "done"): _written, ("writer", "error"): _deps_stage,
               ("reviewer", "done"): _review_stage, ("reviewer", "error"): _written}


def clean_stage(board: Board, unit: str) -> tuple[str, str | None]:
    if board.contract != "recorded":
        return "handed-off", None
    last = board.last(unit, ("writer", "reviewer"))
    step = CLEAN_STEPS.get((last["role"], last["state"]), _deps_stage) if last else _deps_stage
    state_, action_ = step(board, unit)
    gated = action_ in GATED_STEPS and not _deps_ready(board, unit)
    return state_, None if gated else action_


def scaffold_stage(board: Board, unit: str) -> tuple[str, str | None]:
    return clean_stage(board, unit) if board.contract == "recorded" else ("pending", None)


def _stage_of(board: Board, unit: str):
    if unit == app_roles.SCAFFOLD:
        return scaffold_stage
    return clean_stage if unit in board.handed else draft_stage


def _terminal_record(board: Board, unit: str) -> str | None:
    record = board.record(unit)
    return record["status"] if record is not None and record["status"] in TERMINAL_RECORDS else None


def _stop_state(board: Board, unit: str) -> str | None:
    if app_domain.unit_incident(board.t, unit):
        return "incident"
    running = board.running(unit)
    if running:
        return f"{running[-1]['role']}-running"
    terminal = _terminal_record(board, unit)
    return terminal or ("blocked" if _deps_stopped(board, unit) else None)


def unit_stage(board: Board, unit: str) -> tuple[str, str | None]:
    stopped = _stop_state(board, unit)
    return (stopped, None) if stopped else _stage_of(board, unit)(board, unit)


def _handoff_action(t: Task, unit: str, wave: int) -> dict:
    draft = t.d / "drafts" / unit / "spec.json"
    return action("handoff", unit, wave, ["handoff", "--task", str(t.c), str(draft)])


def _scan_action(t: Task, unit: str, wave: int) -> dict:
    drafts = sorted(str(p) for p in (t.d / "drafts" / unit).iterdir())
    return action("scan", unit, wave, ["scan", "--task", str(t.c), *drafts])


def _dicts(value) -> list[dict]:
    return [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []


def _replay_check(record) -> dict:
    checks = _dicts(record.get("checks")) if isinstance(record, dict) else []
    return next((c for c in checks if c.get("check") == gate2.REPLAY), {})


def _replay_rows(record) -> list[dict]:
    return _dicts(_replay_check(record).get("scenarios"))


def _fidelity(counts: dict) -> str:
    if counts["endpoints_failed"]:
        return "failed"
    return "measured" if counts["endpoints_measured"] else "not measured"


def replay_summary(record) -> dict | None:
    counts = _replay_check(record).get("counts")
    if not isinstance(counts, dict) or not REPLAY_COUNTS <= counts.keys():
        return None
    return {"pages_checked": counts["pages_checked"], "pages_missing": counts["pages_missing"],
            "fidelity": _fidelity(counts)}


def _missing_steps(row: dict) -> list[tuple]:
    missing, gaps = row.get("missing"), row.get("gaps")
    steps = [(i, None) for i in missing] if isinstance(missing, list) else []
    return steps + ([(None, g) for g in gaps] if isinstance(gaps, list) else [])


def _replay_gaps(record) -> list[dict]:
    return [{"scenario_id": r.get("scenario_id"), "step": step, "reason": reason, "close": CLOSE_GAP}
            for r in _replay_rows(record) for step, reason in _missing_steps(r)]


def _verify_action(t: Task, unit: str, wave: int) -> dict:
    step = action("verify", unit, wave, ["verify", "--task", str(t.c), "--unit", unit], "operator")
    gaps = _replay_gaps(gate2.read_record(t, unit))
    return {**step, "missing": gaps} if gaps else step


def _fix_action(t: Task, unit: str, wave: int) -> dict:
    return action("spawn-writer-fix", unit, wave, ["spawn", "writer", "--task", str(t.c), "--unit", unit, "--fix"])


UNIT_ACTIONS = {"handoff": _handoff_action, "scan": _scan_action, "verify": _verify_action, "fix": _fix_action}


def unit_action(board: Board, unit: str, step: str) -> dict:
    wave = board.plan["wave"][unit]
    build = UNIT_ACTIONS.get(step)
    return build(board.t, unit, wave) if build else spawn_action(board.t, step, unit, wave)


def _row(board: Board, unit: str, state_: str) -> dict:
    row = {"unit": unit, "wave": board.plan["wave"][unit], "depends_on": board.plan["deps"][unit], "state": state_}
    replay = replay_summary(board.record(unit))
    return {**row, "replay": replay} if replay else row


def walk(board: Board) -> tuple[list[dict], list[dict]]:
    rows, steps = [], []
    for unit in (u for wave in board.plan["waves"] for u in wave):
        state_, step = unit_stage(board, unit)
        board.states[unit] = state_
        rows.append(_row(board, unit, state_))
        steps += [unit_action(board, unit, step)] if step else []
    return rows, steps


def _contract_due(board: Board) -> bool:
    units = board.plan["units"]
    return board.contract != "recorded" and bool(units) and set(units) <= board.handed


def _contract_busy(board: Board) -> bool:
    return any(w["state"] == "running" for w in board.workers if w["role"] == "writer" and w.get("unit") is None)


def _contract_step(board: Board) -> dict:
    last = board.last(None, ("writer",))
    if board.contract == "written" and (last is None or last["state"] == "done"):
        return action("contract", None, None, ["contract", "--task", str(board.t.c)])
    return spawn_action(board.t, "writer", None, None)


def contract_actions(board: Board) -> list[dict]:
    return [_contract_step(board)] if _contract_due(board) and not _contract_busy(board) else []


def _replayed(t: Task, unit: str) -> bool:
    return app_roles.replayed(app_roles.trusted_doc(t, t.k / "handoff" / unit / "spec.json"))


def _standin_build(t: Task) -> list[dict]:
    inputs = _run_inputs(t)
    argv = ["standin", "build", "--task", str(t.c), *inputs]
    return [action("standin-build", app_roles.STANDIN, None, argv)] if inputs else []


def _standin_busy(workers: list[dict]) -> bool:
    return any(w["unit"] == app_roles.STANDIN and w["state"] == "running" for w in workers if w.get("unit"))


def _secrets_flags(t: Task) -> list[str]:
    declared = standin.build_record(t).get("declared_sha256")
    return [] if declared in (None, standin.declared_sha256([])) else ["--secrets-file", SECRETS_FILE]


def _standin_review(t: Task, draft: str, workers: list[dict]) -> list[dict]:
    if _standin_busy(workers):
        return []
    if standin.sanitized_digest(t) == draft:
        argv = ["standin", "publish", "--task", str(t.c), *_secrets_flags(t)]
        return [action("standin-publish", app_roles.STANDIN, None, argv)]
    return [spawn_action(t, "sanitizer", app_roles.STANDIN, None)]


def _standin_needed(board: Board) -> bool:
    return any(_replayed(board.t, unit) for unit in sorted(board.handed & set(board.plan["units"])))


def _published(t: Task) -> str | None:
    return _file_sha(standin.publish_path(t), t.k) if gate2.load_standin(t) is not None else None


def standin_actions(board: Board) -> list[dict]:
    if not _standin_needed(board):
        return []
    t = board.t
    draft, published = _file_sha(standin.draft_path(t), t.d), _published(t)
    if draft is None:
        idle = not standin.active_roles(board.workers)
        return _standin_build(t) if idle and not published else []
    return [] if draft == published else _standin_review(t, draft, board.workers)


def _mtime(path: Path) -> int | None:
    try:
        info = path.lstat()
    except OSError:
        return None
    return info.st_mtime_ns if stat.S_ISREG(info.st_mode) else None


def _report_rows(doc: dict) -> list[dict]:
    rows = [r for key in REPORT_ROWS if isinstance(doc.get(key), list) for r in doc[key]]
    return [r for r in rows if isinstance(r, dict) and r.get("decision") == "build"]


def _report_pair(t: Task) -> dict | None:
    try:
        doc = authority.trusted(t, t.c / REPORT).doc
        text = authority.check(t, t.c / REPORT_MARKDOWN).decode("utf-8")
    except (TaskError, UnicodeDecodeError):
        return None
    generation = doc.get("generation")
    return doc if isinstance(generation, str) and f"Generation: {generation}." in text.splitlines() else None


def _report_bound(board: Board) -> bool:
    doc = _report_pair(board.t)
    if doc is None or doc.get("final") is not True:
        return False
    return {r.get("clean_id") or r.get("capability_id"): r.get("outcome") for r in _report_rows(doc)} == board.states


def _report_step(board: Board) -> list[dict]:
    t = board.t
    stamps = (_mtime(t.c / "units" / u / gate2.RECORD) for u in board.states)
    newest = max((s for s in stamps if s is not None), default=0)
    report = _mtime(t.c / REPORT)
    if report is not None and report >= newest and _report_bound(board):
        return []
    return [action("report", None, None, ["report", "--task", str(t.c)])]


def _destination(t: Task) -> str:
    return gate1.require_gate1_approved(t)["destination_path"]


def _manifest(t: Task) -> dict:
    doc = app_roles.trusted_doc(t, t.k / export.STAGE / export.MANIFEST)
    valid = isinstance(doc, dict) and not schema.validate(doc, state.load_schema(export.MANIFEST_KIND))
    return doc if valid else {}


def _staged_step(t: Task, doc: dict) -> list[dict]:
    if doc.get("status") != export.STAGED:
        return []
    return [action("export", None, None, ["export", "--task", str(t.c), "--dest", _destination(t)], "operator")]


def _units_passed(board: Board) -> bool:
    return any(s == "passed" for u, s in board.states.items() if u != app_roles.SCAFFOLD)


def _export_due(t: Task, doc: dict) -> bool:
    if doc.get("status") in (None, export.FAILED):
        return True
    return app_roles.entry_ns(t, MANIFEST_REL) < app_roles.entry_ns(t, f"C/{REPORT}")


def _export_step(board: Board) -> list[dict]:
    if not _units_passed(board):
        return []
    doc = _manifest(board.t)
    if _export_due(board.t, doc):
        return [action("export", None, None, ["export", "--task", str(board.t.c)])]
    return _staged_step(board.t, doc)


def _compare_step(t: Task) -> list[dict]:
    if _manifest(t).get("status") != export.EXPORTED:
        return []
    argv = ["compare", str(t.c / CAPABILITIES), str(Path(_destination(t)) / export.CAPABILITIES)]
    return [{**action("compare", None, None, argv), "again": AGAIN}]


def end_actions(board: Board) -> list[dict]:
    states = list(board.states.values())
    if not states or any(s not in FINAL_STATES for s in states):
        return []
    return _report_step(board) or _export_step(board) or _compare_step(board.t)


def _consumes(doc, digest: str) -> bool:
    return isinstance(doc, dict) and doc.get("plan_sha256") == digest and doc.get("status") != LAUNCH_ERROR


def _consumed(t: Task, digest: str) -> bool:
    runs = t.c / "runs"
    return any(_consumes(app_roles.trusted_doc(t, p), digest) for p in sorted(runs.glob("r-*/run.json")))


def _latest_observers(workers: list[dict]) -> list[dict]:
    latest: dict[str, dict] = {}
    for w in (w for w in workers if w["role"] == "observer"):
        latest[w["run_id"]] = w
    return [latest[run] for run in sorted(latest)]


def _pending_plan(t: Task, w: dict) -> bytes | None:
    if w["state"] != "done":
        return None
    try:
        data = app_roles.read_plain(t.c / "runs" / f"{w['run_id']}.json", t.c / "runs")
    except app_scan.ArtifactError:
        return None
    digest = app_roles.sha256(data)
    return data if digest == w.get("plan_sha256") and not _consumed(t, digest) else None


def _ports(run_id: str, data: bytes) -> list[int]:
    try:
        return list(runner.request_of_plan(f"runs/{run_id}.json", data).loopback_ports)
    except TaskError as e:
        raise TaskError(f"the settled plan of run {run_id!r} cannot run: {e}. Spawn the observer of run "
                        f"{run_id!r} again to write a new plan") from e


def _observe_step(t: Task, w: dict, data: bytes) -> dict:
    plan = t.c / "runs" / f"{w['run_id']}.json"
    argv = ["observe-run", "--task", str(t.c), "--plan", str(plan), "--plan-sha256", w["plan_sha256"]]
    return {**action("observe-run", None, None, argv, "operator"), "plan_sha256": w["plan_sha256"],
            "loopback_ports": _ports(w["run_id"], data)}


def observer_actions(t: Task, workers: list[dict]) -> list[dict]:
    pending = ((w, _pending_plan(t, w)) for w in _latest_observers(workers))
    return [_observe_step(t, w, data) for w, data in pending if data is not None]


def gate_state(t: Task) -> tuple[str, dict | None]:
    try:
        return "approved", gate1.require_gate1_approved(t)
    except TaskError:
        return GATE_STATES.get(t.manifest.get("gate1"), "not-approved"), None


def _auditing(workers: list[dict]) -> bool:
    return any(w["role"] == "auditor" and w["state"] == "running" for w in workers)


def _audited(workers: list[dict]) -> bool:
    ended = [w for w in workers if w["role"] == "auditor" and w["state"] != "running"]
    last = max(ended, key=lambda w: w["ended_at"], default=None)
    return last is not None and last["state"] == "done"


def _audit_steps(t: Task, workers: list[dict]) -> list[dict]:
    if _auditing(workers):
        return []
    return [_approval_step(t)] if _audited(workers) else [spawn_action(t, "auditor", None, None)]


def _web(t: Task) -> dict | None:
    doc = app_roles.trusted_doc(t, t.c / MANIFEST)
    web = doc.get("web") if isinstance(doc, dict) else None
    return web if isinstance(web, dict) else None


def _run_input(folder: Path) -> list[str]:
    for name, flag in RUN_INPUTS:
        if _mtime(folder / name) is not None:
            return [flag, str(folder / name)]
    return []


def _run_inputs(t: Task) -> list[str]:
    runs = t.c / "runs"
    real = runs.is_dir() and not runs.is_symlink()
    folders = sorted(p for p in runs.iterdir() if p.is_dir() and not p.is_symlink()) if real else []
    return [arg for folder in folders for arg in _run_input(folder)]


def _origins(web: dict) -> list[str]:
    allowed = web.get("allowed_origins")
    return [o for o in allowed if isinstance(o, str)] if isinstance(allowed, list) else []


def _capture_steps(t: Task) -> list[dict]:
    web = _web(t)
    if web is None or not isinstance(web.get("origin"), str) or _run_inputs(t):
        return []
    flags = [arg for origin in _origins(web) for arg in ("--allow-origin", origin)]
    argv = ["web", "capture", "--task", str(t.c), *flags, "--url", web["origin"]]
    return [action("web-capture", None, None, argv)]


def _graph_current(t: Task) -> bool:
    try:
        graph, listing = authority.trusted(t, t.c / "graph.json"), authority.trusted(t, t.c / CAPABILITIES)
    except TaskError:
        return False
    rows = listing.doc.get("capabilities")
    ids = [r.get("capability_id") for r in rows if isinstance(r, dict)] if isinstance(rows, list) else []
    return app_triage.graph_matches(graph.doc, listing.sha256, ids)


def _empty_list(t: Task) -> bool:
    doc = app_roles.trusted_doc(t, t.c / CAPABILITIES)
    return not (isinstance(doc, dict) and doc.get("capabilities"))


def _list_steps(t: Task) -> list[dict]:
    if _empty_list(t):
        return [action("curate", None, None, ["curate", "--task", str(t.c), "--edits", "<edits.json>"])]
    return [] if _graph_current(t) else [action("graph", None, None, ["graph", "--task", str(t.c)])]


def _inventory_steps(t: Task, recorded: set[str]) -> list[dict]:
    if f"C/{CAPABILITIES}" not in recorded:
        return [action("capabilities", None, None, ["capabilities", "--task", str(t.c)])]
    return _capture_steps(t) or _list_steps(t)


def _packet_part(packet, key: str) -> dict:
    part = packet.get(key) if isinstance(packet, dict) else None
    return part if isinstance(part, dict) else {}


def _packet_current(t: Task, packet) -> bool:
    listing, cycles = _packet_part(packet, "capability_list"), _packet_part(packet, "cycles")
    if cycles.get("graph") is not True:
        return False
    graph_sha = app_roles.trusted_sha(t, t.c / "graph.json")
    return listing.get("sha256") == app_roles.trusted_sha(t, t.c / CAPABILITIES) and cycles.get("sha256") == graph_sha


def pre_gate_actions(t: Task, workers: list[dict]) -> list[dict]:
    steps = _inventory_steps(t, set(authority.recorded(t)))
    if steps:
        return steps
    packet = app_roles.trusted_doc(t, t.c / app_triage.PACKET)
    if not _packet_current(t, packet):
        return [action("triage", None, None, ["triage", "--task", str(t.c)])]
    return _audit_steps(t, workers) if packet.get("status") == app_triage.AWAITING else []


def _entry_point(t: Task) -> bool:
    doc = app_roles.trusted_doc(t, t.c / CAPABILITIES)
    caps = doc.get("capabilities") if isinstance(doc, dict) else None
    return isinstance(caps, list) and any(isinstance(c, dict) and c.get("kind") == "entry" for c in caps)


def _observer_spawn(t: Task, workers: list[dict]) -> list[dict]:
    busy = any(w["state"] != "error" for w in _latest_observers(workers))
    if busy or _web(t) is not None or not _entry_point(t):
        return []
    return [action("spawn-observer", None, None, ["spawn", "observer", "--task", str(t.c), "--run-id", OBSERVER_RUN])]


def _approval_step(t: Task) -> dict:
    if app_roles.audit_digest(t) != app_roles.packet_audit(t):
        return action("triage", None, None, ["triage", "--task", str(t.c)])
    return action("gate1", None, None, ["gate1", "--task", str(t.c), "--decision", "<decision.json>"], "operator")


GATE_ACTIONS = {"not-approved": pre_gate_actions, "awaiting": pre_gate_actions}


def gate_actions(t: Task, gate: str, workers: list[dict]) -> list[dict]:
    build = GATE_ACTIONS.get(gate)
    if build is None or t.manifest.get("gate1") == gate1.APPROVED:
        return []
    return _observer_spawn(t, workers) + build(t, workers)


def halted(t: Task) -> bool:
    return app_domain.halted(t)


def _active(w: dict) -> dict:
    return {"id": w["id"], "role": w["role"], "unit": w.get("unit"), "run_id": w.get("run_id"),
            "worker": w.get("worker"), "close": ["recreate", "role-result", w["status_file"]]}


def _unit_report(t: Task, decision: dict | None, workers: list[dict]) -> tuple[dict, list[dict]]:
    if decision is None:
        return NO_UNITS, []
    plan = app_roles.plan(t, decision)
    contract = app_roles.contract_state(t, plan["units"])
    board = Board(t, plan, workers, app_roles.handed_off(t), contract, _rejected(t))
    units, steps = _titled_report(board, app_roles.unit_titles(t))
    return {**units, **app_handoff.plain_drafts(t, plan["units"]), **_handoff_lost(t)}, steps


def _handoff_lost(t: Task) -> dict:
    lost = {unit: f"{problem}; the next recreate handoff drops the unit from the package; hand off its draft again"
            for unit, problem in app_handoff.lost_units(t).items()}
    return {"handoff_lost": lost} if lost else {}


def _titled_report(board: Board, titles: dict[str, str]) -> tuple[dict, list[dict]]:
    rows, steps = walk(board)
    units = {"contract": board.contract, "waves": board.plan["waves"], "units": _titled(rows, titles)}
    return units, contract_actions(board) + standin_actions(board) + _titled(steps, titles) + end_actions(board)


def _titled(items: list[dict], titles: dict[str, str]) -> list[dict]:
    return [{**i, "title": titles.get(i["unit"])} for i in items]


def _assemble(t: Task, gate: str, workers: list[dict], units: dict, steps: list[dict]) -> dict:
    stop = halted(t)
    return {"task": str(t.c), "gate1": gate, "halted": stop, **units,
            "active": [_active(w) for w in workers if w["state"] == "running"], "next": [] if stop else steps}


def _operator_first(steps: list[dict]) -> list[dict]:
    return [s for s in steps if s["actor"] == "operator"] + [s for s in steps if s["actor"] != "operator"]


def _halted_units(t: Task, decision: dict | None, workers: list[dict]) -> tuple[dict, list[dict]]:
    try:
        return _unit_report(t, decision, workers)
    except TaskError as e:
        if not halted(t):
            raise
        return {**NO_UNITS, "error": str(e)}, []


def report(t: Task) -> dict:
    gate, decision = gate_state(t)
    workers = app_roles.workers(t)
    units, steps = _halted_units(t, decision, workers)
    steps = _operator_first(observer_actions(t, workers) + gate_actions(t, gate, workers) + steps)
    return _assemble(t, gate, workers, units, steps)


def run(args) -> int:
    print(json.dumps(report(state.load(args.task)), indent=2))
    return 0
