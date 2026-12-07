from __future__ import annotations

import hashlib
import json
import sys

from .. import evidence, schema
from ..scan import passed, strings_of
from ..task import TaskError, now, read_json, write_json
from . import app_handoff, app_scan

HELP = "validate and record the clean-side shared contract K/contract.json before unit writers start"
RECORD = "contract-record.json"


def add_arguments(parser) -> None:
    parser.add_argument("--task", required=True, help="the task's contaminated side root (acquire prints it)")


def _cross_refs(contract: dict, units: set[str], slots: set[str]) -> list[str]:
    problems = []
    owners: dict[str, str] = {}
    for m in contract["modules"]:
        for u in m["units"]:
            if u in owners:
                problems.append(f"unit {u} is in 2 modules")
            owners[u] = m["module_id"]
    if set(owners) != units:
        missing, extra = sorted(units - set(owners)), sorted(set(owners) - units)
        problems += [f"handed-off unit {u} has no module" for u in missing]
        problems += [f"module unit {u} was not handed off" for u in extra]
    for label, values in (("module_id", [m["module_id"] for m in contract["modules"]]),
                          ("module path", [m["path"].rstrip("/") for m in contract["modules"]])):
        if len(values) != len(set(values)):
            problems.append(f"a {label} repeats")
    named = [u for s in contract["test_seams"] for u in s["units"]]
    named += [i["owner_unit"] for i in contract["interfaces"]]
    named += [u for w in contract["asset_wiring"] for u in w["used_by"]]
    problems += [f"unknown unit {u}" for u in sorted(set(named) - units)]
    problems += [f"unknown asset slot {w['slot_id']}" for w in contract["asset_wiring"] if w["slot_id"] not in slots]
    return problems


def _public_names(t, package: dict) -> set[str]:
    names: set[str] = set()
    for item in package["items"]:
        spec = read_json(t.k / "handoff" / item["file"])
        names |= app_scan.public_names(spec)
    return names


def check(t) -> tuple[list[str], bytes | None, list[str]]:
    package = app_handoff.read_package(t)
    if not package["items"]:
        raise TaskError("no handed-off unit yet; run recreate handoff first")
    problems = app_handoff.verify_package(t)
    if problems:
        return problems, None, []
    path = t.k / "contract.json"
    if not path.is_file():
        raise TaskError(f"no contract at {path}; a clean writer writes it first")
    try:
        raw = app_scan.read_artifact(path, t, (t.k,))
        contract = app_scan.parse_json(raw, path.name)
    except app_scan.ArtifactError as e:
        return [str(e)], None, []
    errors = schema.validate(contract, app_handoff.load_schema("app-contract"))
    if errors:
        return ["schema: " + e for e in errors[:8]], None, []
    units = {i["unit_id"] for i in package["items"]}
    _, slots = app_handoff.asset_slots(t)
    problems = _cross_refs(contract, units, {s["slot_id"] for s in slots})
    findings = app_scan.scan_clean_text("\n".join(strings_of(contract)), t, _public_names(t, package))
    problems += [f"leakage {f.check}: {f.detail}" for f in findings if f.severity == "block"]
    return problems, raw, sorted(units)


def run(args) -> int:
    t = app_scan.load_task(args.task)
    app_handoff.require_gate1_approved(t)
    record = t.k / RECORD
    problems, raw, units = check(t)
    if problems or raw is None:
        record.unlink(missing_ok=True)
        print(json.dumps({"contract": str(t.k / "contract.json"), "valid": False,
                          "problems": [evidence.escape(p) for p in problems]}, indent=2, ensure_ascii=True))
        for p in problems:
            print(f"CONTRACT {evidence.escape(p)}", file=sys.stderr)
        return 1
    write_json(record, {"task_id": t.id, "recorded": now(), "sha256": hashlib.sha256(raw).hexdigest(),
                        "units": units})
    print(json.dumps({"contract": str(t.k / "contract.json"), "valid": True, "record": str(record)},
                     indent=2, ensure_ascii=True))
    print(f"recorded the shared contract for {len(units)} unit(s)", file=sys.stderr)
    return 0
