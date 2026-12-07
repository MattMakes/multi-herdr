from __future__ import annotations

import fcntl
import hashlib
import json
import os
import secrets
import tempfile
from contextlib import contextmanager
from pathlib import Path

from .. import schema
from ..scan import passed, strings_of
from ..task import Task, TaskError, is_within, now, read_json, write_json
from . import app_scan

STRIPPED = ("provenance", "review")
DECISION = "gate1-decision.json"
SLOT_MAP = "asset-slots.json"
SCHEMA_DIR = Path(__file__).resolve().parents[4] / "app-recreate" / "schemas"
SPEC_FILE = "spec.json"


class Rejected(Exception):
    pass


def load_schema(kind: str) -> dict:
    return read_json(SCHEMA_DIR / f"{kind}.schema.json")


def require_gate1_approved(task: Task) -> dict:
    path = task.c / DECISION
    if not path.is_file():
        raise TaskError(f"GATE 1 is not approved: no {DECISION} for task {task.id}")
    try:
        decision = read_json(path)
    except (OSError, ValueError, RecursionError) as e:
        raise TaskError(f"GATE 1 is not approved: {DECISION} is not readable JSON") from e
    if not isinstance(decision, dict) or decision.get("proceed") is not True:
        raise TaskError("GATE 1 is not approved: the operator decision is not proceed")
    caps = decision.get("capabilities")
    if not isinstance(caps, dict) or "build" not in caps.values():
        raise TaskError("GATE 1 is not approved: no capability is marked build")
    dest = decision.get("destination_path")
    if not isinstance(dest, str) or not os.path.isabs(dest):
        raise TaskError("GATE 1 is not approved: the destination path is not absolute")
    return decision


def clean_slot_id(kind: str, slot_id: str) -> str:
    return f"{kind}-{hashlib.sha256(slot_id.encode()).hexdigest()[:10]}"


def asset_slots(task: Task) -> tuple[dict[str, str], list[dict]]:
    path = task.c / "asset-manifest.json"
    assets = read_json(path).get("assets", []) if path.is_file() else []
    mapping, slots = {}, []
    for a in sorted(assets, key=lambda x: x["slot_id"]):
        clean = clean_slot_id(a["kind"], a["slot_id"])
        if clean in mapping:
            raise TaskError(f"2 asset slots map to the same clean slot id {clean}")
        mapping[clean] = a["slot_id"]
        limits = {k: v for k, v in a.get("constraints", {}).items() if k in ("format", "width", "height")}
        slots.append({"slot_id": clean, "kind": a["kind"], **limits})
    return mapping, slots


def write_slot_map(task: Task) -> list[dict]:
    mapping, slots = asset_slots(task)
    write_json(task.c / SLOT_MAP, {"task_id": task.id, "slots": mapping})
    return slots


@contextmanager
def package_lock(task: Task):
    folder = safe_dir(task.k / "handoff", task.k)
    fd = os.open(folder / ".lock", os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def safe_dir(folder: Path, root: Path) -> Path:
    if folder.is_symlink() or (folder.exists() and not folder.is_dir()):
        raise Rejected(f"{folder.name} is not a plain folder")
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    if folder.is_symlink() or not is_within(folder.resolve(), root.resolve()):
        raise Rejected(f"{folder.name} is not a plain folder in {root}")
    return folder


def _write_bytes(path: Path, body: bytes) -> None:
    fd, tmp = tempfile.mkstemp(dir=path.parent, prefix=".tmp-")
    with os.fdopen(fd, "wb") as f:
        f.write(body)
    os.replace(tmp, path)


def read_package(task: Task) -> dict:
    path = task.k / "handoff" / "package.json"
    if path.is_file():
        return read_json(path)
    return {"task_id": task.id, "created": now(), "items": []}


def _quarantine(task: Task, unit: str, name: str, raw: bytes, checks: list[str], notes: str) -> str:
    inc_id = "inc-" + secrets.token_hex(4)
    folder = task.d / "quarantine-cr"
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd = os.open(folder / f"{inc_id}-{unit}-{name}", os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "wb") as f:
        f.write(raw)
    incident = {"incident_id": inc_id, "detected": now(), "artifact": f"{unit}/{name}", "checks": checks,
                "action": "quarantined", "notes": notes}
    errors = schema.validate(incident, schema.load_schema("incident"))
    if errors:
        raise TaskError("incident record is invalid: " + "; ".join(errors[:3]))
    write_json(task.c / "contaminated" / "incidents" / f"{inc_id}.json", incident)
    return inc_id


def _locate(task: Task, raw_path: str) -> tuple[Path, str]:
    path = Path(os.path.expanduser(raw_path)).resolve()
    drafts = task.d / "drafts"
    if path.parent.parent != drafts or is_within(path, task.c):
        raise Rejected(f"{path.name}: a draft must be a file in {drafts}/<unit>/")
    return path, path.parent.name


def _load_draft(task: Task, path: Path) -> tuple[bytes, dict]:
    try:
        raw = app_scan.read_artifact(path, task, (task.d / "drafts",))
        spec = app_scan.parse_json(raw, path.name)
    except (app_scan.ArtifactError, TaskError) as e:
        raise Rejected(f"{path.name}: {e}") from e
    errors = schema.validate(spec, load_schema("app-unit-spec"))
    if errors:
        raise Rejected(f"{path.name}: schema: " + "; ".join(errors[:5]))
    return raw, spec


def _check_selection(spec: dict, folder_unit: str, decision: dict, slots: dict, package: dict) -> None:
    unit = spec["unit"]
    if unit["unit_id"] != folder_unit:
        raise Rejected(f"{folder_unit}: the spec names unit {unit['unit_id']}, not its folder {folder_unit}")
    if spec.get("review", {}).get("status") != "approved":
        raise Rejected(f"{folder_unit}: not approved by the sanitizer")
    if decision["capabilities"].get(unit["capability_id"]) != "build":
        raise Rejected(f"{folder_unit}: capability {unit['capability_id']} is not marked build at GATE 1")
    unknown = sorted({r["slot_id"] for r in spec["asset_refs"]} - set(slots))
    if unknown:
        raise Rejected(f"{folder_unit}: unknown asset slot(s): {', '.join(unknown)}")
    for item in package["items"]:
        if item["capability_id"] == unit["capability_id"] and item["unit_id"] != unit["unit_id"]:
            raise Rejected(f"{folder_unit}: capability {unit['capability_id']} already has unit {item['unit_id']}")


def _cross(task: Task, raw_path: str, decision: dict, slots: dict, package: dict) -> str:
    path, folder_unit = _locate(task, raw_path)
    raw, spec = _load_draft(task, path)
    _check_selection(spec, folder_unit, decision, slots, package)
    clean = {k: v for k, v in spec.items() if k not in STRIPPED}
    findings = app_scan.scan_spec(clean, task)
    if not passed(findings):
        blocked = [f for f in findings if f.severity == "block"]
        checks = [f.check for f in blocked]
        inc = _quarantine(task, folder_unit, path.name, raw, checks, "; ".join(f.detail for f in blocked))
        raise Rejected(f"{folder_unit}: leakage ({', '.join(checks)}); quarantined as {inc}")
    out_dir = safe_dir(task.k / "handoff" / folder_unit, task.k)
    body = (json.dumps(clean, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    _write_bytes(out_dir / SPEC_FILE, body)
    unit = clean["unit"]
    package["items"] = [i for i in package["items"] if i["unit_id"] != folder_unit]
    package["items"].append({
        "unit_id": folder_unit, "capability_id": unit["capability_id"], "spec_id": clean["spec_id"],
        "depends_on": unit["depends_on"], "wave": unit["wave"], "file": f"{folder_unit}/{SPEC_FILE}",
        "sha256": hashlib.sha256(body).hexdigest(), "bytes": len(body),
    })
    package["items"].sort(key=lambda i: i["unit_id"])
    return folder_unit


def build_context(task: Task, decision: dict, slots: list[dict], package: dict) -> dict:
    items = package["items"]
    waves: dict[int, list[str]] = {}
    for i in items:
        waves.setdefault(i["wave"], []).append(i["unit_id"])
    return {
        "schema_version": 1,
        "task_id": task.id,
        "target_language": decision.get("target_language"),
        "dependency_policy": {"policy": decision.get("dependency_policy"),
                              "allowed_dependencies": list(decision.get("allowed_dependencies") or [])},
        "asset_slots": slots,
        "units": [{"unit_id": i["unit_id"], "capability_id": i["capability_id"], "depends_on": i["depends_on"],
                   "wave": i["wave"], "spec": f"handoff/{i['file']}", "out": f"units/{i['unit_id']}/out"}
                  for i in items],
        "waves": [sorted(waves[w]) for w in sorted(waves)],
        "handoff_package": "handoff/package.json",
    }


def write_context(task: Task, decision: dict, slots: list[dict], package: dict) -> Path:
    context = build_context(task, decision, slots, package)
    findings = app_scan.scan_clean_text("\n".join(strings_of(context)), task)
    if not passed(findings):
        raise Rejected("context would leak: " + ", ".join(f.check for f in findings if f.severity == "block"))
    path = task.k / "context.json"
    write_json(path, context)
    return path


def handoff(task: Task, drafts: list[str]) -> tuple[list[str], list[str]]:
    decision = require_gate1_approved(task)
    done, failures = [], []
    try:
        with package_lock(task):
            slots = write_slot_map(task)
            mapping = {s["slot_id"] for s in slots}
            package = read_package(task)
            for raw in drafts:
                try:
                    done.append(_cross(task, raw, decision, mapping, package))
                except Rejected as e:
                    failures.append(str(e))
            package["created"] = now()
            write_json(task.k / "handoff" / "package.json", package)
            if package["items"]:
                write_context(task, decision, slots, package)
    except Rejected as e:
        failures.append(str(e))
    return done, failures


def verify_package(task: Task) -> list[str]:
    folder = task.k / "handoff"
    problems = []
    for item in read_package(task)["items"]:
        path = folder / item["file"]
        try:
            body = app_scan.read_artifact(path, task, (folder,))
        except (app_scan.ArtifactError, TaskError):
            problems.append(f"{item['file']} is missing or not a plain file")
            continue
        if hashlib.sha256(body).hexdigest() != item["sha256"]:
            problems.append(f"{item['file']} changed after handoff")
    return problems
