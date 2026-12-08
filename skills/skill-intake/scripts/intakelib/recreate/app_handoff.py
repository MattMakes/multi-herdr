from __future__ import annotations

import fcntl
import hashlib
import json
import os
import secrets
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

from .. import schema
from .. import task as tasklib
from ..scan import Finding, passed, strings_of
from ..task import Task, TaskError, is_within, now
from . import app_roles, app_scan, authority, gate1, graph, state

STRIPPED = ("provenance", "review")
SLOT_MAP = "asset-slots.json"
SLOT_LIMITS = ("format", "width", "height")
SPEC_FILE = "spec.json"
PACKAGE = "package.json"
CONTEXT = "context.json"
QUARANTINE = "quarantine-cr"
EXCLUSIVE = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
DRAFT_ROLES = ("analyst", "sanitizer")
VALUE_OPS = ("equals", "not-equals", "contains", "gte", "lte", "length", "type")


class Rejected(Exception):
    pass


def require_gate1_approved(task: Task) -> dict:
    try:
        return gate1.require_gate1_approved(task)
    except TaskError as e:
        raise TaskError(f"GATE 1 is not approved: {e}") from None


def clean_slot_id(kind: str, slot_id: str) -> str:
    return f"{kind}-{hashlib.sha256(slot_id.encode()).hexdigest()[:10]}"


def _slot(asset: dict) -> dict:
    limits = {k: v for k, v in asset.get("constraints", {}).items() if k in SLOT_LIMITS}
    return {"slot_id": clean_slot_id(asset["kind"], asset["slot_id"]), "kind": asset["kind"], **limits}


def _assets(task: Task) -> list[dict]:
    path = task.c / "asset-manifest.json"
    assets = json.loads(authority.check(task, path)).get("assets", []) if path.is_file() else []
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
    authority.record(task, task.c / SLOT_MAP, {"task_id": task.id, "slots": mapping})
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
    safe_dir(task.k / "handoff", task.k)
    lock = state.private_root(state.authority_root(task)) / "handoff.lock"
    fd = os.open(lock, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def _package_path(task: Task) -> Path:
    return task.k / "handoff" / PACKAGE


def package_bytes(task: Task) -> bytes | None:
    path = _package_path(task)
    if path.exists() or path.is_symlink() or "K/handoff/package.json" in authority.recorded(task):
        return authority.check(task, path)
    return None


def read_package(task: Task) -> dict:
    body = package_bytes(task)
    return json.loads(body) if body is not None else {"task_id": task.id, "created": now(), "items": []}


def _sha256(body: bytes | None) -> str | None:
    return None if body is None else hashlib.sha256(body).hexdigest()


def generation(task: Task) -> dict:
    decision = gate1.decision_path(task)
    return {"package_sha256": _sha256(package_bytes(task)),
            "decision_sha256": _sha256(decision.read_bytes() if decision.is_file() else None)}


def _open_dir(name: str, parent: int) -> int:
    try:
        os.mkdir(name, 0o700, dir_fd=parent)
    except FileExistsError:
        pass
    try:
        return os.open(name, DIR_FLAGS, dir_fd=parent)
    except OSError as e:
        raise Rejected(f"{name} is not a plain folder ({e.strerror}); nothing was written there") from None


def _write_new(base: Path, parts: tuple[str, ...], name: str, body: bytes) -> None:
    fds = [os.open(base, DIR_FLAGS)]
    try:
        for part in parts:
            fds.append(_open_dir(part, fds[-1]))
        with os.fdopen(os.open(name, EXCLUSIVE, 0o600, dir_fd=fds[-1]), "wb") as f:
            f.write(body)
    finally:
        for fd in fds:
            os.close(fd)


def _record_incident(task: Task, incident: dict) -> None:
    errors = schema.validate(incident, schema.load_schema("incident"))
    if errors:
        raise TaskError("incident record is invalid: " + "; ".join(errors[:3]))
    body = (json.dumps(incident, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
    parts = ("contaminated", task.id, "contaminated", "incidents")
    _write_new(task.base, parts, f"{incident['incident_id']}.json", body)


def quarantine(task: Task, artifact: str, raw: bytes, blocked: list[Finding]) -> str:
    inc_id = "inc-" + secrets.token_hex(4)
    _write_new(task.base, ("drafts", task.id, QUARANTINE), f"{inc_id}-{artifact.replace('/', '-')}", raw)
    _record_incident(task, {
        "incident_id": inc_id, "detected": now(), "artifact": artifact, "action": "quarantined",
        "checks": [f.check for f in blocked], "notes": "; ".join(f.detail for f in blocked)})
    return inc_id


@dataclass(frozen=True)
class Draft:
    path: Path
    unit: str
    raw: bytes
    spec: dict


def _locate(task: Task, raw_path: str) -> tuple[Path, str]:
    path = Path(os.path.expanduser(raw_path)).resolve()
    drafts = task.d / "drafts"
    if path.parent.parent != drafts or is_within(path, task.c):
        raise Rejected(f"{path.name}: a draft must be a file in {drafts}/<unit>/")
    return path, path.parent.name


def _read_draft(task: Task, path: Path) -> tuple[bytes, object]:
    try:
        raw = app_scan.read_artifact(path, task, (task.d / "drafts",))
        return raw, app_scan.parse_json(raw, path.name)
    except (app_scan.ArtifactError, TaskError) as e:
        raise Rejected(f"{path.name}: {e}") from e


def _load_draft(task: Task, raw_path: str) -> Draft:
    path, unit = _locate(task, raw_path)
    raw, spec = _read_draft(task, path)
    errors = schema.validate(spec, state.load_schema("app-unit-spec"))
    if errors:
        raise Rejected(f"{path.name}: schema: " + "; ".join(errors[:5]))
    return Draft(path, unit, raw, spec)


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


def _graph_doc(task: Task) -> dict:
    try:
        doc = app_scan.parse_json(authority.check(task, task.c / "graph.json"), "graph.json")
    except app_scan.ArtifactError as e:
        raise Rejected(f"C/graph.json: {e}") from None
    if not isinstance(doc, dict):
        raise Rejected("C/graph.json is not a JSON object")
    return doc


def _node_deps(node) -> tuple[str, list[str]] | None:
    if not isinstance(node, dict) or not isinstance(node.get("capability_id"), str):
        return None
    deps = node.get("depends_on")
    return (node["capability_id"], deps) if isinstance(deps, list) and all(isinstance(d, str) for d in deps) else None


def _current_graph(task: Task) -> dict:
    listing = authority.check(task, task.c / "capabilities.json")
    doc = _graph_doc(task)
    if doc.get("capability_list_sha256") != _sha256(listing):
        raise Rejected("C/graph.json was not built from the current C/capabilities.json; run recreate graph again")
    return doc


def _unit_nodes(doc: dict) -> list:
    units = doc.get("units")
    nodes = units.get("nodes") if isinstance(units, dict) else None
    return nodes if isinstance(nodes, list) else [None]


def graph_deps(task: Task) -> dict[str, list[str]]:
    pairs = [_node_deps(n) for n in _unit_nodes(_current_graph(task))]
    if None in pairs:
        raise Rejected("C/graph.json has no valid units.nodes list")
    return dict(pairs)


def plan(task: Task, decision: dict) -> dict:
    build = app_roles.build_units(decision)
    known = graph_deps(task)
    edges = {u: {d for d in known.get(u, []) if d in build and d != u} for u in build}
    layer = graph.layers(build, edges)
    return {"units": build, "deps": {u: sorted(layer["deps"][u]) for u in build}, "wave": layer["wave"]}


def _planned_deps(run: HandoffRun, unit: str) -> list[str]:
    return run.plan["deps"][unit]


def _wrong_folder(run: HandoffRun, draft: Draft) -> str | None:
    named = draft.spec["unit"]["unit_id"]
    return f"the spec names unit {named}, not its folder" if named != draft.unit else None


def _other_capability(run: HandoffRun, draft: Draft) -> str | None:
    unit, cap = draft.spec["unit"]["unit_id"], draft.spec["unit"]["capability_id"]
    return None if unit == cap else f"unit_id {unit} differs from capability_id {cap}"


def _not_build(run: HandoffRun, draft: Draft) -> str | None:
    unit = draft.unit
    planned = run.decision["capabilities"].get(unit) == "build" and unit in run.plan["units"]
    return None if planned else f"capability {unit} is not marked build at GATE 1"


def _wrong_dependencies(run: HandoffRun, draft: Draft) -> str | None:
    given, planned = sorted(set(draft.spec["unit"]["depends_on"])), _planned_deps(run, draft.unit)
    return None if given == planned else f"depends_on {given} differs from the plan {planned}"


def _not_approved(run: HandoffRun, draft: Draft) -> str | None:
    return None if draft.spec.get("review", {}).get("status") == "approved" else "not approved by the sanitizer"


def _draft_runs(run: HandoffRun, unit: str) -> list[dict]:
    return [w for w in run.workers if w.get("unit") == unit and w.get("role") in DRAFT_ROLES]


def _approved_digest(last: dict, draft: Draft) -> str | None:
    digests = last.get("draft_sha256")
    return digests.get(f"D/drafts/{draft.unit}/{draft.path.name}") if isinstance(digests, dict) else None


def _last_run_problem(last: dict, draft: Draft) -> str | None:
    if (last.get("role"), last.get("state")) != ("sanitizer", "done"):
        return "no sanitizer result approves this draft; run the sanitizer and recreate role-result first"
    return None if _approved_digest(last, draft) == _sha256(draft.raw) else "the draft changed after the sanitizer"


def _sanitizer_problem(runs: list[dict], draft: Draft) -> str | None:
    if any(w.get("state") == "running" for w in runs):
        return "an analyst or sanitizer of the unit still runs"
    return _last_run_problem(runs[-1] if runs else {}, draft)


def _not_sanitized(run: HandoffRun, draft: Draft) -> str | None:
    return _sanitizer_problem(_draft_runs(run, draft.unit), draft) if run.fleet else None


def _unknown_slots(run: HandoffRun, draft: Draft) -> str | None:
    unknown = sorted({r["slot_id"] for r in draft.spec["asset_refs"]} - {s["slot_id"] for s in run.slots})
    return f"unknown asset slot(s): {', '.join(unknown)}" if unknown else None


def _repeated_ids(run: HandoffRun, draft: Draft) -> str | None:
    spec = draft.spec
    ids = [b["behavior_id"] for b in spec["behaviors"]] + [s["scenario_id"] for s in spec["scenarios"]]
    repeated = sorted({i for i in ids if ids.count(i) > 1})
    return f"behavior and scenario id(s) repeat: {', '.join(repeated)}" if repeated else None


def _unknown_behaviors(run: HandoffRun, draft: Draft) -> str | None:
    known = {b["behavior_id"] for b in draft.spec["behaviors"]}
    unknown = sorted({i for s in draft.spec["scenarios"] for i in s["behavior_ids"]} - known)
    return f"a scenario names unknown behavior(s): {', '.join(unknown)}" if unknown else None


def _open_expectations(run: HandoffRun, draft: Draft) -> str | None:
    expects = (e for s in draft.spec["scenarios"] for e in s["expect"])
    open_ops = sorted({e["op"] for e in expects if e["op"] in VALUE_OPS and "value" not in e})
    return f"an expect with op {', '.join(open_ops)} has no value" if open_ops else None


SELECTION_CHECKS = (_wrong_folder, _other_capability, _not_build, _wrong_dependencies, _not_approved,
                    _not_sanitized, _unknown_slots, _repeated_ids, _unknown_behaviors, _open_expectations)


def _encode(clean: dict) -> bytes:
    return (json.dumps(clean, indent=2, ensure_ascii=False) + "\n").encode("utf-8")


def _role_runs(task: Task) -> tuple[bool, list[dict]]:
    fleet = tasklib.fleet_mode()
    return fleet, app_roles.workers(task) if fleet else []


def _bounded(unit: str, clean: dict) -> bytes:
    body = _encode(clean)
    if len(body) > app_scan.MAX_ARTIFACT_BYTES:
        raise Rejected(f"{unit}: the clean spec is larger than {app_scan.MAX_ARTIFACT_BYTES} bytes")
    return body


class HandoffRun:
    def __init__(self, task: Task, decision: dict, slots: list[dict]) -> None:
        self.task, self.decision, self.slots = task, decision, slots
        self.plan = plan(task, decision)
        self.fleet, self.workers = _role_runs(task)
        self.package = read_package(task)
        self.staged: dict[str, bytes] = {}
        self.done: list[str] = []
        self.failures: list[str] = []

    def check_selection(self, draft: Draft) -> None:
        problem = next((p for p in (check(self, draft) for check in SELECTION_CHECKS) if p), None)
        if problem:
            raise Rejected(f"{draft.unit}: {problem}")

    def check_leaks(self, clean: dict, draft: Draft) -> None:
        findings = app_scan.scan_spec(clean, self.task)
        if not passed(findings):
            artifact = f"{draft.unit}/{draft.path.name}"
            blocked = [f for f in findings if f.severity == "block"]
            inc = quarantine(self.task, artifact, draft.raw, blocked)
            raise Rejected(f"{artifact}: leakage ({', '.join(f.check for f in blocked)}); quarantined as {inc}")

    def cleaned(self, draft: Draft) -> dict:
        clean = {k: v for k, v in draft.spec.items() if k not in STRIPPED}
        unit = draft.unit
        clean["unit"] = {**clean["unit"], "depends_on": _planned_deps(self, unit), "wave": self.plan["wave"][unit]}
        self.check_leaks(clean, draft)
        return clean

    def items_with(self, unit: str, clean: dict, body: bytes) -> list[dict]:
        meta = clean["unit"]
        items = [i for i in self.package["items"] if i["unit_id"] != unit]
        items.append({"unit_id": unit, "capability_id": meta["capability_id"], "spec_id": clean["spec_id"],
                      "depends_on": meta["depends_on"], "wave": meta["wave"], "file": f"{unit}/{SPEC_FILE}",
                      "sha256": hashlib.sha256(body).hexdigest(), "bytes": len(body)})
        return sorted(items, key=lambda i: i["unit_id"])

    def context(self, items: list[dict]) -> dict:
        context = build_context(self.task, self.decision, self.slots, items)
        findings = app_scan.scan_clean_text("\n".join(strings_of(context)), self.task)
        if not passed(findings):
            raise Rejected("context would leak: " + ", ".join(f.check for f in findings if f.severity == "block"))
        return context

    def unit_context(self, unit: str, items: list[dict]) -> None:
        try:
            self.context(items)
        except Rejected as e:
            raise Rejected(f"{unit}: {e}") from None

    def stage(self, unit: str, clean: dict) -> None:
        body = _bounded(unit, clean)
        safe_dir(self.task.k / "handoff" / unit, self.task.k)
        items = self.items_with(unit, clean, body)
        self.unit_context(unit, items)
        self.package["items"] = items
        self.staged[unit] = body

    def cross(self, raw_path: str) -> str:
        draft = _load_draft(self.task, raw_path)
        self.check_selection(draft)
        self.stage(draft.unit, self.cleaned(draft))
        return draft.unit

    def attempt(self, raw_path: str) -> None:
        try:
            self.done.append(self.cross(raw_path))
        except Rejected as e:
            self.failures.append(str(e))

    def same_decision(self) -> None:
        if require_gate1_approved(self.task) != self.decision:
            raise Rejected("the GATE 1 decision changed during the handoff; run recreate handoff again")

    def write_specs(self) -> None:
        k = self.task.k
        for unit, body in sorted(self.staged.items()):
            authority.record(self.task, safe_dir(k / "handoff" / unit, k) / SPEC_FILE, body)

    def publish(self) -> None:
        self.same_decision()
        self.write_specs()
        self.package["created"] = now()
        authority.record(self.task, self.task.k / CONTEXT, self.context(self.package["items"]))
        authority.record(self.task, _package_path(self.task), self.package)

    def save(self) -> None:
        if not self.staged:
            return
        try:
            self.publish()
        except Rejected as e:
            self.failures.append(str(e))
            self.done.clear()


def _check_wall(task: Task) -> None:
    problems = app_scan.load_wall(task).problems()
    if problems:
        raise Rejected("the leakage wall is incomplete: " + "; ".join(detail for _, detail in problems))


def _run(task: Task, drafts: list[str]) -> tuple[list[str], list[str]]:
    decision = require_gate1_approved(task)
    _check_wall(task)
    run = HandoffRun(task, decision, write_slot_map(task))
    for raw_path in drafts:
        run.attempt(raw_path)
    run.save()
    return run.done, run.failures


def handoff(task: Task, drafts: list[str]) -> tuple[list[str], list[str]]:
    try:
        with package_lock(task):
            return _run(task, drafts)
    except Rejected as e:
        return [], [str(e)]


def _item_problem(task: Task, folder: Path, item: dict) -> str | None:
    try:
        body = authority.check(task, folder / item["file"])
    except TaskError as e:
        return str(e)
    return None if hashlib.sha256(body).hexdigest() == item["sha256"] else f"{item['file']} changed after handoff"


def verify_items(task: Task, package: dict) -> list[str]:
    folder = task.k / "handoff"
    problems = (_item_problem(task, folder, item) for item in package["items"])
    return [p for p in problems if p]


def verify_package(task: Task) -> list[str]:
    return verify_items(task, read_package(task))
