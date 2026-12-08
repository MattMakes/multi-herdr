from __future__ import annotations

import errno
import fcntl
import hashlib
import json
import os
import shlex
import shutil
import stat
import subprocess
import tempfile
import unicodedata
from contextlib import contextmanager, suppress
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath

from .. import schema, targets, task
from . import app_domain, app_roles, authority, gate1, gate2, runner, state

STAGE = "export-stage"
TREE = "tree"
MANIFEST = "export-manifest.json"
MANIFEST_KIND = "export-manifest"
LIST_KIND = "capability-list"
VERIFY_KIND = "unit-verify"
CAPABILITIES = "capabilities.json"
ASSETS_NEEDED = "assets-needed.json"
CONTRACT = "contract.json"
CONTRACT_RECORD = "contract-record.json"
GENERATED = "generated"
EXPORTED, STAGED, FAILED = "exported", "staged-for-operator", "integration-failed"
PASSED = "passed"
SCAFFOLD = "out"
EMPTY_SHA256 = hashlib.sha256(b"").hexdigest()
NO_WRITE = (errno.EACCES, errno.EPERM, errno.EROFS)
GIT_TIMEOUT = 120
FALLBACK_ID = ("app-recreate", "app-recreate@localhost.invalid")
GIT_SAFE = ("-c", f"core.hooksPath={os.devnull}", "-c", "core.fsmonitor=false", "-c", "commit.gpgsign=false",
            "-c", "gc.auto=0", "-c", "core.autocrlf=false", "-c", "core.pager=cat")
REFUSED_CONFIG = ("filter.", "include.", "includeif.")
BRANCH_PREFIX = "recreate/"
RECORD_DIR = ".recreate"
RECORD = f"{RECORD_DIR}/export-record.json"
GENERATED_NAMES = (CAPABILITIES, ASSETS_NEEDED, RECORD)
SCAFFOLD_OWNER = "@scaffold"
GENERATED_OWNER = "@generated"
INITIAL_BRANCH = "main"
DEST_LIMIT = 16 << 20
REGULAR, EXECUTABLE = "100644", "100755"
FILE_MODES = {REGULAR: 0o644, EXECUTABLE: 0o755}
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
READ_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
WRITE_FLAGS = os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW
LOCKS = "export-locks"
TASK_LOCK = "export.lock"
TAIL = 2000
NOT_RUN = "not-run"


class ExportRefused(task.TaskError):
    pass


class Unsafe(ExportRefused):
    pass


class IntegrityFailure(task.TaskError):
    pass


class IntegrationFailed(task.TaskError):
    pass


class GitFailed(task.TaskError):
    pass


@dataclass(frozen=True)
class Item:
    source: str
    data: bytes
    mode: str = REGULAR


@dataclass
class Prior:
    files: dict[str, dict] = field(default_factory=dict)
    caps: list[dict] = field(default_factory=list)
    assets: list[dict] = field(default_factory=list)
    record_sha: str | None = None


@dataclass
class Export:
    t: task.Task
    dest: Path
    units: list[dict]
    contract: dict
    prior: Prior = field(default_factory=Prior)
    files: dict[str, Item] = field(default_factory=dict)
    owners: dict[str, set[str]] = field(default_factory=dict)
    kept: dict[str, dict] = field(default_factory=dict)
    removed: list[str] = field(default_factory=list)
    integration: dict = field(default_factory=dict)
    deps: dict[str, list[str]] = field(default_factory=dict)


@dataclass
class Journal:
    files: list[tuple[str, tuple[bytes, str] | None]] = field(default_factory=list)
    dirs: list[str] = field(default_factory=list)
    current: str = ""


def _sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _fold(rel: str) -> str:
    return unicodedata.normalize("NFC", rel).casefold()


def _folders(rel: str) -> list[str]:
    parts = rel.split("/")
    return ["/".join(parts[:i]) for i in range(1, len(parts))]


def _require_size(size: int, limit: int, label: str, error: type[task.TaskError]) -> None:
    if size > limit:
        raise error(f"{label} is larger than {limit} bytes")


def _require_regular(info: os.stat_result, limit: int, label: str, error: type[task.TaskError]) -> None:
    if not stat.S_ISREG(info.st_mode):
        raise error(f"{label} is not a regular file")
    _require_size(info.st_size, limit, label, error)


def _git_mode(st_mode: int) -> str:
    return EXECUTABLE if st_mode & 0o111 else REGULAR


def _bounded(fd: int, limit: int, label: str, error: type[task.TaskError]) -> tuple[bytes, str]:
    with os.fdopen(fd, "rb") as f:
        info = os.fstat(f.fileno())
        _require_regular(info, limit, label, error)
        data = f.read(limit + 1)
    _require_size(len(data), limit, label, error)
    return data, _git_mode(info.st_mode)


def _k_file(k: Path, rel: str) -> tuple[bytes, str]:
    path = k / rel
    if path.resolve() != k.resolve() / rel:
        raise IntegrityFailure(f"{rel} is not a regular file in K")
    try:
        fd = os.open(path, READ_FLAGS)
    except OSError as err:
        raise IntegrityFailure(f"{rel} is a symlink or cannot be read in K: {err.strerror}") from None
    return _bounded(fd, gate2.FILE_LIMIT, rel, IntegrityFailure)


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


def _check_record(t: task.Task, record, unit: str) -> dict:
    errors = schema.validate(record, state.load_schema(VERIFY_KIND))
    if errors:
        raise IntegrityFailure(f"units/{unit}/verify.json fails {VERIFY_KIND}.schema.json: {errors[0]}")
    if record["unit_id"] != unit or record["task_id"] != t.id:
        raise IntegrityFailure(f"units/{unit}/verify.json is the record of unit {record['unit_id']} of task "
                               f"{record['task_id']}, not of unit {unit} of task {t.id}")
    return record


def _read_record(t: task.Task, unit: str) -> dict | None:
    path = t.c / "units" / unit / "verify.json"
    if not path.is_file():
        return None
    return _check_record(t, _load_record(t, path, unit), unit)


def _context(t: task.Task) -> dict:
    path = t.k / "context.json"
    if not path.is_file():
        raise ExportRefused(f"task {t.id}: K/context.json is missing: run recreate handoff first")
    return _trusted(t, path)


def _contract(t: task.Task) -> dict:
    record = _trusted(t, t.k / CONTRACT_RECORD)
    data, _ = _k_file(t.k, CONTRACT)
    if not isinstance(record, dict) or record.get("sha256") != _sha(data):
        raise IntegrityFailure(f"K/{CONTRACT} does not match K/{CONTRACT_RECORD}")
    try:
        return json.loads(data)
    except (ValueError, UnicodeDecodeError):
        raise IntegrityFailure(f"K/{CONTRACT} is not valid JSON") from None


def _node_deps(node) -> tuple[str, list[str]] | None:
    if not isinstance(node, dict) or not isinstance(node.get("capability_id"), str):
        return None
    deps = node.get("depends_on")
    return node["capability_id"], [d for d in deps if isinstance(d, str)] if isinstance(deps, list) else []


def _check_graph_digest(t: task.Task, graph: dict) -> None:
    if graph.get("capability_list_sha256") != _sha(_trusted_bytes(t, t.c / "capabilities.json")):
        raise IntegrityFailure("C/graph.json has no capability_list_sha256 that matches C/capabilities.json: "
                               "run recreate graph again")


def _unit_nodes(graph: dict) -> list:
    units = graph.get("units")
    nodes = units.get("nodes") if isinstance(units, dict) else None
    if not isinstance(nodes, list):
        raise IntegrityFailure("C/graph.json has no unit nodes: run recreate graph again")
    return nodes


def graph_deps(t: task.Task) -> dict[str, list[str]]:
    graph = _trusted(t, t.c / "graph.json")
    if not isinstance(graph, dict):
        raise IntegrityFailure("C/graph.json is not a JSON object: run recreate graph again")
    _check_graph_digest(t, graph)
    return dict(p for p in map(_node_deps, _unit_nodes(graph)) if p)


def _passed_record(t: task.Task, unit: dict, builds: set[str]) -> dict | None:
    if unit["capability_id"] not in builds:
        return None
    uid = unit["unit_id"]
    record = _read_record(t, uid)
    if record is None or record.get("status") != PASSED:
        return None
    return record if app_roles.fresh_record(t, uid, app_roles.plan_deps(t, uid)) else None


def passed_units(t: task.Task, decision: dict) -> list[tuple[dict, dict]]:
    builds = set(gate1.groups(decision)["build"])
    pairs = [(unit, _passed_record(t, unit, builds)) for unit in _context(t)["units"]]
    out = [(unit, record) for unit, record in pairs if record is not None]
    if not out:
        raise ExportRefused(f"task {t.id}: no unit passed GATE 2, so there is nothing to export")
    return sorted(out, key=lambda pair: pair[0]["unit_id"])


def _bad_path(rel: str) -> bool:
    parts = rel.split("/")
    return rel.startswith("/") or any(p in ("", ".", "..") for p in parts) or "\\" in rel or "\0" in rel


def _reserved(dest_rel: str) -> bool:
    parts = [_fold(p) for p in dest_rel.split("/")]
    return ".git" in parts or parts[0] == RECORD_DIR or _fold(dest_rel) in (CAPABILITIES, ASSETS_NEEDED)


def _owner_prefix(rel: str, unit: str) -> str:
    for prefix in (f"units/{unit}/out/", f"{SCAFFOLD}/"):
        if rel.startswith(prefix) and len(rel) > len(prefix):
            return prefix
    raise IntegrityFailure(f"the GATE 2 record of unit {unit} names {rel}, which is outside its clean files")


def _dest_path(unit: str, rel: str) -> str:
    if _bad_path(rel):
        raise IntegrityFailure(f"the GATE 2 record of unit {unit} has a bad path: {rel!r}")
    dest_rel = rel[len(_owner_prefix(rel, unit)):]
    if _reserved(dest_rel):
        raise IntegrityFailure(f"{rel} exports to {dest_rel}, a path in .git or a name that the export generates")
    return dest_rel


def _verified(k: Path, rel: str, digest: str) -> Item:
    data, mode = _k_file(k, rel)
    if _sha(data) != digest:
        raise IntegrityFailure(f"{rel} does not match the SHA-256 of its GATE 2 record")
    return Item(rel, data, mode)


def _entry(k: Path, unit: str, row: dict) -> tuple[str, Item]:
    dest_rel = _dest_path(unit, row["path"])
    return dest_rel, _verified(k, row["path"], row["sha256"])


def _place(e: Export, dest_rel: str, item: Item) -> None:
    known = e.files.setdefault(dest_rel, item)
    if (known.data, known.mode) != (item.data, item.mode):
        raise IntegrityFailure(f"{item.source} and {known.source} both export to {dest_rel} with different "
                               "bytes or modes")


def _collect_row(e: Export, unit: str, row: dict) -> str:
    dest_rel, item = _entry(e.t.k, unit, row)
    _place(e, dest_rel, item)
    e.owners.setdefault(dest_rel, set()).add(SCAFFOLD_OWNER if item.source.startswith(f"{SCAFFOLD}/") else unit)
    return item.source


def _collect_record(e: Export, unit: str, record: dict) -> set[str]:
    return {_collect_row(e, unit, row) for row in record["files"]}


def _scaffold_rows(record: dict) -> frozenset:
    return frozenset((r["path"], r["sha256"]) for r in record["files"] if r["path"].startswith(f"{SCAFFOLD}/"))


def _same_scaffold(records: list[dict]) -> None:
    if len({_scaffold_rows(r) for r in records}) > 1:
        raise IntegrityFailure("the GATE 2 records of the passed units list different K/out files: "
                               "run recreate verify again")


def _walk_error(err: OSError) -> None:
    raise IntegrityFailure(f"{err.filename} cannot be read in K: {err.strerror}")


def _walk(root: Path, k: Path) -> list[str]:
    found = []
    for folder, dirs, names in os.walk(root, onerror=_walk_error):
        for name in dirs + names:
            path = Path(folder) / name
            if path.is_symlink() or not path.is_dir():
                found.append(path.relative_to(k).as_posix())
    return found


def _check_root(k: Path, root: Path) -> None:
    rel = root.relative_to(k).as_posix()
    if os.path.lexists(root) and (root.is_symlink() or not root.is_dir() or root.resolve() != k.resolve() / rel):
        raise IntegrityFailure(f"{rel} is a symlink or not a folder in K")


def _unlisted(e: Export, listed: set[str]) -> None:
    k = e.t.k
    roots = [k / "units" / u["unit_id"] / "out" for u in e.units] + [k / SCAFFOLD]
    for root in roots:
        _check_root(k, root)
    extra = sorted(rel for root in roots if root.is_dir() for rel in _walk(root, k) if rel not in listed)
    if extra:
        raise IntegrityFailure(f"{extra[0]} is in K but in no GATE 2 record of a passed unit")


def _fold_map(e: Export) -> dict[str, str]:
    found: dict[str, str] = {}
    for dest_rel in sorted(e.files):
        other = found.setdefault(_fold(dest_rel), dest_rel)
        if other != dest_rel:
            raise IntegrityFailure(f"{e.files[other].source} and {e.files[dest_rel].source} export to {other} and "
                                   f"{dest_rel}, which differ only in case or Unicode form")
    return found


def check_paths(e: Export) -> None:
    folded = _fold_map(e)
    for dest_rel in sorted(e.files):
        clash = next((folded[f] for f in map(_fold, _folders(dest_rel)) if f in folded), None)
        if clash is not None:
            raise IntegrityFailure(f"{e.files[clash].source} exports the file {clash}, and "
                                   f"{e.files[dest_rel].source} exports {dest_rel} inside it")


def collect(e: Export, records: list[dict]) -> None:
    _same_scaffold(records)
    listed = [_collect_record(e, unit["unit_id"], record) for unit, record in zip(e.units, records)]
    _unlisted(e, set().union(*listed))
    check_paths(e)


def _licence_name(dest_rel: str) -> bool:
    return PurePosixPath(dest_rel).name.upper().startswith(targets.LICENCE_PREFIXES)


def _outside_digests(t: task.Task) -> set[str]:
    assets = _trusted(t, t.c / "asset-manifest.json").get("assets", [])
    files = _trusted(t, t.c / "inventory.json").get("files", [])
    return {row.get("sha256") for row in assets + files} - {None, EMPTY_SHA256}


def check_clean(e: Export) -> None:
    licences = sorted(d for d in e.files if _licence_name(d))
    if licences:
        raise IntegrityFailure(f"{', '.join(licences)}: each is a licence or notice file; the export carries no "
                               "such file")
    outside = _outside_digests(e.t)
    copied = sorted(d for d, item in e.files.items() if _sha(item.data) in outside)
    if copied:
        raise IntegrityFailure(f"{copied[0]} has the same bytes as a file of the outside app")


def _remaining(e: Export, row: dict) -> set[str]:
    return set(row["owners"]) - {u["unit_id"] for u in e.units} - {SCAFFOLD_OWNER, GENERATED_OWNER}


def _join(e: Export, path: str, row: dict) -> None:
    remaining = _remaining(e, row)
    if remaining and row["sha256"] != _sha(e.files[path].data):
        raise ExportRefused(f"{path} belongs to {', '.join(sorted(remaining))}, which this export does not export "
                            "again, and this export writes other bytes to it. Export those units in this task too, "
                            "or move the file in the unit")
    e.owners[path] |= remaining


def _plan_path(e: Export, path: str, row: dict) -> None:
    if path in e.files:
        _join(e, path, row)
    elif _remaining(e, row):
        e.kept[path] = {**row, "owners": sorted(_remaining(e, row))}
    else:
        e.removed.append(path)


def plan(e: Export) -> None:
    for path, row in sorted(e.prior.files.items()):
        if path not in GENERATED_NAMES:
            _plan_path(e, path, row)


def _handed_off(t: task.Task, unit_id: str) -> str | None:
    items = _trusted(t, t.k / "handoff" / "package.json")["items"]
    return next((i["sha256"] for i in items if i["unit_id"] == unit_id), None)


def _spec(t: task.Task, unit: dict) -> dict:
    digest = _handed_off(t, unit["unit_id"])
    body = _trusted_bytes(t, t.k / unit["spec"]) if digest is not None else b""
    if digest is None or _sha(body) != digest:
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
    return sorted(d for d, owners in e.owners.items() if unit in owners)


def _capability(e: Export, unit: dict, caps: dict[str, str]) -> dict:
    return {
        "capability_id": unit["capability_id"], **_from_spec(_spec(e.t, unit)),
        "depends_on": sorted(set(e.deps.get(unit["capability_id"], [])) & set(caps.values())),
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


def export_record(e: Export) -> dict:
    files = dict(e.kept)
    files.update({p: {"sha256": _sha(item.data), "owners": sorted(e.owners.get(p, {GENERATED_OWNER}))}
                  for p, item in e.files.items() if p != RECORD})
    return {"schema_version": 1, "files": dict(sorted(files.items()))}


def add_generated(e: Export) -> list[str]:
    caps = capability_list(e)
    errors = schema.validate(caps, state.load_schema(LIST_KIND))
    if errors:
        raise IntegrityFailure(f"the internal capability list fails {LIST_KIND}.schema.json: {errors[0]}")
    e.files[CAPABILITIES] = Item(GENERATED, _json_bytes(caps))
    e.files[ASSETS_NEEDED] = Item(GENERATED, _json_bytes(assets_needed(e, caps["capabilities"])))
    e.files[RECORD] = Item(GENERATED, _json_bytes(export_record(e)))
    return [c["capability_id"] for c in caps["capabilities"]]


def _exact(parent: int, name: str) -> bool:
    names = os.listdir(parent)
    if name in names:
        return True
    alias = next((n for n in names if _fold(n) == _fold(name)), None)
    if alias is not None:
        raise Unsafe(f"{name} differs only in case or Unicode form from {alias}")
    return False


def _open_dir(parent: int, name: str) -> int:
    try:
        return os.open(name, DIR_FLAGS, dir_fd=parent)
    except OSError as err:
        if err.errno in (errno.ENOTDIR, errno.ELOOP):
            raise Unsafe(f"{name} is a symlink or not a folder") from None
        raise


def _child(parent: int, name: str, created: list[str] | None, rel: str) -> int:
    if not _exact(parent, name):
        if created is None:
            raise FileNotFoundError(errno.ENOENT, os.strerror(errno.ENOENT), rel)
        os.mkdir(name, 0o755, dir_fd=parent)
        created.append(rel)
    return _open_dir(parent, name)


@contextmanager
def _parent(root: int, rel: str, created: list[str] | None = None):
    parts = rel.split("/")
    fd = os.dup(root)
    try:
        for i, name in enumerate(parts[:-1]):
            child = _child(fd, name, created, "/".join(parts[:i + 1]))
            os.close(fd)
            fd = child
        yield fd, parts[-1]
    finally:
        os.close(fd)


def _read_leaf(parent: int, name: str, label: str) -> tuple[bytes, str] | None:
    if not _exact(parent, name):
        return None
    try:
        fd = os.open(name, READ_FLAGS, dir_fd=parent)
    except OSError as err:
        raise Unsafe(f"{label} is a symlink or cannot be read: {err.strerror}") from None
    return _bounded(fd, DEST_LIMIT, label, Unsafe)


def _read_at(root: int, rel: str) -> tuple[bytes, str] | None:
    try:
        with _parent(root, rel) as (parent, name):
            return _read_leaf(parent, name, rel)
    except FileNotFoundError:
        return None


def _write_leaf(parent: int, name: str, data: bytes, mode: str) -> None:
    fd = os.open(name, WRITE_FLAGS, FILE_MODES[mode], dir_fd=parent)
    with os.fdopen(fd, "wb") as f:
        f.write(data)
        os.fchmod(f.fileno(), FILE_MODES[mode])


def _create(root: int, rel: str, item: Item, created: list[str]) -> None:
    with _parent(root, rel, created) as (parent, name):
        _write_leaf(parent, name, item.data, item.mode)


def _put(root: int, rel: str, item: Item, journal: Journal) -> None:
    journal.current = rel
    journal.files.append((rel, _read_at(root, rel)))
    _create(root, rel, item, journal.dirs)


def _rmdir(root: int, folder: str) -> bool:
    try:
        with _parent(root, folder) as (parent, name):
            os.rmdir(name, dir_fd=parent)
    except OSError:
        return False
    return True


def _drop(root: int, rel: str, journal: Journal) -> None:
    journal.current = rel
    old = _read_at(root, rel)
    if old is None:
        return
    journal.files.append((rel, old))
    with _parent(root, rel) as (parent, name):
        os.unlink(name, dir_fd=parent)
    for folder in reversed(_folders(rel)):
        if not _rmdir(root, folder):
            return


def _restore(root: int, rel: str, old: tuple[bytes, str] | None) -> None:
    with _parent(root, rel, []) as (parent, name):
        if old is None:
            os.unlink(name, dir_fd=parent)
        else:
            _write_leaf(parent, name, *old)


def _rollback(root: int, journal: Journal) -> None:
    for rel, old in reversed(journal.files):
        with suppress(OSError, task.TaskError):
            _restore(root, rel, old)
    for folder in reversed(journal.dirs):
        _rmdir(root, folder)


def _apply(e: Export, root: int, journal: Journal) -> None:
    for rel in e.removed:
        _drop(root, rel, journal)
    for rel, item in sorted(e.files.items()):
        _put(root, rel, item, journal)


def _open_root(dest: Path) -> int:
    try:
        return os.open(dest, os.O_RDONLY | os.O_DIRECTORY)
    except OSError as err:
        raise ExportRefused(f"cannot read the destination {dest}: {err.strerror}") from None


def _read_in(root: int, dest: Path, rel: str) -> bytes | None:
    try:
        found = _read_at(root, rel)
    except OSError as err:
        raise ExportRefused(f"cannot read {rel} in {dest}: {err.strerror}") from None
    return None if found is None else found[0]


def _dest_file(dest: Path, rel: str) -> bytes | None:
    if not dest.is_dir():
        return None
    root = _open_root(dest)
    try:
        return _read_in(root, dest, rel)
    finally:
        os.close(root)


def _parse_dest(data: bytes, where: str):
    try:
        return json.loads(data)
    except (ValueError, UnicodeDecodeError) as err:
        raise ExportRefused(f"{where} is not valid JSON: {err}") from None


def _owner_list(value) -> bool:
    return isinstance(value, list) and bool(value) and all(isinstance(o, str) and o for o in value)


def _record_row(rel, row) -> bool:
    return (isinstance(rel, str) and not _bad_path(rel) and isinstance(row, dict)
            and isinstance(row.get("sha256"), str) and _owner_list(row.get("owners")))


def _record_files(data: bytes, where: str) -> dict[str, dict]:
    doc = _parse_dest(data, where)
    files = doc.get("files") if isinstance(doc, dict) else None
    if not isinstance(files, dict) or not all(_record_row(rel, row) for rel, row in files.items()):
        raise ExportRefused(f"{where} is not a valid export record: it needs a files map of path to sha256 and "
                            "owners")
    return files


def _prior_caps(dest: Path, files: dict) -> list[dict]:
    data = _dest_file(dest, CAPABILITIES) if CAPABILITIES in files else None
    if data is None:
        return []
    doc = _parse_dest(data, f"{dest / CAPABILITIES}")
    errors = schema.validate(doc, state.load_schema(LIST_KIND))
    if errors:
        raise ExportRefused(f"{dest / CAPABILITIES} fails {LIST_KIND}.schema.json: {errors[0]}")
    return doc["capabilities"]


def _slot_row(row) -> bool:
    return isinstance(row, dict) and isinstance(row.get("slot_id"), str)


def _prior_assets(dest: Path, files: dict) -> list[dict]:
    data = _dest_file(dest, ASSETS_NEEDED) if ASSETS_NEEDED in files else None
    if data is None:
        return []
    doc = _parse_dest(data, f"{dest / ASSETS_NEEDED}")
    rows = doc.get("assets") if isinstance(doc, dict) else None
    if not isinstance(rows, list) or not all(_slot_row(r) for r in rows):
        raise ExportRefused(f"{dest / ASSETS_NEEDED} is not a valid asset checklist: it needs an assets list with "
                            "a slot_id in each")
    return rows


def read_prior(dest: Path) -> Prior:
    data = _dest_file(dest, RECORD)
    if data is None:
        return Prior()
    files = _record_files(data, f"{dest / RECORD}")
    return Prior(files, _prior_caps(dest, files), _prior_assets(dest, files), _sha(data))


def _accepted(e: Export, rel: str) -> set[str]:
    digests = {_sha(e.files[rel].data)} if rel in e.files else set()
    prior = e.prior.record_sha if rel == RECORD else e.prior.files.get(rel, {}).get("sha256")
    return digests | ({prior} - {None})


def _conflict(e: Export, root: int, rel: str) -> str | None:
    try:
        found = _read_at(root, rel)
    except Unsafe as why:
        return f"{rel} ({why})"
    if found is None or _sha(found[0]) in _accepted(e, rel):
        return None
    return f"{rel} (a person changed or added it after the last export)"


def check_changed(e: Export, root: int) -> None:
    found = [c for c in (_conflict(e, root, rel) for rel in sorted(set(e.files) | set(e.removed))) if c]
    if found:
        raise ExportRefused(f"the destination repository {e.dest} has {len(found)} path(s) that this export cannot "
                            f"write or remove: {'; '.join(found)}. Restore or move each file, commit, and run the "
                            "export again")


def command(t: task.Task, dest: Path) -> str:
    return f"recreate export --task {shlex.quote(str(t.c))} --dest {shlex.quote(str(dest))}"


def _clear_stage(stage: Path) -> None:
    if stage.is_symlink():
        raise IntegrityFailure(f"{stage} is a symlink")
    if stage.exists():
        shutil.rmtree(stage)


def _write_all(root: Path, files: dict[str, Item]) -> None:
    root.mkdir(parents=True)
    fd = os.open(root, DIR_FLAGS)
    try:
        for rel, item in sorted(files.items()):
            _create(fd, rel, item, [])
    finally:
        os.close(fd)


def stage(e: Export) -> Path:
    root = e.t.k / STAGE
    _clear_stage(root)
    _write_all(root / TREE, e.files)
    return root


def _rows(e: Export) -> list[dict]:
    return [{"path": d, "sha256": _sha(item.data), "mode": item.mode, "from": item.source}
            for d, item in sorted(e.files.items())]


def manifest(e: Export, caps: list[str], delivery: dict) -> dict:
    return {"schema_version": 1, "task_id": e.t.id, "staged": str(e.t.k / STAGE / TREE),
            "destination": str(e.dest), "units": [u["unit_id"] for u in e.units], "capabilities": caps,
            "files": _rows(e), "removed": list(e.removed), "integration": e.integration, **delivery}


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


def _git_env(dest: Path, extra: dict | None) -> dict:
    env = {k: os.environ[k] for k in ("PATH", "LANG", "LC_ALL", "TMPDIR") if k in os.environ}
    env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_ATTR_NOSYSTEM="1",
               GIT_TERMINAL_PROMPT="0", GIT_LITERAL_PATHSPECS="1", HOME=os.devnull,
               GIT_DIR=str(dest / ".git"), GIT_WORK_TREE=str(dest))
    return {**env, **(extra or {})}


def _text(data: bytes) -> str:
    return data.decode("utf-8", "surrogateescape").strip()


def git(dest: Path, *args: str, check: bool = True, data: bytes = b"",
        env: dict | None = None) -> subprocess.CompletedProcess:
    try:
        r = subprocess.run(["git", *GIT_SAFE, *args], cwd=dest, env=_git_env(dest, env), input=data,
                           capture_output=True, timeout=GIT_TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as err:
        raise GitFailed(f"git {args[0]} in {dest} did not run: {err}") from None
    if check and r.returncode != 0:
        raise GitFailed(f"git {args[0]} in {dest} exited {r.returncode}: {_text(r.stderr)}")
    return r


def _out(dest: Path, *args: str, **kw) -> str:
    return _text(git(dest, *args, **kw).stdout)


def _ref(dest: Path, ref: str) -> str | None:
    r = git(dest, "rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}", check=False)
    return _text(r.stdout) if r.returncode == 0 else None


def _tree_of(dest: Path, commit: str) -> str:
    return _out(dest, "rev-parse", f"{commit}^{{tree}}")


def _current_branch(dest: Path) -> str | None:
    return _out(dest, "symbolic-ref", "--quiet", "--short", "HEAD", check=False) or None


def _is_repo(dest: Path) -> bool:
    git_dir = dest / ".git"
    if not os.path.lexists(git_dir):
        return False
    if git_dir.is_symlink() or not git_dir.is_dir():
        raise ExportRefused(f"{git_dir} is a symlink or a file; the export needs a repository with its own .git "
                            "folder")
    return True


def _check_config(dest: Path) -> None:
    names = _text(git(dest, "config", "--name-only", "--list", "-z", check=False).stdout).split("\0")
    bad = sorted({n.lower() for n in names if n.lower().startswith(REFUSED_CONFIG)})
    if bad:
        raise ExportRefused(f"the destination repository {dest} sets {', '.join(bad)} in its git config. The export "
                            "runs no git filter and reads no included config file. Remove the setting, or export "
                            "to another folder")


def _init_repo(dest: Path) -> None:
    if any(dest.iterdir()):
        raise ExportRefused(f"the destination {dest} is not empty and is not a git repository")
    git(dest, "init", "--quiet", f"--initial-branch={INITIAL_BRANCH}")


def _clean_head(dest: Path) -> str | None:
    _check_config(dest)
    if git(dest, "status", "--porcelain", "-z", "--untracked-files=all").stdout:
        raise ExportRefused(f"the destination repository {dest} has uncommitted changes; commit or stash them")
    return _ref(dest, "HEAD")


def _open_repo(dest: Path) -> str | None:
    if _is_repo(dest):
        return _clean_head(dest)
    _init_repo(dest)
    return None


def _blob_ids(e: Export) -> dict[str, tuple[str, str]]:
    return {p: (item.mode, _out(e.dest, "hash-object", "-w", "--no-filters", "--stdin", data=item.data))
            for p, item in sorted(e.files.items())}


def _index_row(path: str, entry: tuple[str, str]) -> str:
    return f"{entry[0]} {entry[1]}\t{path}\0"


def _index_info(expected: dict[str, tuple[str, str]], removed: list[str]) -> bytes:
    gone = ("0", "0" * len(next(iter(expected.values()))[1]))
    rows = [_index_row(p, entry) for p, entry in expected.items()] + [_index_row(p, gone) for p in removed]
    return "".join(rows).encode("utf-8", "surrogateescape")


def _intended_tree(e: Export, base: str | None, expected: dict[str, tuple[str, str]]) -> str:
    with tempfile.TemporaryDirectory(prefix="recreate-index-") as tmp:
        env = {"GIT_INDEX_FILE": str(Path(tmp) / "index")}
        git(e.dest, "read-tree", *([base] if base else ["--empty"]), env=env)
        git(e.dest, "update-index", "-z", "--index-info", data=_index_info(expected, e.removed), env=env)
        return _out(e.dest, "write-tree", env=env)


def _entries(dest: Path, tree: str | None) -> dict[str, tuple[str, str]]:
    if tree is None:
        return {}
    rows = {}
    for entry in filter(None, git(dest, "ls-tree", "-r", "-z", "--full-tree", tree).stdout.split(b"\0")):
        meta, path = entry.decode("utf-8", "surrogateescape").split("\t", 1)
        mode, _, oid = meta.split(" ")
        rows[path] = (mode, oid)
    return rows


def _wanted(e: Export, base: str | None, expected: dict) -> dict[str, tuple[str, str]]:
    want = {**_entries(e.dest, _tree_of(e.dest, base) if base else None), **expected}
    for path in e.removed:
        want.pop(path, None)
    return want


def _check_tree(e: Export, base: str | None, tree: str, expected: dict) -> None:
    want = _wanted(e, base, expected)
    got = _entries(e.dest, tree)
    wrong = sorted(p for p in set(want) | set(got) if want.get(p) != got.get(p))
    if wrong:
        raise GitFailed(f"the git tree of the export differs from the verified files at {wrong[0]}")


def _already(e: Export, base: str | None, tree: str, branch: str) -> dict | None:
    if base is not None and _tree_of(e.dest, base) == tree:
        return {"commit": base, "branch": _current_branch(e.dest), "unchanged": True}
    tip = _ref(e.dest, f"refs/heads/{branch}")
    if tip is None:
        return None
    if _tree_of(e.dest, tip) == tree:
        return {"commit": tip, "branch": branch, "unchanged": True}
    raise ExportRefused(f"the destination repository {e.dest} already has the branch {branch}")


def _cat(dest: Path, oids: list[str]) -> dict[str, bytes]:
    out = git(dest, "cat-file", "--batch", data="".join(f"{o}\n" for o in oids).encode("ascii")).stdout
    found, at = {}, 0
    for oid in oids:
        end = out.index(b"\n", at)
        size = int(out[at:end].split()[2])
        found[oid] = out[end + 1:end + 1 + size]
        at = end + 2 + size
    return found


def _plain_files(entries: dict[str, tuple[str, str]]) -> dict[str, tuple[str, str]]:
    return {p: row for p, row in entries.items() if row[0] in FILE_MODES and not _bad_path(p)}


def _items(files: dict[str, tuple[str, str]], blobs: dict[str, bytes]) -> dict[str, Item]:
    return {p: Item(p, blobs[row[1]], row[0]) for p, row in files.items()}


def _materialize(dest: Path, entries: dict[str, tuple[str, str]], root: Path) -> None:
    files = _plain_files(entries)
    blobs = _cat(dest, sorted({row[1] for row in files.values()}))
    _write_all(root, _items(files, blobs))


def _run(ex: gate2.Exec, argv: list[str], tmp: str) -> dict:
    refusal = gate2.refused_argv(ex.t, argv, ex.cwd)
    if refusal:
        return gate2.run_record(argv, ("refused", None, refusal), ex.kind, False)
    with tempfile.TemporaryDirectory(prefix="recreate-export-log-") as logs:
        outcome = gate2._launch(ex, argv, tmp, Path(logs) / "output.log")
    return gate2.run_record(argv, outcome, ex.kind, False)


def _run_all(ex: gate2.Exec, argvs: list[list[str]], tmp: str) -> list[dict]:
    runs: list[dict] = []
    for argv in argvs:
        runs.append(_run(ex, list(argv), tmp))
        if runs[-1]["status"] != gate2.PASS:
            break
    return runs


def _summary(runs: list[dict]) -> list[dict]:
    return [{k: run[k] for k in ("argv", "status", "exit_code")} for run in runs]


def _judge(runs: list[dict], tested: bool) -> dict:
    failed = next((run for run in runs if run["status"] != gate2.PASS), None)
    if failed is not None:
        return {"status": "failed", "runs": _summary(runs),
                "note": f"the command {' '.join(failed['argv'])} ends {failed['status']} (exit "
                        f"{failed['exit_code']}) in the exported tree: {failed['output_tail'][-TAIL:]}"}
    if not tested:
        return {"status": "not-tested", "runs": _summary(runs),
                "note": "the contract has no test command, so no check tests the exported tree"}
    return {"status": "passed", "runs": _summary(runs), "note": "the contract build and test commands pass"}


def _not_run(note: str) -> dict:
    return {"status": NOT_RUN, "runs": [], "note": note}


def _commands(contract: dict, name: str) -> list[list[str]]:
    return contract.get("commands", {}).get(name, [])


def _sandbox_runs(e: Export, tree: str, kind: str, argvs: list[list[str]]) -> list[dict]:
    with tempfile.TemporaryDirectory(prefix="recreate-export-check-") as tmp:
        root = Path(os.path.realpath(tmp)) / "app"
        _materialize(e.dest, _entries(e.dest, tree), root)
        return _run_all(gate2.Exec(e.t, kind, root, gate2.DEFAULT_TIMEOUT, root), argvs, str(root.parent))


def integration(e: Export, tree: str) -> dict:
    kind = runner.sandbox_kind()
    if kind is None:
        return {"status": "unverified", "runs": [], "note": runner.REFUSAL}
    test = _commands(e.contract, "test")
    return _judge(_sandbox_runs(e, tree, kind, _commands(e.contract, "build") + test), bool(test))


def _operator_env(dest: Path) -> dict:
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    return {**env, "GIT_DIR": str(dest / ".git")}


def _printable(value: str) -> str:
    return value if value.isprintable() else ""


def _identity_value(dest: Path, key: str) -> str:
    try:
        r = subprocess.run(["git", "config", "--get", key], cwd=dest, env=_operator_env(dest), capture_output=True,
                           text=True, timeout=GIT_TIMEOUT)
    except (OSError, subprocess.TimeoutExpired):
        return ""
    return _printable(r.stdout.strip()) if r.returncode == 0 else ""


def _identity(dest: Path) -> dict:
    name, email = (_identity_value(dest, key) for key in ("user.name", "user.email"))
    name, email = (name, email) if name and email else FALLBACK_ID
    return {"GIT_AUTHOR_NAME": name, "GIT_AUTHOR_EMAIL": email, "GIT_COMMITTER_NAME": name,
            "GIT_COMMITTER_EMAIL": email}


def _commit_tree(e: Export, tree: str, base: str | None) -> str:
    parents = ["-p", base] if base else []
    message = f"Export {len(e.units)} unit(s) of recreate task {e.t.id}\n"
    return _out(e.dest, "commit-tree", *parents, "--no-gpg-sign", "-m", message, tree, env=_identity(e.dest))


def _publish(e: Export, branch: str, commit: str) -> None:
    r = git(e.dest, "update-ref", "--stdin", data=f"create refs/heads/{branch} {commit}\n".encode("ascii"),
            check=False)
    if r.returncode != 0:
        raise ExportRefused(f"git cannot create the branch {branch} in {e.dest}: {_text(r.stderr)}")


def _switch(e: Export, branch: str, commit: str) -> None:
    git(e.dest, "symbolic-ref", "HEAD", f"refs/heads/{branch}")
    git(e.dest, "read-tree", commit)
    git(e.dest, "update-index", "-q", "--refresh", check=False)


def _write_and_publish(e: Export, root: int, branch: str, commit: str) -> None:
    journal = Journal()
    try:
        _apply(e, root, journal)
        _publish(e, branch, commit)
    except (OSError, task.TaskError) as err:
        _rollback(root, journal)
        if isinstance(err, task.TaskError):
            raise
        raise ExportRefused(f"cannot write {journal.current} in {e.dest}: {err.strerror or err}. The export "
                            "restored each file that it changed, and the repository is unchanged") from None


def _target_branch(e: Export, base: str | None) -> str:
    return INITIAL_BRANCH if base is None else f"{BRANCH_PREFIX}{e.t.id}"


def _build_tree(e: Export, base: str | None) -> str:
    expected = _blob_ids(e)
    tree = _intended_tree(e, base, expected)
    _check_tree(e, base, tree, expected)
    return tree


def _test_tree(e: Export, tree: str) -> None:
    e.integration = integration(e, tree)
    if e.integration["status"] == "failed":
        raise IntegrationFailed(e.integration["note"])


def _commit(e: Export, root: int, base: str | None, tree: str) -> dict:
    branch = _target_branch(e, base)
    commit = _commit_tree(e, tree, base)
    _write_and_publish(e, root, branch, commit)
    _switch(e, branch, commit)
    return {"commit": commit, "branch": branch, "unchanged": False}


def _deliver_tree(e: Export, root: int, base: str | None) -> dict:
    tree = _build_tree(e, base)
    done = _already(e, base, tree, _target_branch(e, base))
    if done is not None:
        e.integration = _not_run("the destination already holds this tree")
        return done
    _test_tree(e, tree)
    return _commit(e, root, base, tree)


def deliver(e: Export) -> dict:
    base = _open_repo(e.dest)
    root = os.open(e.dest, os.O_RDONLY | os.O_DIRECTORY)
    try:
        check_changed(e, root)
        return _deliver_tree(e, root, base)
    finally:
        os.close(root)


def task_lock(t: task.Task) -> Path:
    return state.authority_root(t) / TASK_LOCK


def destination_lock(t: task.Task, dest: Path) -> Path:
    return state.authority_root(t).parent / LOCKS / f"{_sha(str(dest).encode('utf-8', 'surrogateescape'))}.lock"


@contextmanager
def _flock(path: Path, busy: str):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise ExportRefused(f"{busy}; run the export again when it ends") from None
        yield
    finally:
        os.close(fd)


@contextmanager
def locked(t: task.Task, dest: Path):
    with _flock(task_lock(t), f"another export of task {t.id} runs now"):
        with _flock(destination_lock(t, dest), f"another export to {dest} runs now"):
            yield


def _task_deps(t: task.Task) -> dict[str, list[str]]:
    if app_domain.halted(t):
        raise ExportRefused(f"task {t.id} has an unresolved task-level domain incident in "
                            "C/contaminated/incidents/; recreate status shows the halt")
    return graph_deps(t)


def _start(t: task.Task, dest: Path, pairs: list[tuple[dict, dict]]) -> Export:
    e = Export(t, dest, [unit for unit, _ in pairs], _contract(t), read_prior(dest))
    collect(e, [record for _, record in pairs])
    return e


def prepare(t: task.Task, decision: dict, dest: Path) -> tuple[Export, list[str]]:
    deps = _task_deps(t)
    e = _start(t, dest, passed_units(t, decision))
    e.deps = deps
    check_clean(e)
    plan(e)
    return e, add_generated(e)


def _record(e: Export, caps: list[str], delivery: dict) -> dict:
    doc = manifest(e, caps, delivery)
    state.write_valid(e.t.k / STAGE / MANIFEST, doc, MANIFEST_KIND)
    return doc


def _delivered(e: Export, caps: list[str]) -> dict:
    _record(e, caps, {"status": STAGED, "commit": None, "branch": None})
    try:
        result = deliver(e)
    except IntegrationFailed:
        _record(e, caps, {"status": FAILED, "commit": None, "branch": None})
        raise
    unchanged = result.pop("unchanged")
    return {**_record(e, caps, {**result, "status": EXPORTED}), "unchanged": unchanged, "command": None}


def _staged(e: Export, caps: list[str]) -> dict:
    doc = _record(e, caps, {"status": STAGED, "commit": None, "branch": None})
    return {**doc, "unchanged": False, "command": command(e.t, e.dest)}


def _export(t: task.Task, decision: dict, dest: Path) -> dict:
    e, caps = prepare(t, decision, dest)
    stage(e)
    e.integration = _not_run("the export runs the check when it delivers")
    return _delivered(e, caps) if writable(dest) else _staged(e, caps)


def run(t: task.Task, raw_dest: str | None) -> dict:
    decision = gate1.require_gate1_approved(t)
    dest = gate1.check_destination(raw_dest or decision["destination_path"], t)
    with locked(t, dest):
        return _export(t, decision, dest)
