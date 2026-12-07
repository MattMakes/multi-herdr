from __future__ import annotations

import json
import os
from pathlib import Path

from .. import task
from . import app_triage

APPROVED, STOPPED = "approved", "stopped"
DECISION = "gate1-decision.json"
SCHEMA = "gate1-decision"
MAX_DECISION_BYTES = 1 << 20
MARKERS = ("skills/copied.json", "teammates/_template.md", "crates/horch-core/tests/skills_catalog.rs")
DISPOSITIONS = ("build", "later", "never")
OPEN_PHASES = (app_triage.AWAITING, "gate1-approved")


class Gate1Refused(task.TaskError):
    pass


def _no_duplicates(pairs: list[tuple[str, object]]) -> dict:
    keys = [k for k, _ in pairs]
    repeated = sorted({k for k in keys if keys.count(k) > 1})
    if repeated:
        raise Gate1Refused(f"the decision file repeats a key (duplicate {', '.join(repeated)})")
    return dict(pairs)


def read_decision(path: str) -> dict:
    p = Path(path)
    if p.is_symlink() or not p.is_file():
        raise Gate1Refused(f"the decision file is not a regular file: {path}")
    if p.stat().st_size > MAX_DECISION_BYTES:
        raise Gate1Refused(f"the decision file is over {MAX_DECISION_BYTES} bytes")
    try:
        data = json.loads(p.read_text(encoding="utf-8"), object_pairs_hook=_no_duplicates)
    except (ValueError, UnicodeDecodeError) as e:
        raise Gate1Refused(f"the decision file is not valid JSON: {e}") from None
    if not isinstance(data, dict):
        raise Gate1Refused("the decision file is not a JSON object")
    return data


def _markers(d: Path) -> bool:
    return all((d / m).is_file() for m in MARKERS)


def _main_checkout(d: Path) -> Path | None:
    dotgit = d / ".git"
    if not dotgit.is_file():
        return None
    text = dotgit.read_text(encoding="utf-8", errors="replace").strip()
    if not text.startswith("gitdir:"):
        return None
    gitdir = Path(text[len("gitdir:"):].strip())
    gitdir = (gitdir if gitdir.is_absolute() else d / gitdir).resolve()
    if gitdir.parent.name != "worktrees":
        return None
    return gitdir.parent.parent.parent


def herdr_roots() -> list[Path]:
    roots: set[Path] = set()
    starts = [Path(__file__).resolve()]
    try:
        starts.append(Path.cwd().resolve())
    except OSError:
        pass
    for start in starts:
        for d in (start, *start.parents):
            if not _markers(d):
                continue
            roots.add(d)
            main = _main_checkout(d)
            if main is not None and _markers(main):
                roots.add(main)
    return sorted(roots)


def check_destination(raw: str, t: task.Task) -> Path:
    if not os.path.isabs(raw):
        raise Gate1Refused(f"destination_path must be an absolute path: {raw!r}")
    dest = Path(raw).resolve()
    for root in herdr_roots():
        if task.overlaps(dest, root):
            raise Gate1Refused(f"destination_path {dest} overlaps the multi-herdr checkout {root}")
    if task.overlaps(dest, t.base.resolve()):
        raise Gate1Refused(f"destination_path {dest} overlaps the state base {t.base} that holds C, D and K")
    if dest.exists() and not dest.is_dir():
        raise Gate1Refused(f"destination_path {dest} exists and is not a folder")
    return dest


def load_packet(t: task.Task) -> dict:
    path = t.c / app_triage.PACKET
    if not path.is_file() or t.manifest.get("gate1") not in (app_triage.AWAITING, APPROVED, STOPPED):
        raise Gate1Refused(f"task {t.id}: GATE 1 is {t.manifest.get('gate1') or 'not run'}: "
                           "run recreate triage first; GATE 1 needs a paused triage")
    packet = task.read_json(path)
    if packet.get("status") != app_triage.AWAITING:
        raise Gate1Refused(f"task {t.id}: the GATE 1 packet status is {packet.get('status')!r}")
    return packet


def _dispositions(caps: dict, ids: list[str]) -> dict[str, list[str]]:
    missing = [i for i in ids if i not in caps]
    extra = sorted(set(caps) - set(ids))
    if missing or extra:
        raise Gate1Refused("capabilities must name every capability of the GATE 1 packet once: "
                           f"missing {', '.join(missing) or 'none'}; unknown {', '.join(extra) or 'none'}")
    groups = {d: [i for i in ids if caps[i] == d] for d in DISPOSITIONS}
    if not groups["build"]:
        raise Gate1Refused("at least 1 capability must be marked build")
    return groups


def _dependencies(decision: dict) -> None:
    policy = decision.get("dependency_policy")
    allowed = decision.get("allowed_dependencies")
    if policy is None:
        raise Gate1Refused("dependency_policy is required: stdlib-only, approved-list or any-vetted")
    if allowed is not None and len(set(allowed)) != len(allowed):
        raise Gate1Refused("allowed_dependencies repeats a name")
    if policy == "approved-list" and not allowed:
        raise Gate1Refused("dependency_policy approved-list needs a non-empty allowed_dependencies")
    if policy == "stdlib-only" and allowed:
        raise Gate1Refused("dependency_policy stdlib-only takes no allowed_dependencies")


def _acknowledged(decision: dict, packet: dict) -> None:
    given = decision.get("acknowledged_findings") or []
    known = {f["id"] for f in packet["security"]["findings"]}
    unknown = sorted(set(given) - known)
    if unknown:
        raise Gate1Refused(f"acknowledged_findings names no finding of the packet: {', '.join(unknown)}")
    missing = [i for i in packet["security"]["acknowledge"] if i not in given]
    if missing:
        raise Gate1Refused(f"acknowledged_findings must name each finding that needs acknowledgement: "
                           f"{', '.join(missing)}")


def _language(decision: dict, packet: dict) -> tuple[str, str]:
    if "target_language" in decision:
        return decision["target_language"], "operator"
    language = packet.get("primary_language")
    if not isinstance(language, str) or app_triage.schema_errors({"proceed": True, "target_language": language},
                                                                 SCHEMA):
        raise Gate1Refused("the outside source has no usable primary language: give target_language")
    return language, "default"


def _approve(t: task.Task, decision: dict, packet: dict) -> dict:
    if "destination_path" not in decision:
        raise Gate1Refused("destination_path is required when proceed is true")
    dest = check_destination(decision["destination_path"], t)
    _dispositions(decision.get("capabilities") or {}, [c["capability_id"] for c in packet["capabilities"]])
    _dependencies(decision)
    _acknowledged(decision, packet)
    language, source = _language(decision, packet)
    return {**decision, "destination_path": str(dest), "target_language": language,
            "target_language_source": source}


def decide(t: task.Task, raw: dict) -> dict:
    packet = load_packet(t)
    if t.manifest.get("gate1") == STOPPED or t.manifest.get("phase") not in OPEN_PHASES:
        raise Gate1Refused(f"task {t.id}: GATE 1 is closed (gate1 {t.manifest.get('gate1')!r}, "
                           f"phase {t.manifest.get('phase')!r})")
    errors = app_triage.schema_errors(raw, SCHEMA)
    if errors:
        raise Gate1Refused(f"the decision fails {SCHEMA}.schema.json: {'; '.join(errors[:5])}")
    record = _approve(t, raw, packet) if raw["proceed"] else dict(raw)
    record.update(task_id=t.id, decided=task.now(), packet_sha256=app_triage.sha256_file(t.c / app_triage.PACKET))
    app_triage.write_valid(t.c / DECISION, record, SCHEMA)
    t.manifest["gate1"] = APPROVED if raw["proceed"] else STOPPED
    task.set_phase(t, "gate1-approved" if raw["proceed"] else "stopped-gate-1")
    return record


def _current_ids(t: task.Task) -> list[str]:
    caps = task.read_json(t.c / "capabilities.json").get("capabilities") or []
    return [c.get("capability_id") for c in caps if isinstance(c, dict)]


def require_gate1_approved(t: task.Task) -> dict:
    if t.manifest.get("gate1") != APPROVED:
        raise Gate1Refused(f"task {t.id}: GATE 1 is {t.manifest.get('gate1') or 'not run'}, not approved")
    path = t.c / DECISION
    if not path.is_file():
        raise Gate1Refused(f"task {t.id}: no {DECISION}")
    decision = task.read_json(path)
    errors = app_triage.schema_errors(decision, SCHEMA)
    if errors or decision.get("proceed") is not True:
        raise Gate1Refused(f"task {t.id}: {DECISION} is not an approval")
    if decision.get("packet_sha256") != app_triage.sha256_file(t.c / app_triage.PACKET):
        raise Gate1Refused(f"task {t.id}: the GATE 1 packet changed after the decision")
    check_destination(decision["destination_path"], t)
    _dispositions(decision["capabilities"], _current_ids(t))
    return decision


def groups(decision: dict) -> dict[str, list[str]]:
    caps = decision.get("capabilities") or {}
    return {d: sorted(i for i, v in caps.items() if v == d) for d in DISPOSITIONS}
