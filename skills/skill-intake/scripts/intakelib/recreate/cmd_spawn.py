from __future__ import annotations

import json
import sys

from ..roles import RoleError
from . import app_roles, cmd_brief, state

HELP = "brief + domain snapshot + horch spawn of 1 role worker for 1 unit or 1 observer run (fleet mode)"


def add_arguments(p) -> None:
    cmd_brief.add_arguments(p)


def run(args) -> int:
    try:
        out = app_roles.spawn(state.load(args.task), cmd_brief.claim(args))
    except RoleError as e:
        print(f"recreate: {e}", file=sys.stderr)
        return e.code
    print(json.dumps(out, indent=2))
    print(f"spawned {out['worker'] or 'a worker'} for {out['id']}; end the turn and wait for its DONE line",
          file=sys.stderr)
    return 0
