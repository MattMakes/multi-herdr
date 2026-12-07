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
UNCHANGED, CHANGED, UNKNOWN = "unchanged", "changed", "unknown_coverage"
PACKET_KEYS = ("schema_version", "task_id", "target", "licence", "asset_manifest", "unknowns")


def _read(path: Path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except OSError as e:
        raise TaskError(f"cannot read {path}: {e.strerror}") from None
    except (UnicodeDecodeError, json.JSONDecodeError) as e:
        raise TaskError(f"{path} is not JSON: {e}") from None


def _require_unique(path: Path, caps: list[dict]) -> None:
    ids = [c["capability_id"] for c in caps]
    twice = sorted({cid for cid in ids if ids.count(cid) > 1})
    if twice:
        raise TaskError(f"{path} lists capability_id {twice[0]!r} more than once")


def load_list(path: Path) -> dict:
    doc = _read(path)
    errors = schema.validate(doc, state.load_schema(LIST_KIND))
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


def _rule(text: str) -> str:
    return SPACE.sub(" ", text).strip().casefold()


def _rules(cap: dict) -> dict[str, str]:
    out: dict[str, str] = {}
    for text in cap["behaviors"]:
        out.setdefault(_rule(text), text)
    return out


def _status(outside: dict, inside: dict, differs: bool) -> str:
    if not (outside["behaviors"] and inside["behaviors"]):
        return UNKNOWN
    if differs:
        return CHANGED
    return UNKNOWN if outside["unknowns"] or inside["unknowns"] else UNCHANGED


def _diff(outside: dict, inside: dict) -> tuple[list[str], list[str]]:
    ours, theirs = _rules(outside), _rules(inside)
    added = sorted(text for key, text in ours.items() if key not in theirs)
    removed = sorted(text for key, text in theirs.items() if key not in ours)
    return added, removed


def _match(outside: dict, inside: dict) -> dict:
    added, removed = _diff(outside, inside)
    return {
        "outside_id": outside["capability_id"],
        "inside_id": inside["capability_id"],
        "title": outside["title"],
        "status": _status(outside, inside, bool(added or removed)),
        "behaviors_added": added,
        "behaviors_removed": removed,
    }


def _targets(outside: list[dict], mapping: dict[str, str]) -> list[str]:
    owner: dict[str, str] = {}
    for cap in outside:
        cid = cap["capability_id"]
        target = mapping.get(cid, cid)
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


def _groups(outside: list[dict], inside: dict[str, dict], targets: list[str]) -> dict:
    pairs = [(o, inside.get(t)) for o, t in zip(outside, targets)]
    in_both = [_match(o, i) for o, i in pairs if i is not None]
    return {
        "only_outside": [_single(o) for o, i in pairs if i is None],
        "only_inside": _only_inside(inside, in_both),
        "in_both": in_both,
    }


def compare(outside_doc: dict, inside_doc: dict, mapping: dict[str, str]) -> dict:
    outside = sorted(outside_doc["capabilities"], key=lambda c: c["capability_id"])
    inside = {c["capability_id"]: c for c in inside_doc["capabilities"]}
    report = {"schema_version": 1, "outside": _side(outside_doc), "inside": _side(inside_doc)}
    report.update(_groups(outside, inside, _targets(outside, mapping)))
    report["unused_mappings"] = _unused(mapping, outside)
    report["counts"] = _counts(report)
    return _checked(report)


def selection(outside_doc: dict, report: dict) -> dict:
    wanted = {c["capability_id"] for c in report["only_outside"]}
    wanted |= {m["outside_id"] for m in report["in_both"] if m["status"] == CHANGED}
    packet = {key: outside_doc[key] for key in PACKET_KEYS if key in outside_doc}
    caps = sorted((c for c in outside_doc["capabilities"] if c["capability_id"] in wanted), key=lambda c: c["capability_id"])
    packet["capabilities"] = [dict(c, decision="pending") for c in caps]
    return packet


def summary(report: dict) -> str:
    n = report["counts"]
    return (f"{n['only_outside']} only outside, {n['only_inside']} only inside, {n['in_both']} in both "
            f"({n['unchanged']} unchanged, {n['changed']} changed, {n['unknown_coverage']} unknown coverage)")
