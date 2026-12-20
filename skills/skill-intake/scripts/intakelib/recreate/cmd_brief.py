from __future__ import annotations

import json
import sys

from ..roles import RoleError
from . import app_roles, state

HELP = "write a role brief from its fixed template, for 1 unit or 1 observer run"


def add_arguments(p) -> None:
    p.add_argument("role", choices=app_roles.ROLES)
    p.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")
    p.add_argument("--unit", help="a unit: a capability marked build at GATE 1")
    p.add_argument("--run-id", help="the observer only: a plain id for 1 observation run")
    p.add_argument("--fix", action="store_true", help="a unit writer only: a fix brief for K/units/<unit>/fixes.json")


def claim(args) -> app_roles.Claim:
    return app_roles.Claim(args.role, args.unit, args.run_id, args.fix)


def run(args) -> int:
    try:
        out = app_roles.brief(state.load(args.task), claim(args))
    except RoleError as e:
        print(f"recreate: {e}", file=sys.stderr)
        return e.code
    print(json.dumps(out, indent=2))
    return 0
