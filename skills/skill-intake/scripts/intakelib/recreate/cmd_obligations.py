from __future__ import annotations

import hashlib
import json
import os
import sys
from pathlib import Path
from typing import Callable, NamedTuple

from .. import schema, task
from ..task import TaskError
from . import app_roles, app_scan, authority, capabilities, gate1, gate2, obligations, state

HELP = "derive the required claims from the evidence and show which unit owns and closes each one"
RECORD = "obligations.json"
CLAIMS = "claims.json"
SCHEMA = "obligations"
OPEN_EXIT = 3


class Unusable(Exception):
    pass


class Run(NamedTuple):
    t: task.Task
    ledger: obligations.Ledger
    inputs: list[dict]
    named: dict[str, list[str]]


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


def _kind(rel: str) -> str:
    return obligations.EVIDENCE_RECORD.fullmatch(rel).group(2)


def _checked(t: task.Task, kind: str, doc) -> dict:
    name = obligations.RECORD_SCHEMAS[kind]
    errors = schema.validate(doc, state.load_schema(name))
    if errors:
        raise Unusable(f"the record fails {name}.schema.json: {errors[0]}")
    if doc["task_id"] != t.id:
        raise Unusable("the record names another task")
    return doc


def _parsed(t: task.Task, rel: str, kind: str, body: bytes) -> dict:
    try:
        doc = app_scan.parse_json(body, Path(rel).name)
    except app_scan.ArtifactError as e:
        raise Unusable(str(e)) from None
    return _checked(t, kind, doc)


def _read_evidence(run: Run, rel: str, body: bytes) -> None:
    run.inputs.append({"path": rel, "sha256": _sha256(body)})
    kind = _kind(rel)
    try:
        obligations.DERIVE[kind](run.ledger, rel, _parsed(run.t, rel, kind, body), run.named)
    except Unusable as e:
        run.ledger.unknown(rel, str(e))


def _evidence(run: Run, rel: str) -> None:
    path = run.t.c / rel[len("C/"):]
    if _oversize(path):
        run.ledger.unknown(rel, f"the record is over the limit of {obligations.MAX_EVIDENCE_BYTES} bytes; "
                                "it is not read")
        return
    _read_evidence(run, rel, authority.check(run.t, path))


def _derive(t: task.Task, inputs: list[dict]) -> obligations.Ledger:
    ledger = obligations.Ledger()
    caps = _capability_list(t, inputs)
    obligations.capability_obligations(ledger, caps)
    listed = caps.get("capabilities")
    run = Run(t, ledger, inputs, obligations.capability_files(listed if isinstance(listed, list) else []))
    for rel in _evidence_paths(t, ledger):
        _evidence(run, rel)
    obligations.settle(ledger)
    return ledger


def _spec_doc(body: bytes, unit: str) -> dict:
    try:
        return app_scan.parse_json(body, "spec.json")
    except app_scan.ArtifactError as e:
        raise TaskError(f"refused: the handed-off spec of unit {unit} is not readable ({e})") from None


def _spec_ids(spec: dict) -> frozenset[str]:
    rows = [*(spec.get("behaviors") or []), *(spec.get("scenarios") or [])]
    ids = (r.get("behavior_id") or r.get("scenario_id") for r in rows if isinstance(r, dict))
    return frozenset(i for i in ids if isinstance(i, str))


def _spec(t: task.Task, item: dict) -> tuple[str, frozenset[str]]:
    name = item.get("file")
    if not isinstance(name, str):
        raise TaskError(f"refused: the package item of unit {item['unit_id']} names no spec file")
    body = authority.check(t, t.k / "handoff" / name)
    if _sha256(body) != item.get("sha256"):
        raise TaskError(f"refused: the handed-off spec of unit {item['unit_id']} changed after handoff")
    return _sha256(body), _spec_ids(_spec_doc(body, item["unit_id"]))


def _claims_schema() -> dict:
    doc = state.load_schema(SCHEMA)
    return {**doc["$defs"]["claims"], "$defs": doc["$defs"]}


def _claims_doc(t: task.Task, unit: str, path: Path) -> tuple[str, list[dict]]:
    body = app_roles.read_plain(path, t.d, obligations.MAX_CLAIMS_BYTES)
    doc = app_scan.parse_json(body, CLAIMS)
    errors = schema.validate(doc, _claims_schema())
    if errors:
        raise app_scan.ArtifactError(f"{CLAIMS} fails the claims rule of {SCHEMA}.schema.json: {errors[0]}")
    if doc["unit"] != unit:
        raise app_scan.ArtifactError(f"{CLAIMS} names unit {doc['unit']}")
    return _sha256(body), doc["claims"]


def _unit_claims(t: task.Task, item: dict, problems: list[str]) -> obligations.UnitClaims | None:
    path = t.d / "drafts" / item["unit_id"] / CLAIMS
    if not os.path.lexists(path):
        return None
    spec = _spec(t, item)
    try:
        return obligations.UnitClaims(item["unit_id"], *spec, *_claims_doc(t, item["unit_id"], path))
    except app_scan.ArtifactError as e:
        problems.append(f"unit {item['unit_id']}: D/drafts/{item['unit_id']}/{CLAIMS} is refused ({e}); "
                        "its claims are not used")
        return None


def _verifier(t: task.Task, passes: gate2.Passes) -> Callable[[str], str | None]:
    def current(unit: str) -> str | None:
        if not passes.current(unit):
            return None
        return _sha256(authority.check(t, t.c / "units" / unit / gate2.RECORD))
    return current


def _no_verifier(unit: str) -> None:
    return None


def _items(t: task.Task) -> list[dict]:
    items = [i for i in gate2.package_items(t).values() if isinstance(i.get("unit_id"), str)]
    return sorted(items, key=lambda i: i["unit_id"])


def _passes(t: task.Task) -> gate2.Passes:
    return gate2.Passes(t, app_roles.plan(t, gate1.require_gate1_approved(t))["deps"])


def _owners(t: task.Task, problems: list[str]) -> tuple[list[obligations.UnitClaims], Callable[[str], str | None]]:
    items = _items(t)
    if not items:
        return [], _no_verifier
    found = [_unit_claims(t, item, problems) for item in items]
    return [owner for owner in found if owner], _verifier(t, _passes(t))


def build(t: task.Task) -> dict:
    inputs: list[dict] = []
    problems: list[str] = []
    ledger = _derive(t, inputs)
    owners, current = _owners(t, problems)
    obligations.apply_claims(ledger, owners, problems)
    doc = obligations.ledger_doc(ledger, problems, current)
    return {"schema_version": 1, "task_id": t.id, "created": task.now(), "inputs": inputs, **doc}


def _summary_line(doc: dict) -> str:
    s = doc["summary"]
    verdict = "complete" if doc["complete"] else "open"
    return (f"recreate obligations: {s['obligations']} obligations, {s['closed']} closed, {s['uncovered']} "
            f"uncovered, {s['unknowns']} unknowns, {s['problems']} problems; the ledger is {verdict}")


def _print(t: task.Task, doc: dict, full: bool) -> None:
    brief = {"artifact": str(t.c / RECORD), "complete": doc["complete"], **doc["summary"]}
    print(json.dumps(doc, indent=2, sort_keys=True) if full else capabilities.brief(brief))
    print(_summary_line(doc), file=sys.stderr)


def _publish(t: task.Task, doc: dict, full: bool) -> int:
    try:
        state.validate(t.c / RECORD, doc, SCHEMA)
    except state.SchemaFailure as e:
        print(f"recreate obligations: internal error: {e}", file=sys.stderr)
        return 1
    authority.record(t, t.c / RECORD, doc)
    _print(t, doc, full)
    return 0 if doc["complete"] else OPEN_EXIT


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = state.load(args.task)
        return _publish(t, build(t), args.json)
