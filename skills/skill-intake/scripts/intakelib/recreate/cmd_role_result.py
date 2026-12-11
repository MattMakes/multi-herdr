from __future__ import annotations

import json
import sys

from ..roles import RoleError
from . import app_roles

HELP = "check a role's status file, its unit report and its scoped domain snapshot"


def add_arguments(p) -> None:
    p.add_argument("status_file", help="the status file that the role named in its DONE line")


def run(args) -> int:
    try:
        out = app_roles.role_result(args.status_file)
    except RoleError as e:
        print(f"recreate: {e}", file=sys.stderr)
        return e.code
    print(json.dumps(out, indent=2, ensure_ascii=True))
    return 0
