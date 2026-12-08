from __future__ import annotations

import json
from dataclasses import dataclass, field
from pathlib import Path

from ..task import Task, TaskError
from . import app_domain, app_roles, app_scan, app_triage, gate1, state

HELP = "print the unit states, the dependency waves, the active role workers and the next runnable actions"
MAX_REVIEWS = 3
STOP_STATES = ("failed", "blocked", "incident")
GATE_STATES = {app_triage.AWAITING: "awaiting", gate1.STOPPED: "stopped"}
NO_UNITS = {"contract": None, "waves": [], "units": []}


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

    def last(self, unit: str | None, roles: tuple[str, ...]) -> dict | None:
        ended = [w for w in self.workers if w.get("unit") == unit and w["role"] in roles and w["state"] != "running"]
        return max(ended, key=lambda w: w["ended_at"], default=None)

    def running(self, unit: str) -> list[dict]:
        return [w for w in self.workers if w.get("unit") == unit and w["state"] == "running"]

    def rounds(self, unit: str) -> int:
        return sum(1 for w in self.workers if w.get("unit") == unit and w["role"] == "reviewer" and w["state"] == "done")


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
    return ("drafted", "sanitizer") if _draft(board.t, unit) is not None else ("pending", "analyst")


def _sanitize_again(board: Board, unit: str) -> tuple[str, str | None]:
    return "drafted", "sanitizer"


def _sanitized(board: Board, unit: str) -> tuple[str, str | None]:
    return ("approved", "handoff") if _approved(board, _draft(board.t, unit)) else ("rejected", "analyst")


DRAFT_STEPS = {("analyst", "done"): _drafted, ("analyst", "error"): _redraft,
               ("sanitizer", "done"): _sanitized, ("sanitizer", "error"): _sanitize_again}


def draft_stage(board: Board, unit: str) -> tuple[str, str | None]:
    last = board.last(unit, ("analyst", "sanitizer"))
    step = DRAFT_STEPS.get((last["role"], last["state"]), _redraft) if last else _redraft
    return step(board, unit)


def _deps_stage(board: Board, unit: str) -> tuple[str, str | None]:
    deps = [board.states.get(d) for d in board.plan["deps"][unit]]
    if any(s in STOP_STATES for s in deps):
        return "blocked", None
    return ("handed-off", "writer") if all(s == "reviewed" for s in deps) else ("handed-off", None)


def _written(board: Board, unit: str) -> tuple[str, str | None]:
    return "written", "reviewer"


def _review_stage(board: Board, unit: str) -> tuple[str, str | None]:
    review = app_roles.read_doc(board.t.k / "units" / unit / "review.json", board.t.k)
    if isinstance(review, dict) and review.get("verdict") == "pass":
        return "reviewed", None
    return ("failed", None) if board.rounds(unit) >= MAX_REVIEWS else ("review-failed", "reviewer")


CLEAN_STEPS = {("writer", "done"): _written, ("writer", "error"): _deps_stage,
               ("reviewer", "done"): _review_stage, ("reviewer", "error"): _written}


def clean_stage(board: Board, unit: str) -> tuple[str, str | None]:
    if board.contract != "recorded":
        return "handed-off", None
    last = board.last(unit, ("writer", "reviewer"))
    step = CLEAN_STEPS.get((last["role"], last["state"]), _deps_stage) if last else _deps_stage
    return step(board, unit)


def _has_incident(t: Task, unit: str) -> bool:
    folder = t.c / "units" / unit / "incidents"
    return folder.exists() and (folder.is_symlink() or any(folder.iterdir()))


def scaffold_stage(board: Board, unit: str) -> tuple[str, str | None]:
    return clean_stage(board, unit) if board.contract == "recorded" else ("pending", None)


def _stage_of(board: Board, unit: str):
    if unit == app_roles.SCAFFOLD:
        return scaffold_stage
    return clean_stage if unit in board.handed else draft_stage


def unit_stage(board: Board, unit: str) -> tuple[str, str | None]:
    if _has_incident(board.t, unit):
        return "incident", None
    running = board.running(unit)
    if running:
        return f"{running[-1]['role']}-running", None
    return _stage_of(board, unit)(board, unit)


def unit_action(board: Board, unit: str, step: str) -> dict:
    t, wave = board.t, board.plan["wave"][unit]
    if step == "handoff":
        draft = t.d / "drafts" / unit / "spec.json"
        return action("handoff", unit, wave, ["handoff", "--task", str(t.c), str(draft)])
    return spawn_action(t, step, unit, wave)


def _row(board: Board, unit: str, state_: str) -> dict:
    return {"unit": unit, "wave": board.plan["wave"][unit], "depends_on": board.plan["deps"][unit], "state": state_}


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


def _consumed_plans(t: Task) -> set[str]:
    runs = t.c / "runs"
    docs = (app_roles.read_doc(p, runs) for p in sorted(runs.glob("r-*/run.json")))
    return {d["plan"] for d in docs if isinstance(d, dict) and isinstance(d.get("plan"), str)}


def _observed_runs(workers: list[dict]) -> list[str]:
    observers = [w for w in workers if w["role"] == "observer"]
    busy = {w["run_id"] for w in observers if w["state"] == "running"}
    return sorted({w["run_id"] for w in observers if w["state"] == "done"} - busy)


def _plan_pending(t: Task, run: str, used: set[str]) -> bool:
    plan = t.c / "runs" / f"{run}.json"
    return plan.is_file() and not plan.is_symlink() and f"runs/{plan.name}" not in used


def _observe_step(t: Task, run: str) -> dict:
    plan = t.c / "runs" / f"{run}.json"
    return action("observe-run", None, None, ["observe-run", "--task", str(t.c), "--plan", str(plan)], "operator")


def observer_actions(t: Task, workers: list[dict]) -> list[dict]:
    used = _consumed_plans(t)
    return [_observe_step(t, run) for run in _observed_runs(workers) if _plan_pending(t, run, used)]


def gate_state(t: Task) -> tuple[str, dict | None]:
    try:
        return "approved", gate1.require_gate1_approved(t)
    except TaskError:
        return GATE_STATES.get(t.manifest.get("gate1"), "not-approved"), None


def gate_actions(t: Task, gate: str) -> list[dict]:
    if gate != "awaiting":
        return []
    return [action("gate1", None, None, ["gate1", "--task", str(t.c), "--decision", "<decision.json>"], "operator")]


def _halting(path: Path, root: Path) -> bool:
    doc = app_roles.read_doc(path, root)
    checks = doc.get("checks") if isinstance(doc, dict) else None
    return not isinstance(checks, list) or app_domain.CHECK in checks


def halted(t: Task) -> bool:
    folder = t.c / "contaminated" / "incidents"
    paths = sorted(folder.glob("*.json")) if folder.is_dir() else []
    return any(_halting(p, folder) for p in paths)


def _active(w: dict) -> dict:
    return {"id": w["id"], "role": w["role"], "unit": w.get("unit"), "run_id": w.get("run_id"),
            "worker": w.get("worker")}


def _unit_report(t: Task, decision: dict | None, workers: list[dict]) -> tuple[dict, list[dict]]:
    if decision is None:
        return NO_UNITS, []
    plan = app_roles.plan(t, decision)
    contract = app_roles.contract_state(t, plan["units"])
    board = Board(t, plan, workers, app_roles.handed_off(t), contract, _rejected(t))
    rows, steps = walk(board)
    return {"contract": contract, "waves": plan["waves"], "units": rows}, contract_actions(board) + steps


def _assemble(t: Task, gate: str, workers: list[dict], units: dict, steps: list[dict]) -> dict:
    stop = halted(t)
    return {"task": str(t.c), "gate1": gate, "halted": stop, **units,
            "active": [_active(w) for w in workers if w["state"] == "running"], "next": [] if stop else steps}


def report(t: Task) -> dict:
    gate, decision = gate_state(t)
    workers = app_roles.workers(t)
    units, steps = _unit_report(t, decision, workers)
    steps = observer_actions(t, workers) + gate_actions(t, gate) + steps
    return _assemble(t, gate, workers, units, steps)


def run(args) -> int:
    print(json.dumps(report(state.load(args.task)), indent=2))
    return 0
