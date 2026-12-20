from __future__ import annotations

import hashlib
import json
import sys

from .. import task
from ..task import TaskError
from . import app_scan, app_triage, authority, capabilities, electron_app, state

HELP = "read an Electron app in the quarantine without running it: archive, package, entry, preloads, pages, IPC, fuses"
RECORD = "electron.json"
NOT_FOUND = 3


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full record, not the summary")


def _inventory(t: task.Task) -> tuple[dict, str]:
    path = t.c / "inventory.json"
    if not path.is_file():
        raise TaskError(f"no {path.name} in {path.parent}; run recreate acquire first")
    body = authority.check(t, path)
    try:
        doc = json.loads(body)
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise TaskError(f"refused: {path.name} is not readable ({e})") from None
    return doc, hashlib.sha256(body).hexdigest()


def _analysis(t: task.Task) -> dict:
    inventory, digest = _inventory(t)
    try:
        found = electron_app.analyze(t.c / "quarantine" / "src", inventory["files"])
    except electron_app.SourceChanged as e:
        raise TaskError(f"refused: {e}") from None
    return {"schema_version": 1, "task_id": t.id, "inventory_sha256": digest,
            "summary": electron_app.summary(found), **found}


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    try:
        state.validate(t.c / RECORD, doc, "electron")
    except state.SchemaFailure as e:
        print(f"recreate electron: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, t.c / RECORD, doc)
    _report(t, doc, full)
    return 0


def _report(t: task.Task, doc: dict, full: bool) -> None:
    s = doc["summary"]
    print(json.dumps(doc, indent=2, sort_keys=True) if full
          else capabilities.brief({"artifact": str(t.c / RECORD), **s}))
    print(f"recreate electron: {s['apps']} apps, {s['channels']} channels ({s['paired']} paired), "
          f"{s['wires']} fuse wires, {s['unknowns']} unknowns", file=sys.stderr)


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = app_triage.trust_manifest(state.load(args.task))
        doc = _analysis(t)
        if not electron_app.found(doc):
            print("recreate electron: no Electron app and no fuse wire in the quarantine", file=sys.stderr)
            return NOT_FOUND
        return _publish(t, doc, args.json)
