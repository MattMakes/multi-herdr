from __future__ import annotations

import json
import os
import re
import stat
from collections import Counter
from pathlib import Path

from .. import schema
from ..task import TaskError
from . import state

LIST_KIND = "capability-list"
REPORT_KIND = "capability-compare"
ID = re.compile(r"[a-z0-9][a-z0-9-]{0,63}")
CLEAN_ID = re.compile(r"u-[0-9a-f]{12}")
SPACE = re.compile(r"\s+")
QUOTES = frozenset('"`')
UNCHANGED, CHANGED, UNKNOWN = "unchanged", "changed", "unknown_coverage"
EXPORTED = "internal"
MAX_INPUT_BYTES = 16 * 1024 * 1024
MAX_DEPTH = 64


class _Duplicate(ValueError):
    pass


def _unique_keys(pairs: list[tuple[str, object]]) -> dict:
    out: dict = {}
    for key, value in pairs:
        if key in out:
            raise _Duplicate(f"the key {key!r} appears more than once in 1 object")
        out[key] = value
    return out


def _regular(fh, path: Path) -> bytes:
    if not stat.S_ISREG(os.fstat(fh.fileno()).st_mode):
        raise TaskError(f"{path} is not a regular file")
    return fh.read(MAX_INPUT_BYTES + 1)


def _bytes(path: Path) -> bytes:
    try:
        with os.fdopen(os.open(path, os.O_RDONLY | os.O_NONBLOCK), "rb") as fh:
            data = _regular(fh, path)
    except OSError as e:
        raise TaskError(f"cannot read {path}: {e.strerror}") from None
    if len(data) > MAX_INPUT_BYTES:
        raise TaskError(f"{path} is larger than {MAX_INPUT_BYTES} bytes")
    return data


def _require_shallow(doc) -> None:
    stack = [(doc, 1)]
    while stack:
        item, depth = stack.pop()
        if depth > MAX_DEPTH:
            raise ValueError(f"the document nests deeper than {MAX_DEPTH} levels")
        children = item.values() if isinstance(item, dict) else item if isinstance(item, list) else ()
        stack.extend((child, depth + 1) for child in children)


def _decode(path: Path, data: bytes):
    try:
        doc = json.loads(data.decode("utf-8"), object_pairs_hook=_unique_keys)
        _require_shallow(doc)
        json.dumps(doc, ensure_ascii=False).encode("utf-8")
    except (ValueError, RecursionError) as e:
        raise TaskError(f"{path} is not valid JSON: {str(e)[:200]}") from None
    return doc


def _read(path: Path):
    return _decode(path, _bytes(path))


def _id_problem(cap: dict) -> str | None:
    cid, clean = cap["capability_id"], cap.get("clean_id")
    checks = (
        (ID.fullmatch(cid), f"capability_id {cid!r} is not a capability id"),
        (clean is not None, f"capability {cid!r} has no clean_id; compare matches capabilities by clean_id"),
        (CLEAN_ID.fullmatch(clean or ""), f"capability {cid!r} has clean_id {clean!r}, which is not a clean id"),
    )
    return next((message for passed, message in checks if not passed), None)


def _require_ids(path: Path, cap: dict) -> None:
    problem = _id_problem(cap)
    if problem:
        raise TaskError(f"{path}: {problem}")


def _require_unique(path: Path, caps: list[dict], key: str) -> None:
    counts = Counter(c[key] for c in caps)
    twice = sorted(value for value, n in counts.items() if n > 1)
    if twice:
        raise TaskError(f"{path} lists {key} {twice[0]!r} more than once")


def _require_schema(path: Path, doc) -> None:
    errors = schema.validate(doc, state.load_schema(LIST_KIND))
    if not errors and type(doc["schema_version"]) is not int:
        errors = ["$.schema_version: must be the integer 1"]
    if errors:
        raise TaskError(f"{path} fails {LIST_KIND}.schema.json: {'; '.join(errors[:5])}")


def load_list(path: Path) -> dict:
    doc = _read(path)
    _require_schema(path, doc)
    for cap in doc["capabilities"]:
        _require_ids(path, cap)
    _require_unique(path, doc["capabilities"], "capability_id")
    _require_unique(path, doc["capabilities"], "clean_id")
    return doc


def load_map(path: Path) -> dict[str, str]:
    doc = _read(path)
    if not isinstance(doc, dict):
        raise TaskError(f"{path} must be a JSON object of outside_id to internal_id")
    for key, value in doc.items():
        if not isinstance(value, str) or not ID.fullmatch(key) or not ID.fullmatch(value):
            raise TaskError(f"{path}: entry {key!r} must map a capability_id to a capability_id")
    return doc


def _prose(text: str) -> str:
    return SPACE.sub(" ", text).casefold()


def _close(text: str, j: int, quote: str) -> int | None:
    while j < len(text):
        if text[j] == quote:
            return j
        j += 2 if text[j] == "\\" else 1
    return None


def _quote_end(text: str, i: int, unclosed: set[str]) -> int | None:
    quote = text[i]
    if quote not in QUOTES or quote in unclosed:
        return None
    close = _close(text, i + 1, quote)
    if close is None:
        unclosed.add(quote)
    return close


def _literals(text: str) -> list[str]:
    parts, start, i, unclosed = [], 0, 0, set()
    while i < len(text):
        close = _quote_end(text, i, unclosed)
        if close is None:
            i += 2 if text[i] == "\\" else 1
            continue
        parts += [text[start:i], text[i:close + 1]]
        start = i = close + 1
    return parts + [text[start:]]


def _rule(text: str) -> str:
    parts = _literals(text.strip())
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


def _mapped(cid: str, mapping: dict[str, str], inside: dict[str, dict]) -> str:
    target = mapping[cid]
    if target not in inside:
        raise TaskError(f"the map sends outside capability {cid!r} to internal {target!r}, "
                        "which the internal list does not have")
    return target


def _target(cap: dict, mapping: dict[str, str], inside: dict[str, dict], by_clean: dict[str, str]) -> str | None:
    cid = cap["capability_id"]
    return _mapped(cid, mapping, inside) if cid in mapping else by_clean.get(cap["clean_id"])


def _one_owner(outside: list[dict], targets: list[str | None]) -> None:
    owner: dict[str, str] = {}
    for cap, target in zip(outside, targets):
        if target in owner:
            raise TaskError(f"outside capabilities {owner[target]!r} and {cap['capability_id']!r} "
                            f"both match internal {target!r}")
        owner.update({target: cap["capability_id"]} if target else {})


def _targets(outside: list[dict], mapping: dict[str, str], inside: dict[str, dict]) -> list[str | None]:
    by_clean = {c["clean_id"]: k for k, c in inside.items()}
    targets = [_target(cap, mapping, inside, by_clean) for cap in outside]
    _one_owner(outside, targets)
    return targets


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
    return [(o, inside[t] if t else None) for o, t in zip(outside, _targets(outside, mapping, inside))]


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


def no_clean_match_line(report: dict, mapping: dict[str, str]) -> str | None:
    by_clean = [m for m in report["in_both"] if m["outside_id"] not in mapping]
    n = report["counts"]
    if by_clean or not (n["only_outside"] + n["in_both"] and n["only_inside"] + n["in_both"]):
        return None
    return "0 rows matched by clean_id; the lists come from 2 different apps or 2 state bases: --map FILE gives the pairs"


def unproven_lineage_line(outside_doc: dict, inside_doc: dict, report: dict, mapping: dict[str, str]) -> str | None:
    by_clean = [m for m in report["in_both"] if m["outside_id"] not in mapping]
    tasks = {outside_doc.get("task_id"), inside_doc.get("task_id")}
    if not by_clean or (len(tasks) == 1 and None not in tasks):
        return None
    return (f"{len(by_clean)} rows matched by clean_id across 2 tasks; a clean_id names a capability id, "
            "not an app: if the lists come from 2 different apps, --map FILE gives the pairs")


def summary(report: dict) -> str:
    n = report["counts"]
    return (f"{n['only_outside']} only outside, {n['only_inside']} only inside, {n['in_both']} in both "
            f"({n['unchanged']} unchanged, {n['changed']} changed, {n['unknown_coverage']} unknown coverage)"
            f"{_only_outside_line(report)}")
