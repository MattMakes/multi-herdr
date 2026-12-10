from __future__ import annotations

import json
import sys

from .. import task
from ..acquire import Caps
from ..task import TaskError
from . import acquire_app, authority, state, unpack

HELP = "list the nested packages of the quarantine with a SHA-256 for each member, and extract them on request"
RECORD = "unpack.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--extract", action="store_true",
                   help="keep the members of each read package in C/quarantine/unpack/<id>/, read-only")
    p.add_argument("--max-depth", type=int, default=unpack.DEFAULT_DEPTH,
                   help=f"the deepest package level to open, 1 to {unpack.MAX_DEPTH}")
    p.add_argument("--max-total-bytes", type=int, default=acquire_app.APP_CAPS.total_bytes,
                   help="the total size of all members of the run")
    p.add_argument("--max-files", type=int, default=acquire_app.APP_CAPS.files,
                   help="the member count of the run")


def _caps(args) -> Caps:
    if not 1 <= args.max_depth <= unpack.MAX_DEPTH:
        raise TaskError(f"--max-depth must be 1 to {unpack.MAX_DEPTH}")
    if args.max_total_bytes < 1 or args.max_files < 1:
        raise TaskError("--max-total-bytes and --max-files must be 1 or more")
    base = acquire_app.APP_CAPS
    return Caps(total_bytes=args.max_total_bytes, files=args.max_files, file_bytes=base.file_bytes, depth=base.depth)


def _inventory(t: task.Task) -> list[dict]:
    path = t.c / "inventory.json"
    if not path.is_file():
        raise TaskError(f"no inventory.json in {t.c}; run recreate acquire first")
    return json.loads(authority.check(t, path))["files"]


def _publish(t: task.Task, doc: dict) -> int:
    try:
        state.validate(t.c / RECORD, doc, "unpack")
    except state.SchemaFailure as e:
        print(f"recreate unpack: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, t.c / RECORD, doc)
    _report(t, doc["summary"])
    return 3 if doc["summary"]["refused"] else 0


def _report(t: task.Task, s: dict) -> None:
    print(json.dumps({"artifact": str(t.c / RECORD), **s}, indent=2, sort_keys=True))
    print(f"recreate unpack: {s['containers']} packages, {s['members']} members, {s['refused']} refused, "
          f"{s['contradictions']} digest contradictions", file=sys.stderr)


def run(args) -> int:
    caps = _caps(args)
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        doc = unpack.build(t, _inventory(t), caps, args.max_depth, args.extract)
        return _publish(t, doc)
