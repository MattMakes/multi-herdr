from __future__ import annotations

import json
import os
import shlex
import sys

from .. import task
from . import app_triage, gate1, state

HELP = "record the operator's GATE 1 decision, or check that GATE 1 is approved"
EXIT = {gate1.APPROVED: 0, gate1.STOPPED: 4}


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task dir that acquire printed")
    action = p.add_mutually_exclusive_group(required=True)
    action.add_argument("--decision", help="the operator's GATE 1 decision file (JSON)")
    action.add_argument("--check", action="store_true", help="exit 0 only when GATE 1 is approved")


def _summary(status: str, decision: dict) -> str:
    return json.dumps({"gate1": status, "decision": app_triage.DECISION, **gate1.groups(decision),
                       "target_language": decision.get("target_language"),
                       "destination_path": decision.get("destination_path")})


def _operator_command(args) -> str:
    return (f"recreate gate1 --task {shlex.quote(str(task.resolve(args.task)))} "
            f"--decision {shlex.quote(str(task.resolve(args.decision)))}")


def _refuse_in_fleet_pane(args) -> None:
    if any(os.environ.get(name) for name in task.FLEET_VARS):
        raise gate1.Gate1Refused("only the operator records the GATE 1 decision, and this command runs in a fleet "
                                 "pane. The operator runs this command in a terminal outside the fleet: "
                                 f"{_operator_command(args)}")


def _act(args) -> tuple[str, dict]:
    if not args.check:
        _refuse_in_fleet_pane(args)
    if args.check:
        return gate1.APPROVED, gate1.require_gate1_approved(state.load(args.task))
    decision = gate1.decide(state.locate(args.task), gate1.read_decision(args.decision))
    return gate1.APPROVED if decision["proceed"] else gate1.STOPPED, decision


def run(args) -> int:
    try:
        status, decision = _act(args)
    except task.TaskError as e:
        print(f"recreate gate1: refused: {e}", file=sys.stderr)
        return 2
    print(_summary(status, decision))
    print(f"recreate gate1: GATE 1 {status}", file=sys.stderr)
    return EXIT[status]
