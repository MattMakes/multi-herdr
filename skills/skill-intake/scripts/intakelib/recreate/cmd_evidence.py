from __future__ import annotations

import json
import sys
from pathlib import Path

from . import evidence, state

HELP = "check the basis and the evidence ids of each behavior and write C/evidence.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _summary(path: Path, doc: dict) -> dict:
    return {"artifact": str(path), "counts": doc["counts"], "ids": doc["ids"], "problems": len(doc["problems"]),
            "no_evidence": len(doc["no_evidence"])}


def _publish(path: Path, doc: dict, full: bool) -> int:
    print(json.dumps(doc if full else _summary(path, doc), indent=2, sort_keys=True))
    print(f"recreate evidence: {len(doc['behaviors'])} behaviors, {len(doc['no_evidence'])} with no evidence, "
          f"{len(doc['problems'])} problems", file=sys.stderr)
    return 1 if doc["problems"] else 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        doc = evidence.assess(t)
        path = evidence.write(t, doc)
    return _publish(path, doc, args.json)
