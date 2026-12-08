from __future__ import annotations

import hashlib
import json
import os
import stat
from pathlib import Path

from .. import task
from . import app_audit, app_roles, app_triage, authority, capabilities, cmd_acquire, state

APPROVED, STOPPED = "approved", "stopped"
NOT_BUILT = ("later", "never")
GRAPH = "graph.json"
DECISION = app_triage.DECISION
SCHEMA = "gate1-decision"
MAX_DECISION_BYTES = 1 << 20
FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
AFTER_TRIAGE = "after triage wrote the GATE 1 packet; run recreate triage again"
AFTER_DECISION = "after the GATE 1 packet; the approval does not cover the new audit entries"
MARKERS = ("skills/copied.json", "teammates/_template.md", "crates/horch-core/tests/skills_catalog.rs")
DISPOSITIONS = ("build", "later", "never")
OPEN_PHASES = (app_triage.AWAITING, "gate1-approved")


class Gate1Refused(task.TaskError):
    pass


def _policy_missing(policy: str | None, allowed: list | None) -> bool:
    return policy is None


def _allowed_repeats(policy: str | None, allowed: list | None) -> bool:
    return allowed is not None and len(set(allowed)) != len(allowed)


def _approved_list_empty(policy: str | None, allowed: list | None) -> bool:
    return policy == "approved-list" and not allowed


def _stdlib_with_list(policy: str | None, allowed: list | None) -> bool:
    return policy == "stdlib-only" and bool(allowed)


DEPENDENCY_RULES = (
    (_policy_missing, "dependency_policy is required: stdlib-only, approved-list or any-vetted"),
    (_allowed_repeats, "allowed_dependencies repeats a name"),
    (_approved_list_empty, "dependency_policy approved-list needs a non-empty allowed_dependencies"),
    (_stdlib_with_list, "dependency_policy stdlib-only takes no allowed_dependencies"),
)


def _no_duplicates(pairs: list[tuple[str, object]]) -> dict:
    out: dict = {}
    repeated = set()
    for key, value in pairs:
        if key in out:
            repeated.add(key)
        out[key] = value
    if repeated:
        raise Gate1Refused(f"the decision file repeats a key (duplicate {', '.join(sorted(repeated))})")
    return out


def _open_decision(p: Path) -> int:
    try:
        return os.open(p, FILE_FLAGS)
    except OSError as e:
        raise Gate1Refused(f"the decision file is not a regular file or cannot be read: {p} ({e.strerror})") from None


def _decision_bytes(p: Path) -> bytes:
    with os.fdopen(_open_decision(p), "rb") as f:
        if not stat.S_ISREG(os.fstat(f.fileno()).st_mode):
            raise Gate1Refused(f"the decision file is not a regular file: {p}")
        body = f.read(MAX_DECISION_BYTES + 1)
    if len(body) > MAX_DECISION_BYTES:
        raise Gate1Refused(f"the decision file is over {MAX_DECISION_BYTES} bytes")
    return body


def read_decision(path: str) -> dict:
    try:
        data = json.loads(_decision_bytes(Path(path)), object_pairs_hook=_no_duplicates)
    except (ValueError, RecursionError) as e:
        raise Gate1Refused(f"the decision file is not valid JSON: {e}") from None
    if not isinstance(data, dict):
        raise Gate1Refused("the decision file is not a JSON object")
    return data


def _markers(d: Path) -> bool:
    return all((d / m).is_file() for m in MARKERS)


def _gitdir(d: Path) -> Path | None:
    dotgit = d / ".git"
    text = dotgit.read_text(encoding="utf-8", errors="replace").strip() if dotgit.is_file() else ""
    if not text.startswith("gitdir:"):
        return None
    gitdir = Path(text[len("gitdir:"):].strip())
    return (gitdir if gitdir.is_absolute() else d / gitdir).resolve()


def _main_checkout(d: Path) -> Path | None:
    gitdir = _gitdir(d)
    if gitdir is None or gitdir.parent.name != "worktrees":
        return None
    main = gitdir.parent.parent.parent
    return main if _markers(main) else None


def _starts() -> list[Path]:
    starts = [Path(__file__).resolve()]
    try:
        starts.append(Path.cwd().resolve())
    except OSError:
        pass
    return starts


def _roots_above(start: Path) -> set[Path]:
    roots = {d for d in (start, *start.parents) if _markers(d)}
    mains = {_main_checkout(d) for d in roots}
    return roots | {m for m in mains if m is not None}


def herdr_roots() -> list[Path]:
    return sorted(set().union(*(_roots_above(s) for s in _starts())))


def _forbidden(t: task.Task, dest: Path) -> list[tuple[Path, str]]:
    roots = [(r, f"the multi-herdr checkout {r}") for r in sorted(set(herdr_roots()) | _roots_above(dest))]
    return roots + [(t.base.resolve(), f"the state base {t.base} that holds C, D and K")]


def _identity(p: Path) -> tuple[int, int] | None:
    try:
        st = os.stat(p)
    except OSError:
        return None
    return st.st_dev, st.st_ino


def _inside(path: Path, root: Path) -> bool:
    ident = _identity(root)
    return ident is not None and ident in {_identity(d) for d in (path, *path.parents)}


def _overlaps(dest: Path, root: Path) -> bool:
    return task.overlaps(dest, root) or _inside(dest, root) or _inside(root, dest)


def _absolute(raw: str) -> Path:
    if not os.path.isabs(raw):
        raise Gate1Refused(f"destination_path must be an absolute path: {raw!r}")
    return Path(raw).resolve()


def check_destination(raw: str, t: task.Task) -> Path:
    dest = _absolute(raw)
    clash = next((label for root, label in _forbidden(t, dest) if _overlaps(dest, root)), None)
    if clash:
        raise Gate1Refused(f"destination_path {dest} overlaps {clash}")
    if dest.exists() and not dest.is_dir():
        raise Gate1Refused(f"destination_path {dest} exists and is not a folder")
    return dest


def _trusted(t: task.Task, path: Path) -> tuple[bytes, dict]:
    body = authority.check(t, path)
    try:
        data = json.loads(body)
    except ValueError as e:
        raise Gate1Refused(f"{path.name} is not valid JSON: {e}") from None
    if not isinstance(data, dict):
        raise Gate1Refused(f"{path.name} is not a JSON object")
    return body, data


def load_packet(t: task.Task) -> tuple[bytes, dict]:
    path = t.c / app_triage.PACKET
    if not path.is_file() or t.manifest.get("gate1") not in (app_triage.AWAITING, APPROVED, STOPPED):
        raise Gate1Refused(f"task {t.id}: GATE 1 is {t.manifest.get('gate1') or 'not run'}: "
                           "run recreate triage first; GATE 1 needs a paused triage")
    body, packet = _trusted(t, path)
    if packet.get("status") != app_triage.AWAITING:
        raise Gate1Refused(f"task {t.id}: the GATE 1 packet status is {packet.get('status')!r}")
    return body, packet


def _coverage(caps: dict, ids: list[str]) -> None:
    missing = [i for i in ids if i not in caps]
    extra = sorted(set(caps) - set(ids))
    if missing or extra:
        raise Gate1Refused("capabilities must name every capability of the GATE 1 packet once: "
                           f"missing {', '.join(missing) or 'none'}; unknown {', '.join(extra) or 'none'}")


def _not_reserved(ids: list[str]) -> None:
    reserved = next((i for i in ids if i in capabilities.RESERVED_IDS), None)
    if reserved:
        raise Gate1Refused(f"the capability id {reserved} is reserved for a unit that recreate makes; "
                           "rename the capability with recreate curate, then run recreate triage again")


def _dispositions(caps: dict, ids: list[str]) -> None:
    _coverage(caps, ids)
    if "build" not in caps.values():
        raise Gate1Refused("at least 1 capability must be marked build")


def _dependencies(decision: dict) -> None:
    policy, allowed = decision.get("dependency_policy"), decision.get("allowed_dependencies")
    broken = next((message for rule, message in DEPENDENCY_RULES if rule(policy, allowed)), None)
    if broken:
        raise Gate1Refused(broken)


def _acknowledged(decision: dict, packet: dict) -> None:
    given = decision.get("acknowledged_findings") or []
    unknown = sorted(set(given) - {f["id"] for f in packet["security"]["findings"]})
    if unknown:
        raise Gate1Refused(f"acknowledged_findings names no finding of the packet: {', '.join(unknown)}")
    missing = [i for i in packet["security"]["acknowledge"] if i not in given]
    if missing:
        raise Gate1Refused(f"acknowledged_findings must name each finding that needs acknowledgement: "
                           f"{', '.join(missing)}")


def _usable_language(language) -> bool:
    return isinstance(language, str) and not app_triage.schema_errors({"proceed": True, "target_language": language},
                                                                        SCHEMA)


def _language(decision: dict, packet: dict) -> tuple[str, str]:
    if "target_language" in decision:
        return decision["target_language"], "operator"
    if not _usable_language(packet.get("primary_language")):
        raise Gate1Refused("the outside source has no usable primary language: give target_language")
    return packet["primary_language"], "default"


def _node_deps(node) -> tuple[str, list[str]]:
    deps = node.get("depends_on") if isinstance(node.get("depends_on"), list) else []
    return str(node.get("capability_id")), [d for d in deps if isinstance(d, str)]


def _unit_deps(t: task.Task) -> dict[str, list[str]]:
    if not os.path.lexists(t.c / GRAPH):
        return {}
    units = _trusted(t, t.c / GRAPH)[1].get("units")
    nodes = units.get("nodes") if isinstance(units, dict) else None
    return dict(_node_deps(n) for n in nodes or [] if isinstance(n, dict))


def _unbuilt_needs(caps: dict, deps: dict[str, list[str]]) -> list[str]:
    built = sorted(c for c, v in caps.items() if v == "build")
    return [f"{c} depends on {d} ({caps[d]})" for c in built for d in deps.get(c, []) if caps.get(d) in NOT_BUILT]


def _build_needs(t: task.Task, caps: dict) -> None:
    unbuilt = _unbuilt_needs(caps, _unit_deps(t))
    if unbuilt:
        raise Gate1Refused("a capability marked build depends on a capability that is not built: "
                           f"{'; '.join(unbuilt)}; mark the dependency build, or the dependent later or never")


def _check_capabilities(t: task.Task, decision: dict, packet: dict) -> None:
    ids = [c["capability_id"] for c in packet["capabilities"]]
    _not_reserved(ids)
    _dispositions(decision.get("capabilities") or {}, ids)
    _build_needs(t, decision["capabilities"])


def _no_running_auditor(t: task.Task) -> None:
    running = [w["id"] for w in app_roles.workers(t) if w.get("role") == "auditor" and w.get("state") == "running"]
    if running:
        raise Gate1Refused(f"task {t.id}: the auditor {', '.join(running)} still runs; wait for its role-result, "
                           "run recreate triage again, then decide")


def _approve(t: task.Task, decision: dict, packet: dict) -> dict:
    if "destination_path" not in decision:
        raise Gate1Refused("destination_path is required when proceed is true")
    _no_running_auditor(t)
    dest = check_destination(decision["destination_path"], t)
    _check_capabilities(t, decision, packet)
    _dependencies(decision)
    _acknowledged(decision, packet)
    language, source = _language(decision, packet)
    return {**decision, "destination_path": str(dest), "target_language": language,
            "target_language_source": source}


def _recorded_stop(t: task.Task) -> bool:
    path = decision_path(t)
    if not os.path.lexists(path):
        return False
    try:
        return task.read_json(path).get("proceed") is not True
    except (OSError, ValueError, AttributeError):
        return True


def _check_open(t: task.Task) -> None:
    if _recorded_stop(t):
        raise Gate1Refused(f"task {t.id}: GATE 1 is {STOPPED}: {DECISION} in the operator root is not an approval")
    if t.manifest.get("gate1") == STOPPED or t.manifest.get("phase") not in OPEN_PHASES:
        raise Gate1Refused(f"task {t.id}: GATE 1 is closed (gate1 {t.manifest.get('gate1')!r}, "
                           f"phase {t.manifest.get('phase')!r})")


def _check_schema(decision: dict) -> None:
    errors = app_triage.schema_errors(decision, SCHEMA)
    if errors:
        raise Gate1Refused(f"the decision fails {SCHEMA}.schema.json: {'; '.join(errors[:5])}")


def decision_path(t: task.Task) -> Path:
    return state.operator_root(t) / DECISION


def _persist(t: task.Task, record: dict, packet_body: bytes) -> None:
    record.update(task_id=t.id, decided=task.now(), packet_sha256=hashlib.sha256(packet_body).hexdigest())
    _check_schema(record)
    state.private_root(state.operator_root(t))
    task.write_json(decision_path(t), record)
    t.manifest["gate1"] = APPROVED if record["proceed"] else STOPPED
    cmd_acquire.set_phase(t, "gate1-approved" if record["proceed"] else "stopped-gate-1")


def _capability_list(t: task.Task, packet: dict) -> list[str]:
    body, caps = _trusted(t, t.c / "capabilities.json")
    judged = (packet.get("capability_list") or {}).get("sha256")
    if hashlib.sha256(body).hexdigest() != judged:
        raise Gate1Refused(f"task {t.id}: C/capabilities.json differs from the list in the GATE 1 packet; "
                           "run recreate triage again")
    return [c.get("capability_id") for c in caps.get("capabilities") or [] if isinstance(c, dict)]


def _audit_current(t: task.Task, packet: dict, after: str) -> None:
    judged = (packet.get("audit") or {}).get("sha256")
    if app_roles.audit_digest(t) != judged:
        raise Gate1Refused(f"task {t.id}: {app_audit.LOG} changed {after}")


def _current(t: task.Task, packet: dict, after: str) -> list[str]:
    ids = _capability_list(t, packet)
    _audit_current(t, packet, after)
    return ids


def _decide(t: task.Task, raw: dict) -> dict:
    body, packet = load_packet(t)
    _check_open(t)
    _check_schema(raw)
    _current(t, packet, AFTER_TRIAGE)
    record = _approve(t, raw, packet) if raw["proceed"] else dict(raw)
    _persist(t, record, body)
    return record


def decide(t: task.Task, raw: dict) -> dict:
    with app_triage.transition(t):
        return _decide(state.load(str(t.c)), raw)


def _approval(t: task.Task) -> dict:
    path = decision_path(t)
    if not path.is_file():
        raise Gate1Refused(f"task {t.id}: GATE 1 is {t.manifest.get('gate1') or 'not run'}, not approved: "
                           f"no {DECISION} in the operator root")
    decision = task.read_json(path)
    refusal = _refusal(t, decision)
    if refusal:
        raise Gate1Refused(refusal)
    return decision


def _refusal(t: task.Task, decision: dict) -> str | None:
    if decision.get("proceed") is False:
        return f"task {t.id}: GATE 1 is {STOPPED}, not approved"
    invalid = app_triage.schema_errors(decision, SCHEMA) or decision.get("proceed") is not True
    return f"task {t.id}: {DECISION} is not an approval" if invalid else None


def require_gate1_approved(t: task.Task) -> dict:
    decision = _approval(t)
    body, packet = _trusted(t, t.c / app_triage.PACKET)
    if decision.get("packet_sha256") != hashlib.sha256(body).hexdigest():
        raise Gate1Refused(f"task {t.id}: C/{app_triage.PACKET} changed after the GATE 1 decision")
    check_destination(decision["destination_path"], t)
    _dispositions(decision["capabilities"], _current(t, packet, AFTER_DECISION))
    return decision


def groups(decision: dict) -> dict[str, list[str]]:
    caps = decision.get("capabilities") or {}
    return {d: sorted(i for i, v in caps.items() if v == d) for d in DISPOSITIONS}
