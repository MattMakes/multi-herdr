from __future__ import annotations

import errno
import hashlib
import json
import os
import re
import shlex
import shutil
import subprocess
import tempfile
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath

from .. import schema, task
from . import authority, gate1, state

STAGE = "export-stage"
TREE = "tree"
MANIFEST = "export-manifest.json"
MANIFEST_KIND = "export-manifest"
LIST_KIND = "capability-list"
CAPABILITIES = "capabilities.json"
ASSETS_NEEDED = "assets-needed.json"
GENERATED = "generated"
EXPORTED, STAGED = "exported", "staged-for-operator"
PASSED = "passed"
SCAFFOLD = "out"
LICENCE_NAME = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE)([.-].*)?$", re.IGNORECASE)
EMPTY_SHA256 = hashlib.sha256(b"").hexdigest()
NO_WRITE = (errno.EACCES, errno.EPERM, errno.EROFS)
GIT_TIMEOUT = 120
FALLBACK_ID = ("-c", "user.name=app-recreate", "-c", "user.email=app-recreate@localhost.invalid")
BRANCH_PREFIX = "recreate/"
RECORD = ".recreate/export-record.json"
GENERATED_NAMES = (CAPABILITIES, ASSETS_NEEDED, RECORD)
SCAFFOLD_OWNER = "@scaffold"
GENERATED_OWNER = "@generated"
NOT_A_FILE = "not-a-regular-file"
INITIAL_BRANCH = "main"


class ExportRefused(task.TaskError):
    pass


class IntegrityFailure(task.TaskError):
    pass


class GitFailed(task.TaskError):
    pass


@dataclass
class Prior:
    files: dict[str, dict] = field(default_factory=dict)
    caps: list[dict] = field(default_factory=list)
    assets: list[dict] = field(default_factory=list)


@dataclass
class Export:
    t: task.Task
    dest: Path
    units: list[dict]
    prior: Prior = field(default_factory=Prior)
    files: dict[str, tuple[str, bytes]] = field(default_factory=dict)
    owners: dict[str, str] = field(default_factory=dict)
    removed: list[str] = field(default_factory=list)


def _trusted_bytes(t: task.Task, path: Path) -> bytes:
    try:
        return authority.check(t, path)
    except authority.AuthorityRefused as e:
        raise IntegrityFailure(str(e)) from None


def _trusted(t: task.Task, path: Path):
    return json.loads(_trusted_bytes(t, path))


def _load_record(t: task.Task, path: Path, unit: str):
    try:
        return _trusted(t, path)
    except (ValueError, UnicodeDecodeError) as e:
        raise IntegrityFailure(f"units/{unit}/verify.json is not valid JSON: {e}") from None


def _well_formed(record, unit: str) -> bool:
    return isinstance(record, dict) and record.get("unit_id") == unit and isinstance(record.get("files"), list)


def _read_record(t: task.Task, unit: str) -> dict | None:
    path = t.c / "units" / unit / "verify.json"
    if not path.is_file():
        return None
    record = _load_record(t, path, unit)
    if not _well_formed(record, unit):
        raise IntegrityFailure(f"units/{unit}/verify.json does not name unit {unit} with a files list")
    return record


def _context(t: task.Task) -> dict:
    path = t.k / "context.json"
    if not path.is_file():
        raise ExportRefused(f"task {t.id}: K/context.json is missing: run recreate handoff first")
    return _trusted(t, path)


def _passed_record(t: task.Task, unit: dict, builds: set[str]) -> dict | None:
    if unit["capability_id"] not in builds:
        return None
    record = _read_record(t, unit["unit_id"])
    return record if record is not None and record.get("status") == PASSED else None


def passed_units(t: task.Task, decision: dict) -> list[tuple[dict, dict]]:
    builds = set(gate1.groups(decision)["build"])
    pairs = [(unit, _passed_record(t, unit, builds)) for unit in _context(t)["units"]]
    out = [(unit, record) for unit, record in pairs if record is not None]
    if not out:
        raise ExportRefused(f"task {t.id}: no unit passed GATE 2, so there is nothing to export")
    return sorted(out, key=lambda pair: pair[0]["unit_id"])


def _bad_path(rel: str) -> bool:
    parts = rel.split("/")
    return rel.startswith("/") or any(p in ("", ".", "..") for p in parts) or "\\" in rel


def _owner_prefix(rel: str, unit: str) -> str:
    for prefix in (f"units/{unit}/out/", f"{SCAFFOLD}/"):
        if rel.startswith(prefix) and len(rel) > len(prefix):
            return prefix
    raise IntegrityFailure(f"the GATE 2 record of unit {unit} names {rel}, which is outside its clean files")


def _verified_bytes(k: Path, rel: str, digest) -> bytes:
    path = k / rel
    if path.is_symlink() or not path.is_file() or path.resolve() != k.resolve() / rel:
        raise IntegrityFailure(f"{rel} is not a regular file in K")
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise IntegrityFailure(f"{rel} does not match the SHA-256 of its GATE 2 record")
    return data


def _entry(k: Path, unit: str, row) -> tuple[str, str, bytes]:
    rel = row.get("path") if isinstance(row, dict) else None
    if not isinstance(rel, str) or _bad_path(rel):
        raise IntegrityFailure(f"the GATE 2 record of unit {unit} has a bad path: {rel!r}")
    prefix = _owner_prefix(rel, unit)
    return rel, rel[len(prefix):], _verified_bytes(k, rel, row.get("sha256"))


def _place(e: Export, rel: str, dest_rel: str, data: bytes) -> None:
    known = e.files.get(dest_rel)
    if known is not None and known[1] != data:
        raise IntegrityFailure(f"{rel} and {known[0]} both export to {dest_rel} with different bytes")
    if dest_rel in GENERATED_NAMES:
        raise IntegrityFailure(f"{rel} exports to {dest_rel}, a name that the export generates")
    e.files[dest_rel] = (rel, data)


def _walk(root: Path, k: Path) -> list[str]:
    found = []
    for folder, dirs, names in os.walk(root):
        for name in dirs + names:
            path = Path(folder) / name
            if path.is_symlink() or not path.is_dir():
                found.append(path.relative_to(k).as_posix())
    return found


def _unlisted(e: Export, listed: set[str]) -> None:
    k = e.t.k
    roots = [k / "units" / u["unit_id"] / "out" for u in e.units] + [k / SCAFFOLD]
    extra = sorted(rel for root in roots if root.is_dir() for rel in _walk(root, k) if rel not in listed)
    if extra:
        raise IntegrityFailure(f"{extra[0]} is in K but in no GATE 2 record of a passed unit")


def _collect_row(e: Export, unit: str, row) -> str:
    rel, dest_rel, data = _entry(e.t.k, unit, row)
    _place(e, rel, dest_rel, data)
    e.owners[dest_rel] = SCAFFOLD_OWNER if rel.startswith(f"{SCAFFOLD}/") else unit
    return rel


def _collect_record(e: Export, unit: str, record: dict) -> set[str]:
    return {_collect_row(e, unit, row) for row in record["files"]}


def collect(e: Export, records: list[dict]) -> None:
    listed = [_collect_record(e, unit["unit_id"], record) for unit, record in zip(e.units, records)]
    _unlisted(e, set().union(*listed))


def _licence_name(dest_rel: str) -> bool:
    return LICENCE_NAME.match(PurePosixPath(dest_rel).name) is not None


def _outside_digests(t: task.Task) -> set[str]:
    assets = _trusted(t, t.c / "asset-manifest.json").get("assets", [])
    files = _trusted(t, t.c / "inventory.json").get("files", [])
    return {row.get("sha256") for row in assets + files} - {None, EMPTY_SHA256}


def check_clean(e: Export) -> None:
    licences = sorted(d for d in e.files if _licence_name(d))
    if licences:
        raise IntegrityFailure(f"{licences[0]} is a licence or notice file; the export carries no such file")
    outside = _outside_digests(e.t)
    copied = sorted(d for d, (_, data) in e.files.items() if hashlib.sha256(data).hexdigest() in outside)
    if copied:
        raise IntegrityFailure(f"{copied[0]} has the same bytes as a file of the outside app")


def _handed_off(t: task.Task, unit_id: str) -> str | None:
    items = _trusted(t, t.k / "handoff" / "package.json")["items"]
    return next((i["sha256"] for i in items if i["unit_id"] == unit_id), None)


def _spec(t: task.Task, unit: dict) -> dict:
    digest = _handed_off(t, unit["unit_id"])
    body = _trusted_bytes(t, t.k / unit["spec"]) if digest is not None else b""
    if digest is None or hashlib.sha256(body).hexdigest() != digest:
        raise IntegrityFailure(f"the handed-off spec of unit {unit['unit_id']} does not match K/handoff/package.json")
    return json.loads(body)


def _behavior(b: dict) -> str:
    return f"Given {b['given']}, when {b['when']}, then {b['then']}."


def _criteria(spec: dict) -> list[str]:
    found = [f"{s['title']}." for s in spec.get("scenarios", [])]
    return found or [f"Each behavior of {spec['title']} passes its test."]


def _from_spec(spec: dict) -> dict:
    return {"title": spec["title"], "summary": spec["summary"], "behaviors": [_behavior(b) for b in spec["behaviors"]],
            "acceptance_criteria": _criteria(spec), "unknowns": list(spec.get("unknowns", [])),
            "asset_slots": sorted({a["slot_id"] for a in spec["asset_refs"]})}


def _unit_files(e: Export, unit: str) -> list[str]:
    prefix = f"units/{unit}/out/"
    return sorted(d for d, (rel, _) in e.files.items() if rel.startswith(prefix))


def _capability(e: Export, unit: dict, caps: dict[str, str]) -> dict:
    return {
        "capability_id": unit["capability_id"], **_from_spec(_spec(e.t, unit)),
        "depends_on": sorted({caps[u] for u in unit["depends_on"] if u in caps}),
        "evidence_files": _unit_files(e, unit["unit_id"]), "wave": unit["wave"], "decision": "build",
    }


def capability_list(e: Export) -> dict:
    caps = {u["unit_id"]: u["capability_id"] for u in e.units}
    new = [_capability(e, u, caps) for u in e.units]
    ids = {c["capability_id"] for c in new}
    kept = [c for c in e.prior.caps if c["capability_id"] not in ids]
    return {"schema_version": 1, "task_id": e.t.id, "target": {"kind": "internal", "name": e.dest.name},
            "asset_manifest": ASSETS_NEEDED, "unknowns": [],
            "capabilities": sorted(kept + new, key=lambda c: c["capability_id"])}


def _slots(e: Export) -> list[dict]:
    merged = {row["slot_id"]: {k: v for k, v in row.items() if k not in ("status", "used_by")}
              for row in e.prior.assets}
    merged.update({s["slot_id"]: s for s in _context(e.t).get("asset_slots", [])})
    return list(merged.values())


def assets_needed(e: Export, caps: list[dict]) -> dict:
    users: dict[str, list[str]] = {}
    for cap in caps:
        for slot in cap["asset_slots"]:
            users.setdefault(slot, []).append(cap["capability_id"])
    return {"schema_version": 1, "assets": [{**s, "status": "needed", "used_by": users.get(s["slot_id"], [])}
                                            for s in _slots(e)]}


def _json_bytes(data: dict) -> bytes:
    return (json.dumps(data, indent=2, sort_keys=True, ensure_ascii=True) + "\n").encode("ascii")


def add_generated(e: Export) -> list[str]:
    caps = capability_list(e)
    errors = schema.validate(caps, state.load_schema(LIST_KIND))
    if errors:
        raise IntegrityFailure(f"the internal capability list fails {LIST_KIND}.schema.json: {errors[0]}")
    e.files[CAPABILITIES] = (GENERATED, _json_bytes(caps))
    e.files[ASSETS_NEEDED] = (GENERATED, _json_bytes(assets_needed(e, caps["capabilities"])))
    e.files[RECORD] = (GENERATED, _json_bytes(export_record(e)))
    return [c["capability_id"] for c in caps["capabilities"]]


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def plan_removals(e: Export) -> list[str]:
    exported = set(e.owners.values())
    return sorted(p for p, row in e.prior.files.items() if row["unit"] in exported and p not in e.files)


def export_record(e: Export) -> dict:
    files = {p: row for p, row in e.prior.files.items() if p not in e.removed}
    files.update({p: {"sha256": _sha(data), "unit": e.owners.get(p, GENERATED_OWNER)}
                  for p, (_, data) in e.files.items() if p != RECORD})
    return {"schema_version": 1, "files": dict(sorted(files.items()))}


def _read_dest_json(path: Path):
    try:
        return task.read_json(path)
    except (ValueError, UnicodeDecodeError) as err:
        raise ExportRefused(f"{path} is not valid JSON: {err}") from None


def _record_row(rel, row) -> bool:
    return (isinstance(rel, str) and not _bad_path(rel) and isinstance(row, dict)
            and isinstance(row.get("sha256"), str) and isinstance(row.get("unit"), str))


def _record_files(path: Path) -> dict[str, dict]:
    doc = _read_dest_json(path)
    files = doc.get("files") if isinstance(doc, dict) else None
    if not isinstance(files, dict) or not all(_record_row(rel, row) for rel, row in files.items()):
        raise ExportRefused(f"{path} is not a valid export record: it needs a files map of path to sha256 and unit")
    return files


def _prior_caps(dest: Path, files: dict) -> list[dict]:
    path = dest / CAPABILITIES
    if CAPABILITIES not in files or not path.is_file():
        return []
    doc = _read_dest_json(path)
    errors = schema.validate(doc, state.load_schema(LIST_KIND))
    if errors:
        raise ExportRefused(f"{path} fails {LIST_KIND}.schema.json: {errors[0]}")
    return doc["capabilities"]


def _slot_row(row) -> bool:
    return isinstance(row, dict) and isinstance(row.get("slot_id"), str)


def _prior_assets(dest: Path, files: dict) -> list[dict]:
    path = dest / ASSETS_NEEDED
    if ASSETS_NEEDED not in files or not path.is_file():
        return []
    doc = _read_dest_json(path)
    rows = doc.get("assets") if isinstance(doc, dict) else None
    if not isinstance(rows, list) or not all(_slot_row(r) for r in rows):
        raise ExportRefused(f"{path} is not a valid asset checklist: it needs an assets list with a slot_id in each")
    return rows


def read_prior(dest: Path) -> Prior:
    path = dest / RECORD
    if not path.is_file():
        return Prior()
    files = _record_files(path)
    return Prior(files, _prior_caps(dest, files), _prior_assets(dest, files))


def _dest_digest(path: Path) -> str | None:
    if path.is_symlink() or path.is_dir():
        return NOT_A_FILE
    return _sha(path.read_bytes()) if path.is_file() else None


def _accepted(e: Export, rel: str) -> set[str]:
    digests = {_sha(e.files[rel][1])} if rel in e.files else set()
    if rel in e.prior.files:
        digests.add(e.prior.files[rel]["sha256"])
    return digests


def _person_changed(e: Export, rel: str) -> bool:
    current = _dest_digest(e.dest / rel)
    return current is not None and current not in _accepted(e, rel)


def check_changed(e: Export) -> None:
    targets = sorted((set(e.files) - {RECORD}) | set(e.removed))
    changed = [rel for rel in targets if _person_changed(e, rel)]
    if changed:
        raise ExportRefused(f"the destination repository {e.dest} has {len(changed)} file(s) that changed after "
                            f"the last export, and this export would overwrite or remove them: {', '.join(changed)}. "
                            "Restore or move each file, commit, and run the export again")


def command(t: task.Task, dest: Path) -> str:
    return f"recreate export --task {shlex.quote(str(t.c))} --dest {shlex.quote(str(dest))}"


def write_tree(root: Path, files: dict[str, tuple[str, bytes]]) -> None:
    for dest_rel, (_, data) in sorted(files.items()):
        target = root / dest_rel
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)


def _clear_stage(stage: Path) -> None:
    if stage.is_symlink():
        raise IntegrityFailure(f"{stage} is a symlink")
    if stage.exists():
        shutil.rmtree(stage)


def _rows(e: Export) -> list[dict]:
    return [{"path": d, "sha256": hashlib.sha256(data).hexdigest(), "from": rel}
            for d, (rel, data) in sorted(e.files.items())]


def manifest(e: Export, caps: list[str], delivery: dict) -> dict:
    return {"schema_version": 1, "task_id": e.t.id, "staged": str(e.t.k / STAGE / TREE),
            "destination": str(e.dest), "units": [u["unit_id"] for u in e.units], "capabilities": caps,
            "files": _rows(e), **delivery}


def stage(e: Export) -> Path:
    root = e.t.k / STAGE
    _clear_stage(root)
    write_tree(root / TREE, e.files)
    return root


def writable(dest: Path) -> bool:
    try:
        dest.mkdir(parents=True, exist_ok=True)
        fd, probe = tempfile.mkstemp(dir=dest, prefix=".recreate-probe-")
    except OSError as err:
        if err.errno in NO_WRITE:
            return False
        raise ExportRefused(f"cannot use the destination {dest}: {err.strerror}") from None
    os.close(fd)
    os.unlink(probe)
    return True


def _git_env() -> dict:
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env["GIT_TERMINAL_PROMPT"] = "0"
    return env


def git(dest: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess:
    try:
        r = subprocess.run(["git", "-c", "commit.gpgsign=false", *args], cwd=dest, env=_git_env(),
                           capture_output=True, text=True, timeout=GIT_TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as err:
        raise GitFailed(f"git {args[0]} in {dest} did not run: {err}") from None
    if check and r.returncode != 0:
        raise GitFailed(f"git {args[0]} in {dest} exited {r.returncode}: {r.stderr.strip()}")
    return r


def _has_head(dest: Path) -> bool:
    return git(dest, "rev-parse", "--verify", "--quiet", "HEAD", check=False).returncode == 0


def _is_repo(dest: Path) -> bool:
    return (dest / ".git").exists()


def _check_existing(dest: Path, branch: str) -> None:
    if git(dest, "status", "--porcelain").stdout.strip():
        raise ExportRefused(f"the destination repository {dest} has uncommitted changes; commit or stash them")
    if git(dest, "rev-parse", "--verify", "--quiet", f"refs/heads/{branch}", check=False).returncode == 0:
        raise ExportRefused(f"the destination repository {dest} already has the branch {branch}")


def check_target(dest: Path, branch: str) -> None:
    if _is_repo(dest):
        if _has_head(dest):
            _check_existing(dest, branch)
        return
    leftovers = [p.name for p in dest.iterdir()]
    if leftovers:
        raise ExportRefused(f"the destination {dest} is not empty and is not a git repository")


def _identity(dest: Path) -> tuple[str, ...]:
    return () if git(dest, "config", "--get", "user.email", check=False).stdout.strip() else FALLBACK_ID


def _commit(dest: Path, message: str) -> str:
    git(dest, *_identity(dest), "commit", "--quiet", "--message", message)
    return git(dest, "rev-parse", "HEAD").stdout.strip()


def _current_branch(dest: Path) -> str:
    return git(dest, "symbolic-ref", "--short", "HEAD").stdout.strip()


def apply_tree(e: Export) -> None:
    check_changed(e)
    if e.removed:
        git(e.dest, "rm", "-q", "-f", "--ignore-unmatch", "--", *e.removed)
    write_tree(e.dest, e.files)
    git(e.dest, "add", "--all")


def _deliver_update(e: Export, branch: str, message: str) -> dict:
    apply_tree(e)
    if git(e.dest, "diff", "--cached", "--quiet", "HEAD", check=False).returncode == 0:
        return {"commit": git(e.dest, "rev-parse", "HEAD").stdout.strip(), "branch": _current_branch(e.dest),
                "unchanged": True}
    git(e.dest, "switch", "--quiet", "-c", branch)
    return {"commit": _commit(e.dest, message), "branch": branch, "unchanged": False}


def _deliver_new(e: Export, message: str) -> dict:
    if not _is_repo(e.dest):
        git(e.dest, "init", "--quiet", f"--initial-branch={INITIAL_BRANCH}")
    apply_tree(e)
    return {"commit": _commit(e.dest, message), "branch": _current_branch(e.dest), "unchanged": False}


def deliver(e: Export) -> dict:
    branch = f"{BRANCH_PREFIX}{e.t.id}"
    check_target(e.dest, branch)
    message = f"Export {len(e.units)} unit(s) of recreate task {e.t.id}\n"
    if _is_repo(e.dest) and _has_head(e.dest):
        return _deliver_update(e, branch, message)
    return _deliver_new(e, message)


def prepare(t: task.Task, raw_dest: str | None) -> tuple[Export, list[str]]:
    decision = gate1.require_gate1_approved(t)
    dest = gate1.check_destination(raw_dest or decision["destination_path"], t)
    pairs = passed_units(t, decision)
    e = Export(t, dest, [unit for unit, _ in pairs], read_prior(dest))
    collect(e, [record for _, record in pairs])
    check_clean(e)
    e.removed = plan_removals(e)
    return e, add_generated(e)


def _record(e: Export, caps: list[str], delivery: dict) -> dict:
    doc = manifest(e, caps, delivery)
    state.write_valid(e.t.k / STAGE / MANIFEST, doc, MANIFEST_KIND)
    return doc


def run(t: task.Task, raw_dest: str | None) -> dict:
    e, caps = prepare(t, raw_dest)
    stage(e)
    staged = {"status": STAGED, "commit": None, "branch": None, "command": command(t, e.dest)}
    if not writable(e.dest):
        return {**_record(e, caps, staged), "unchanged": False}
    _record(e, caps, staged)
    result = deliver(e)
    unchanged = result.pop("unchanged")
    return {**_record(e, caps, {**result, "status": EXPORTED, "command": None}), "unchanged": unchanged}
