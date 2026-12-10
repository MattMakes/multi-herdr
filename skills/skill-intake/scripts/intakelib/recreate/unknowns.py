from __future__ import annotations

import re
from typing import NamedTuple

from ..task import TaskError

SCHEMA_VERSION = 1
MAX_TEXT = 4000
MAX_RECORDS = 1000
MAX_REVISIONS = 50
MAX_LEDGER_BYTES = 4 * 1024 * 1024
ROLES = ("operator", "controller", "analyst", "observer", "auditor", "sanitizer", "writer", "reviewer")
EVIDENCE_FILES = {"run": ("runs", "run.json"), "capture": ("runs", "capture.json"),
                  "scenario": ("runs", "scenario.json"), "verify": ("units", "verify.json")}
EVIDENCE_RE = re.compile(r"^(run|capture|scenario|verify):([a-z0-9][a-z0-9._-]{0,127})$")
CONTROL_RE = re.compile(r"[\x00-\x1f\x7f-\x9f]")
BLANKS_RE = re.compile(r"\s+")
LIST_PLACE = "capabilities"
SPEC_PLACES = ("draft", "handoff")
RESOLVED = "resolved"
OPEN = "open"


class Refused(TaskError):
    pass


class View(NamedTuple):
    sha256: str
    lines: list[str]


class Edit(NamedTuple):
    by: str
    at: str
    text: str
    note: str | None


def normal(text: str) -> str:
    return BLANKS_RE.sub(" ", text).strip().casefold()


def clean_text(text: str, what: str) -> str:
    stripped = text.strip()
    if not stripped or len(stripped) > MAX_TEXT:
        raise Refused(f"refused: the {what} must hold 1 to {MAX_TEXT} characters")
    if CONTROL_RE.search(stripped) or len(stripped.splitlines()) != 1:
        raise Refused(f"refused: the {what} must be 1 line with no control character")
    return stripped


def clean_note(note: str | None) -> str | None:
    return None if note is None else clean_text(note, "note")


def evidence_target(evidence: str) -> tuple[str, str]:
    m = EVIDENCE_RE.match(evidence)
    if not m:
        raise Refused(f"refused: the evidence id must be <kind>:<id> with a kind of {', '.join(EVIDENCE_FILES)} "
                      "and an id of at most 128 lower-case letters, digits, '.', '_' or '-'")
    return m.group(1), m.group(2)


def empty(task_id: str) -> dict:
    return {"schema_version": SCHEMA_VERSION, "task_id": task_id, "records": []}


def texts_of(rec: dict) -> set[str]:
    return {normal(r["text"]) for r in rec["revisions"]}


def find(ledger: dict, unknown_id: str) -> dict:
    for rec in ledger["records"]:
        if rec["unknown_id"] == unknown_id:
            return rec
    raise Refused(f"refused: the ledger holds no record {unknown_id}")


def require_open(rec: dict) -> dict:
    if rec["status"] != OPEN:
        raise Refused(f"refused: {rec['unknown_id']} is resolved; add a new record for a new unknown")
    return rec


def _duplicate(ledger: dict, capability_id: str | None, text: str) -> dict | None:
    key = normal(text)
    for rec in ledger["records"]:
        if rec["status"] == OPEN and rec["capability_id"] == capability_id and key in texts_of(rec):
            return rec
    return None


def _revision(rec: dict, action: str, edit: Edit, evidence: dict | None) -> dict:
    return {"revision": len(rec["revisions"]) + 1, "at": edit.at, "by": edit.by, "action": action,
            "text": edit.text, "note": edit.note, "evidence": evidence}


def _append(rec: dict, action: str, edit: Edit, evidence: dict | None = None) -> dict:
    if len(rec["revisions"]) >= MAX_REVISIONS:
        raise Refused(f"refused: {rec['unknown_id']} holds {MAX_REVISIONS} revisions, the limit")
    rec["revisions"].append(_revision(rec, action, edit, evidence))
    rec["status"] = RESOLVED if action == "resolve" else OPEN
    return rec


def add(ledger: dict, capability_id: str | None, edit: Edit) -> dict:
    if len(ledger["records"]) >= MAX_RECORDS:
        raise Refused(f"refused: the ledger holds {MAX_RECORDS} records, the limit")
    same = _duplicate(ledger, capability_id, edit.text)
    if same:
        raise Refused(f"refused: the open record {same['unknown_id']} holds this text already; revise it")
    rec = {"unknown_id": f"unk-{len(ledger['records']) + 1:04d}", "capability_id": capability_id,
           "status": OPEN, "revisions": [], "seen": []}
    ledger["records"].append(_append(rec, "add", edit))
    return rec


def revise(rec: dict, edit: Edit) -> dict:
    require_open(rec)
    if normal(edit.text) == normal(rec["revisions"][-1]["text"]):
        raise Refused(f"refused: the text of {rec['unknown_id']} is the same; a revision must change it")
    return _append(rec, "revise", edit)


def resolve(rec: dict, edit: Edit, evidence: dict) -> dict:
    require_open(rec)
    return _append(rec, "resolve", edit._replace(text=rec["revisions"][-1]["text"]), evidence)


def _holds(view: View | None, rec: dict) -> bool:
    return view is not None and bool(texts_of(rec) & {normal(line) for line in view.lines})


def _sight(rec: dict, places: dict[str, View]) -> bool:
    known = {s["place"] for s in rec["seen"]}
    new = [{"place": p, "sha256": v.sha256} for p, v in places.items() if p not in known and _holds(v, rec)]
    rec["seen"].extend(new)
    return bool(new)


def sight(ledger: dict, views: dict) -> bool:
    changed = [_sight(rec, views.get(rec["capability_id"], {})) for rec in ledger["records"]]
    return any(changed)


def _recorded(ledger: dict, capability_id: str | None, line: str) -> bool:
    key = normal(line)
    return any(r["capability_id"] == capability_id and key in texts_of(r) for r in ledger["records"])


def _lines(views: dict):
    for cid, places in views.items():
        for place, view in places.items():
            yield from ({"place": place, "capability_id": cid, "text": line} for line in view.lines)


def unrecorded(ledger: dict, views: dict) -> list[dict]:
    rows = [r for r in _lines(views) if not _recorded(ledger, r["capability_id"], r["text"])]
    return list({(r["place"], r["capability_id"], normal(r["text"])): r for r in rows}.values())


def _latest_spec(places: dict[str, View]) -> View | None:
    return places.get("handoff") or places.get("draft")


def _lost(rec: dict, places: dict[str, View]) -> list[str]:
    seen = {s["place"] for s in rec["seen"]}
    lost = ["capabilities"] if LIST_PLACE in seen and not _holds(places.get(LIST_PLACE), rec) else []
    spec_seen = bool(seen & set(SPEC_PLACES))
    return lost + (["spec"] if spec_seen and not _holds(_latest_spec(places), rec) else [])


def disappeared(ledger: dict, views: dict) -> list[dict]:
    return [{"unknown_id": rec["unknown_id"], "capability_id": rec["capability_id"], "place": place}
            for rec in ledger["records"] if rec["status"] == OPEN
            for place in _lost(rec, views.get(rec["capability_id"], {}))]


def matches(rec: dict, status: str, capability_id: str | None, any_concern: bool) -> bool:
    status_ok = status == "all" or rec["status"] == status
    return status_ok and (any_concern or rec["capability_id"] == capability_id)
