from __future__ import annotations

import json
import os
import sys
from pathlib import Path

from .. import evidence, task
from . import app_roles, app_scan, app_triage, authority, state, unknowns
from .unknowns import Edit, Refused, View

HELP = "keep the residual unknowns as records with revisions, close one only with evidence, and audit them"
LEDGER = "unknowns.json"
SPEC_FILE = "spec.json"


def _concern(p) -> None:
    group = p.add_mutually_exclusive_group()
    group.add_argument("--capability", help="the capability id that the unknown concerns")
    group.add_argument("--unit", help="the unit (clean id) that the unknown concerns")


def _action(sub, name: str, text_help: str):
    p = sub.add_parser(name, help=text_help)
    p.add_argument("--task", required=True, help="the contaminated task folder that acquire printed")
    return p


def _writer(sub, name: str, text_help: str):
    p = _action(sub, name, text_help)
    p.add_argument("--by", required=True, choices=unknowns.ROLES, help="the role that gives this revision")
    p.add_argument("--note", help="1 line about this revision")
    return p


def _add_parser(sub) -> None:
    p = _writer(sub, "add", "record a new unknown")
    p.add_argument("--text", required=True, help="the unknown, 1 line")
    _concern(p)


def _revise_parser(sub) -> None:
    p = _writer(sub, "revise", "add a revision with a new text to an open record")
    p.add_argument("--id", required=True, help="the unknown id, unk-NNNN")
    p.add_argument("--text", required=True, help="the new text, 1 line")


def _resolve_parser(sub) -> None:
    p = _writer(sub, "resolve", "close an open record with a trusted evidence file")
    p.add_argument("--id", required=True, help="the unknown id, unk-NNNN")
    p.add_argument("--evidence", required=True, help="run:<id>, capture:<id>, scenario:<id> or verify:<unit>")


def _list_parser(sub) -> None:
    p = _action(sub, "list", "print the records")
    p.add_argument("--status", choices=("open", "resolved", "all"), default="all", help="the records to print")
    _concern(p)


def _audit_parser(sub) -> None:
    _action(sub, "audit", "find unknown lines with no record and records that left a later spec")


def add_arguments(p) -> None:
    sub = p.add_subparsers(dest="action", required=True, metavar="<action>")
    for build in (_add_parser, _revise_parser, _resolve_parser, _list_parser, _audit_parser):
        build(sub)


class _Context:
    def __init__(self, t: task.Task) -> None:
        self.t = t
        listing = authority.trusted(t, t.c / "capabilities.json")
        self.caps = _checked(t.c / "capabilities.json", listing.doc, "capability-list")
        self.caps_sha = listing.sha256
        self.ledger = _ledger(t)

    def capability(self, args) -> str | None:
        if args.capability is not None:
            return self._by("capability_id", args.capability)
        if args.unit is not None:
            return self._by("clean_id", args.unit)
        return None

    def _by(self, key: str, value: str) -> str:
        for cap in self.caps["capabilities"]:
            if cap.get(key) == value:
                return cap["capability_id"]
        raise Refused(f"refused: C/capabilities.json holds no capability with {key} {evidence.escape(value)}")

    def unit_of(self, capability_id: str | None) -> str | None:
        return None if capability_id is None else self._row(capability_id).get("clean_id")

    def _row(self, capability_id: str) -> dict:
        return next(c for c in self.caps["capabilities"] if c["capability_id"] == capability_id)


def _shallow(doc: dict, what: str) -> dict:
    try:
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise Refused(f"refused: {what}: {e}") from None
    return doc


def _checked(path: Path, doc: dict, kind: str) -> dict:
    try:
        return state.validate(path, _shallow(doc, path.name), kind)
    except state.SchemaFailure as e:
        raise Refused(f"refused: {e}") from None


def _ledger_path(t: task.Task) -> Path:
    return t.c / LEDGER


def _ledger(t: task.Task) -> dict:
    path = _ledger_path(t)
    if not os.path.lexists(path) and f"C/{LEDGER}" not in authority.recorded(t):
        return unknowns.empty(t.id)
    body = authority.check(t, path)
    if len(body) > unknowns.MAX_LEDGER_BYTES:
        raise Refused(f"refused: {LEDGER} is larger than {unknowns.MAX_LEDGER_BYTES} bytes, the limit")
    return _ledger_doc(t, path, body)


def _ledger_doc(t: task.Task, path: Path, body: bytes) -> dict:
    try:
        doc = app_scan.parse_json(body, LEDGER)
    except app_scan.ArtifactError as e:
        raise Refused(f"refused: {e}") from None
    if not isinstance(doc, dict):
        raise Refused(f"refused: {LEDGER} is not a JSON object")
    _checked(path, doc, "unknowns")
    if doc["task_id"] != t.id:
        raise Refused(f"refused: {LEDGER} belongs to another task")
    return doc


def _spec_lines(doc, name: str) -> list[str]:
    lines = doc.get("unknowns") if isinstance(doc, dict) else None
    if not isinstance(lines, list) or not all(isinstance(line, str) for line in lines):
        raise app_scan.ArtifactError(f"{name} holds no list of unknown lines")
    return lines


def _draft(t: task.Task, unit: str) -> View | None:
    root = t.d / "drafts"
    path = root / unit / SPEC_FILE
    if not os.path.lexists(path):
        return None
    raw = app_roles.read_plain(path, root)
    return View(app_roles.sha256(raw), _spec_lines(app_scan.parse_json(raw, SPEC_FILE), SPEC_FILE))


def _handoff(t: task.Task, unit: str) -> View | None:
    path = t.k / "handoff" / unit / SPEC_FILE
    if not os.path.lexists(path):
        return None
    spec = authority.trusted(t, path)
    try:
        return View(spec.sha256, _spec_lines(spec.doc, SPEC_FILE))
    except app_scan.ArtifactError as e:
        raise Refused(f"refused: the handoff spec of {unit}: {e}") from None


class _Views:
    def __init__(self, ctx: _Context) -> None:
        self.ctx = ctx
        self.unreadable: list[dict] = []
        self.places: dict = {None: {unknowns.LIST_PLACE: View(ctx.caps_sha, ctx.caps["unknowns"])}}
        for cap in ctx.caps["capabilities"]:
            self.places[cap["capability_id"]] = self._capability(cap)

    def _capability(self, cap: dict) -> dict[str, View]:
        places = {unknowns.LIST_PLACE: View(self.ctx.caps_sha, cap["unknowns"])}
        unit = cap.get("clean_id")
        if unit:
            places.update(self._specs(cap["capability_id"], unit))
        return places

    def _specs(self, capability_id: str, unit: str) -> dict[str, View]:
        found = {"draft": self._readable_draft(capability_id, unit), "handoff": _handoff(self.ctx.t, unit)}
        return {place: view for place, view in found.items() if view is not None}

    def _readable_draft(self, capability_id: str, unit: str) -> View | None:
        try:
            return _draft(self.ctx.t, unit)
        except app_scan.ArtifactError as e:
            self.unreadable.append({"place": "draft", "capability_id": capability_id, "reason": str(e)})
            return None


def _save(ctx: _Context) -> None:
    path = _ledger_path(ctx.t)
    _checked(path, ctx.ledger, "unknowns")
    authority.record(ctx.t, path, ctx.ledger)


def _commit(ctx: _Context, rec: dict) -> int:
    unknowns.sight(ctx.ledger, _Views(ctx).places)
    _save(ctx)
    print(json.dumps(rec, indent=2, sort_keys=True))
    print(f"recreate unknowns: {rec['unknown_id']} is {rec['status']}, revision {len(rec['revisions'])}",
          file=sys.stderr)
    return 0


def _edit(args, text: str) -> Edit:
    return Edit(args.by, task.now(), unknowns.clean_text(text, "text"), unknowns.clean_note(args.note))


def _add(ctx: _Context, args) -> int:
    return _commit(ctx, unknowns.add(ctx.ledger, ctx.capability(args), _edit(args, args.text)))


def _revise(ctx: _Context, args) -> int:
    rec = unknowns.find(ctx.ledger, args.id)
    return _commit(ctx, unknowns.revise(rec, _edit(args, args.text)))


def _evidence_path(ctx: _Context, rec: dict, evidence: str) -> Path:
    kind, ident = unknowns.evidence_target(evidence)
    unit = ctx.unit_of(rec["capability_id"])
    if kind == "verify" and rec["capability_id"] is not None and ident != unit:
        raise Refused(f"refused: verify:{ident} is the record of another unit than {rec['unknown_id']}")
    folder, name = unknowns.EVIDENCE_FILES[kind]
    return ctx.t.c / folder / ident / name


def _evidence(ctx: _Context, rec: dict, evidence_id: str) -> dict:
    found = authority.trusted(ctx.t, _evidence_path(ctx, rec, evidence_id))
    _shallow(found.doc, "the evidence file")
    return {"id": evidence_id, "sha256": found.sha256}


def _resolve(ctx: _Context, args) -> int:
    rec = unknowns.require_open(unknowns.find(ctx.ledger, args.id))
    edit = Edit(args.by, task.now(), "", unknowns.clean_note(args.note))
    return _commit(ctx, unknowns.resolve(rec, edit, _evidence(ctx, rec, args.evidence)))


def _list(ctx: _Context, args) -> int:
    cid = ctx.capability(args)
    every = args.capability is None and args.unit is None
    rows = [r for r in ctx.ledger["records"] if unknowns.matches(r, args.status, cid, every)]
    print(json.dumps({"records": rows}, indent=2, sort_keys=True))
    print(f"recreate unknowns: {len(rows)} records", file=sys.stderr)
    return 0


def _audit(ctx: _Context, args) -> int:
    views = _Views(ctx)
    if unknowns.sight(ctx.ledger, views.places):
        _save(ctx)
    return _report({"unrecorded": unknowns.unrecorded(ctx.ledger, views.places),
                    "disappeared": unknowns.disappeared(ctx.ledger, views.places), "unreadable": views.unreadable})


def _report(found: dict[str, list]) -> int:
    print(json.dumps(found, indent=2, sort_keys=True))
    counts = ", ".join(f"{len(v)} {k}" for k, v in found.items())
    print(f"recreate unknowns audit: {counts}", file=sys.stderr)
    return 1 if any(found.values()) else 0


ACTIONS = {"add": _add, "revise": _revise, "resolve": _resolve, "list": _list, "audit": _audit}


def run(args) -> int:
    with state.transition(state.load(args.task)):
        t = app_triage.trust_manifest(state.load(args.task))
        return ACTIONS[args.action](_Context(t), args)
