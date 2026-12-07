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


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")


def action(t: Task, step: str, unit: str | None, wave: int | None, argv: list[str],
           actor: str = "controller") -> dict:
    return {"actor": actor, "step": step, "unit": unit, "wave": wave, "argv": ["recreate", *argv]}


def spawn_action(t: Task, role: str, unit: str | None, wave: int | None) -> dict:
    flags = ["--unit", unit] if unit else []
    return action(t, f"spawn-{role}", unit, wave, ["spawn", role, "--task", str(t.c), *flags])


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


def _rejected(t: Task) -> set[str]:
    folder = t.d / "quarantine-cr"
    found = set()
    for path in sorted(folder.iterdir()) if folder.is_dir() and not folder.is_symlink() else []:
        try:
            found.add(app_roles.sha256(app_roles.read_plain(path, folder)))
        except app_scan.ArtifactError:
            continue
    return found


def _approved(board: Board, draft: bytes | None) -> bool:
    if draft is None or app_roles.sha256(draft) in board.rejected:
        return False
    try:
        spec = app_scan.parse_json(draft, "spec.json")
    except app_scan.ArtifactError:
        return False
    review = spec.get("review") if isinstance(spec, dict) else None
    return isinstance(review, dict) and review.get("status") == "approved"


def draft_stage(board: Board, unit: str) -> tuple[str, str | None]:
    last = board.last(unit, ("analyst", "sanitizer"))
    if last is None or (last["role"] == "analyst" and last["state"] != "done"):
        return "pending", "analyst"
    draft = _draft(board.t, unit)
    if last["role"] == "analyst":
        return ("drafted", "sanitizer") if draft is not None else ("pending", "analyst")
    if last["state"] != "done":
        return "drafted", "sanitizer"
    return ("approved", "handoff") if _approved(board, draft) else ("rejected", "analyst")


def _deps_stage(board: Board, unit: str) -> tuple[str, str | None]:
    deps = [board.states.get(d) for d in board.plan["deps"][unit]]
    if any(s in STOP_STATES for s in deps):
        return "blocked", None
    return ("handed-off", "writer") if all(s == "reviewed" for s in deps) else ("handed-off", None)


def _review_stage(board: Board, unit: str) -> tuple[str, str | None]:
    review = app_roles.read_doc(board.t.k / "units" / unit / "review.json", board.t.k)
    if isinstance(review, dict) and review.get("verdict") == "pass":
        return "reviewed", None
    return ("failed", None) if board.rounds(unit) >= MAX_REVIEWS else ("review-failed", "reviewer")


def clean_stage(board: Board, unit: str) -> tuple[str, str | None]:
    if board.contract != "recorded":
        return "handed-off", None
    last = board.last(unit, ("writer", "reviewer"))
    if last is None or (last["role"] == "writer" and last["state"] != "done"):
        return _deps_stage(board, unit)
    if last["role"] == "writer" or last["state"] != "done":
        return "written", "reviewer"
    return _review_stage(board, unit)


def _has_incident(t: Task, unit: str) -> bool:
    folder = t.c / "units" / unit / "incidents"
    return folder.exists() and (folder.is_symlink() or any(folder.iterdir()))


def unit_stage(board: Board, unit: str) -> tuple[str, str | None]:
    if _has_incident(board.t, unit):
        return "incident", None
    running = board.running(unit)
    if running:
        return f"{running[-1]['role']}-running", None
    return clean_stage(board, unit) if unit in board.handed else draft_stage(board, unit)


def unit_action(board: Board, unit: str, step: str) -> dict:
    t, wave = board.t, board.plan["wave"][unit]
    if step == "handoff":
        draft = t.d / "drafts" / unit / "spec.json"
        return action(t, "handoff", unit, wave, ["handoff", "--task", str(t.c), str(draft)])
    return spawn_action(t, step, unit, wave)


def walk(board: Board) -> tuple[list[dict], list[dict]]:
    rows, steps = [], []
    for unit in (u for wave in board.plan["waves"] for u in wave):
        state_, step = unit_stage(board, unit)
        board.states[unit] = state_
        rows.append({"unit": unit, "wave": board.plan["wave"][unit], "depends_on": board.plan["deps"][unit],
                     "state": state_})
        steps += [unit_action(board, unit, step)] if step else []
    return rows, steps


def contract_actions(board: Board) -> list[dict]:
    t, units = board.t, board.plan["units"]
    if board.contract == "recorded" or not units or not set(units) <= board.handed:
        return []
    if any(w["state"] == "running" for w in board.workers if w["role"] == "writer" and w.get("unit") is None):
        return []
    last = board.last(None, ("writer",))
    if board.contract == "written" and (last is None or last["state"] == "done"):
        return [action(t, "contract", None, None, ["contract", "--task", str(t.c)])]
    return [spawn_action(t, "writer", None, None)]


def _consumed_plans(t: Task) -> set[str]:
    runs = t.c / "runs"
    docs = (app_roles.read_doc(p, runs) for p in sorted(runs.glob("r-*/run.json")))
    return {d["plan"] for d in docs if isinstance(d, dict) and isinstance(d.get("plan"), str)}


def observer_actions(t: Task, workers: list[dict]) -> list[dict]:
    observers = [w for w in workers if w["role"] == "observer"]
    busy = {w["run_id"] for w in observers if w["state"] == "running"}
    runs = sorted({w["run_id"] for w in observers if w["state"] == "done"} - busy)
    used = _consumed_plans(t)
    plans = [t.c / "runs" / f"{r}.json" for r in runs]
    return [action(t, "observe-run", None, None, ["observe-run", "--task", str(t.c), "--plan", str(p)], "operator")
            for p in plans if p.is_file() and not p.is_symlink() and f"runs/{p.name}" not in used]


def gate_state(t: Task) -> tuple[str, dict | None]:
    try:
        return "approved", gate1.require_gate1_approved(t)
    except TaskError:
        return GATE_STATES.get(t.manifest.get("gate1"), "not-approved"), None


def gate_actions(t: Task, gate: str) -> list[dict]:
    if gate != "awaiting":
        return []
    return [action(t, "gate1", None, None, ["gate1", "--task", str(t.c), "--decision", "<decision.json>"], "operator")]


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


def _unit_report(t: Task, decision: dict, workers: list[dict]) -> tuple[dict, list[dict]]:
    plan = app_roles.plan(t, decision)
    contract = app_roles.contract_state(t, plan["units"])
    board = Board(t, plan, workers, app_roles.handed_off(t), contract, _rejected(t))
    rows, steps = walk(board)
    return {"contract": contract, "waves": plan["waves"], "units": rows}, contract_actions(board) + steps


def report(t: Task) -> dict:
    gate, decision = gate_state(t)
    workers = app_roles.workers(t)
    out = {"task": str(t.c), "gate1": gate, "halted": halted(t), "contract": None, "waves": [], "units": [],
           "active": [_active(w) for w in workers if w["state"] == "running"]}
    steps = observer_actions(t, workers) + gate_actions(t, gate)
    if decision is not None:
        units, unit_steps = _unit_report(t, decision, workers)
        out.update(units)
        steps += unit_steps
    out["next"] = [] if out["halted"] else steps
    return out


def run(args) -> int:
    print(json.dumps(report(state.load(args.task)), indent=2))
    return 0
