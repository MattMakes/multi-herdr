from __future__ import annotations

from collections import Counter

from .. import evidence
from ..task import Task, now
from . import app_roles, gate1, gate2, state

FINAL = frozenset({gate2.PASSED, gate2.FAILED, gate2.BLOCKED})
PENDING = "pending"
JSON_NAME, MARKDOWN_NAME = "report.json", "report.md"


def _strings(value) -> list[str]:
    return [evidence.escape(v) for v in value if isinstance(v, str) and v] if isinstance(value, list) else []


def _named(caps) -> list[dict]:
    rows = [c for c in caps if isinstance(c, dict)] if isinstance(caps, list) else []
    return [c for c in rows if isinstance(c.get("capability_id"), str)]


def capability_unknowns(t: Task) -> tuple[dict[str, list[str]], list[str]]:
    doc = app_roles.read_doc(t.c / "capabilities.json", t.c)
    doc = doc if isinstance(doc, dict) else {}
    per = {c["capability_id"]: _strings(c.get("unknowns")) for c in _named(doc.get("capabilities"))}
    return per, _strings(doc.get("unknowns"))


def _counts(rec: dict, name: str) -> dict[str, int]:
    check = next((c for c in rec["checks"] if c["check"] == name), None)
    return dict(check.get("counts") or {}) if check else {}


def _empty_row(cid: str, decision: str, outcome: str, unknowns: list[str]) -> dict:
    return {"capability_id": cid, "decision": decision, "outcome": outcome, "reasons": [], "blocked_by": [],
            "fix_iterations": 0, "verify_log": None, "copied_text": {}, "security": {}, "unknowns": unknowns}


def _unit_row(t: Task, cid: str, unknowns: list[str]) -> dict:
    rec = gate2.read_record(t, cid)
    if rec is None:
        row = _empty_row(cid, "build", PENDING, unknowns)
        row["reasons"] = ["GATE 2 did not verify this unit yet"]
        return row
    return {"capability_id": cid, "decision": "build", "outcome": rec["status"], "reasons": rec["reasons"],
            "blocked_by": rec["blocked_by"], "fix_iterations": rec["fix_iterations"],
            "verify_log": f"units/{cid}/{gate2.RECORD}", "copied_text": _counts(rec, gate2.COPIED),
            "security": _counts(rec, gate2.SECURITY), "unknowns": unknowns}


def _row(t: Task, cid: str, decision: str, unknowns: list[str]) -> dict:
    if decision == "build":
        return _unit_row(t, cid, unknowns)
    return _empty_row(cid, decision, decision, unknowns)


def build(t: Task) -> dict:
    decisions = gate1.require_gate1_approved(t)["capabilities"]
    per, task_unknowns = capability_unknowns(t)
    rows = [_row(t, cid, decisions[cid], per.get(cid, [])) for cid in sorted(decisions)]
    final = all(r["outcome"] in FINAL for r in rows if r["decision"] == "build")
    return {"schema_version": 1, "task_id": t.id, "created": now(), "final": final,
            "counts": dict(sorted(Counter(r["outcome"] for r in rows).items())), "capabilities": rows,
            "coverage_unknowns": task_unknowns}


def _cell(counts: dict[str, int]) -> str:
    return ", ".join(f"{k} {v}" for k, v in sorted(counts.items())) or "none"


def _table(rows: list[dict]) -> list[str]:
    out = ["| Capability | Decision | Outcome | Fix iterations | Blocked by | Copied text | Security | Verify log |",
           "| --- | --- | --- | --- | --- | --- | --- | --- |"]
    for r in rows:
        out.append(f"| {r['capability_id']} | {r['decision']} | {r['outcome']} | {r['fix_iterations']} | "
                   f"{', '.join(r['blocked_by']) or '-'} | {_cell(r['copied_text'])} | {_cell(r['security'])} | "
                   f"{r['verify_log'] or '-'} |")
    return out


def _reasons(rows: list[dict]) -> list[str]:
    out = ["## Reasons", ""]
    for r in (r for r in rows if r["reasons"]):
        out += [f"### {r['capability_id']} ({r['outcome']})", "", evidence.markdown(r["reasons"])]
    return out


def _unknowns(rows: list[dict], task_unknowns: list[str]) -> list[str]:
    out = ["## Coverage unknowns", ""]
    for cid, items in [("task", task_unknowns)] + [(r["capability_id"], r["unknowns"]) for r in rows]:
        out += [f"### {cid}", "", evidence.markdown(items)] if items else []
    return out


def markdown(doc: dict) -> str:
    counts = ", ".join(f"{n} {k}" for k, n in doc["counts"].items())
    head = [f"# app-recreate report: task {doc['task_id']}", "",
            f"Final: {'yes' if doc['final'] else 'no, a build unit is not passed, failed or blocked yet'}.",
            f"Outcomes: {counts}.", "", "## Capabilities", ""]
    body = head + _table(doc["capabilities"]) + [""] + _reasons(doc["capabilities"])
    return "\n".join(body + _unknowns(doc["capabilities"], doc["coverage_unknowns"])) + "\n"


def write(t: Task) -> dict:
    doc = build(t)
    state.write_valid(t.c / JSON_NAME, doc, "app-report")
    tmp = t.c / f".{MARKDOWN_NAME}.tmp"
    tmp.write_text(markdown(doc), encoding="utf-8")
    tmp.replace(t.c / MARKDOWN_NAME)
    return doc
