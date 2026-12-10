from __future__ import annotations

import json
import sys

from .. import task
from ..acquire import Refused
from ..task import TaskError
from . import app_scan, app_triage, apple_bundle, authority, state

HELP = "read the Apple app bundles of the quarantine without running them: property lists, strings, Mach-O names"
RECORD = "apple-bundle.json"


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--bundle", action="append", default=[], metavar="PATH",
                   help="the quarantine path of 1 .app folder or .ipa file; repeat it; the default is every bundle")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _inventory(t: task.Task) -> list[dict]:
    raw = authority.check(t, t.c / "inventory.json")
    try:
        doc = app_scan.parse_json(raw, "inventory.json")
    except app_scan.ArtifactError as e:
        raise TaskError(f"refused: {e}") from None
    if not isinstance(doc, dict) or not isinstance(doc.get("files"), list):
        raise TaskError("refused: inventory.json holds no file list")
    return doc["files"]


def _read(t: task.Task, wanted: list[str]) -> dict:
    try:
        doc = apple_bundle.read_all(t.c / "quarantine" / "src", _inventory(t), wanted)
    except (apple_bundle.SourceChanged, apple_bundle.BundleRefused) as e:
        raise TaskError(f"refused: {e}") from None
    return {"task_id": t.id, **doc}


def _report(path, doc: dict, full: bool) -> None:
    s = doc["summary"]
    print(json.dumps(doc, indent=2, sort_keys=True) if full else json.dumps({"artifact": str(path), **s}))
    print(f"recreate apple-bundle: {s['bundles']} bundles, {s['read']} read, {s['unknowns']} unknowns",
          file=sys.stderr)


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    path = t.c / RECORD
    try:
        state.validate(path, doc, "apple-bundle")
    except state.SchemaFailure as e:
        print(f"recreate apple-bundle: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, path, doc)
    _report(path, doc, full)
    return 0


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = app_triage.trust_manifest(state.load(args.task))
        try:
            doc = _read(t, args.bundle)
        except Refused as e:
            print(f"recreate apple-bundle: refused: {e}", file=sys.stderr)
            return 3
        return _publish(t, doc, args.json)
