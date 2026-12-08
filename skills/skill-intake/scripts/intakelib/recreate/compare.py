from __future__ import annotations

import json
import re
from pathlib import Path

from .. import schema
from ..task import TaskError
from . import state

LIST_KIND = "capability-list"
REPORT_KIND = "capability-compare"
ID = re.compile(r"^[a-z0-9][a-z0-9-]{0,63}$")
SPACE = re.compile(r"\s+")
LITERAL = re.compile(r"(\"[^\"]*\"|`[^`]*`)")
UNCHANGED, CHANGED, UNKNOWN = "unchanged", "changed", "unknown_coverage"
EXPORTED = "internal"
MAX_INPUT_BYTES = 16 * 1024 * 1024


class _Duplicate(ValueError):
    pass


def _unique_keys(pairs: list[tuple[str, object]]) -> dict:
    out: dict = {}
    for key, value in pairs:
        if key in out:
            raise _Duplicate(f"the key {key!r} appears more than once in 1 object")
        out[key] = value
    return out


def _bytes(path: Path) -> bytes:
    try:
        with open(path, "rb") as fh:
            data = fh.read(MAX_INPUT_BYTES + 1)
    except OSError as e:
        raise TaskError(f"cannot read {path}: {e.strerror}") from None
    if len(data) > MAX_INPUT_BYTES:
        raise TaskError(f"{path} is larger than {MAX_INPUT_BYTES} bytes")
    return data


def _decode(path: Path, data: bytes):
    try:
        doc = json.loads(data.decode("utf-8"), object_pairs_hook=_unique_keys)
        json.dumps(doc, ensure_ascii=False).encode("utf-8")
    except (ValueError, RecursionError) as e:
        raise TaskError(f"{path} is not valid JSON: {str(e)[:200]}") from None
    return doc


def _read(path: Path):
    return _decode(path, _bytes(path))


def _require_unique(path: Path, caps: list[dict]) -> None:
    ids = [c["capability_id"] for c in caps]
    twice = sorted({cid for cid in ids if ids.count(cid) > 1})
    if twice:
        raise TaskError(f"{path} lists capability_id {twice[0]!r} more than once")


def load_list(path: Path) -> dict:
    doc = _read(path)
    errors = schema.validate(doc, state.load_schema(LIST_KIND))
    if not errors and type(doc["schema_version"]) is not int:
        errors = ["$.schema_version: must be the integer 1"]
    if errors:
        raise TaskError(f"{path} fails {LIST_KIND}.schema.json: {'; '.join(errors[:5])}")
    _require_unique(path, doc["capabilities"])
    return doc


def load_map(path: Path) -> dict[str, str]:
    doc = _read(path)
    if not isinstance(doc, dict):
        raise TaskError(f"{path} must be a JSON object of outside_id to internal_id")
    for key, value in doc.items():
        if not isinstance(value, str) or not ID.match(key) or not ID.match(value):
            raise TaskError(f"{path}: entry {key!r} must map a capability_id to a capability_id")
    return doc


def _prose(text: str) -> str:
    return SPACE.sub(" ", text).casefold()


def _rule(text: str) -> str:
    parts = LITERAL.split(text.strip())
    return "".join(part if n % 2 else _prose(part) for n, part in enumerate(parts))


def _rules(cap: dict) -> dict[str, str]:
    out: dict[str, str] = {}
    for text in cap["behaviors"]:
        out.setdefault(_rule(text), text)
    return out


def _covered(cap: dict) -> bool:
    return bool(cap["behaviors"]) and not cap["unknowns"]


def _difference(differs: bool, comparable: bool) -> str:
    if not differs:
        return UNCHANGED
    return CHANGED if comparable else UNKNOWN


def _status(outside: dict, inside: dict, difference: str) -> str:
    return difference if _covered(outside) and _covered(inside) else UNKNOWN


def _diff(outside: dict, inside: dict) -> tuple[list[str], list[str]]:
    ours, theirs = _rules(outside), _rules(inside)
    added = sorted(text for key, text in ours.items() if key not in theirs)
    removed = sorted(text for key, text in theirs.items() if key not in ours)
    return added, removed


def _match(outside: dict, inside: dict, comparable: bool) -> dict:
    added, removed = _diff(outside, inside)
    return {
        "outside_id": outside["capability_id"],
        "inside_id": inside["capability_id"],
        "title": outside["title"],
        "status": _status(outside, inside, _difference(bool(added or removed), comparable)),
        "behaviors_added": added,
        "behaviors_removed": removed,
    }


def _target(cid: str, mapping: dict[str, str], inside: dict[str, dict]) -> str:
    target = mapping.get(cid, cid)
    if cid in mapping and target not in inside:
        raise TaskError(f"the map sends outside capability {cid!r} to internal {target!r}, "
                        "which the internal list does not have")
    return target


def _targets(outside: list[dict], mapping: dict[str, str], inside: dict[str, dict]) -> list[str]:
    owner: dict[str, str] = {}
    for cap in outside:
        cid = cap["capability_id"]
        target = _target(cid, mapping, inside)
        if target in owner:
            raise TaskError(f"outside capabilities {owner[target]!r} and {cid!r} both match internal {target!r}")
        owner[target] = cid
    return list(owner)


def _side(doc: dict) -> dict:
    target = doc["target"]
    return {"kind": target["kind"], "name": target.get("name"),
            "commit": target.get("source", {}).get("commit")}


def _single(cap: dict) -> dict:
    return {"capability_id": cap["capability_id"], "title": cap["title"]}


def _counts(report: dict) -> dict:
    statuses = [m["status"] for m in report["in_both"]]
    counts = {group: len(report[group]) for group in ("only_outside", "only_inside", "in_both")}
    counts.update({status: statuses.count(status) for status in (UNCHANGED, CHANGED, UNKNOWN)})
    return counts


def _unused(mapping: dict[str, str], outside: list[dict]) -> list[dict]:
    outside_ids = {c["capability_id"] for c in outside}
    return [{"outside_id": k, "inside_id": mapping[k]} for k in sorted(mapping) if k not in outside_ids]


def _checked(report: dict) -> dict:
    errors = schema.validate(report, state.load_schema(REPORT_KIND))
    if errors:
        raise AssertionError(f"compare built a report that fails {REPORT_KIND}.schema.json: {'; '.join(errors[:5])}")
    return report


def _only_inside(inside: dict[str, dict], in_both: list[dict]) -> list[dict]:
    matched = {m["inside_id"] for m in in_both}
    return [_single(inside[k]) for k in sorted(inside) if k not in matched]


def _comparable(outside_doc: dict, inside_doc: dict) -> bool:
    return (outside_doc["target"]["kind"] == EXPORTED) == (inside_doc["target"]["kind"] == EXPORTED)


def _pairs(outside_doc: dict, inside: dict[str, dict], mapping: dict[str, str]) -> list[tuple[dict, dict | None]]:
    outside = sorted(outside_doc["capabilities"], key=lambda c: c["capability_id"])
    return [(o, inside.get(t)) for o, t in zip(outside, _targets(outside, mapping, inside))]


def _groups(pairs: list[tuple[dict, dict | None]], inside: dict[str, dict], comparable: bool) -> dict:
    in_both = [_match(o, i, comparable) for o, i in pairs if i is not None]
    return {
        "only_outside": [_single(o) for o, i in pairs if i is None],
        "only_inside": _only_inside(inside, in_both),
        "in_both": in_both,
    }


def compare(outside_doc: dict, inside_doc: dict, mapping: dict[str, str]) -> dict:
    inside = {c["capability_id"]: c for c in inside_doc["capabilities"]}
    report = {"schema_version": 1, "outside": _side(outside_doc), "inside": _side(inside_doc)}
    report.update(_groups(_pairs(outside_doc, inside, mapping), inside, _comparable(outside_doc, inside_doc)))
    report["unused_mappings"] = _unused(mapping, outside_doc["capabilities"])
    report["counts"] = _counts(report)
    return _checked(report)


def _only_outside_line(report: dict) -> str:
    ids = [c["capability_id"] for c in report["only_outside"]]
    return f"; only outside: {', '.join(ids)}" if ids else ""


def summary(report: dict) -> str:
    n = report["counts"]
    return (f"{n['only_outside']} only outside, {n['only_inside']} only inside, {n['in_both']} in both "
            f"({n['unchanged']} unchanged, {n['changed']} changed, {n['unknown_coverage']} unknown coverage)"
            f"{_only_outside_line(report)}")
