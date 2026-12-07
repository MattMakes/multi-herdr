from __future__ import annotations

import json
import sys

from .. import evidence
from ..scan import Finding, passed
from ..task import TaskError, is_within, resolve
from . import app_scan

HELP = "leakage-scan unit drafts in D or clean artifacts in K before they reach a clean role"


def add_arguments(parser) -> None:
    parser.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")
    parser.add_argument("paths", nargs="+", help="files in the drafts or clean side root")


def run(args) -> int:
    t = app_scan.load_task(args.task)
    results, bad = [], 0
    for raw in args.paths:
        path = resolve(raw)
        if is_within(path, t.c) or not (is_within(path, t.d) or is_within(path, t.k)):
            raise TaskError(f"recreate scan checks files in the drafts or clean side root only: {path}")
        try:
            findings = app_scan.scan_unit_artifact(path, t)
        except app_scan.ArtifactError as e:
            findings = [Finding("malformed", str(e), "block")]
        ok = passed(findings)
        results.append({"path": str(path), "passed": ok, "findings": [
            {"check": f.check, "severity": f.severity, "detail": evidence.escape(f.detail)} for f in findings]})
        print(f"{evidence.escape(str(path))}: {'clean' if ok else 'LEAK'}", file=sys.stderr)
        bad += not ok
    print(json.dumps({"results": results}, indent=2, ensure_ascii=True))
    return 1 if bad else 0
