from __future__ import annotations

import hashlib
import json
import os
import sys
from pathlib import Path
from typing import Callable

from .. import schema, task
from ..task import TaskError
from . import app_roles, app_scan, authority, capabilities, gate1, gate2, obligations, state

HELP = "derive the required claims from the evidence and show which unit owns and closes each one"
RECORD = "obligations.json"
CLAIMS = "claims.json"
SCHEMA = "obligations"
OPEN_EXIT = 3


def add_arguments(p) -> None:
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    p.add_argument("--json", action="store_true", help="print the full ledger, not the summary")


def _sha256(body: bytes) -> str:
    return hashlib.sha256(body).hexdigest()


def _capability_list(t: task.Task, inputs: list[dict]) -> dict:
    path = t.c / "capabilities.json"
    if not os.path.lexists(path):
        raise TaskError(f"no capabilities.json in {t.c}; run recreate capabilities first")
    found = authority.trusted(t, path)
    try:
        app_scan.require_shallow(found.doc)
    except ValueError as e:
        raise TaskError(f"refused: C/capabilities.json: {e}") from None
    inputs.append({"path": obligations.CAPABILITIES, "sha256": found.sha256})
    return found.doc


def _evidence_paths(t: task.Task, ledger: obligations.Ledger) -> list[str]:
    found = [rel for rel in authority.recorded(t) if obligations.EVIDENCE_RECORD.fullmatch(rel)]
    extra = len(found) - obligations.MAX_RECORDS
    if extra > 0:
        ledger.over(f"{extra} more evidence record(s) are not read; the ledger stays open")
    return found[:obligations.MAX_RECORDS]


def _oversize(path: Path) -> bool:
    try:
        return os.lstat(path).st_size > obligations.MAX_EVIDENCE_BYTES
    except OSError:
        return False


def _problem(t: task.Task, rel: str, kind: str, doc) -> str | None:
    errors = schema.validate(doc, state.load_schema(obligations.RECORD_SCHEMAS[kind]))
    if errors:
        return f"the record fails {obligations.RECORD_SCHEMAS[kind]}.schema.json: {errors[0]}"
    return "the record names another task" if doc["task_id"] != t.id else None


def _parsed(t: task.Task, rel: str, kind: str, body: bytes) -> tuple[dict | None, str | None]:
    try:
        doc = app_scan.parse_json(body, Path(rel).name)
    except app_scan.ArtifactError as e:
        return None, str(e)
    problem = _problem(t, rel, kind, doc)
    return (None, problem) if problem else (doc, None)


def _evidence(t: task.Task, ledger: obligations.Ledger, rel: str, inputs: list[dict], named: dict) -> None:
    path = t.c / rel[len("C/"):]
    if _oversize(path):
        ledger.unknown(rel, f"the record is over the limit of {obligations.MAX_EVIDENCE_BYTES} bytes; it is not read")
        return
    body = authority.check(t, path)
    inputs.append({"path": rel, "sha256": _sha256(body)})
    kind = obligations.EVIDENCE_RECORD.fullmatch(rel).group(2)
    doc, problem = _parsed(t, rel, kind, body)
    if problem:
        ledger.unknown(rel, problem)
    else:
        obligations.DERIVE[kind](ledger, rel, doc, named)


def _derive(t: task.Task, inputs: list[dict]) -> obligations.Ledger:
    ledger = obligations.Ledger()
    caps = _capability_list(t, inputs)
    obligations.capability_obligations(ledger, caps)
    listed = caps.get("capabilities")
    named = obligations.capability_files(listed if isinstance(listed, list) else [])
    for rel in _evidence_paths(t, ledger):
        _evidence(t, ledger, rel, inputs, named)
    obligations.settle(ledger)
    return ledger


def _spec(t: task.Task, item: dict) -> tuple[bytes, dict]:
    name = item.get("file")
    if not isinstance(name, str):
        raise TaskError(f"refused: the package item of unit {item['unit_id']} names no spec file")
    body = authority.check(t, t.k / "handoff" / name)
    if _sha256(body) != item.get("sha256"):
        raise TaskError(f"refused: the handed-off spec of unit {item['unit_id']} changed after handoff")
    return body, app_scan.parse_json(body, "spec.json")


def _spec_ids(spec: dict) -> frozenset[str]:
    rows = [*(spec.get("behaviors") or []), *(spec.get("scenarios") or [])]
    ids = (r.get("behavior_id") or r.get("scenario_id") for r in rows if isinstance(r, dict))
    return frozenset(i for i in ids if isinstance(i, str))


def _claims_schema() -> dict:
    doc = state.load_schema(SCHEMA)
    return {**doc["$defs"]["claims"], "$defs": doc["$defs"]}


def _claims_doc(t: task.Task, unit: str, path: Path) -> tuple[bytes, dict]:
    body = app_roles.read_plain(path, t.d, obligations.MAX_CLAIMS_BYTES)
    doc = app_scan.parse_json(body, CLAIMS)
    errors = schema.validate(doc, _claims_schema())
    if errors:
        raise app_scan.ArtifactError(f"{CLAIMS} fails the claims rule of {SCHEMA}.schema.json: {errors[0]}")
    if doc["unit"] != unit:
        raise app_scan.ArtifactError(f"{CLAIMS} names unit {doc['unit']}")
    return body, doc


def _unit_claims(t: task.Task, item: dict, problems: list[str]) -> obligations.UnitClaims | None:
    unit = item["unit_id"]
    path = t.d / "drafts" / unit / CLAIMS
    if not os.path.lexists(path):
        return None
    spec_body, spec = _spec(t, item)
    try:
        body, doc = _claims_doc(t, unit, path)
    except app_scan.ArtifactError as e:
        problems.append(f"unit {unit}: D/drafts/{unit}/{CLAIMS} is refused ({e}); its claims are not used")
        return None
    return obligations.UnitClaims(unit, _spec_ids(spec), _sha256(spec_body), _sha256(body), doc["claims"])


def _verifier(t: task.Task, passes: gate2.Passes) -> Callable[[str], str | None]:
    def current(unit: str) -> str | None:
        if not passes.current(unit):
            return None
        return _sha256(authority.check(t, t.c / "units" / unit / gate2.RECORD))
    return current


def _owners(t: task.Task, problems: list[str]) -> tuple[list[obligations.UnitClaims], Callable[[str], str | None]]:
    items = [i for i in gate2.package_items(t).values() if isinstance(i.get("unit_id"), str)]
    if not items:
        return [], lambda unit: None
    passes = gate2.Passes(t, app_roles.plan(t, gate1.require_gate1_approved(t))["deps"])
    found = (_unit_claims(t, item, problems) for item in sorted(items, key=lambda i: i["unit_id"]))
    return [owner for owner in found if owner], _verifier(t, passes)


def build(t: task.Task) -> dict:
    inputs: list[dict] = []
    problems: list[str] = []
    ledger = _derive(t, inputs)
    owners, current = _owners(t, problems)
    obligations.apply_claims(ledger, owners, problems)
    doc = obligations.ledger_doc(ledger, problems, current)
    return {"schema_version": 1, "task_id": t.id, "created": task.now(), "inputs": inputs, **doc}


def _brief(t: task.Task, doc: dict) -> str:
    return capabilities.brief({"artifact": str(t.c / RECORD), "complete": doc["complete"], **doc["summary"]})


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    try:
        state.validate(t.c / RECORD, doc, SCHEMA)
    except state.SchemaFailure as e:
        print(f"recreate obligations: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, t.c / RECORD, doc)
    print(json.dumps(doc, indent=2, sort_keys=True) if full else _brief(t, doc))
    s = doc["summary"]
    print(f"recreate obligations: {s['obligations']} obligations, {s['closed']} closed, {s['uncovered']} uncovered, "
          f"{s['unknowns']} unknowns, {s['problems']} problems; the ledger is "
          f"{'complete' if doc['complete'] else 'open'}", file=sys.stderr)
    return 0 if doc["complete"] else OPEN_EXIT


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        return _publish(t, build(t), args.json)
