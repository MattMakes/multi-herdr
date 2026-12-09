from __future__ import annotations

import copy
import json
import os
import re
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath
from typing import Callable

from .. import schema
from ..task import Task, TaskError
from . import app_scan, app_triage, capabilities, gate1, state

EDITS_SCHEMA = "capability-edits"
MAX_EDITS_BYTES = 1 << 20
CLOSED = (gate1.APPROVED, gate1.STOPPED)
MERGED_LISTS = ("behaviors", "acceptance_criteria", "unknowns")
SORTED_LISTS = ("evidence_files", "asset_slots")
SET_FIELDS = ("kind", "title", "summary")
COMMON_KEYS = frozenset(("op", "capability_id", "by", "reason"))
OP_KEYS = {
    "merge": frozenset(("from",)),
    "split": frozenset(("parts",)),
    "rename": frozenset(("to",)),
    "drop": frozenset(),
    "set": frozenset(SET_FIELDS),
    "rules": frozenset(("behaviors", "acceptance_criteria")),
    "add": frozenset(("kind", "title", "summary", "captures")),
}
GIVEN_WHEN_THEN = re.compile(r"^Given\b.+\bwhen\b.+\bthen\b.+", re.I | re.S)
CAPTURE_FILE = "runs/{}/capture.json"
CAPTURE_SCHEMA = "web-capture"
SPLIT_NOTE = " After a split, "


class CurateRefused(TaskError):
    pass


@dataclass
class Context:
    clean: Callable[[str], str]
    read: Callable[[str], str | None] = lambda rel: None
    slots: dict[str, str] = field(default_factory=dict)
    capture: Callable[[str], bool] = lambda run: False


def check_open(manifest: dict) -> None:
    if manifest.get("gate1") in CLOSED:
        raise CurateRefused(f"GATE 1 is {manifest['gate1']}: the capability list is closed to edits")


def require_open(t: Task) -> Task:
    trusted = app_triage.trust_manifest(t)
    check_open(trusted.manifest)
    if os.path.lexists(gate1.decision_path(trusted)):
        raise CurateRefused("GATE 1 has a decision in the operator root: the capability list is closed to edits")
    return trusted


def _edits_text(p: Path) -> str:
    if p.is_symlink() or not p.is_file():
        raise CurateRefused(f"the edits file is not a regular file: {p}")
    if p.stat().st_size > MAX_EDITS_BYTES:
        raise CurateRefused(f"the edits file is over {MAX_EDITS_BYTES} bytes")
    try:
        return p.read_bytes().decode("utf-8")
    except UnicodeDecodeError as e:
        raise CurateRefused(f"the edits file is not valid UTF-8: {e.reason} at byte {e.start}") from None


def _no_duplicates(pairs: list[tuple[str, object]]) -> dict:
    keys = [k for k, _ in pairs]
    repeated = sorted({k for k in keys if keys.count(k) > 1})
    if repeated:
        raise CurateRefused(f"the edits file repeats a key: {', '.join(repeated)}")
    return dict(pairs)


def _parsed(text: str):
    try:
        return json.loads(text, object_pairs_hook=_no_duplicates)
    except ValueError as e:
        raise CurateRefused(f"the edits file is not valid JSON: {e}") from None


def _check_keys(n: int, edit: dict) -> None:
    extra = sorted(set(edit) - COMMON_KEYS - OP_KEYS[edit["op"]])
    if extra:
        raise CurateRefused(f"edit {n} ({edit['op']}): {', '.join(extra)} does not apply to {edit['op']}")


def read_edits(path: str) -> dict:
    data = _parsed(_edits_text(Path(path)))
    errors = schema.validate(data, state.load_schema(EDITS_SCHEMA))
    if errors:
        raise CurateRefused(f"the edits file fails {EDITS_SCHEMA}.schema.json: {'; '.join(errors[:5])}")
    for n, edit in enumerate(data["edits"], start=1):
        _check_keys(n, edit)
    return data


def _need(caps: dict, cid: str) -> dict:
    if cid not in caps:
        raise CurateRefused(f"no capability {cid!r}")
    return caps[cid]


def _free(caps: dict, cid: str) -> None:
    if cid in capabilities.FOLDER_EXCLUDED_IDS:
        raise CurateRefused(f"capability id {cid!r} is reserved")
    if cid in caps:
        raise CurateRefused(f"capability {cid!r} exists already")


def _fresh(caps: dict, cid: str, ctx: Context) -> str:
    _free(caps, cid)
    clean = ctx.clean(cid)
    holder = next((c["capability_id"] for c in caps.values() if c.get("clean_id") == clean), None)
    if holder:
        raise CurateRefused(f"the clean id of {cid!r} belongs to {holder!r}, which kept it at a rename; "
                            "give the new capability another id")
    return clean


def _union(a: list, b: list) -> list:
    return list(dict.fromkeys([*a, *b]))


def _absorb(target: dict, source: dict) -> None:
    for key in MERGED_LISTS:
        target[key] = _union(target.get(key, []), source.get(key, []))
    for key in SORTED_LISTS:
        target[key] = sorted(set(target.get(key, [])) | set(source.get(key, [])))
    rows = {p["path"]: p for p in [*source.get("placements", []), *target.get("placements", [])]}
    target["placements"] = [rows[path] for path in sorted(rows)]


def _merge(caps: dict, edit: dict, ctx: Context) -> str:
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


def _slots_used(files: list[str], slots: list[str], ctx: Context) -> list[str]:
    texts = [t for t in (ctx.read(f) for f in files) if t]
    names = {slot: PurePosixPath(ctx.slots.get(slot, slot)).name for slot in slots}
    return sorted(slot for slot in slots if any(names[slot] in text for text in texts))


def _test_files(source: dict) -> list[str]:
    placed = {p["path"] for p in source.get("placements", [])}
    return [f for f in source["evidence_files"] if f not in placed]


def _part_head(source: dict, part: dict, ctx: Context) -> dict:
    kind = part.get("kind") or source.get("kind", "feature")
    title = part.get("title") or part["capability_id"].replace("-", " ").capitalize()
    summary = part.get("summary") or f"Split from {source['capability_id']}: {len(part['files'])} source file(s)."
    return {"capability_id": part["capability_id"], "clean_id": ctx.clean(part["capability_id"]), "kind": kind,
            "title": title, "summary": summary,
            "decision": capabilities.default_decision(kind), "decision_source": "default"}


def _part_unknowns(source: dict) -> list[str]:
    return _union([capabilities.RULES_UNKNOWN], source.get("unknowns", []))


def _part(source: dict, part: dict, ctx: Context) -> dict:
    head, files = _part_head(source, part, ctx), sorted(part["files"])
    return {**head, "behaviors": [b for b in source["behaviors"] if _about(b, files)],
            "acceptance_criteria": capabilities.criteria(head["title"]), "depends_on": [],
            "evidence_files": sorted([*files, *_test_files(source)]), "unknowns": _part_unknowns(source),
            "asset_slots": _slots_used(files, source.get("asset_slots", []), ctx),
            "placements": [{"path": f, "rule": "curate"} for f in files]}


def _distinct(values: list[str]) -> None:
    if len(set(values)) != len(values):
        raise CurateRefused("split parts repeat a capability id or a file")


def _free_parts(caps: dict, parts: list[dict], ctx: Context) -> None:
    ids = [p["capability_id"] for p in parts]
    for cid in ids:
        _fresh(caps, cid, ctx)
    _distinct(ids)


def _check_held(source: dict, files: set[str]) -> None:
    held = {p["path"] for p in source.get("placements", [])}
    stray = sorted(files - held)
    if stray:
        raise CurateRefused(f"split names files that {source['capability_id']!r} does not hold: {', '.join(stray)}")
    if held <= files:
        raise CurateRefused(f"split moves every file of {source['capability_id']!r}: keep 1 file, "
                            "or split the rest and rename the source")


def _split_files(caps: dict, source: dict, edit: dict, ctx: Context) -> set[str]:
    parts = edit.get("parts") or []
    if not parts:
        raise CurateRefused("split needs a parts list")
    _free_parts(caps, parts, ctx)
    files = [f for p in parts for f in p["files"]]
    _distinct(files)
    _check_held(source, set(files))
    return set(files)


def _drop_moved(source: dict, moved: set[str]) -> None:
    source["behaviors"] = [b for b in source["behaviors"] if not _about(b, sorted(moved))]
    source["evidence_files"] = [f for f in source["evidence_files"] if f not in moved]
    source["placements"] = [p for p in source.get("placements", []) if p["path"] not in moved]


def _remove(source: dict, moved: set[str], ctx: Context) -> None:
    _drop_moved(source, moved)
    kept = [p["path"] for p in source["placements"]]
    source["asset_slots"] = _slots_used(kept, source.get("asset_slots", []), ctx)
    source["unknowns"] = _union([capabilities.RULES_UNKNOWN], source.get("unknowns", []))
    source["behaviors"] = [b for b in source["behaviors"] if not GIVEN_WHEN_THEN.match(b)]
    source["acceptance_criteria"] = capabilities.criteria(source["title"])


def _resummarize(source: dict, held: int, parts: list[str]) -> None:
    kept = len(source.get("placements", []))
    head = source["summary"].split(SPLIT_NOTE)[0].rstrip()
    source["summary"] = f"{head}{SPLIT_NOTE}it keeps {kept} of its {held} source file(s); {', '.join(parts)} hold the rest."


def _part_ids(edit: dict) -> list[str]:
    return [p["capability_id"] for p in edit["parts"]]


def _add_parts(caps: dict, source: dict, edit: dict, ctx: Context) -> None:
    caps.update({part["capability_id"]: _part(source, part, ctx) for part in edit["parts"]})


def _split(caps: dict, edit: dict, ctx: Context) -> str:
    source = _need(caps, edit["capability_id"])
    held = len(source.get("placements", []))
    moved = _split_files(caps, source, edit, ctx)
    _add_parts(caps, source, edit, ctx)
    _remove(source, moved, ctx)
    _resummarize(source, held, _part_ids(edit))
    return f"split {', '.join(_part_ids(edit))} out of {edit['capability_id']}"


def _rename(caps: dict, edit: dict, ctx: Context) -> str:
    _need(caps, edit["capability_id"])
    new = edit.get("to")
    if not new:
        raise CurateRefused("rename needs a to id")
    _free(caps, new)
    caps[new] = {**caps.pop(edit["capability_id"]), "capability_id": new}
    return f"renamed {edit['capability_id']} to {new}"


def _drop(caps: dict, edit: dict, ctx: Context) -> str:
    _need(caps, edit["capability_id"])
    del caps[edit["capability_id"]]
    return f"dropped {edit['capability_id']}"


def _set(caps: dict, edit: dict, ctx: Context) -> str:
    cap = _need(caps, edit["capability_id"])
    fields = {k: edit[k] for k in SET_FIELDS if k in edit}
    if not fields:
        raise CurateRefused("set needs kind, title or summary")
    cap.update(fields)
    if "kind" in fields and cap.get("decision_source", "default") == "default":
        cap.update(decision=capabilities.default_decision(fields["kind"]), decision_source="default")
    return f"set {', '.join(sorted(fields))} of {edit['capability_id']}"


def _checked_rules(edit: dict) -> tuple[list[str], list[str]]:
    rules, tests = edit.get("behaviors") or [], edit.get("acceptance_criteria") or []
    if not rules or not tests:
        raise CurateRefused("rules needs behaviors and acceptance_criteria")
    loose = [r for r in rules if not GIVEN_WHEN_THEN.match(r)]
    if loose:
        raise CurateRefused(f"each behavior must read 'Given ... when ... then ...': {loose[0]!r}")
    return rules, tests


def _authored(unknown: str) -> bool:
    return unknown in (capabilities.RULES_UNKNOWN, capabilities.NO_TESTS) or unknown.endswith(capabilities.TESTS_BY_NAME)


def _rules(caps: dict, edit: dict, ctx: Context) -> str:
    cap = _need(caps, edit["capability_id"])
    rules, tests = _checked_rules(edit)
    cap.update(behaviors=list(rules), acceptance_criteria=list(tests),
               unknowns=[u for u in cap["unknowns"] if not _authored(u)])
    return f"wrote {len(rules)} behavior rule(s) for {edit['capability_id']}"


def _capture_doc(body: bytes):
    try:
        doc = json.loads(body, object_pairs_hook=_no_duplicates)
        app_scan.require_shallow(doc)
        return doc
    except (ValueError, RecursionError, CurateRefused):
        return None


def valid_capture(body: bytes, run: str, task_id: str) -> bool:
    doc = _capture_doc(body)
    return (isinstance(doc, dict) and not schema.validate(doc, state.load_schema(CAPTURE_SCHEMA))
            and doc["capture_id"] == run and doc["task_id"] == task_id)


def _checked_captures(edit: dict, ctx: Context) -> list[str]:
    captures = edit.get("captures") or []
    missing = sorted(c for c in set(captures) if not ctx.capture(c))
    if not captures or missing:
        raise CurateRefused("add needs captures that are valid capture records of this task in C/runs; "
                            f"missing or invalid capture {', '.join(missing) or 'list'}")
    return sorted(captures)


def _observed_head(edit: dict, captures: list[str], ctx: Context) -> dict:
    cid, kind = edit["capability_id"], edit.get("kind") or "feature"
    return {"capability_id": cid, "clean_id": ctx.clean(cid), "kind": kind,
            "title": edit.get("title") or cid.replace("-", " ").capitalize(),
            "summary": edit.get("summary") or f"Observed in {len(captures)} web capture(s).",
            "decision": capabilities.default_decision(kind), "decision_source": "default"}


def _observed(head: dict, captures: list[str]) -> dict:
    return {**head, "behaviors": [], "acceptance_criteria": capabilities.criteria(head["title"]), "depends_on": [],
            "evidence_files": [CAPTURE_FILE.format(c) for c in captures],
            "unknowns": [capabilities.RULES_UNKNOWN, capabilities.NO_TESTS], "asset_slots": [], "placements": []}


def _add(caps: dict, edit: dict, ctx: Context) -> str:
    _fresh(caps, edit["capability_id"], ctx)
    captures = _checked_captures(edit, ctx)
    caps[edit["capability_id"]] = _observed(_observed_head(edit, captures, ctx), captures)
    return f"added {edit['capability_id']} from {', '.join(captures)}"


OPERATIONS = {"merge": _merge, "split": _split, "rename": _rename, "drop": _drop, "set": _set, "rules": _rules,
              "add": _add}


def _record(edit: dict, by: str, at: str, detail: str) -> dict:
    reason = {"reason": edit["reason"]} if edit.get("reason") else {}
    return {"op": edit["op"], "capability_id": edit["capability_id"], "by": by, "at": at, "detail": detail, **reason}


def _apply_one(caps: dict, n: int, edit: dict, ctx: Context) -> str:
    try:
        return OPERATIONS[edit["op"]](caps, edit, ctx)
    except CurateRefused as e:
        raise CurateRefused(f"edit {n} ({edit['op']} {edit['capability_id']}): {e}") from None


def _reset_graph(doc: dict) -> None:
    for cap in doc["capabilities"]:
        cap["depends_on"] = []
        cap.pop("wave", None)
    if capabilities.EMPTY_DEPENDS not in doc["unknowns"]:
        doc["unknowns"].append(capabilities.EMPTY_DEPENDS)


def _run_edits(caps: dict, edits: dict, at: str, ctx: Context) -> list[dict]:
    return [_record(edit, edit.get("by") or edits["author"], at, _apply_one(caps, n, edit, ctx))
            for n, edit in enumerate(edits["edits"], start=1)]


def _refuse_shared(caps: list[dict]) -> None:
    shared = state.shared_clean_ids(caps)
    if shared:
        raise CurateRefused(f"2 capabilities share the clean id {', '.join(shared)}")


def apply(doc: dict, edits: dict, at: str, ctx: Context) -> dict:
    out = copy.deepcopy(doc)
    caps = {c["capability_id"]: c for c in out["capabilities"]}
    records = _run_edits(caps, edits, at, ctx)
    out["capabilities"] = [caps[cid] for cid in sorted(caps)]
    _refuse_shared(out["capabilities"])
    out["curation"] = [*out.get("curation", []), *records]
    _reset_graph(out)
    return out
