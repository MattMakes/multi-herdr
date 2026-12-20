from __future__ import annotations

import hashlib
import json
import re
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple
from urllib.parse import parse_qsl, urlsplit

from .. import schema
from ..task import Task, TaskError, now
from . import app_scan, authority, runner, standin, state

KIND = "scenario-compare"
FOLDER = "scenario-compare"
SCENARIO_KIND = "scenario"
MAX_STEPS = 200
RECORD_LIMIT = 8 << 20
MAX_RECORDS = 1000
LISTED = 20
VERSION = 1
SAME, DIFFERENT, UNKNOWN, ABSENT = "same", "different", "unknown", "absent"
PAGE_CHECKED = "page-compared"
NOT_RECORDED = "not-recorded"
RULES = [
    "steps align by index; a step aligns only when its action and its inputs are equal after the URL rule",
    "URL: the origin becomes a token, the path stays, the query pairs are sorted, the fragment is dropped",
    "origin token: the origin of the first navigate step is page; each other origin is origin-N in seq order",
    "a transaction is excluded when its URL is not http or https, its path ends with .js, .mjs, .cjs, .css or "
    ".map, or its response media type is HTML, CSS, JavaScript, image, font, audio or video",
    "transaction key: method, origin token, path, sorted query, status or failure stage, redirect count, "
    "request body digest and response body digest",
    "body: JSON text is parsed and written with sorted keys; other text stays; a binary body is its byte "
    "count; a truncated body is marked",
    "headers, timings and seq numbers are ignored; the transactions of a step compare as a multiset",
    "page text: the #text nodes in order, outside script, style, noscript and template, joined by a newline",
    "accessibility text: role, aria-label and placeholder of each element that has 1 of them, in order",
    "screenshot: the sha256 of the PNG that the capture recorded",
]
RULES_SHA256 = hashlib.sha256(json.dumps(RULES).encode("utf-8")).hexdigest()
ASSET_SUFFIXES = (".js", ".mjs", ".cjs", ".css", ".map")
ASSET_MEDIA = re.compile(r"(?:text/html|text/css|image/|font/|audio/|video/|.*javascript)")
WEB_SCHEMES = ("http", "https")
HIDDEN = frozenset(("script", "style", "noscript", "template"))
A11Y = ("role", "aria-label", "placeholder")
SCENARIO_PATH = re.compile(r"C/runs/w-[0-9a-f]{16}/scenario\.json")
RECORD_PATH = re.compile(rf"C/{FOLDER}/w-[0-9a-f]{{16}}_w-[0-9a-f]{{16}}\.json")


@dataclass(frozen=True)
class Run:
    path: str
    sha256: str
    capture_sha256: str
    doc: dict
    capture: dict
    units: tuple[str, ...]


@dataclass(frozen=True)
class Side:
    run: Run
    step: dict
    tokens: dict


def _sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _digest(text: str) -> str:
    return _sha256(text.encode("utf-8", "surrogatepass"))


def _shallow(rel: str, doc) -> None:
    try:
        app_scan.require_shallow(doc)
    except ValueError as e:
        raise TaskError(f"refused {rel}: {e}") from None


def _trusted(t: Task, rel: str) -> authority.Trusted:
    found = authority.trusted(t, t.c / rel)
    if len(found.body) > standin.CAPTURE_LIMIT:
        raise TaskError(f"refused {rel}: it is larger than {standin.CAPTURE_LIMIT} bytes")
    _shallow(rel, found.doc)
    return found


def _steps_problem(steps: list[dict]) -> str | None:
    if len(steps) > MAX_STEPS:
        return f"it has more than {MAX_STEPS} steps"
    return None if len({s["index"] for s in steps}) == len(steps) else "it repeats a step index"


def load_run(t: Task, given: str) -> Run:
    rel = runner.relative_to(t.c, given)
    found = _trusted(t, rel)
    source = standin.load_captures(t, [], [str(t.c / rel)])[0]
    problem = _steps_problem(found.doc["steps"])
    if problem:
        raise TaskError(f"refused {rel}: {problem}")
    _shallow(found.doc["capture"], source.capture)
    capture_sha256 = _sha256(authority.check(t, t.c / found.doc["capture"]))
    return Run(rel, found.sha256, capture_sha256, found.doc, source.capture, source.units)


def origin_of(url) -> str | None:
    parts = urlsplit(url) if isinstance(url, str) else None
    if parts is None or parts.scheme not in WEB_SCHEMES or not parts.netloc:
        return None
    return f"{parts.scheme}://{parts.netloc}".lower()


def web_origin(t: Task) -> str:
    web = t.manifest.get("web")
    found = origin_of(web.get("origin")) if isinstance(web, dict) else None
    if found is None:
        raise TaskError(f"refused: {t.c / 'task.json'} has no web.origin; scenario-compare needs a web task")
    return found


def _navigations(doc: dict) -> list[str | None]:
    return [origin_of((s.get("inputs") or {}).get("url")) for s in doc["steps"] if s["action"] == "navigate"]


def _pair_problem(ref: Run, cand: Run) -> str | None:
    if ref.path == cand.path:
        return "the reference and the candidate are the same run"
    if ref.doc["name"] != cand.doc["name"]:
        return f"the reference runs scenario name {ref.doc['name']!r} and the candidate {cand.doc['name']!r}"
    return None


def _origin_problem(ref: Run, cand: Run, outside: str) -> str | None:
    if _navigations(ref.doc)[:1] != [outside]:
        return f"the first navigate step of the reference is not on the outside origin {outside}"
    found = _navigations(cand.doc)
    if found and found[0] and outside not in found:
        return None
    return f"the candidate must start with a navigate step and never navigate to the outside origin {outside}"


def check_sides(ref: Run, cand: Run, outside: str) -> None:
    problem = _pair_problem(ref, cand) or _origin_problem(ref, cand, outside)
    if problem:
        raise TaskError(f"refused: {problem}")


def is_asset(row: dict) -> bool:
    parts = urlsplit(row["url"])
    media = (row.get("mime") or "").split(";")[0].strip().lower()
    return parts.scheme not in WEB_SCHEMES or parts.path.endswith(ASSET_SUFFIXES) or bool(ASSET_MEDIA.match(media))


def tokens_of(run: Run) -> dict:
    found = {_navigations(run.doc)[0]: "page"}
    for row in sorted(run.capture["http"], key=lambda r: r["seq"]):
        origin = origin_of(row["url"])
        if origin and origin not in found and not is_asset(row):
            found[origin] = f"origin-{len(found)}"
    return found


def local_url(url: str, tokens: dict) -> list:
    parts = urlsplit(url)
    query = sorted(parse_qsl(parts.query, keep_blank_values=True))
    return [tokens.get(origin_of(url), "other"), parts.path or "/", [list(pair) for pair in query]]


def _canonical(text: str) -> str:
    try:
        return json.dumps(json.loads(text), sort_keys=True, separators=(",", ":"))
    except (ValueError, RecursionError):
        return text


def body_digest(value: dict | None) -> str | None:
    if value is None:
        return None
    if value["binary"] or value["text"] is None:
        return f"binary:{value['bytes']}"
    mark = "truncated:" if value["truncated"] else "text:"
    return _digest(mark + _canonical(value["text"]))


def transaction_key(row: dict, tokens: dict) -> str:
    origin, path, query = local_url(row["url"], tokens)
    failure = row.get("failure")
    key = {"method": row["method"].upper(), "origin": origin, "path": path, "query": query,
           "status": f"failed:{failure['stage']}" if failure else row["status"], "redirects": len(row["redirects"]),
           "request": body_digest(row["request_body"]), "response": body_digest(row["response_body"])}
    return json.dumps(key, sort_keys=True)


def _shape(side: Side) -> list:
    inputs = dict(side.step.get("inputs") or {})
    if isinstance(inputs.get("url"), str):
        inputs["url"] = local_url(inputs["url"], side.tokens)
    return [side.step["action"], inputs]


def _evidence(side: Side) -> dict:
    return side.step.get("evidence") or {}


def _blocked(sides: tuple[Side, Side]) -> str | None:
    if any(s.step.get("evidence") is None for s in sides):
        return "no-evidence"
    return "evidence-lost" if any(_evidence(s).get("failures") for s in sides) else None


def _lossy(run: Run) -> bool:
    capture = run.capture
    return bool(capture.get("dropped") or capture.get("lost") or capture.get("failures"))


def _step_rows(side: Side) -> list[dict]:
    seqs = set(_evidence(side).get("http") or [])
    return [r for r in side.run.capture["http"] if r["seq"] in seqs or r["step"] == side.step["index"]]


def _kept(side: Side) -> tuple[Counter, int]:
    rows = _step_rows(side)
    kept = [r for r in rows if not is_asset(r)]
    return Counter(transaction_key(r, side.tokens) for r in kept), len(rows) - len(kept)


def _listed(found: Counter) -> list[dict]:
    return [json.loads(key) for key in sorted(found.elements())][:LISTED]


def _network_state(sides: tuple[Side, Side], blocked: str | None, differs: bool) -> tuple[str, str | None]:
    reason = blocked or ("capture-loss" if any(_lossy(s.run) for s in sides) else None)
    if reason:
        return UNKNOWN, reason
    return (DIFFERENT, None) if differs else (SAME, None)


def _only(only: tuple[Counter, Counter]) -> dict:
    return {"only_counts": {"reference": sum(only[0].values()), "candidate": sum(only[1].values())},
            "only_reference": _listed(only[0]), "only_candidate": _listed(only[1])}


def network(sides: tuple[Side, Side], blocked: str | None) -> dict:
    kept = [_kept(s) for s in sides]
    only = (kept[0][0] - kept[1][0], kept[1][0] - kept[0][0])
    state_, reason = _network_state(sides, blocked, bool(only[0] or only[1]))
    return {"state": state_, "reason": reason, "excluded": {"reference": kept[0][1], "candidate": kept[1][1]},
            **_only(only)}


def _dom_row(side: Side) -> tuple[dict | None, str | None]:
    seq = _evidence(side).get("dom")
    if seq is None:
        return None, None
    row = next((r for r in side.run.capture["dom"] if r["seq"] == seq), None)
    if row is None:
        return None, "dom-not-recorded"
    return (None, "dom-truncated") if row["truncated"] else (row, None)


def page_text(nodes: list[dict]) -> str:
    lines, hidden_below = [], None
    for node in nodes:
        if hidden_below is not None and node["depth"] > hidden_below:
            continue
        hidden_below = node["depth"] if node["name"] in HIDDEN else None
        text = " ".join((node["text"] or "").split())
        lines += [text] if node["name"] == "#text" and text else []
    return "\n".join(lines)


def accessibility_text(nodes: list[dict]) -> str:
    rows = ([f"{k}={n['attrs'][k]}" for k in A11Y if k in n["attrs"]] for n in nodes)
    return "\n".join(";".join(row) for row in rows if row)


def _text_seen(side: Side) -> tuple[str | None, str | None]:
    row, reason = _dom_row(side)
    return (_digest(page_text(row["nodes"])), None) if row else (None, reason)


def _accessibility_seen(side: Side) -> tuple[str | None, str | None]:
    row, reason = _dom_row(side)
    return (_digest(accessibility_text(row["nodes"])), None) if row else (None, reason)


def _shot_seen(side: Side) -> tuple[str | None, str | None]:
    seq = _evidence(side).get("screenshot")
    if seq is None:
        return None, None
    row = next((r for r in side.run.capture["screenshots"] if r["seq"] == seq), None)
    return (row["sha256"], None) if row and row["sha256"] else (None, "screenshot-invalid")


def _aspect(state_: str, reason: str | None, ref=None, cand=None) -> dict:
    return {"state": state_, "reason": reason, "reference": ref, "candidate": cand}


def _presence(a: str | None, b: str | None) -> str | None:
    return "one-side-absent" if (a is None) != (b is None) else None


def _compared(a: str | None, b: str | None) -> dict:
    if a is None:
        return _aspect(ABSENT, None)
    return _aspect(SAME if a == b else DIFFERENT, None, a, b)


def judge(seen: list[tuple[str | None, str | None]]) -> dict:
    (a, a_reason), (b, b_reason) = seen
    reason = a_reason or b_reason or _presence(a, b)
    return _aspect(UNKNOWN, reason, a, b) if reason else _compared(a, b)


PAGE_ASPECTS = (("text", _text_seen), ("accessibility", _accessibility_seen), ("screenshot", _shot_seen))


def _page_aspects(sides: tuple[Side, Side], blocked: str | None) -> dict:
    if blocked:
        return {name: _aspect(UNKNOWN, blocked) for name, _ in PAGE_ASPECTS}
    return {name: judge([seen(s) for s in sides]) for name, seen in PAGE_ASPECTS}


def _status(sides: tuple[Side, Side]) -> dict:
    a, b = (s.step["status"] for s in sides)
    return _aspect(SAME if a == b else DIFFERENT, None, a, b)


def is_page_check(step: dict) -> bool:
    inputs = step.get("inputs") or {}
    return step["action"] == "assert" and "selector" in inputs and not ({"request", "storage"} & inputs.keys())


def _result(aspects: dict) -> str:
    found = {a["state"] for a in aspects.values()}
    return DIFFERENT if DIFFERENT in found else UNKNOWN if UNKNOWN in found else SAME


def compare_step(sides: tuple[Side, Side]) -> dict:
    blocked = _blocked(sides)
    aspects = {"status": _status(sides), "network": network(sides, blocked), **_page_aspects(sides, blocked)}
    step = sides[0].step
    return {"index": step["index"], "action": step["action"], "page_check": is_page_check(step),
            "result": _result(aspects), "aspects": aspects}


def _by_index(run: Run) -> dict[int, dict]:
    return {s["index"]: s for s in run.doc["steps"]}


def _alignment(ref: dict, cand: dict, mismatched: list[int]) -> list[dict]:
    rows = [(i, "reference-only") for i in ref.keys() - cand.keys()]
    rows += [(i, "candidate-only") for i in cand.keys() - ref.keys()] + [(i, "step-mismatch") for i in mismatched]
    return [{"index": i, "kind": kind} for i, kind in sorted(rows)]


def _sides(run: Run) -> dict[int, Side]:
    tokens = tokens_of(run)
    return {i: Side(run, s, tokens) for i, s in _by_index(run).items()}


def _aligned(ref: Run, cand: Run) -> list[tuple[Side, Side]]:
    a, b = _sides(ref), _sides(cand)
    return [(a[i], b[i]) for i in sorted(a.keys() & b.keys())]


def _pairs(ref: Run, cand: Run) -> tuple[list[tuple[Side, Side]], list[dict]]:
    pairs = _aligned(ref, cand)
    mismatched = [p[0].step["index"] for p in pairs if _shape(p[0]) != _shape(p[1])]
    kept = [p for p in pairs if p[0].step["index"] not in mismatched]
    return kept, _alignment(_by_index(ref), _by_index(cand), mismatched)


def _counts(steps: list[dict], failures: list[dict]) -> dict:
    found = Counter(s["result"] for s in steps)
    return {"steps": len(steps), SAME: found[SAME], DIFFERENT: found[DIFFERENT], UNKNOWN: found[UNKNOWN],
            "unaligned": len(failures)}


def _status_of(counts: dict) -> str:
    if counts[DIFFERENT] or counts["unaligned"]:
        return DIFFERENT
    return UNKNOWN if counts[UNKNOWN] else SAME


def _run_row(run: Run) -> dict:
    return {"scenario_id": run.doc["scenario_id"], "path": run.path, "sha256": run.sha256,
            "capture": run.doc["capture"], "capture_sha256": run.capture_sha256}


def normalization() -> dict:
    return {"version": VERSION, "rules": list(RULES), "sha256": RULES_SHA256}


def _outcome(ref: Run, cand: Run) -> dict:
    pairs, failures = _pairs(ref, cand)
    steps = [compare_step(p) for p in pairs]
    counts = _counts(steps, failures)
    return {"status": _status_of(counts), "counts": counts, "steps": steps, "alignment_failures": failures}


def compare(t: Task, reference: str, candidate: str) -> dict:
    ref, cand = load_run(t, reference), load_run(t, candidate)
    check_sides(ref, cand, web_origin(t))
    return {"schema_version": 1, "task_id": t.id, "created": now(), "name": ref.doc["name"],
            "units": sorted(ref.units), "reference": _run_row(ref), "candidate": _run_row(cand),
            "normalization": normalization(), **_outcome(ref, cand)}


def record_path(t: Task, doc: dict) -> Path:
    return t.c / FOLDER / f"{doc['reference']['scenario_id']}_{doc['candidate']['scenario_id']}.json"


def signature(units, rows) -> tuple:
    return tuple(sorted(units)), tuple((r["index"], r["action"]) for r in rows)


def eligible(row: dict) -> bool:
    return (row["action"], row["state"], row["reason"]) == ("assert", standin.MISSING, NOT_RECORDED)


@dataclass
class Pages:
    owners: dict = field(default_factory=dict)
    twins: Counter = field(default_factory=Counter)
    records: dict = field(default_factory=dict)
    refused: list = field(default_factory=list)
    blind: bool = False

    def _record(self, scenario: dict) -> tuple[dict | None, str]:
        if self.blind:
            return None, "scenario-refused"
        found = signature(scenario["units"], scenario["checks"])
        if self.twins[found] > 1:
            return None, "ambiguous-scenario"
        record = self.records.get(self.owners.get(found))
        return record, "no-comparison"

    def _state(self, record: dict | None, index: int) -> tuple[str, str]:
        row = next((s for s in record["steps"] if s["index"] == index), None) if record else None
        if row and row["page_check"] and row["result"] == SAME and row["aspects"]["text"]["state"] == SAME:
            return standin.CHECKED, PAGE_CHECKED
        return standin.MISSING, "page-differs"

    def rows(self, scenario: dict) -> list[dict]:
        record, reason = self._record(scenario)
        found = [r["index"] for r in scenario["checks"] if eligible(r)]
        states = [self._state(record, i) if record else (standin.MISSING, reason) for i in found]
        return [{"index": i, "state": s, "reason": why} for i, (s, why) in zip(found, states)]


def _scenario_doc(t: Task, rel: str) -> dict:
    doc = _trusted(t, rel).doc
    errors = schema.validate(doc, state.load_schema(SCENARIO_KIND))
    if errors or doc.get("task_id") != t.id:
        raise TaskError(f"refused {rel}: it fails {SCENARIO_KIND}.schema.json or belongs to another task")
    return doc


class Scope(NamedTuple):
    units: dict
    outside: str


def _add_scenario(t: Task, pages: Pages, rel: str, scope: Scope) -> None:
    doc = _scenario_doc(t, rel[2:])
    if _navigations(doc)[:1] != [scope.outside]:
        return
    unit = scope.units.get(doc["name"])
    found = signature((unit,) if unit else (), doc["steps"])
    pages.twins[found] += 1
    pages.owners[found] = rel[2:]


def _current(t: Task, path: str, digest: str) -> bool:
    try:
        return _sha256(authority.check(t, t.c / path)) == digest
    except TaskError:
        return False


def _fresh(t: Task, doc: dict) -> bool:
    sides = (doc["reference"], doc["candidate"])
    return doc["normalization"]["sha256"] == RULES_SHA256 and doc["task_id"] == t.id and all(
        _current(t, s["path"], s["sha256"]) and _current(t, s["capture"], s["capture_sha256"]) for s in sides)


def _record_doc(t: Task, rel: str) -> dict:
    found = _trusted(t, rel)
    if len(found.body) > RECORD_LIMIT:
        raise TaskError(f"refused {rel}: it is larger than {RECORD_LIMIT} bytes")
    errors = schema.validate(found.doc, state.load_schema(KIND))
    if errors:
        raise TaskError(f"refused {rel}: it fails {KIND}.schema.json: {'; '.join(errors[:5])}")
    return found.doc


def _newer(doc: dict, held: dict | None) -> bool:
    return held is None or doc["created"] >= held["created"]


def _add_record(t: Task, pages: Pages, rel: str) -> None:
    doc = _record_doc(t, rel[2:])
    owner = doc["reference"]["path"]
    if _fresh(t, doc) and _newer(doc, pages.records.get(owner)):
        pages.records[owner] = doc


def _guarded(pages: Pages, add, *args) -> bool:
    try:
        add(*args)
    except TaskError as e:
        pages.refused.append(str(e))
        return False
    return True


def _listed_paths(t: Task) -> tuple[list[str], list[str]]:
    paths = authority.recorded(t)
    runs = [p for p in paths if SCENARIO_PATH.fullmatch(p)]
    records = [p for p in paths if RECORD_PATH.fullmatch(p)]
    if len(runs) + len(records) > MAX_RECORDS:
        raise TaskError(f"refused: task {t.id} has more than {MAX_RECORDS} scenario and scenario-compare records")
    return runs, records


def page_verdicts(t: Task) -> Pages:
    pages, scope = Pages(), Scope(standin.unit_names(t), web_origin(t))
    runs, records = _listed_paths(t)
    pages.blind = not all([_guarded(pages, _add_scenario, t, pages, rel, scope) for rel in runs])
    for rel in records:
        _guarded(pages, _add_record, t, pages, rel)
    return pages
