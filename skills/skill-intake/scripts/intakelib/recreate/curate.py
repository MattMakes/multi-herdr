from __future__ import annotations

import copy
import json
from pathlib import Path

from .. import schema
from ..task import TaskError
from . import capabilities, gate1, state

EDITS_SCHEMA = "capability-edits"
MAX_EDITS_BYTES = 1 << 20
CLOSED = (gate1.APPROVED, gate1.STOPPED)
MERGED_LISTS = ("behaviors", "acceptance_criteria", "unknowns")
SORTED_LISTS = ("evidence_files", "asset_slots")
SET_FIELDS = ("kind", "title", "summary")


class CurateRefused(TaskError):
    pass


def check_open(manifest: dict) -> None:
    if manifest.get("gate1") in CLOSED:
        raise CurateRefused(f"GATE 1 is {manifest['gate1']}: the capability list is closed to edits")


def _edits_text(p: Path) -> str:
    if p.is_symlink() or not p.is_file():
        raise CurateRefused(f"the edits file is not a regular file: {p}")
    if p.stat().st_size > MAX_EDITS_BYTES:
        raise CurateRefused(f"the edits file is over {MAX_EDITS_BYTES} bytes")
    return p.read_text(encoding="utf-8", errors="replace")


def _parsed(text: str):
    try:
        return json.loads(text)
    except ValueError as e:
        raise CurateRefused(f"the edits file is not valid JSON: {e}") from None


def read_edits(path: str) -> dict:
    data = _parsed(_edits_text(Path(path)))
    errors = schema.validate(data, state.load_schema(EDITS_SCHEMA))
    if errors:
        raise CurateRefused(f"the edits file fails {EDITS_SCHEMA}.schema.json: {'; '.join(errors[:5])}")
    return data


def _need(caps: dict, cid: str) -> dict:
    if cid not in caps:
        raise CurateRefused(f"no capability {cid!r}")
    return caps[cid]


def _free(caps: dict, cid: str) -> None:
    if cid in caps:
        raise CurateRefused(f"capability {cid!r} exists already")


def _union(a: list, b: list) -> list:
    return list(dict.fromkeys([*a, *b]))


def _absorb(target: dict, source: dict) -> None:
    for key in MERGED_LISTS:
        target[key] = _union(target.get(key, []), source.get(key, []))
    for key in SORTED_LISTS:
        target[key] = sorted(set(target.get(key, [])) | set(source.get(key, [])))
    rows = {p["path"]: p for p in [*source.get("placements", []), *target.get("placements", [])]}
    target["placements"] = [rows[path] for path in sorted(rows)]


def _merge(caps: dict, edit: dict) -> str:
    target, sources = _need(caps, edit["capability_id"]), edit.get("from") or []
    if not sources or edit["capability_id"] in sources or len(set(sources)) != len(sources):
        raise CurateRefused("merge needs a from list of other, distinct capabilities")
    for cid in sources:
        _need(caps, cid)
    for cid in sources:
        _absorb(target, caps.pop(cid))
    return f"merged {', '.join(sources)} into {edit['capability_id']}"


def _about(behavior: str, files: list[str]) -> bool:
    return any(behavior.startswith(f"`{f}`") for f in files)


def _part_head(source: dict, part: dict) -> dict:
    kind = part.get("kind") or source.get("kind", "feature")
    title = part.get("title") or part["capability_id"].replace("-", " ").capitalize()
    summary = part.get("summary") or f"Split from {source['capability_id']}: {len(part['files'])} source file(s)."
    return {"capability_id": part["capability_id"], "kind": kind, "title": title, "summary": summary,
            "decision": capabilities.default_decision(kind), "decision_source": "default"}


def _part(source: dict, part: dict) -> dict:
    head, files = _part_head(source, part), sorted(part["files"])
    return {**head, "behaviors": [b for b in source["behaviors"] if _about(b, files)],
            "acceptance_criteria": capabilities.criteria(head["title"], []), "depends_on": [],
            "evidence_files": files, "unknowns": [capabilities.NO_TESTS], "asset_slots": [],
            "placements": [{"path": f, "rule": "curate"} for f in files]}


def _distinct(values: list[str]) -> None:
    if len(set(values)) != len(values):
        raise CurateRefused("split parts repeat a capability id or a file")


def _split_files(caps: dict, source: dict, parts: list[dict]) -> set[str]:
    for cid in [p["capability_id"] for p in parts]:
        _free(caps, cid)
    _distinct([p["capability_id"] for p in parts])
    files = [f for p in parts for f in p["files"]]
    _distinct(files)
    stray = sorted(set(files) - {p["path"] for p in source.get("placements", [])})
    if stray:
        raise CurateRefused(f"split names files that {source['capability_id']!r} does not hold: {', '.join(stray)}")
    return set(files)


def _remove(source: dict, moved: set[str]) -> None:
    source["behaviors"] = [b for b in source["behaviors"] if not _about(b, sorted(moved))]
    source["evidence_files"] = [f for f in source["evidence_files"] if f not in moved]
    source["placements"] = [p for p in source.get("placements", []) if p["path"] not in moved]


def _split(caps: dict, edit: dict) -> str:
    source, parts = _need(caps, edit["capability_id"]), edit.get("parts") or []
    if not parts:
        raise CurateRefused("split needs a parts list")
    moved = _split_files(caps, source, parts)
    for part in parts:
        caps[part["capability_id"]] = _part(source, part)
    _remove(source, moved)
    return f"split {', '.join(p['capability_id'] for p in parts)} out of {edit['capability_id']}"


def _rename(caps: dict, edit: dict) -> str:
    _need(caps, edit["capability_id"])
    new = edit.get("to")
    if not new:
        raise CurateRefused("rename needs a to id")
    _free(caps, new)
    caps[new] = {**caps.pop(edit["capability_id"]), "capability_id": new}
    return f"renamed {edit['capability_id']} to {new}"


def _drop(caps: dict, edit: dict) -> str:
    _need(caps, edit["capability_id"])
    del caps[edit["capability_id"]]
    return f"dropped {edit['capability_id']}"


def _set(caps: dict, edit: dict) -> str:
    cap = _need(caps, edit["capability_id"])
    fields = {k: edit[k] for k in SET_FIELDS if k in edit}
    if not fields:
        raise CurateRefused("set needs kind, title or summary")
    cap.update(fields)
    if "kind" in fields and cap.get("decision_source", "default") == "default":
        cap.update(decision=capabilities.default_decision(fields["kind"]), decision_source="default")
    return f"set {', '.join(sorted(fields))} of {edit['capability_id']}"


OPERATIONS = {"merge": _merge, "split": _split, "rename": _rename, "drop": _drop, "set": _set}


def _record(edit: dict, by: str, at: str, detail: str) -> dict:
    reason = {"reason": edit["reason"]} if edit.get("reason") else {}
    return {"op": edit["op"], "capability_id": edit["capability_id"], "by": by, "at": at, "detail": detail, **reason}


def _apply_one(caps: dict, n: int, edit: dict) -> str:
    try:
        return OPERATIONS[edit["op"]](caps, edit)
    except CurateRefused as e:
        raise CurateRefused(f"edit {n} ({edit['op']} {edit['capability_id']}): {e}") from None


def _reset_graph(doc: dict) -> None:
    for cap in doc["capabilities"]:
        cap["depends_on"] = []
        cap.pop("wave", None)
    if capabilities.EMPTY_DEPENDS not in doc["unknowns"]:
        doc["unknowns"].append(capabilities.EMPTY_DEPENDS)


def _run_edits(caps: dict, edits: dict, at: str) -> list[dict]:
    records = []
    for n, edit in enumerate(edits["edits"], start=1):
        detail = _apply_one(caps, n, edit)
        records.append(_record(edit, edit.get("by") or edits["author"], at, detail))
    return records


def apply(doc: dict, edits: dict, at: str) -> dict:
    out = copy.deepcopy(doc)
    caps = {c["capability_id"]: c for c in out["capabilities"]}
    records = _run_edits(caps, edits, at)
    out["capabilities"] = [caps[cid] for cid in sorted(caps)]
    out["curation"] = [*out.get("curation", []), *records]
    _reset_graph(out)
    return out
