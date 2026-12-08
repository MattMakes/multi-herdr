from __future__ import annotations

import os
import tempfile
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

from .. import evidence
from ..task import Task, TaskError, now
from . import app_roles, cmd_status, gate1, gate2, state

PENDING, ERROR, INCIDENT = "pending", "error", "incident"
FINAL = frozenset({gate2.PASSED, gate2.FAILED, gate2.BLOCKED, INCIDENT})
JSON_NAME, MARKDOWN_NAME = "report.json", "report.md"
NOT_VERIFIED = "GATE 2 did not verify this unit yet"
STOPPED = {gate2.FAILED: "the unit stopped before GATE 2: the reviewer did not pass it in 3 reviews",
           INCIDENT: "an incident stops this unit: recreate status shows its state as incident"}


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


def handoff_unknowns(t: Task) -> dict[str, list[str]]:
    specs = {cid: gate2.read_spec(t, item) for cid, item in gate2.package_items(t).items()}
    return {cid: _strings(spec.get("unknowns")) for cid, spec in specs.items() if isinstance(spec, dict)}


def merged_unknowns(t: Task, caps: dict[str, str]) -> tuple[dict[str, list[str]], list[str]]:
    per, task_unknowns = capability_unknowns(t)
    for unit, items in handoff_unknowns(t).items():
        known = per.setdefault(caps.get(unit, unit), [])
        known += [u for u in items if u not in known]
    return per, task_unknowns


def _counts(rec: dict, name: str) -> dict[str, int]:
    check = next((c for c in rec["checks"] if c["check"] == name), None)
    return dict(check.get("counts") or {}) if check else {}


def _empty_row(cid: str, decision: str, outcome: str, unknowns: list[str]) -> dict:
    return {"capability_id": cid, "decision": decision, "outcome": outcome, "reasons": [], "blocked_by": [],
            "fix_iterations": 0, "verify_log": None, "copied_text": {}, "security": {}, "unknowns": unknowns}


def _reason_row(cid: str, outcome: str, unknowns: list[str], reason: str) -> dict:
    row = _empty_row(cid, "build", outcome, unknowns)
    row["reasons"] = [evidence.escape(reason)]
    return row


def _replay(rec: dict) -> dict:
    check = next((c for c in rec["checks"] if c["check"] == gate2.REPLAY), None)
    return {"replay": check.get("scenarios") or []} if check else {}


def _record_row(cid: str, rec: dict, unknowns: list[str]) -> dict:
    return {"capability_id": cid, "decision": "build", "outcome": rec["status"], "reasons": rec["reasons"],
            "blocked_by": rec["blocked_by"], "fix_iterations": rec["fix_iterations"],
            "verify_log": f"units/{cid}/{gate2.RECORD}", "copied_text": _counts(rec, gate2.COPIED),
            "security": _counts(rec, gate2.SECURITY), "unknowns": unknowns, **_replay(rec)}


def _gate2_row(t: Task, cid: str, unknowns: list[str]) -> dict:
    try:
        rec = gate2.stored_record(t, cid)
    except TaskError as e:
        return _reason_row(cid, ERROR, unknowns, str(e))
    return _record_row(cid, rec, unknowns) if rec else _reason_row(cid, PENDING, unknowns, NOT_VERIFIED)


def _stopped(row: dict, state_: str | None) -> dict:
    reason = STOPPED.get(state_)
    if reason is None or row["outcome"] == state_:
        return row
    kept = [] if row["outcome"] == PENDING else row["reasons"]
    return {**row, "outcome": state_, "reasons": kept + [reason]}


def _unit_row(t: Task, cid: str, unknowns: list[str], states: dict[str, str]) -> dict:
    return _stopped(_gate2_row(t, cid, unknowns), states.get(cid))


def unit_states(t: Task) -> dict[str, str]:
    return {r["unit"]: r["state"] for r in cmd_status.report(t)["units"]}


def _row(t: Task, unit: str, decision: str, unknowns: list[str], states: dict[str, str]) -> dict:
    if decision == "build":
        return _unit_row(t, unit, unknowns, states)
    return _empty_row(unit, decision, decision, unknowns)


@dataclass(frozen=True)
class Rows:
    t: Task
    units: dict[str, str | None]
    titles: dict[str, str]
    per: dict[str, list[str]]
    task_unknowns: list[str]
    states: dict[str, str]

    @classmethod
    def of(cls, t: Task, states: dict[str, str]) -> Rows:
        units = app_roles.unit_names(t)
        caps = {unit: cid for cid, unit in units.items() if unit}
        return cls(t, units, app_roles.unit_titles(t), *merged_unknowns(t, caps), states)

    def named(self, row: dict, cid: str) -> dict:
        unit = self.units.get(cid)
        clean = {"clean_id": unit} if unit else {}
        title = {"title": self.titles[unit]} if unit in self.titles else {}
        return {**row, "capability_id": cid, **clean, **title}

    def row(self, cid: str, decision: str) -> dict:
        unit = self.units.get(cid) if decision == "build" else None
        return self.named(_row(self.t, unit or cid, decision, self.per.get(cid, []), self.states), cid)


def scaffold_rows(t: Task, states: dict[str, str]) -> list[dict]:
    recorded = os.path.lexists(t.c / "units" / gate2.SCAFFOLD / gate2.RECORD)
    return [_unit_row(t, gate2.SCAFFOLD, [], states)] if recorded or gate2.scaffold_written(t) else []


def capability_rows(t: Task, decisions: dict[str, str], states: dict[str, str]) -> tuple[list[dict], list[str]]:
    rows = Rows.of(t, states)
    return [rows.row(cid, decisions[cid]) for cid in sorted(decisions)], rows.task_unknowns


def is_final(rows: list[dict]) -> bool:
    return all(r["outcome"] in FINAL for r in rows if r["decision"] == "build")


def outcome_counts(rows: list[dict]) -> dict[str, int]:
    return dict(sorted(Counter(r["outcome"] for r in rows).items()))


def build(t: Task) -> dict:
    decisions = gate1.require_gate1_approved(t)["capabilities"]
    states = unit_states(t)
    rows, task_unknowns = capability_rows(t, decisions, states)
    scaffold = scaffold_rows(t, states)
    return {"schema_version": 1, "task_id": t.id, "created": now(), "final": is_final(rows + scaffold),
            "counts": outcome_counts(rows), "capabilities": rows, "scaffold": scaffold,
            "coverage_unknowns": task_unknowns}


def _cell(counts: dict[str, int]) -> str:
    return ", ".join(f"{k} {v}" for k, v in sorted(counts.items())) or "none"


def _table(rows: list[dict]) -> list[str]:
    out = ["| Capability | Unit | Title | Decision | Outcome | Fix iterations | Blocked by | Copied text | Security "
           "| Verify log |", "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    for r in rows:
        out.append(f"| {r['capability_id']} | {r.get('clean_id', '-')} | {r.get('title', '-')} | {r['decision']} | "
                   f"{r['outcome']} | {r['fix_iterations']} | "
                   f"{', '.join(r['blocked_by']) or '-'} | {_cell(r['copied_text'])} | {_cell(r['security'])} | "
                   f"{r['verify_log'] or '-'} |")
    return out


def _reasons(rows: list[dict]) -> list[str]:
    out = ["## Reasons", ""]
    for r in (r for r in rows if r["reasons"]):
        out += [f"### {r['capability_id']} ({r['outcome']})", "", evidence.markdown(r["reasons"])]
    return out


def _replay_line(cid: str, scenario: dict) -> str:
    missing = ", ".join(map(str, scenario["missing"])) or "none"
    excluded = f", excluded exchanges {scenario['excluded']}" if scenario["excluded"] else ""
    return f"- {cid} {scenario['scenario_id']}: {scenario['status']}, missing steps {missing}{excluded}"


def _replays(rows: list[dict]) -> list[str]:
    found = [_replay_line(r["capability_id"], s) for r in rows for s in r.get("replay", [])]
    replayed = [r["capability_id"] for r in rows if "replay" in r and not r["replay"]]
    found += [f"- {cid}: no scenario was replayed" for cid in replayed]
    return ["## Stand-in replay", "", *found, ""] if found else []


def _unknowns(rows: list[dict], task_unknowns: list[str]) -> list[str]:
    out = ["## Coverage unknowns", ""]
    for cid, items in [("task", task_unknowns)] + [(r["capability_id"], r["unknowns"]) for r in rows]:
        out += [f"### {cid}", "", evidence.markdown(items)] if items else []
    return out


def markdown(doc: dict) -> str:
    counts = ", ".join(f"{n} {k}" for k, n in doc["counts"].items())
    head = [f"# app-recreate report: task {doc['task_id']}", "", f"Created: {doc['created']}.",
            f"Final: {'yes' if doc['final'] else 'no, a build unit is not passed, failed or blocked yet'}.",
            f"Outcomes: {counts}.", "", "## Capabilities", ""]
    rows = doc["scaffold"] + doc["capabilities"]
    body = head + _table(rows) + [""] + _replays(rows) + _reasons(rows)
    return "\n".join(body + _unknowns(doc["capabilities"], doc["coverage_unknowns"])) + "\n"


def publish(path: Path, text: str) -> None:
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.")
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.write(text)
    os.replace(tmp, path)


def write(t: Task) -> dict:
    with gate2.task_lock(t):
        doc = build(t)
        state.write_valid(t.c / JSON_NAME, doc, "app-report")
        publish(t.c / MARKDOWN_NAME, markdown(doc))
    return doc
