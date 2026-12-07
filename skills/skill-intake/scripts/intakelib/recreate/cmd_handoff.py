from __future__ import annotations

import json
import sys

from .. import evidence
from . import app_handoff, app_scan

HELP = "move sanitizer-approved unit specs of build capabilities from D/drafts/<unit>/ to K/handoff/<unit>/"


def add_arguments(parser) -> None:
    parser.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")
    parser.add_argument("drafts", nargs="+", help="draft files, each in D/drafts/<unit>/")


def run(args) -> int:
    t = app_scan.load_task(args.task)
    done, failures = app_handoff.handoff(t, args.drafts)
    context = t.k / "context.json"
    print(json.dumps({"handed_off": done, "rejected": [evidence.escape(f) for f in failures],
                      "package": str(t.k / "handoff" / "package.json"),
                      "context": str(context) if context.is_file() else None}, indent=2, ensure_ascii=True))
    for unit in done:
        print(f"handed off {unit}", file=sys.stderr)
    for f in failures:
        print(f"REJECTED {evidence.escape(f)}", file=sys.stderr)
    return 1 if failures else 0
