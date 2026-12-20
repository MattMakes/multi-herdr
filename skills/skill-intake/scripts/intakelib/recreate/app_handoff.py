from __future__ import annotations

import fcntl
import hashlib
import json
import os
import secrets
import stat
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from typing import NamedTuple

from .. import schema
from .. import task as tasklib
from ..scan import Finding, passed, strings_of
from ..task import Task, TaskError, is_within, now
from . import app_domain, app_roles, app_scan, authority, gate1, graph, state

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
JSON_TYPES = ("string", "number", "integer", "boolean", "object", "array", "null")
ASSET_MANIFEST = "asset-manifest.json"
APPROVALS = "draft-approvals.json"
HEX = frozenset("0123456789abcdef")


class Rejected(Exception):
    pass


class Approvals(NamedTuple):
    pairs: frozenset
    problem: str | None


def _digest(value) -> bool:
    return isinstance(value, str) and len(value) == 64 and set(value) <= HEX


def _approval_entry(entry) -> bool:
    if not isinstance(entry, dict) or set(entry) != {"unit", "sha256"}:
        return False
    return isinstance(entry["unit"], str) and _digest(entry["sha256"])


def _approvals_problem(doc: dict) -> str | None:
    entries = doc.get("approved")
    if set(doc) != {"approved"} or not isinstance(entries, list):
        return "it must be a JSON object with 1 key, approved, that holds a list"
    if not all(map(_approval_entry, entries)):
        return "each entry must be an object with only unit and sha256, and sha256 has 64 lowercase hex characters"
    pairs = [(e["unit"], e["sha256"]) for e in entries]
    return "it lists an entry 2 times" if len(set(pairs)) != len(pairs) else None


def _approvals_doc(task: Task) -> dict:
    path = state.operator_root(task) / APPROVALS
    return authority.trusted(task, path).doc if os.path.lexists(path) else {"approved": []}


def operator_approvals(task: Task) -> Approvals:
    try:
        doc = _approvals_doc(task)
    except TaskError as e:
        return Approvals(frozenset(), f"O/{APPROVALS} is damaged ({e})")
    problem = _approvals_problem(doc)
    if problem:
        return Approvals(frozenset(), f"O/{APPROVALS} is damaged: {problem}")
    return Approvals(frozenset((e["unit"], e["sha256"]) for e in doc["approved"]), None)


def _draft_row(task: Task, unit: str, approved: frozenset) -> list[dict]:
    try:
        raw = app_roles.read_plain(task.d / "drafts" / unit / SPEC_FILE, task.d / "drafts")
    except app_scan.ArtifactError:
        return []
    digest = hashlib.sha256(raw).hexdigest()
    return [{"unit": unit, "sha256": digest, "approved": (unit, digest) in approved}]


def plain_drafts(task: Task, units: list[str]) -> dict:
    if tasklib.fleet_mode():
        return {}
    approved = operator_approvals(task).pairs
    return {"drafts": [row for unit in units for row in _draft_row(task, unit, approved)]}


class Generation(NamedTuple):
    package: dict
    digests: dict


def require_gate1_approved(task: Task) -> dict:
    try:
        return gate1.require_gate1_approved(task)
    except TaskError as e:
        raise TaskError(f"GATE 1 is not approved: {e}") from None


def not_halted(task: Task) -> None:
    if app_domain.halted(task):
        raise TaskError(f"refused: task {task.id} has an unresolved task-level domain incident in "
                        "C/contaminated/incidents/; recreate status shows the halt")


def approval(task: Task) -> authority.Trusted:
    not_halted(task)
    decision = require_gate1_approved(task)
    approved = authority.trusted(task, gate1.decision_path(task))
    if approved.doc != decision:
        raise TaskError("the GATE 1 decision changed while recreate read it; run the step again")
    return approved


def clean_slot_id(kind: str, slot_id: str) -> str:
    return f"{kind}-{hashlib.sha256(slot_id.encode()).hexdigest()[:10]}"


def _slot(asset: dict) -> dict:
    limits = {k: v for k, v in asset.get("constraints", {}).items() if k in SLOT_LIMITS}
    return {"slot_id": clean_slot_id(asset["kind"], asset["slot_id"]), "kind": asset["kind"], **limits}


def _valid_asset(asset) -> bool:
    if not isinstance(asset, dict) or not isinstance(asset.get("constraints", {}), dict):
        return False
    return isinstance(asset.get("slot_id"), str) and isinstance(asset.get("kind"), str)


def _assets(task: Task) -> list[dict]:
    assets = authority.trusted(task, task.c / ASSET_MANIFEST).doc.get("assets")
    if not isinstance(assets, list) or not all(map(_valid_asset, assets)):
        raise TaskError(f"C/{ASSET_MANIFEST} has no valid assets list; run recreate acquire again")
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


def _k_rel(task: Task, path: Path) -> str:
    return f"K/{path.relative_to(task.k).as_posix()}"


def _has_package(task: Task) -> bool:
    path = _package_path(task)
    return os.path.lexists(path) or _k_rel(task, path) in authority.recorded(task)


def package_bytes(task: Task) -> bytes | None:
    return authority.check(task, _package_path(task)) if _has_package(task) else None


def _new_package(task: Task) -> dict:
    return {"task_id": task.id, "created": now(), "items": []}


def read_package(task: Task) -> dict:
    body = package_bytes(task)
    return json.loads(body) if body is not None else _new_package(task)


def _start_package(task: Task) -> tuple[dict, str | None]:
    try:
        return read_package(task), None
    except TaskError:
        return _new_package(task), (f"K/handoff/{PACKAGE} does not match its authority record; this handoff "
                                    "starts a new package; hand off the draft of each earlier unit again")


def _sha256(body: bytes | None) -> str | None:
    return None if body is None else hashlib.sha256(body).hexdigest()


def _stale(package: dict, decision_sha256: str, context_sha256: str) -> str | None:
    if package.get("decision_sha256") != decision_sha256:
        return "K/handoff/package.json comes from another GATE 1 decision; run recreate handoff again"
    if package.get("context_sha256") != context_sha256:
        return "K/context.json is not the context of K/handoff/package.json; run recreate handoff again"
    return None


def current(task: Task, decision: authority.Trusted) -> Generation:
    if not _has_package(task):
        raise TaskError("no handed-off unit yet; run recreate handoff first")
    package = authority.trusted(task, _package_path(task))
    context = authority.trusted(task, task.k / CONTEXT)
    problem = _stale(package.doc, decision.sha256, context.sha256)
    if problem:
        raise TaskError(problem)
    return Generation(package.doc, {"package_sha256": package.sha256, "context_sha256": context.sha256,
                                    "decision_sha256": decision.sha256})


def generation(task: Task) -> dict:
    try:
        return current(task, authority.trusted(task, gate1.decision_path(task))).digests
    except TaskError as e:
        return {"refused": str(e)}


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


def _node_deps(node) -> tuple[str, list[str]] | None:
    if not isinstance(node, dict) or not isinstance(node.get("capability_id"), str):
        return None
    deps = node.get("depends_on")
    return (node["capability_id"], deps) if isinstance(deps, list) and all(isinstance(d, str) for d in deps) else None


def _current_graph(task: Task) -> dict:
    listing = authority.trusted(task, task.c / "capabilities.json")
    doc = authority.trusted(task, task.c / "graph.json").doc
    if doc.get("capability_list_sha256") != listing.sha256:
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
    return app_roles.clean_deps(task, dict(pairs))


def plan(task: Task, decision: dict) -> dict:
    build = app_roles.build_units(task, decision)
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
    return None if unit in run.plan["units"] else f"unit {unit} is not the clean id of a build capability of GATE 1"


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


def _operator_problem(run: HandoffRun, draft: Draft) -> str | None:
    if run.approvals.problem:
        return run.approvals.problem
    digest = _sha256(draft.raw)
    if (draft.unit, digest) in run.approvals.pairs:
        return None
    path = state.operator_root(run.task) / APPROVALS
    return (f'O/{APPROVALS} does not list {{"unit": "{draft.unit}", "sha256": "{digest}"}}; '
            f"the operator adds that entry to the approved list of {path}")


def _not_sanitized(run: HandoffRun, draft: Draft) -> str | None:
    if run.fleet:
        return _sanitizer_problem(_draft_runs(run, draft.unit), draft)
    return _operator_problem(run, draft)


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


def _number(value) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def _count(value) -> bool:
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def _type_name(value) -> bool:
    return isinstance(value, str) and value in JSON_TYPES


OPERANDS = {"length": _count, "gte": _number, "lte": _number, "type": _type_name}


def _bad_operand(expect: dict) -> bool:
    valid = OPERANDS.get(expect["op"])
    return valid is not None and "value" in expect and not valid(expect["value"])


def _wrong_operands(run: HandoffRun, draft: Draft) -> str | None:
    bad = sorted({e["op"] for s in draft.spec["scenarios"] for e in s["expect"] if _bad_operand(e)})
    return f"an expect with op {', '.join(bad)} has a value that the op cannot use" if bad else None


SELECTION_CHECKS = (_wrong_folder, _other_capability, _not_build, _wrong_dependencies, _not_approved,
                    _not_sanitized, _unknown_slots, _repeated_ids, _unknown_behaviors, _open_expectations,
                    _wrong_operands)


def _encode(clean: dict) -> bytes:
    return (json.dumps(clean, indent=2, ensure_ascii=False) + "\n").encode("utf-8")


def _approval_evidence(task: Task) -> tuple[bool, list[dict], Approvals]:
    if tasklib.fleet_mode():
        return True, app_roles.workers(task), Approvals(frozenset(), None)
    return False, [], operator_approvals(task)


def _bounded(unit: str, clean: dict) -> bytes:
    body = _encode(clean)
    if len(body) > app_scan.MAX_ARTIFACT_BYTES:
        raise Rejected(f"{unit}: the clean spec is larger than {app_scan.MAX_ARTIFACT_BYTES} bytes")
    return body


def _prior(task: Task, path: Path) -> bytes | None:
    if os.path.lexists(path) and not stat.S_ISREG(os.lstat(path).st_mode):
        raise Rejected(f"{_k_rel(task, path)} is not a plain file; nothing was published")
    try:
        return authority.check(task, path)
    except TaskError:
        return None


def _restored(task: Task, path: Path, body: bytes | None) -> str | None:
    try:
        authority.record(task, path, body)
    except (OSError, TaskError) as e:
        return f"{_k_rel(task, path)} ({e})"
    return None


def _restore(task: Task, previous: dict[Path, bytes | None]) -> list[str]:
    errors = [_restored(task, path, body) for path, body in previous.items()]
    return [e for e in errors if e]


class HandoffRun:
    def __init__(self, task: Task, approved: authority.Trusted, slots: list[dict]) -> None:
        self.task, self.decision, self.decision_sha256, self.slots = task, approved.doc, approved.sha256, slots
        self.plan = plan(task, self.decision)
        self.fleet, self.workers, self.approvals = _approval_evidence(task)
        self.package, self.reset = _start_package(task)
        self.lost: dict[str, str] = {}
        self.dropped = self.carry()
        self.staged: dict[str, bytes] = {}
        self.done: list[str] = []
        self.failures: list[str] = []

    def fits(self, item: dict) -> bool:
        unit = item["unit_id"]
        if self.package.get("decision_sha256") == self.decision_sha256:
            return True
        if unit not in self.plan["units"]:
            return False
        return item["depends_on"] == self.plan["deps"][unit] and item["wave"] == self.plan["wave"][unit]

    def intact(self, item: dict) -> bool:
        problem = _item_problem(self.task, self.task.k / "handoff", item)
        if problem:
            self.lost[item["unit_id"]] = problem
        return problem is None

    def carry(self) -> list[str]:
        if self.reset:
            return sorted(self.plan["units"])
        items = self.package["items"]
        self.package["items"] = [i for i in items if self.fits(i) and self.intact(i)]
        kept = {i["unit_id"] for i in self.package["items"]}
        return sorted(i["unit_id"] for i in items if i["unit_id"] not in kept)

    def notices(self) -> list[str]:
        lost = [f"{unit}: the unit left the package; hand off its draft again; {problem}"
                for unit, problem in sorted(self.lost.items()) if unit not in self.staged]
        return ([self.reset] if self.reset else []) + lost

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

    def spec_path(self, unit: str) -> Path:
        return self.task.k / "handoff" / unit / SPEC_FILE

    def targets(self) -> list[Path]:
        units = sorted(set(self.staged) | set(self.dropped))
        return [self.spec_path(u) for u in units] + [self.task.k / CONTEXT, _package_path(self.task)]

    def write_specs(self) -> None:
        for unit in sorted(set(self.dropped) - set(self.staged)):
            authority.record(self.task, self.spec_path(unit), None)
        for unit, body in sorted(self.staged.items()):
            safe_dir(self.spec_path(unit).parent, self.task.k)
            authority.record(self.task, self.spec_path(unit), body)

    def write_all(self, context: bytes) -> None:
        self.write_specs()
        context_sha256 = authority.record(self.task, self.task.k / CONTEXT, context)
        self.package.update(created=now(), decision_sha256=self.decision_sha256, context_sha256=context_sha256)
        authority.record(self.task, _package_path(self.task), self.package)

    def rollback(self, previous: dict[Path, bytes | None], cause: Exception) -> None:
        errors = _restore(self.task, previous)
        if errors:
            units = ", ".join(sorted(set(self.staged) | set(lost_units(self.task))))
            raise Rejected(f"the handoff could not publish ({cause}); run recreate handoff again; "
                           f"the restore failed for {'; '.join(errors)}; "
                           f"hand off the draft of each of these units again: {units}")
        raise Rejected(f"the handoff could not publish ({cause}); the previous handoff stays")

    def publish(self) -> None:
        context = _encode(self.context(self.package["items"]))
        previous = {path: _prior(self.task, path) for path in self.targets()}
        try:
            self.write_all(context)
        except (OSError, TaskError) as e:
            self.rollback(previous, e)

    def save(self) -> None:
        if not self.staged:
            return
        try:
            self.publish()
        except Rejected as e:
            self.failures.append(str(e))
            self.done.clear()
            return
        self.failures.extend(self.notices())


def _check_wall(task: Task) -> None:
    problems = app_scan.load_wall(task).problems()
    if problems:
        raise Rejected("the leakage wall is incomplete: " + "; ".join(detail for _, detail in problems))


def _run(task: Task, drafts: list[str]) -> tuple[list[str], list[str]]:
    approved = approval(task)
    _check_wall(task)
    run = HandoffRun(task, approved, write_slot_map(task))
    for raw_path in drafts:
        run.attempt(raw_path)
    run.save()
    return run.done, run.failures


def handoff(task: Task, drafts: list[str]) -> tuple[list[str], list[str]]:
    try:
        with state.transition(task), package_lock(task):
            return _run(task, drafts)
    except Rejected as e:
        return [], [str(e)]


def _item_problem(task: Task, folder: Path, item: dict) -> str | None:
    try:
        body = authority.check(task, folder / item["file"])
    except TaskError as e:
        return str(e)
    return None if hashlib.sha256(body).hexdigest() == item["sha256"] else f"{item['file']} changed after handoff"


def lost_units(task: Task) -> dict[str, str]:
    folder = task.k / "handoff"
    problems = ((i["unit_id"], _item_problem(task, folder, i)) for i in _start_package(task)[0]["items"])
    return {unit: problem for unit, problem in problems if problem}


def verify_items(task: Task, package: dict) -> list[str]:
    folder = task.k / "handoff"
    problems = (_item_problem(task, folder, item) for item in package["items"])
    return [p for p in problems if p]


def verify_package(task: Task) -> list[str]:
    return verify_items(task, read_package(task))
