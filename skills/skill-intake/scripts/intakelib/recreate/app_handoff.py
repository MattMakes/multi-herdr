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
from ..scan import Finding, passed, strings_of
from ..task import Task, TaskError, is_within, now, read_json, write_json
from . import app_scan, state

STRIPPED = ("provenance", "review")
DECISION = "gate1-decision.json"
SLOT_MAP = "asset-slots.json"
SLOT_LIMITS = ("format", "width", "height")
SPEC_FILE = "spec.json"
EXCLUSIVE = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW


class Rejected(Exception):
    pass


def _proceeds(decision: dict) -> bool:
    return decision.get("proceed") is True


def _builds(decision: dict) -> bool:
    caps = decision.get("capabilities")
    return isinstance(caps, dict) and "build" in caps.values()


def _has_destination(decision: dict) -> bool:
    dest = decision.get("destination_path")
    return isinstance(dest, str) and os.path.isabs(dest)


GATE_CHECKS = (
    (_proceeds, "the operator decision is not proceed"),
    (_builds, "no capability is marked build"),
    (_has_destination, "the destination path is not absolute"),
)


def _read_decision(task: Task) -> dict:
    try:
        decision = read_json(task.c / DECISION)
    except FileNotFoundError as e:
        raise TaskError(f"GATE 1 is not approved: no {DECISION} for task {task.id}") from e
    except (OSError, ValueError, RecursionError) as e:
        raise TaskError(f"GATE 1 is not approved: {DECISION} is not readable JSON") from e
    return decision if isinstance(decision, dict) else {}


def require_gate1_approved(task: Task) -> dict:
    decision = _read_decision(task)
    failed = [message for check, message in GATE_CHECKS if not check(decision)]
    if failed:
        raise TaskError(f"GATE 1 is not approved: {failed[0]}")
    return decision


def clean_slot_id(kind: str, slot_id: str) -> str:
    return f"{kind}-{hashlib.sha256(slot_id.encode()).hexdigest()[:10]}"


def _slot(asset: dict) -> dict:
    limits = {k: v for k, v in asset.get("constraints", {}).items() if k in SLOT_LIMITS}
    return {"slot_id": clean_slot_id(asset["kind"], asset["slot_id"]), "kind": asset["kind"], **limits}


def _assets(task: Task) -> list[dict]:
    path = task.c / "asset-manifest.json"
    assets = read_json(path).get("assets", []) if path.is_file() else []
    return sorted(assets, key=lambda a: a["slot_id"])


def asset_slots(task: Task) -> tuple[dict[str, str], list[dict]]:
    assets = _assets(task)
    slots = [_slot(a) for a in assets]
    mapping = {s["slot_id"]: a["slot_id"] for s, a in zip(slots, assets)}
    if len(mapping) != len(slots):
        raise TaskError("2 asset slots map to the same clean slot id")
    return mapping, slots


def write_slot_map(task: Task) -> list[dict]:
    mapping, slots = asset_slots(task)
    write_json(task.c / SLOT_MAP, {"task_id": task.id, "slots": mapping})
    return slots


def safe_dir(folder: Path, root: Path) -> Path:
    if folder.is_symlink() or (folder.exists() and not folder.is_dir()):
        raise Rejected(f"{folder.name} is not a plain folder")
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    if folder.is_symlink() or not is_within(folder.resolve(), root.resolve()):
        raise Rejected(f"{folder.name} is not a plain folder in {root}")
    return folder


@contextmanager
def package_lock(task: Task):
    fd = os.open(safe_dir(task.k / "handoff", task.k) / ".lock", os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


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


def _keep_copy(task: Task, name: str, raw: bytes) -> None:
    folder = task.d / "quarantine-cr"
    folder.mkdir(mode=0o700, parents=True, exist_ok=True)
    with os.fdopen(os.open(folder / name, EXCLUSIVE, 0o600), "wb") as f:
        f.write(raw)


def _record_incident(task: Task, incident: dict) -> None:
    errors = schema.validate(incident, schema.load_schema("incident"))
    if errors:
        raise TaskError("incident record is invalid: " + "; ".join(errors[:3]))
    write_json(task.c / "contaminated" / "incidents" / f"{incident['incident_id']}.json", incident)


def quarantine(task: Task, artifact: str, raw: bytes, blocked: list[Finding]) -> str:
    inc_id = "inc-" + secrets.token_hex(4)
    _keep_copy(task, f"{inc_id}-{artifact.replace('/', '-')}", raw)
    _record_incident(task, {
        "incident_id": inc_id, "detected": now(), "artifact": artifact, "action": "quarantined",
        "checks": [f.check for f in blocked], "notes": "; ".join(f.detail for f in blocked)})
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
    errors = schema.validate(spec, state.load_schema("app-unit-spec"))
    if errors:
        raise Rejected(f"{path.name}: schema: " + "; ".join(errors[:5]))
    return raw, spec


def _unit_entry(item: dict) -> dict:
    return {"unit_id": item["unit_id"], "capability_id": item["capability_id"], "depends_on": item["depends_on"],
            "wave": item["wave"], "spec": f"handoff/{item['file']}", "out": f"units/{item['unit_id']}/out"}


def _waves(items: list[dict]) -> list[list[str]]:
    waves: dict[int, list[str]] = {}
    for item in items:
        waves.setdefault(item["wave"], []).append(item["unit_id"])
    return [sorted(waves[w]) for w in sorted(waves)]


def _policy(decision: dict) -> dict:
    return {"policy": decision.get("dependency_policy"),
            "allowed_dependencies": list(decision.get("allowed_dependencies") or [])}


def build_context(task: Task, decision: dict, slots: list[dict], items: list[dict]) -> dict:
    return {
        "schema_version": 1, "task_id": task.id, "target_language": decision.get("target_language"),
        "dependency_policy": _policy(decision), "asset_slots": slots,
        "units": [_unit_entry(i) for i in items], "waves": _waves(items), "handoff_package": "handoff/package.json",
    }


def _wrong_folder(run: HandoffRun, spec: dict, unit: str) -> str | None:
    named = spec["unit"]["unit_id"]
    return f"the spec names unit {named}, not its folder" if named != unit else None


def _not_approved(run: HandoffRun, spec: dict, unit: str) -> str | None:
    return None if spec.get("review", {}).get("status") == "approved" else "not approved by the sanitizer"


def _not_build(run: HandoffRun, spec: dict, unit: str) -> str | None:
    cap = spec["unit"]["capability_id"]
    return None if run.capabilities.get(cap) == "build" else f"capability {cap} is not marked build at GATE 1"


def _unknown_slots(run: HandoffRun, spec: dict, unit: str) -> str | None:
    unknown = sorted({r["slot_id"] for r in spec["asset_refs"]} - run.slot_ids)
    return f"unknown asset slot(s): {', '.join(unknown)}" if unknown else None


def _capability_taken(run: HandoffRun, spec: dict, unit: str) -> str | None:
    cap = spec["unit"]["capability_id"]
    others = [i["unit_id"] for i in run.package["items"] if i["capability_id"] == cap and i["unit_id"] != unit]
    return f"capability {cap} already has unit {others[0]}" if others else None


SELECTION_CHECKS = (_wrong_folder, _not_approved, _not_build, _unknown_slots, _capability_taken)


class HandoffRun:
    def __init__(self, task: Task, decision: dict, slots: list[dict]) -> None:
        self.task = task
        self.decision = decision
        self.capabilities = decision["capabilities"]
        self.slots = slots
        self.slot_ids = {s["slot_id"] for s in slots}
        self.package = read_package(task)
        self.done: list[str] = []
        self.failures: list[str] = []

    def check_selection(self, spec: dict, unit: str) -> None:
        problems = [p for p in (check(self, spec, unit) for check in SELECTION_CHECKS) if p]
        if problems:
            raise Rejected(f"{unit}: {problems[0]}")

    def check_leaks(self, clean: dict, artifact: str, raw: bytes) -> None:
        findings = app_scan.scan_spec(clean, self.task)
        if not passed(findings):
            blocked = [f for f in findings if f.severity == "block"]
            inc = quarantine(self.task, artifact, raw, blocked)
            raise Rejected(f"{artifact}: leakage ({', '.join(f.check for f in blocked)}); quarantined as {inc}")

    def record(self, unit: str, clean: dict, body: bytes) -> None:
        meta = clean["unit"]
        items = [i for i in self.package["items"] if i["unit_id"] != unit]
        items.append({"unit_id": unit, "capability_id": meta["capability_id"], "spec_id": clean["spec_id"],
                      "depends_on": meta["depends_on"], "wave": meta["wave"], "file": f"{unit}/{SPEC_FILE}",
                      "sha256": hashlib.sha256(body).hexdigest(), "bytes": len(body)})
        self.package["items"] = sorted(items, key=lambda i: i["unit_id"])

    def cleaned(self, spec: dict, artifact: str, raw: bytes) -> dict:
        clean = {k: v for k, v in spec.items() if k not in STRIPPED}
        self.check_leaks(clean, artifact, raw)
        return clean

    def publish(self, unit: str, clean: dict) -> None:
        body = (json.dumps(clean, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
        _write_bytes(safe_dir(self.task.k / "handoff" / unit, self.task.k) / SPEC_FILE, body)
        self.record(unit, clean, body)

    def cross(self, raw_path: str) -> str:
        path, unit = _locate(self.task, raw_path)
        raw, spec = _load_draft(self.task, path)
        self.check_selection(spec, unit)
        self.publish(unit, self.cleaned(spec, f"{unit}/{path.name}", raw))
        return unit

    def attempt(self, raw_path: str) -> None:
        try:
            self.done.append(self.cross(raw_path))
        except Rejected as e:
            self.failures.append(str(e))

    def write_context(self) -> None:
        context = build_context(self.task, self.decision, self.slots, self.package["items"])
        findings = app_scan.scan_clean_text("\n".join(strings_of(context)), self.task)
        if not passed(findings):
            raise Rejected("context would leak: " + ", ".join(f.check for f in findings if f.severity == "block"))
        write_json(self.task.k / "context.json", context)

    def save(self) -> None:
        self.package["created"] = now()
        write_json(self.task.k / "handoff" / "package.json", self.package)
        if self.package["items"]:
            self.write_context()


def _run(task: Task, decision: dict, drafts: list[str]) -> tuple[list[str], list[str]]:
    run = HandoffRun(task, decision, write_slot_map(task))
    for raw_path in drafts:
        run.attempt(raw_path)
    try:
        run.save()
    except Rejected as e:
        run.failures.append(str(e))
    return run.done, run.failures


def handoff(task: Task, drafts: list[str]) -> tuple[list[str], list[str]]:
    decision = require_gate1_approved(task)
    try:
        with package_lock(task):
            return _run(task, decision, drafts)
    except Rejected as e:
        return [], [str(e)]


def _item_problem(task: Task, folder: Path, item: dict) -> str | None:
    try:
        body = app_scan.read_artifact(folder / item["file"], task, (folder,))
    except (app_scan.ArtifactError, TaskError):
        return f"{item['file']} is missing or not a plain file"
    return None if hashlib.sha256(body).hexdigest() == item["sha256"] else f"{item['file']} changed after handoff"


def verify_package(task: Task) -> list[str]:
    folder = task.k / "handoff"
    problems = (_item_problem(task, folder, item) for item in read_package(task)["items"])
    return [p for p in problems if p]
