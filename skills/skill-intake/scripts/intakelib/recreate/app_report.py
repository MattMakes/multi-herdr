from __future__ import annotations

import os
import secrets
from collections import Counter
from dataclasses import dataclass

from .. import evidence
from ..task import Task, TaskError, now
from . import app_roles, authority, cmd_status, gate1, gate2, state

PENDING, ERROR, INCIDENT = "pending", "error", "incident"
STALE_STATE = "stale"
FINAL = frozenset({gate2.PASSED, gate2.FAILED, gate2.BLOCKED, INCIDENT})
JSON_NAME, MARKDOWN_NAME = "report.json", "report.md"
NOT_VERIFIED = "GATE 2 did not verify this unit yet"
STALE = ("the pass is not current: a file, the review or an input changed after GATE 2; "
         "run recreate verify again")
STOPPED = {gate2.FAILED: "the unit stopped before GATE 2: the reviewer did not pass it in 3 reviews",
           gate2.BLOCKED: "an upstream unit failed: recreate status shows this unit as blocked",
           INCIDENT: "an incident stops this unit: recreate status shows its state as incident"}


def _strings(value) -> list[str]:
    return [evidence.escape(v) for v in value if isinstance(v, str) and v] if isinstance(value, list) else []


def _named(caps) -> list[dict]:
    rows = [c for c in caps if isinstance(c, dict)] if isinstance(caps, list) else []
    return [c for c in rows if isinstance(c.get("capability_id"), str)]


def capability_unknowns(t: Task) -> tuple[dict[str, list[str]], list[str]]:
    doc = authority.trusted(t, t.c / "capabilities.json").doc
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
    if check is None:
        return {}
    return {"replay": check.get("scenarios") or [], "replay_counts": dict(check.get("counts") or {})}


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


def _current(row: dict, state_: str | None) -> dict:
    if row["outcome"] != gate2.PASSED or state_ == gate2.PASSED:
        return row
    return {**row, "outcome": PENDING, "reasons": row["reasons"] + [STALE]}


def _unit_row(t: Task, cid: str, unknowns: list[str], states: dict[str, str]) -> dict:
    state_ = states.get(cid)
    return _current(_stopped(_gate2_row(t, cid, unknowns), state_), state_)


def unit_states(t: Task, passes: gate2.Passes) -> dict[str, str]:
    board = {r["unit"]: r["state"] for r in cmd_status.report(t)["units"]}
    return {u: s if s != gate2.PASSED or passes.current(u) else STALE_STATE for u, s in board.items()}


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
    decision = gate1.require_gate1_approved(t)
    decisions = decision["capabilities"]
    states = unit_states(t, gate2.Passes(t, app_roles.plan(t, decision)["deps"]))
    rows, task_unknowns = capability_rows(t, decisions, states)
    scaffold = scaffold_rows(t, states)
    return {"schema_version": 1, "task_id": t.id, "generation": secrets.token_hex(8), "created": now(),
            "final": is_final(rows + scaffold), "counts": outcome_counts(rows), "capabilities": rows,
            "scaffold": scaffold, "coverage_unknowns": task_unknowns}


def _cell(counts: dict[str, int]) -> str:
    return ", ".join(f"{k} {v}" for k, v in sorted(counts.items())) or "none"


def table_text(text: str) -> str:
    return text.replace("\\", "\\\\").replace("|", "\\|").replace("`", "\\`")


def _table(rows: list[dict]) -> list[str]:
    out = ["| Capability | Unit | Title | Decision | Outcome | Fix iterations | Blocked by | Copied text | Security "
           "| Verify log |", "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"]
    for r in rows:
        title = table_text(r.get("title", "-"))
        out.append(f"| {r['capability_id']} | {r.get('clean_id', '-')} | {title} | {r['decision']} | "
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
    more = scenario["missing_count"] - len(scenario["missing"])
    missing += f" and {more} more" if more else ""
    excluded = f", excluded steps {scenario['excluded']}" if scenario["excluded"] else ""
    gaps = f", gaps {', '.join(scenario['gaps'])}" if scenario["gaps"] else ""
    return f"- {cid} {scenario['scenario_id']}: {scenario['status']}, missing steps {missing}{excluded}{gaps}"


def _replay_totals(row: dict) -> list[str]:
    counts = row.get("replay_counts") or {}
    total = sum(counts.get(s, 0) for s in gate2.REPLAY_STATES)
    shown = len(row.get("replay", []))
    if total <= shown:
        return []
    return [f"- {row['capability_id']}: {total - shown} more scenario(s) are not listed; totals {_cell(counts)}"]


def _replay_lines(rows: list[dict]) -> list[str]:
    found = [_replay_line(r["capability_id"], s) for r in rows for s in r.get("replay", [])]
    return found + [ln for r in rows for ln in _replay_totals(r)]


def _unreplayed(rows: list[dict]) -> list[str]:
    return [f"- {r['capability_id']}: no scenario was replayed" for r in rows if "replay" in r and not r["replay"]]


def _replays(rows: list[dict]) -> list[str]:
    found = _replay_lines(rows) + _unreplayed(rows)
    return ["## Stand-in replay", "", *found, ""] if found else []


def _unknowns(rows: list[dict], task_unknowns: list[str]) -> list[str]:
    out = ["## Coverage unknowns", ""]
    for cid, items in [("task", task_unknowns)] + [(r["capability_id"], r["unknowns"]) for r in rows]:
        out += [f"### {cid}", "", evidence.markdown(items)] if items else []
    return out


def markdown(doc: dict) -> str:
    counts = ", ".join(f"{n} {k}" for k, n in doc["counts"].items())
    head = [f"# app-recreate report: task {doc['task_id']}", "", f"Generation: {doc['generation']}.",
            f"Created: {doc['created']}.",
            f"Final: {'yes' if doc['final'] else 'no, a build unit is not passed, failed or blocked yet'}.",
            f"Outcomes: {counts}.", "", "## Capabilities", ""]
    rows = doc["scaffold"] + doc["capabilities"]
    body = head + _table(rows) + [""] + _replays(rows) + _reasons(rows)
    return "\n".join(body + _unknowns(doc["capabilities"], doc["coverage_unknowns"])) + "\n"


def write(t: Task) -> dict:
    with state.transition(t):
        doc = state.validate(t.c / JSON_NAME, build(t), "app-report")
        authority.record(t, t.c / MARKDOWN_NAME, markdown(doc).encode("utf-8"))
        authority.record(t, t.c / JSON_NAME, doc)
    return doc
