from __future__ import annotations

import json
import sys

from .. import evidence
from ..scan import Finding, passed
from ..task import Task, TaskError, is_within, resolve
from . import app_scan

HELP = "leakage-scan unit drafts in D or clean artifacts in K before they reach a clean role"


def add_arguments(parser) -> None:
    parser.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")
    parser.add_argument("paths", nargs="+", help="files in the drafts or clean side root")


def _target(t: Task, raw: str):
    path = resolve(raw)
    if is_within(path, t.c) or not (is_within(path, t.d) or is_within(path, t.k)):
        raise TaskError(f"recreate scan checks files in the drafts or clean side root only: {path}")
    return path


def _findings(t: Task, path) -> list[Finding]:
    try:
        return app_scan.scan_unit_artifact(path, t)
    except app_scan.ArtifactError as e:
        return [Finding("malformed", str(e), "block")]


def scan_one(t: Task, raw: str) -> dict:
    path = _target(t, raw)
    findings = _findings(t, path)
    rows = [{"check": f.check, "severity": f.severity, "detail": evidence.escape(f.detail)} for f in findings]
    return {"path": str(path), "passed": passed(findings), "findings": rows}


def run(args) -> int:
    t = app_scan.load_task(args.task)
    results = [scan_one(t, raw) for raw in args.paths]
    for r in results:
        print(f"{evidence.escape(r['path'])}: {'clean' if r['passed'] else 'LEAK'}", file=sys.stderr)
    print(json.dumps({"results": results}, indent=2, ensure_ascii=True))
    return 0 if all(r["passed"] for r in results) else 1
