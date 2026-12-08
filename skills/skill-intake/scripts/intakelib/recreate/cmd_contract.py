from __future__ import annotations

import hashlib
import json
import sys
from collections import Counter

from .. import evidence, schema
from ..scan import strings_of
from ..task import Task, TaskError, now
from . import app_handoff, app_scan, authority, state

HELP = "validate and record the clean-side shared contract K/contract.json before unit writers start"
RECORD = "contract-record.json"
CONTRACT = "contract.json"


class Invalid(Exception):
    def __init__(self, problems: list[str]) -> None:
        super().__init__("; ".join(problems))
        self.problems = problems


def add_arguments(parser) -> None:
    parser.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")


def _repeated_units(modules: list[dict]) -> list[str]:
    counts = Counter(u for m in modules for u in m["units"])
    return [f"unit {u} is in {n} modules" for u, n in sorted(counts.items()) if n > 1]


def _coverage(modules: list[dict], units: set[str]) -> list[str]:
    owned = {u for m in modules for u in m["units"]}
    missing = [f"handed-off unit {u} has no module" for u in sorted(units - owned)]
    return missing + [f"module unit {u} was not handed off" for u in sorted(owned - units)]


def _repeats(modules: list[dict]) -> list[str]:
    ids = [m["module_id"] for m in modules]
    paths = [m["path"].rstrip("/") for m in modules]
    return [f"a module {label} repeats" for label, values in (("id", ids), ("path", paths))
            if len(values) != len(set(values))]


def _named_units(contract: dict) -> set[str]:
    named = {u for s in contract["test_seams"] for u in s["units"]}
    named |= {i["owner_unit"] for i in contract["interfaces"]}
    return named | {u for w in contract["asset_wiring"] for u in w["used_by"]}


def _references(contract: dict, units: set[str], slots: set[str]) -> list[str]:
    problems = [f"unknown unit {u}" for u in sorted(_named_units(contract) - units)]
    return problems + [f"unknown asset slot {w['slot_id']}" for w in contract["asset_wiring"]
                       if w["slot_id"] not in slots]


def cross_refs(contract: dict, units: set[str], slots: set[str]) -> list[str]:
    modules = contract["modules"]
    return (_repeated_units(modules) + _coverage(modules, units) + _repeats(modules)
            + _references(contract, units, slots))


def _public_names(t: Task, package: dict) -> set[str]:
    specs = (json.loads(authority.check(t, t.k / "handoff" / item["file"])) for item in package["items"])
    return {name for spec in specs for name in app_scan.public_names(spec)}


def _leaks(t: Task, contract: dict, package: dict) -> list[str]:
    findings = app_scan.scan_clean_text("\n".join(strings_of(contract)), t, _public_names(t, package))
    return [f"leakage {f.check}: {f.detail}" for f in findings if f.severity == "block"]


def _problems(t: Task, contract: dict, package: dict) -> list[str]:
    errors = schema.validate(contract, state.load_schema("app-contract"))
    if errors:
        return ["schema: " + e for e in errors[:8]]
    units = {i["unit_id"] for i in package["items"]}
    slots = {s["slot_id"] for s in app_handoff.asset_slots(t)[1]}
    return cross_refs(contract, units, slots) + _leaks(t, contract, package)


def _handed_off(t: Task) -> dict:
    package = app_handoff.read_package(t)
    if not package["items"]:
        raise TaskError("no handed-off unit yet; run recreate handoff first")
    problems = app_handoff.verify_package(t)
    if problems:
        raise Invalid(problems)
    return package


def _load_contract(t: Task) -> tuple[bytes, dict]:
    path = t.k / CONTRACT
    if not path.is_file():
        raise TaskError(f"no contract at {path}; a clean writer writes it first")
    try:
        raw = app_scan.read_artifact(path, t, (t.k,))
        return raw, app_scan.parse_json(raw, path.name)
    except app_scan.ArtifactError as e:
        raise Invalid([str(e)]) from e


def check(t: Task) -> tuple[bytes, list[str]]:
    package = _handed_off(t)
    raw, contract = _load_contract(t)
    problems = _problems(t, contract, package)
    if problems:
        raise Invalid(problems)
    return raw, sorted(i["unit_id"] for i in package["items"])


def _refuse(t: Task, problems: list[str]) -> int:
    authority.record(t, t.k / RECORD, None)
    escaped = [evidence.escape(p) for p in problems]
    print(json.dumps({"contract": str(t.k / CONTRACT), "valid": False, "problems": escaped}, indent=2))
    print("\n".join(f"CONTRACT {p}" for p in escaped), file=sys.stderr)
    return 1


def _record(t: Task, raw: bytes, units: list[str]) -> int:
    record = t.k / RECORD
    authority.record(t, record, {"task_id": t.id, "recorded": now(), "sha256": hashlib.sha256(raw).hexdigest(),
                                 "units": units})
    print(json.dumps({"contract": str(t.k / CONTRACT), "valid": True, "record": str(record)}, indent=2))
    print(f"recorded the shared contract for {len(units)} unit(s)", file=sys.stderr)
    return 0


def run(args) -> int:
    t = state.load(args.task)
    app_handoff.require_gate1_approved(t)
    try:
        raw, units = check(t)
    except Invalid as e:
        return _refuse(t, e.problems)
    return _record(t, raw, units)
