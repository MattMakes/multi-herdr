from __future__ import annotations

import json
import sys

from .. import task
from . import acquire_app, capabilities, state

HELP = "build the capability list C/capabilities.json from an acquired task (every decision is pending)"
PHASES = ("acquired", "capabilities")


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the task_dir that recreate acquire printed")
    p.add_argument("--max-read-bytes", type=int, default=acquire_app.READ_CAP)


def run(args) -> int:
    if args.max_read_bytes < 1:
        print("recreate capabilities: --max-read-bytes must be 1 or more", file=sys.stderr)
        return 2
    t = state.load(args.task)
    state.require_phase(t, PHASES, "run recreate acquire first")
    inv = task.read_json(t.c / "inventory.json")
    assets = task.read_json(t.c / "asset-manifest.json")
    result = capabilities.build(t.id, t.c / "quarantine" / "src", inv, assets, args.max_read_bytes)
    try:
        state.write_valid(t.c / "capabilities.json", result, "capability-list")
    except state.SchemaFailure as e:
        print(f"recreate capabilities: internal error: {e}", file=sys.stderr)
        return 1
    task.set_phase(t, "capabilities")
    caps = result["capabilities"]
    print(f"recreate capabilities: {len(caps)} capabilities, {len(result['unknowns'])} global unknowns, "
          f"every decision pending; wrote {t.c / 'capabilities.json'}", file=sys.stderr)
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0
