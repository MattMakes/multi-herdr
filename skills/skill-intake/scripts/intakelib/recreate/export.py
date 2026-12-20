from __future__ import annotations

import errno
import fcntl
import hashlib
import json
import os
import re
import shlex
import shutil
import stat
import subprocess
import sys
import tempfile
import unicodedata
from contextlib import contextmanager, suppress
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath

from .. import schema, targets, task
from . import app_domain, app_handoff, app_roles, app_scan, authority, gate1, gate2, runner, state

STAGE = "export-stage"
NEW_STAGE = ".export-stage-new"
TREE = "tree"
MANIFEST = "export-manifest.json"
MANIFEST_KIND = "export-manifest"
LIST_KIND = "capability-list"
VERIFY_KIND = "unit-verify"
CAPABILITIES = "capabilities.json"
ASSETS_NEEDED = "assets-needed.json"
CONTRACT = "contract.json"
CONTRACT_RECORD = "contract-record.json"
PACKAGE = "handoff/package.json"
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
CHECK_FILE_LIMIT = 1 << 28
CHECK_TREE_LIMIT = 1 << 30
REGULAR, EXECUTABLE, LINK, GITLINK = "100644", "100755", "120000", "160000"
FILE_MODES = {REGULAR: 0o644, EXECUTABLE: 0o755}
COPIED = (REGULAR, EXECUTABLE, LINK)
ENTRY_KINDS = {GITLINK: "submodule"}
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
READ_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
NEW_FLAGS = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
INDEX, INDEX_LOCK = "index", "index.lock"
TASK_LOCK = "export.lock"
TAIL = 2000
NOT_RUN = "not-run"
CAPABILITY_KEYS = frozenset(("capability_id", "clean_id", "title", "summary", "behaviors", "acceptance_criteria",
                             "unknowns", "asset_slots", "depends_on", "evidence_files", "wave", "decision"))
CAPABILITY_TEXT = ("title", "summary", "behaviors", "acceptance_criteria", "unknowns")
SLOT_KEYS = frozenset(("slot_id", "kind", "format", "width", "height", "status", "used_by"))
SLOT_ID = re.compile(r"(image|font|audio|video|copy)-[0-9a-f]{10}")
OWNER_TAGS = (SCAFFOLD_OWNER, GENERATED_OWNER)
ROW_KEYS = frozenset(("sha256", "mode", "owners"))
DIGEST = re.compile(r"[0-9a-f]{64}")
RESTORE = "Restore the file from the last export commit, and run the export again"
CHANGED = "a person or a program wrote other bytes or another mode than the last export"
DELETED = "a person or a program deleted it"
WRITING = "a person or a program wrote, replaced or deleted it while the export wrote it"
UNTRACKED = "git does not track it in HEAD, so the export record cannot give it to an export"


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
    outside: set[str] = field(default_factory=set)
    caps: list[str] = field(default_factory=list)
    specs: dict[str, dict] = field(default_factory=dict)
    decision: dict = field(default_factory=dict)
    verified: dict[str, str] = field(default_factory=dict)
    git_id: tuple[int, int] | None = None
    tracked: set[str] = field(default_factory=set)
    delivered: dict[str, tuple[str, str]] | None = None
    tail: str = ""


@dataclass
class Journal:
    files: list[tuple[str, tuple[bytes, str] | None, tuple[bytes, str] | None]] = field(default_factory=list)
    dirs: list[str] = field(default_factory=list)
    current: str = ""
    ref: str | None = None
    head: tuple[str, str] | None = None


@dataclass(frozen=True)
class Repo:
    root: int
    git_dir: int
    lock: int
    branch: str
    commit: str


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


def _bounded(fd: int, limit: int, label: str, error: type[task.TaskError]) -> tuple[bytes, str]:
    with os.fdopen(fd, "rb") as f:
        info = os.fstat(f.fileno())
        _require_regular(info, limit, label, error)
        data = f.read(limit + 1)
    _require_size(len(data), limit, label, error)
    return data, gate2.git_mode(info.st_mode)


def _k_file(k: Path, rel: str) -> tuple[bytes, str]:
    path = k / rel
    if path.resolve() != k.resolve() / rel:
        raise IntegrityFailure(f"{rel} is not a regular file in K")
    try:
        fd = os.open(path, READ_FLAGS)
    except OSError as err:
        raise IntegrityFailure(f"{rel} is a symlink or cannot be read in K: {err.strerror}") from None
    return _bounded(fd, gate2.FILE_LIMIT, rel, IntegrityFailure)


def _checked(t: task.Task, path: Path) -> authority.Trusted:
    try:
        return authority.trusted(t, path)
    except authority.AuthorityRefused as e:
        raise IntegrityFailure(str(e)) from None


def _trusted_bytes(t: task.Task, path: Path) -> bytes:
    return _checked(t, path).body


def _trusted(t: task.Task, path: Path) -> dict:
    return _checked(t, path).doc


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
    return _check_record(t, _trusted(t, path), unit)


def _context(t: task.Task) -> dict:
    path = t.k / "context.json"
    if not path.is_file():
        raise ExportRefused(f"task {t.id}: K/context.json is missing: run recreate handoff first")
    return _trusted(t, path)


def _generation(t: task.Task) -> dict:
    found = app_handoff.generation(t)
    if found.get("refused"):
        raise IntegrityFailure(f"the handoff generation of task {t.id} is refused: {found['refused']}")
    return found


def _package_units(t: task.Task) -> list[str]:
    return sorted(str(i.get("unit_id")) for i in _trusted(t, t.k / PACKAGE).get("items", []))


def _same_units(t: task.Task, units) -> bool:
    return isinstance(units, list) and sorted(map(str, units)) == _package_units(t)


def _contract_problem(t: task.Task, record: dict, data: bytes) -> str | None:
    if record.get("sha256") != _sha(data):
        return f"K/{CONTRACT} does not match K/{CONTRACT_RECORD}"
    if record.get("generation") != _generation(t):
        return f"K/{CONTRACT_RECORD} is of another handoff generation: run recreate contract again"
    return None if _same_units(t, record.get("units")) else (
        f"K/{CONTRACT_RECORD} names other units than K/{PACKAGE}: run recreate contract again")


def _check_contract_record(t: task.Task, record: dict, data: bytes) -> None:
    problem = _contract_problem(t, record, data)
    if problem:
        raise IntegrityFailure(problem)


def _contract(t: task.Task) -> dict:
    data, _ = _k_file(t.k, CONTRACT)
    _check_contract_record(t, _trusted(t, t.k / CONTRACT_RECORD), data)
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
    if graph.get("capability_list_sha256") != _checked(t, t.c / "capabilities.json").sha256:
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
    _check_graph_digest(t, graph)
    return app_roles.clean_deps(t, dict(p for p in map(_node_deps, _unit_nodes(graph)) if p))


def _passed_record(t: task.Task, uid: str, deps: list[str]) -> dict | None:
    if app_domain.unit_incident(t, uid):
        return None
    record = _read_record(t, uid)
    if record is None or record.get("status") != PASSED:
        return None
    return record if app_roles.fresh_record(t, uid, deps) else None


def _blocked(chosen: dict, deps: dict[str, list[str]]) -> set[str]:
    return {u for u in chosen if any(d != app_roles.SCAFFOLD and d not in chosen for d in deps.get(u, []))}


def _closure(chosen: dict, deps: dict[str, list[str]]) -> dict:
    blocked = _blocked(chosen, deps)
    while blocked:
        chosen = {u: pair for u, pair in chosen.items() if u not in blocked}
        blocked = _blocked(chosen, deps)
    return chosen


def _passing(t: task.Task, deps: dict[str, list[str]]) -> dict[str, tuple[dict, dict]]:
    units = [u for u in _context(t)["units"] if u["unit_id"] in deps and u["unit_id"] != app_roles.SCAFFOLD]
    pairs = {u["unit_id"]: (u, _passed_record(t, u["unit_id"], deps[u["unit_id"]])) for u in units}
    return {uid: pair for uid, pair in pairs.items() if pair[1] is not None}


def passed_units(t: task.Task, decision: dict) -> list[tuple[dict, dict]]:
    deps = app_roles.plan(t, decision)["deps"]
    chosen = _closure(_passing(t, deps), deps)
    if not chosen:
        raise ExportRefused(f"task {t.id}: no unit passed GATE 2, so there is nothing to export")
    return [chosen[uid] for uid in sorted(chosen)]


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


def _verified(k: Path, row: dict) -> Item:
    rel = row["path"]
    data, mode = _k_file(k, rel)
    if _sha(data) != row["sha256"]:
        raise IntegrityFailure(f"{rel} does not match the SHA-256 of its GATE 2 record")
    if row.get("mode", mode) != mode:
        raise IntegrityFailure(f"{rel} has the mode {mode} in K, and its GATE 2 record binds {row['mode']}")
    return Item(rel, data, mode)


def _entry(k: Path, unit: str, row: dict) -> tuple[str, Item]:
    return _dest_path(unit, row["path"]), _verified(k, row)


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


def _claims(dest_rel: str) -> list[tuple[str, bool, str]]:
    return [(f, False, dest_rel) for f in _folders(dest_rel)] + [(dest_rel, True, dest_rel)]


def _check_claim(e: Export, known: tuple[str, bool, str], new: tuple[str, bool, str]) -> None:
    first, second = e.files[known[2]].source, e.files[new[2]].source
    if known[0] != new[0]:
        raise IntegrityFailure(f"{first} and {second} export to {known[0]} and {new[0]}, which differ only in case "
                               "or Unicode form")
    if (known[1] or new[1]) and known != new:
        raise IntegrityFailure(f"{first} exports the file {known[0]}, and {second} exports {new[2]} inside it")


def check_paths(e: Export) -> None:
    seen: dict[str, tuple[str, bool, str]] = {}
    for dest_rel in sorted(e.files):
        for claim in _claims(dest_rel):
            _check_claim(e, seen.setdefault(_fold(claim[0]), claim), claim)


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


def _copied(e: Export, digests: dict[str, str]) -> None:
    copied = sorted(d for d, digest in digests.items() if digest in e.outside)
    if copied:
        raise IntegrityFailure(f"{copied[0]} has the same bytes as a file of the outside app")


def check_clean(e: Export) -> None:
    licences = sorted(d for d in e.files if _licence_name(d))
    if licences:
        raise IntegrityFailure(f"{', '.join(licences)}: each is a licence or notice file; the export carries no "
                               "such file")
    e.outside = _outside_digests(e.t)
    _copied(e, {d: _sha(item.data) for d, item in e.files.items()})


def _selected(e: Export) -> set[str]:
    return {u["unit_id"] for u in e.units}


def _retained_units(e: Export) -> bool:
    return any(c["capability_id"] not in _selected(e) for c in e.prior.caps)


def _others(e: Export, row: dict) -> set[str]:
    return set(row["owners"]) - _selected(e) - {SCAFFOLD_OWNER, GENERATED_OWNER}


def _keepers(e: Export, row: dict) -> set[str]:
    scaffold = {SCAFFOLD_OWNER} & set(row["owners"]) if _retained_units(e) else set()
    return _others(e, row) | scaffold


def _join(e: Export, path: str, row: dict) -> None:
    remaining = _keepers(e, row)
    item = e.files[path]
    if remaining and (row["sha256"], row["mode"]) != (_sha(item.data), item.mode):
        raise ExportRefused(f"{path} belongs to {', '.join(sorted(remaining))}, and the units of earlier exports that "
                            "this export keeps use its recorded bytes. This export writes other bytes or another "
                            "mode to it. Export those units in this task too, or move the file in the unit")
    e.owners[path] |= remaining


def _plan_path(e: Export, path: str, row: dict) -> None:
    if path in e.files:
        _join(e, path, row)
    elif _keepers(e, row):
        e.kept[path] = {"sha256": row["sha256"], "mode": row["mode"], "owners": sorted(_keepers(e, row))}
    else:
        e.removed.append(path)


def plan(e: Export) -> None:
    for path, row in sorted(e.prior.files.items()):
        if path not in GENERATED_NAMES:
            _plan_path(e, path, row)
    _copied(e, {p: row["sha256"] for p, row in e.kept.items()})


def _handed_off(t: task.Task, unit_id: str) -> str | None:
    items = _trusted(t, t.k / PACKAGE)["items"]
    return next((i["sha256"] for i in items if i["unit_id"] == unit_id), None)


def _spec(t: task.Task, unit: dict) -> dict:
    digest = _handed_off(t, unit["unit_id"])
    body = _trusted_bytes(t, t.k / unit["spec"]) if digest is not None else b""
    if digest is None or _sha(body) != digest:
        raise IntegrityFailure(f"the handed-off spec of unit {unit['unit_id']} does not match K/{PACKAGE}")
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


def _capability(e: Export, unit: dict, known: set[str]) -> dict:
    uid = unit["unit_id"]
    return {
        "capability_id": uid, "clean_id": uid, **_from_spec(e.specs[uid]),
        "depends_on": sorted(set(e.deps.get(uid, [])) & known),
        "evidence_files": _unit_files(e, unit["unit_id"]), "wave": unit["wave"], "decision": "build",
    }


def capability_list(e: Export) -> dict:
    kept = [c for c in e.prior.caps if c["capability_id"] not in _selected(e)]
    known = _selected(e) | {c["capability_id"] for c in kept}
    new = [_capability(e, u, known) for u in e.units]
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


def _record_entry(e: Export, path: str, item: Item) -> dict:
    return {"sha256": _sha(item.data), "mode": item.mode, "owners": sorted(e.owners.get(path, {GENERATED_OWNER}))}


def export_record(e: Export) -> dict:
    files = dict(e.kept)
    files.update({p: _record_entry(e, p, item) for p, item in e.files.items() if p != RECORD})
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


def _names(parent: int) -> list[str]:
    fd = os.open(".", DIR_FLAGS, dir_fd=parent)
    try:
        return os.listdir(fd)
    finally:
        os.close(fd)


def _exact(parent: int, name: str) -> bool:
    names = _names(parent)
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


def _fill(parent: int, tmp: str, data: bytes, mode: str) -> None:
    with os.fdopen(os.open(tmp, NEW_FLAGS, 0o600, dir_fd=parent), "wb") as f:
        f.write(data)
        os.fchmod(f.fileno(), FILE_MODES[mode])


def _discard(parent: int, tmp: str) -> None:
    with suppress(OSError):
        os.unlink(tmp, dir_fd=parent)


def _spare_name() -> str:
    return f".recreate-{os.urandom(6).hex()}"


def _write_leaf(parent: int, name: str, data: bytes, mode: str) -> None:
    tmp = _spare_name()
    try:
        _fill(parent, tmp, data, mode)
        os.rename(tmp, name, src_dir_fd=parent, dst_dir_fd=parent)
    except BaseException:
        _discard(parent, tmp)
        raise


def _create(root: int, rel: str, item: Item, created: list[str]) -> None:
    with _parent(root, rel, created) as (parent, name):
        _write_leaf(parent, name, item.data, item.mode)


def _linked(parent: int, src: str, dst: str) -> bool:
    try:
        os.link(src, dst, src_dir_fd=parent, dst_dir_fd=parent, follow_symlinks=False)
    except (FileExistsError, FileNotFoundError):
        return False
    return True


def _saved_copy(parent: int, saved: str) -> tuple[bytes, str] | None:
    try:
        return _bounded(os.open(saved, READ_FLAGS, dir_fd=parent), DEST_LIMIT, saved, Unsafe)
    except (OSError, Unsafe):
        return None


def _settle(parent: int, name: str, saved: str, expected: tuple[bytes, str]) -> bool:
    if _saved_copy(parent, saved) == expected:
        os.unlink(saved, dir_fd=parent)
        return True
    os.rename(saved, name, src_dir_fd=parent, dst_dir_fd=parent)
    return False


def _add_new(parent: int, name: str, data: bytes, mode: str) -> bool:
    tmp = _spare_name()
    try:
        _fill(parent, tmp, data, mode)
        return _linked(parent, tmp, name)
    finally:
        _discard(parent, tmp)


def _over(parent: int, tmp: str, name: str, saved: str) -> None:
    try:
        os.rename(tmp, name, src_dir_fd=parent, dst_dir_fd=parent)
    except BaseException:
        _discard(parent, saved)
        raise


def _replace(parent: int, name: str, new: tuple[bytes, str], expected: tuple[bytes, str]) -> bool:
    tmp, saved = _spare_name(), _spare_name()
    try:
        _fill(parent, tmp, *new)
        if not _linked(parent, name, saved):
            return False
        _over(parent, tmp, name, saved)
    finally:
        _discard(parent, tmp)
    return _settle(parent, name, saved, expected)


def _remove(parent: int, name: str, expected: tuple[bytes, str]) -> bool:
    saved = _spare_name()
    try:
        os.rename(name, saved, src_dir_fd=parent, dst_dir_fd=parent)
    except FileNotFoundError:
        return False
    return _settle(parent, name, saved, expected)


def _swap(parent: int, name: str, new: tuple[bytes, str] | None, expected: tuple[bytes, str] | None) -> bool:
    if expected is None:
        return _add_new(parent, name, *new)
    return _replace(parent, name, new, expected) if new else _remove(parent, name, expected)


def _changed(e: Export, rel: str, problem: str) -> ExportRefused:
    return ExportRefused(f"{rel} in {e.dest} changed while the export ran: {problem}. The export keeps the change. "
                         "Commit or restore the file, and run the export again")


def _require_known(e: Export, rel: str, old: tuple[bytes, str] | None) -> None:
    problem = _change(e, rel, old)
    if problem:
        raise _changed(e, rel, problem)


def _journaled(journal: Journal, parent: int, name: str, entry: tuple) -> bool:
    journal.files.append(entry)
    if _swap(parent, name, entry[2], entry[1]):
        return True
    journal.files.pop()
    return False


def _write(e: Export, root: int, entry: tuple, journal: Journal) -> None:
    with _parent(root, entry[0], journal.dirs) as (parent, name):
        if _journaled(journal, parent, name, entry):
            return
    raise _changed(e, entry[0], WRITING)


def _put(e: Export, root: int, rel: str, item: Item, journal: Journal) -> None:
    journal.current = rel
    old = _read_at(root, rel)
    if old == (item.data, item.mode):
        return
    _require_known(e, rel, old)
    _write(e, root, (rel, old, (item.data, item.mode)), journal)


def _rmdir(root: int, folder: str) -> bool:
    try:
        with _parent(root, folder) as (parent, name):
            os.rmdir(name, dir_fd=parent)
    except OSError:
        return False
    return True


def _drop(e: Export, root: int, rel: str, journal: Journal) -> None:
    journal.current = rel
    old = _read_at(root, rel)
    if old is None:
        return
    _require_known(e, rel, old)
    _write(e, root, (rel, old, None), journal)
    _prune(root, rel)


def _prune(root: int, rel: str) -> None:
    for folder in reversed(_folders(rel)):
        if not _rmdir(root, folder):
            return


def _restore(root: int, rel: str, old: tuple[bytes, str] | None, new: tuple[bytes, str] | None) -> bool:
    if _read_at(root, rel) == old:
        return True
    with _parent(root, rel, []) as (parent, name):
        return _swap(parent, name, old, new)


def _restored(root: int, rel: str, old: tuple[bytes, str] | None, new: tuple[bytes, str] | None) -> bool:
    try:
        return _restore(root, rel, old, new)
    except (OSError, task.TaskError):
        return False


def _apply(e: Export, root: int, journal: Journal) -> None:
    for rel in e.removed:
        _drop(e, root, rel, journal)
    for rel, item in sorted(e.files.items()):
        _put(e, root, rel, item, journal)


def _open_root(dest: Path) -> int:
    try:
        return os.open(dest, os.O_RDONLY | os.O_DIRECTORY)
    except OSError as err:
        raise ExportRefused(f"cannot read the destination {dest}: {err.strerror}") from None


def _same_dir(path: Path, fd: int) -> None:
    try:
        info = os.stat(path, follow_symlinks=False)
    except OSError:
        info = None
    held = os.fstat(fd)
    if info is None or (info.st_dev, info.st_ino) != (held.st_dev, held.st_ino):
        raise Unsafe(f"{path} is not the folder that the export opened; something moved it while the export ran")


def _read_in(root: int, dest: Path, rel: str) -> bytes | None:
    try:
        found = _read_at(root, rel)
    except OSError as err:
        raise ExportRefused(f"cannot read {rel} in {dest}: {err.strerror}") from None
    return None if found is None else found[0]


def _unique(pairs: list) -> dict:
    found: dict = {}
    for key, value in pairs:
        if key in found:
            raise ValueError(f"the key {key!r} repeats")
        found[key] = value
    return found


def _parse_dest(data: bytes, where: str):
    try:
        doc = json.loads(data, object_pairs_hook=_unique)
        app_scan.require_shallow(doc)
        return doc
    except (ValueError, UnicodeDecodeError, RecursionError) as err:
        raise ExportRefused(f"{where} is not valid JSON: {err}") from None


def _owner(value) -> bool:
    return isinstance(value, str) and (value in OWNER_TAGS or bool(app_roles.CLEAN_ID.fullmatch(value)))


def _owner_list(value) -> bool:
    return isinstance(value, list) and bool(value) and all(map(_owner, value))


def _prior_path(rel) -> bool:
    return isinstance(rel, str) and not _bad_path(rel) and (rel in (CAPABILITIES, ASSETS_NEEDED) or not _reserved(rel))


def _digest(value) -> bool:
    return isinstance(value, str) and bool(DIGEST.fullmatch(value))


def _record_row(rel, row) -> bool:
    return (_prior_path(rel) and isinstance(row, dict) and set(row) == ROW_KEYS and _digest(row["sha256"])
            and isinstance(row["mode"], str) and row["mode"] in FILE_MODES and _owner_list(row["owners"]))


def _record_files(data: bytes, where: str) -> dict[str, dict]:
    doc = _parse_dest(data, where)
    files = doc.get("files") if isinstance(doc, dict) else None
    if not isinstance(files, dict):
        raise ExportRefused(f"{where} is not a valid export record: it needs a files map")
    bad = next((rel for rel, row in files.items() if not _record_row(rel, row)), None)
    if bad is not None:
        _refuse_row(where, bad)
    return files


def _refuse_row(where: str, rel) -> None:
    raise ExportRefused(f"{where} is not a valid export record: the row {rel!r} needs a path outside .git and "
                        f"{RECORD_DIR}, and only the fields sha256, mode and owners: a sha256 of 64 lowercase hex "
                        f"digits, the mode {REGULAR} or {EXECUTABLE}, and owners that are clean unit ids, "
                        f"{SCAFFOLD_OWNER} or {GENERATED_OWNER}. {RESTORE}")


def _refuse_cap(where: str, cap: dict, problem: str) -> None:
    raise ExportRefused(f"{where}: the capability {cap['capability_id']} {problem}. The export keeps only metadata "
                        "that an export wrote. Restore the file from the last export commit, and run the export again")


def _cap_ids(cap: dict) -> list[str]:
    bad_ids = [i for i in (cap["capability_id"], *cap["depends_on"]) if not app_roles.CLEAN_ID.fullmatch(i)]
    bad_slots = [s for s in cap["asset_slots"] if not SLOT_ID.fullmatch(s)]
    return bad_ids + bad_slots + ([] if cap.get("clean_id") == cap["capability_id"] else ["clean_id"])


def _cap_evidence(cap: dict, files: dict) -> list[str]:
    return [p for p in cap.get("evidence_files", []) if cap["capability_id"] not in files.get(p, {}).get("owners", [])]


def _check_cap(cap: dict, files: dict, where: str) -> None:
    extra = sorted(set(cap) - CAPABILITY_KEYS)
    if extra:
        _refuse_cap(where, cap, f"has the field(s) {', '.join(extra)}, which no export writes")
    if _cap_ids(cap):
        _refuse_cap(where, cap, f"names {', '.join(_cap_ids(cap))}, which is not a clean id or a clean slot id")
    if _cap_evidence(cap, files):
        _refuse_cap(where, cap, f"names the evidence file {_cap_evidence(cap, files)[0]}, which the export record "
                                "does not give to it")


def _cap_texts(cap: dict) -> list[str]:
    values = [cap.get(key) for key in CAPABILITY_TEXT]
    return [v for value in values for v in (value if isinstance(value, list) else [value]) if isinstance(v, str)]


def _check_wall(t: task.Task, texts: list[str], where: str) -> None:
    found = app_scan.scan_clean_text("\n".join(texts), t)
    if found:
        raise ExportRefused(f"{where} holds text that fails the wall check of task {t.id}: "
                            f"{'; '.join(f'{f.check}: {f.detail}' for f in found)}. Remove the text from the file "
                            "in a commit, and run the export again")


def _listed_caps(data: bytes, where: str) -> list[dict]:
    doc = _parse_dest(data, where)
    errors = schema.validate(doc, state.load_schema(LIST_KIND))
    if errors:
        raise ExportRefused(f"{where} fails {LIST_KIND}.schema.json: {errors[0]}")
    return doc["capabilities"]


def _prior_caps(t: task.Task, data: bytes | None, files: dict, where: str) -> list[dict]:
    caps = [] if data is None else _listed_caps(data, where)
    for cap in caps:
        _check_cap(cap, files, where)
    _check_wall(t, [s for cap in caps for s in _cap_texts(cap)], where)
    return caps


def _dimension(value) -> bool:
    return type(value) is int and value >= 1


def _clean_ids(value) -> bool:
    return isinstance(value, list) and all(isinstance(i, str) and app_roles.CLEAN_ID.fullmatch(i) for i in value)


def _bad_values(row: dict) -> list[str]:
    checks = {"kind": row.get("kind") == row["slot_id"].split("-")[0], "format": isinstance(row.get("format", ""), str),
              "width": _dimension(row.get("width", 1)), "height": _dimension(row.get("height", 1)),
              "status": row.get("status") == "needed", "used_by": _clean_ids(row.get("used_by"))}
    return [key for key, ok in checks.items() if not ok]


def _slot_problem(row) -> str | None:
    if not isinstance(row, dict) or not isinstance(row.get("slot_id"), str) or not SLOT_ID.fullmatch(row["slot_id"]):
        return "a row with no clean slot_id"
    extra = sorted(set(row) - SLOT_KEYS)
    if extra:
        return f"the slot {row['slot_id']} with the field(s) {', '.join(extra)}, which no export writes"
    bad = _bad_values(row)
    return f"the slot {row['slot_id']} with a value of the wrong type in {', '.join(bad)}" if bad else None


def _asset_rows(data: bytes, where: str) -> list:
    doc = _parse_dest(data, where)
    rows = doc.get("assets") if isinstance(doc, dict) else None
    if not isinstance(rows, list):
        raise ExportRefused(f"{where} is not a valid asset checklist: it needs an assets list")
    return rows


def _prior_assets(t: task.Task, data: bytes | None, where: str) -> list[dict]:
    rows = [] if data is None else _asset_rows(data, where)
    problem = next(filter(None, map(_slot_problem, rows)), None)
    if problem:
        raise ExportRefused(f"{where} has {problem}. Restore the file from the last export commit, and run the "
                            "export again")
    _check_wall(t, [str(r.get("format", "")) for r in rows], where)
    return rows


def _generated_in(root: int, dest: Path, files: dict, name: str) -> bytes | None:
    return _read_in(root, dest, name) if name in files else None


def _prior_meta(t: task.Task, root: int, dest: Path, files: dict) -> tuple[list[dict], list[dict]]:
    caps = _prior_caps(t, _generated_in(root, dest, files, CAPABILITIES), files, f"{dest / CAPABILITIES}")
    return caps, _prior_assets(t, _generated_in(root, dest, files, ASSETS_NEEDED), f"{dest / ASSETS_NEEDED}")


def _prior_of(t: task.Task, root: int, dest: Path, data: bytes) -> Prior:
    files = _record_files(data, f"{dest / RECORD}")
    _check_wall(t, list(files), f"{dest / RECORD}")
    return Prior(files, *_prior_meta(t, root, dest, files), _sha(data))


def read_prior(t: task.Task, root: int, dest: Path) -> Prior:
    data = _read_in(root, dest, RECORD)
    return Prior() if data is None else _prior_of(t, root, dest, data)


def _staged_prior(t: task.Task, dest: Path) -> Prior:
    if not dest.is_dir():
        return Prior()
    root = _open_root(dest)
    try:
        return read_prior(t, root, dest)
    finally:
        os.close(root)


def _accepted(e: Export, rel: str) -> set[tuple[str, str]]:
    found = {(_sha(e.files[rel].data), e.files[rel].mode)} if rel in e.files else set()
    row = e.prior.files.get(rel, {})
    prior = (e.prior.record_sha, REGULAR) if rel == RECORD else (row.get("sha256"), row.get("mode"))
    return found | ({prior} if prior[0] and rel in e.tracked else set())


def _change(e: Export, rel: str, found: tuple[bytes, str] | None) -> str | None:
    if found is None:
        return DELETED if rel in e.tracked and rel not in e.removed else None
    if (_sha(found[0]), found[1]) in _accepted(e, rel):
        return None
    return CHANGED if rel in e.tracked else UNTRACKED


def _conflict(e: Export, root: int, rel: str) -> str | None:
    try:
        found = _read_at(root, rel)
    except Unsafe as why:
        return f"{rel} ({why})"
    problem = _change(e, rel, found)
    return f"{rel} ({problem})" if problem else None


def _cleared(rel: str, removed: set[str]) -> bool:
    return any(f in removed for f in _folders(rel)) or any(r.startswith(f"{rel}/") for r in removed)


def check_changed(e: Export, root: int) -> None:
    removed = set(e.removed)
    paths = sorted(p for p in set(e.files) | removed if p in removed or not _cleared(p, removed))
    found = [c for c in (_conflict(e, root, rel) for rel in paths) if c]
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
    root, new = e.t.k / STAGE, e.t.k / NEW_STAGE
    _clear_stage(new)
    _write_all(new / TREE, e.files)
    _clear_stage(root)
    os.rename(new, root)
    return root


def _rows(e: Export) -> list[dict]:
    return [{"path": d, "sha256": _sha(item.data), "mode": item.mode, "from": item.source}
            for d, item in sorted(e.files.items())]


def _held(e: Export, path: str, row: dict) -> tuple[str, str] | None:
    return (row["sha256"], row["mode"]) if e.delivered is None else e.delivered.get(path)


def _retained_rows(e: Export) -> list[dict]:
    held = {p: _held(e, p, row) for p, row in e.kept.items()}
    return [{"path": p, "sha256": h[0], "mode": h[1], "owners": e.kept[p]["owners"]}
            for p, h in sorted(held.items()) if h]


def manifest(e: Export, delivery: dict) -> dict:
    return {"schema_version": 1, "task_id": e.t.id, "staged": str(e.t.k / STAGE / TREE),
            "destination": str(e.dest), "units": [u["unit_id"] for u in e.units], "capabilities": e.caps,
            "files": _rows(e), "retained": _retained_rows(e), "removed": list(e.removed),
            "integration": e.integration, **delivery}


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


def _spawn(dest: Path, args: tuple[str, ...], env: dict | None, **io) -> subprocess.CompletedProcess:
    try:
        return subprocess.run(["git", *GIT_SAFE, *args], cwd=dest, env=_git_env(dest, env), timeout=GIT_TIMEOUT,
                              **io)
    except (OSError, subprocess.TimeoutExpired) as err:
        raise GitFailed(f"git {args[0]} in {dest} did not run: {err}") from None


def _require_ok(dest: Path, args: tuple[str, ...], r: subprocess.CompletedProcess) -> None:
    if r.returncode != 0:
        raise GitFailed(f"git {args[0]} in {dest} exited {r.returncode}: {_text(r.stderr)}")


def git(dest: Path, *args: str, check: bool = True, data: bytes = b"",
        env: dict | None = None) -> subprocess.CompletedProcess:
    r = _spawn(dest, args, env, input=data, capture_output=True)
    if check:
        _require_ok(dest, args, r)
    return r


def _git_into(dest: Path, fd: int, *args: str) -> None:
    _require_ok(dest, args, _spawn(dest, args, None, stdin=subprocess.DEVNULL, stdout=fd, stderr=subprocess.PIPE))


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
    head = _ref(dest, "HEAD")
    if git(dest, "status", "--porcelain", "-z", "--untracked-files=all").stdout:
        raise ExportRefused(f"the destination repository {dest} has uncommitted changes; commit or stash them")
    if head is None and git(dest, "status", "--porcelain", "-z", "--untracked-files=all", "--ignored").stdout:
        raise ExportRefused(f"the destination repository {dest} has no commit and holds ignored files; the first "
                            "export needs an empty work tree. Move the ignored files out")
    return head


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
    rows = [_index_row(p, gone) for p in removed] + [_index_row(p, entry) for p, entry in expected.items()]
    return "".join(rows).encode("utf-8", "surrogateescape")


def _intended_tree(e: Export, base: str | None, expected: dict[str, tuple[str, str]]) -> str:
    with tempfile.TemporaryDirectory(prefix="recreate-index-") as tmp:
        env = {"GIT_INDEX_FILE": str(Path(tmp) / INDEX)}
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


def _base_entries(dest: Path, base: str | None) -> dict[str, tuple[str, str]]:
    return _entries(dest, _tree_of(dest, base) if base else None)


def _wanted(e: Export, base: str | None, expected: dict) -> dict[str, tuple[str, str]]:
    want = {**_base_entries(e.dest, base), **expected}
    for path in e.removed:
        want.pop(path, None)
    return want


def _check_tree(e: Export, base: str | None, tree: str, expected: dict) -> None:
    want = _wanted(e, base, expected)
    got = _entries(e.dest, tree)
    wrong = sorted(p for p in set(want) | set(got) if want.get(p) != got.get(p))
    if wrong:
        raise GitFailed(f"the git tree of the export differs from the verified files at {wrong[0]}")


def _blob_size(out, oid: str) -> int:
    header = out.readline().split()
    if len(header) != 3 or header[0] != oid.encode("ascii"):
        raise GitFailed(f"git cat-file gives no blob for {oid}")
    return int(header[2])


def _hash_next(out, oid: str) -> str:
    digest, left = hashlib.sha256(), _blob_size(out, oid)
    while left:
        chunk = out.read(min(left, 1 << 20))
        if not chunk:
            raise GitFailed(f"git cat-file ends inside the blob {oid}")
        digest.update(chunk)
        left -= len(chunk)
    out.read(1)
    return digest.hexdigest()


def _batch(dest: Path, ids) -> subprocess.Popen:
    try:
        return subprocess.Popen(["git", *GIT_SAFE, "cat-file", "--batch"], cwd=dest, env=_git_env(dest, None),
                                stdin=ids, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    except OSError as err:
        raise GitFailed(f"git cat-file in {dest} did not run: {err}") from None


def _blob_digests(dest: Path, oids: list[str]) -> dict[str, str]:
    with tempfile.TemporaryFile() as ids:
        ids.write("".join(f"{o}\n" for o in oids).encode("ascii"))
        ids.seek(0)
        with _batch(dest, ids) as proc:
            return {oid: _hash_next(proc.stdout, oid) for oid in oids}


def _inherited(e: Export, tree: str) -> dict[str, tuple[str, str]]:
    kept = {p: row for p, row in _entries(e.dest, tree).items() if p not in e.files and row[0] in FILE_MODES}
    digests = _blob_digests(e.dest, sorted({row[1] for row in kept.values()}))
    return {p: (digests[row[1]], row[0]) for p, row in kept.items()}


def check_candidate(e: Export, tree: str) -> None:
    e.delivered = _inherited(e, tree)
    _copied(e, {p: held[0] for p, held in e.delivered.items()})


def _already(e: Export, base: str | None, tree: str, branch: str) -> dict | None:
    if base is not None and _tree_of(e.dest, base) == tree:
        return {"commit": base, "branch": _current_branch(e.dest), "unchanged": True}
    tip = _ref(e.dest, f"refs/heads/{branch}")
    if tip is None:
        return None
    if _tree_of(e.dest, tip) == tree:
        return {"commit": tip, "branch": branch, "unchanged": True}
    raise ExportRefused(f"the destination repository {e.dest} already has the branch {branch}")


def _sizes(dest: Path, oids: list[str]) -> dict[str, int]:
    out = git(dest, "cat-file", "--batch-check", data="".join(f"{o}\n" for o in oids).encode("ascii")).stdout
    return {oid: int(line.split()[2]) for oid, line in zip(oids, out.decode("ascii").splitlines())}


def _check_sizes(dest: Path, files: dict[str, tuple[str, str]]) -> None:
    sizes = _sizes(dest, sorted({row[1] for row in files.values()}))
    big = next((p for p, row in sorted(files.items()) if sizes[row[1]] > CHECK_FILE_LIMIT), None)
    if big is not None:
        raise ExportRefused(f"{big} in the tree that the export commits is larger than {CHECK_FILE_LIMIT} bytes; "
                            "the integration check copies no file that large. Move the file out of the repository")
    if sum(sizes[row[1]] for row in files.values()) > CHECK_TREE_LIMIT:
        raise ExportRefused(f"the tree that the export commits is larger than {CHECK_TREE_LIMIT} bytes; the "
                            "integration check copies no tree that large")


def _copy_blob(dest: Path, parent: int, name: str, entry: tuple[str, str]) -> None:
    fd = os.open(name, NEW_FLAGS, FILE_MODES[entry[0]], dir_fd=parent)
    try:
        _git_into(dest, fd, "cat-file", "blob", entry[1])
        os.fchmod(fd, FILE_MODES[entry[0]])
    finally:
        os.close(fd)


def _copy_entry(dest: Path, root: int, rel: str, entry: tuple[str, str]) -> None:
    with _parent(root, rel, []) as (parent, name):
        if entry[0] == LINK:
            os.symlink(os.fsdecode(git(dest, "cat-file", "blob", entry[1]).stdout), name, dir_fd=parent)
        else:
            _copy_blob(dest, parent, name, entry)


def _copy_all(dest: Path, copied: dict[str, tuple[str, str]], root: Path) -> None:
    root.mkdir(parents=True)
    fd = os.open(root, DIR_FLAGS)
    try:
        for rel, entry in sorted(copied.items()):
            _copy_entry(dest, fd, rel, entry)
    finally:
        os.close(fd)


def _materialize(dest: Path, entries: dict[str, tuple[str, str]], root: Path) -> list[dict]:
    copied = {p: row for p, row in entries.items() if row[0] in COPIED}
    _check_sizes(dest, copied)
    _copy_all(dest, copied, root)
    return [{"path": p, "kind": ENTRY_KINDS.get(row[0], "other")} for p, row in sorted(entries.items())
            if p not in copied]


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
                        f"{failed['exit_code']}) in the exported tree"}
    if not tested:
        return {"status": "not-tested", "runs": _summary(runs),
                "note": "the contract has no test command, so no check tests the exported tree"}
    return {"status": "passed", "runs": _summary(runs), "note": "the contract build and test commands pass"}


def _not_run(note: str) -> dict:
    return {"status": NOT_RUN, "runs": [], "note": note}


def _not_copied(excluded: list[dict]) -> dict:
    names = ", ".join(f"{x['path']} ({x['kind']})" for x in excluded)
    return {"status": "unverified", "runs": [], "excluded": excluded,
            "note": f"the tree that the export commits holds {len(excluded)} entry(ies) that the check cannot copy: "
                    f"{names}. No command ran"}


def _commands(contract: dict, name: str) -> list[list[str]]:
    return contract.get("commands", {}).get(name, [])


def _run_checks(e: Export, root: Path, kind: str) -> list[dict]:
    ex = gate2.Exec(e.t, kind, root, gate2.DEFAULT_TIMEOUT, root, _bundle(e))
    return _run_all(ex, _commands(e.contract, "build") + _commands(e.contract, "test"), str(root.parent))


def _failure_tail(runs: list[dict]) -> str:
    return next((run["output_tail"] for run in runs if run["status"] != gate2.PASS), "")


def _sandbox_check(e: Export, tree: str, kind: str) -> dict:
    with tempfile.TemporaryDirectory(prefix="recreate-export-check-") as tmp:
        root = Path(os.path.realpath(tmp)) / "app"
        excluded = _materialize(e.dest, _entries(e.dest, tree), root)
        if excluded:
            return _not_copied(excluded)
        runs = _run_checks(e, root, kind)
    e.tail = _failure_tail(runs)
    return _judge(runs, bool(_commands(e.contract, "test")))


def _bundle(e: Export) -> dict | None:
    return gate2.load_standin(e.t) if any(map(gate2.is_web, e.specs.values())) else None


def integration(e: Export, tree: str) -> dict:
    kind = runner.sandbox_kind()
    if kind is None:
        return {"status": "unverified", "runs": [], "note": runner.REFUSAL}
    return _sandbox_check(e, tree, kind)


def _printable(value: str) -> str:
    return value if value.isprintable() else ""


def _identity_value(dest: Path, key: str) -> str:
    r = git(dest, "config", "--get", key, check=False)
    return _printable(_text(r.stdout)) if r.returncode == 0 else ""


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


def _head(dest: Path) -> tuple[str, str]:
    r = git(dest, "symbolic-ref", "--quiet", "HEAD", check=False)
    return ("ref", _text(r.stdout)) if r.returncode == 0 else ("oid", _out(dest, "rev-parse", "HEAD"))


def _head_args(head: tuple[str, str]) -> tuple[str, ...]:
    return ("symbolic-ref", "HEAD", head[1]) if head[0] == "ref" else ("update-ref", "--no-deref", "HEAD", head[1])


def _switch(e: Export, journal: Journal, branch: str) -> None:
    old = _head(e.dest)
    git(e.dest, "symbolic-ref", "HEAD", f"refs/heads/{branch}")
    journal.head = old


def _new_index(e: Export, commit: str) -> bytes:
    with tempfile.TemporaryDirectory(prefix="recreate-index-") as tmp:
        env = {"GIT_INDEX_FILE": str(Path(tmp) / INDEX)}
        git(e.dest, "read-tree", commit, env=env)
        git(e.dest, "update-index", "-q", "--refresh", env=env, check=False)
        _require_exact(e, env)
        return (Path(tmp) / INDEX).read_bytes()


def _require_exact(e: Export, env: dict) -> None:
    changed = git(e.dest, "diff-files", "--name-only", "-z", env=env).stdout.split(b"\0")[0]
    if changed:
        raise ExportRefused(f"git in {e.dest} reads {os.fsdecode(changed)} as other bytes than the verified file: "
                            "a .gitattributes rule or a git setting converts it. The export commits only exact "
                            "verified bytes. Change the rule, or move the file in the unit")


def _install(repo: Repo, data: bytes) -> None:
    view = memoryview(data)
    while view:
        view = view[os.write(repo.lock, view):]
    os.fsync(repo.lock)
    os.rename(INDEX_LOCK, INDEX, src_dir_fd=repo.git_dir, dst_dir_fd=repo.git_dir)


def _git_undo(dest: Path, journal: Journal) -> list[str]:
    steps = [("HEAD", _head_args(journal.head))] if journal.head else []
    if journal.ref:
        steps.append((f"refs/heads/{journal.ref}", ("update-ref", "-d", f"refs/heads/{journal.ref}")))
    return [name for name, args in steps if git(dest, *args, check=False).returncode != 0]


def _undo_files(root: int, journal: Journal, earlier: bool) -> list[str]:
    return [rel for rel, old, new in reversed(journal.files)
            if (old is not None) == earlier and not _restored(root, rel, old, new)]


def _rollback(e: Export, root: int, journal: Journal) -> list[str]:
    problems = _undo_files(root, journal, False)
    for folder in reversed(journal.dirs):
        _rmdir(root, folder)
    return problems + _undo_files(root, journal, True) + _git_undo(e.dest, journal)


def _undone(e: Export, err: Exception, journal: Journal, problems: list[str]) -> task.TaskError:
    after = (f"The export could not restore {', '.join(problems)}: check the repository before you run the export "
             "again" if problems else
             "The export restored each file that it changed, the branch and HEAD, and the repository is unchanged")
    if isinstance(err, task.TaskError):
        return type(err)(f"{err}. {after}")
    return ExportRefused(f"cannot write {journal.current} in {e.dest}: {getattr(err, 'strerror', None) or err}. "
                         f"{after}")


def _transaction(e: Export, repo: Repo) -> None:
    journal = Journal()
    try:
        _apply(e, repo.root, journal)
        index = _new_index(e, repo.commit)
        _publish(e, repo.branch, repo.commit)
        journal.ref = repo.branch
        _switch(e, journal, repo.branch)
        _install(repo, index)
    except (OSError, task.TaskError) as err:
        raise _undone(e, err, journal, _rollback(e, repo.root, journal)) from None


@contextmanager
def _git_dir(e: Export, root: int):
    try:
        fd = os.open(".git", DIR_FLAGS, dir_fd=root)
    except OSError as err:
        raise Unsafe(f"{e.dest / '.git'} is not a folder: {err.strerror}") from None
    try:
        _same_dir(e.dest, root)
        _same_dir(e.dest / ".git", fd)
        _pinned(e, fd)
        yield fd
    finally:
        os.close(fd)


def _dir_id(path: Path) -> tuple[int, int]:
    info = os.stat(path, follow_symlinks=False)
    return info.st_dev, info.st_ino


def _pinned(e: Export, fd: int) -> None:
    held = os.fstat(fd)
    if (held.st_dev, held.st_ino) != e.git_id:
        raise Unsafe(f"{e.dest / '.git'} is not the repository that the export checked: something replaced it while "
                     "the export ran")


def _same_head(e: Export, repo: Repo) -> None:
    if _ref(e.dest, "HEAD") != _ref(e.dest, f"{repo.commit}^"):
        raise ExportRefused(f"HEAD of {e.dest} moved while the export ran: a person or a program committed. Run the "
                            "export again")


def _same_index(e: Export, repo: Repo) -> None:
    base = _ref(e.dest, f"{repo.commit}^")
    args =("diff-index", "--cached", "--name-only", "-z", base) if base else ("ls-files", "-z")
    staged = git(e.dest, *args).stdout.split(b"\0")[0]
    if staged:
        raise ExportRefused(f"the index of {e.dest} changed while the export ran: a person or a program staged "
                            f"{os.fsdecode(staged)}. The export keeps the index. Commit or unstage the change, and run "
                            "the export again")


@contextmanager
def _index_lock(e: Export, git_dir: int):
    try:
        fd = os.open(INDEX_LOCK, NEW_FLAGS, 0o644, dir_fd=git_dir)
    except FileExistsError:
        raise ExportRefused(f"{e.dest / '.git' / INDEX_LOCK} exists: a git command uses the repository, or one "
                            "stopped. Remove the file when no git command runs, and run the export again") from None
    held = os.fstat(fd)
    try:
        yield fd
    finally:
        os.close(fd)
        _drop_own_lock(git_dir, held)


def _drop_own_lock(git_dir: int, held: os.stat_result) -> None:
    try:
        found = os.stat(INDEX_LOCK, dir_fd=git_dir, follow_symlinks=False)
    except FileNotFoundError:
        return
    if (found.st_dev, found.st_ino) == (held.st_dev, held.st_ino):
        os.unlink(INDEX_LOCK, dir_fd=git_dir)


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
        raise IntegrationFailed(f"{e.integration['note']}. The output ends: {e.tail[-TAIL:]}")


def _commit(e: Export, root: int, base: str | None, tree: str) -> dict:
    target = (_target_branch(e, base), _commit_tree(e, tree, base))
    with state.transition(e.t):
        _recheck(e)
        with _git_dir(e, root) as git_dir, _index_lock(e, git_dir) as lock:
            repo = Repo(root, git_dir, lock, *target)
            _same_head(e, repo)
            _same_index(e, repo)
            _transaction(e, repo)
    return {"commit": repo.commit, "branch": repo.branch, "unchanged": False}


def deliver(e: Export, root: int, base: str | None) -> dict:
    tree = _build_tree(e, base)
    check_candidate(e, tree)
    done = _already(e, base, tree, _target_branch(e, base))
    if done is not None:
        e.integration = _not_run("the destination already holds this tree")
        return done
    _test_tree(e, tree)
    return _commit(e, root, base, tree)


def task_lock(t: task.Task) -> Path:
    return state.authority_root(t) / TASK_LOCK


def _try_lock(fd: int, busy: str) -> None:
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        raise ExportRefused(f"{busy}; run the export again when it ends") from None


@contextmanager
def _flock(path: Path, busy: str):
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        _try_lock(fd, busy)
        yield
    finally:
        os.close(fd)


@contextmanager
def _held_destination(dest: Path):
    root = _open_root(dest)
    try:
        _try_lock(root, f"another export to {dest} runs now")
        _same_dir(dest, root)
        yield root
    finally:
        os.close(root)


def _start(t: task.Task, dest: Path, pairs: list[tuple[dict, dict]]) -> Export:
    e = Export(t, dest, [unit for unit, _ in pairs], _contract(t))
    collect(e, [record for _, record in pairs])
    e.specs = {u["unit_id"]: _spec(t, u) for u in e.units}
    return e


def _check_current(t: task.Task, decision: dict, units: list[dict]) -> None:
    passes = gate2.Passes(t, app_roles.plan(t, decision)["deps"])
    stale = [u["unit_id"] for u in units if not passes.current(u["unit_id"])]
    if stale:
        raise IntegrityFailure(f"the GATE 2 pass of unit {', '.join(stale)} is not current: a GATE 2 record of the "
                               "unit or of a unit it depends on did not pass or does not match K. Run recreate "
                               "verify again")


def _not_halted(t: task.Task) -> None:
    if app_domain.halted(t):
        raise ExportRefused(f"task {t.id} has an unresolved task-level domain incident; recreate status shows the "
                            "halt")


def _record_digests(t: task.Task, units: list[dict]) -> dict[str, str]:
    return {u["unit_id"]: _checked(t, t.c / "units" / u["unit_id"] / "verify.json").sha256 for u in units}


def select(t: task.Task, decision: dict, dest: Path) -> Export:
    _not_halted(t)
    deps = graph_deps(t)
    e = _start(t, dest, passed_units(t, decision))
    _check_current(t, decision, e.units)
    gate2.toolchain_roots(t)
    e.deps, e.decision, e.verified = deps, decision, _record_digests(t, e.units)
    check_clean(e)
    return e


def _approved_now(e: Export) -> None:
    try:
        decision = gate1.require_gate1_approved(e.t)
    except task.TaskError as err:
        raise ExportRefused(f"GATE 1 of task {e.t.id} does not approve the export now: {err}") from None
    if decision != e.decision:
        raise ExportRefused(f"the GATE 1 decision of task {e.t.id} changed while the export ran; run the export again")


def _same_records(e: Export) -> None:
    changed = sorted(u for u, digest in _record_digests(e.t, e.units).items() if e.verified[u] != digest)
    if changed:
        raise IntegrityFailure(f"the GATE 2 record of unit {', '.join(changed)} changed while the export ran; run "
                               "the export again")


def _recheck(e: Export) -> None:
    _approved_now(e)
    _not_halted(e.t)
    _check_current(e.t, e.decision, e.units)
    _same_records(e)


def _finish(e: Export, prior: Prior) -> None:
    e.prior = prior
    plan(e)
    e.caps = add_generated(e)


def _record(e: Export, delivery: dict) -> dict:
    path = e.t.k / STAGE / MANIFEST
    doc = state.validate(path, manifest(e, delivery), MANIFEST_KIND)
    authority.record(e.t, path, doc)
    return doc


def _staged(e: Export) -> dict:
    _finish(e, _staged_prior(e.t, e.dest))
    stage(e)
    doc = _record(e, {"status": STAGED, "commit": None, "branch": None})
    return {**doc, "unchanged": False, "command": command(e.t, e.dest)}


def _deliver_staged(e: Export, root: int, base: str | None) -> dict:
    try:
        result = deliver(e, root, base)
    except IntegrationFailed:
        _record(e, {"status": FAILED, "commit": None, "branch": None})
        raise
    unchanged = result.pop("unchanged")
    return {**_record(e, {**result, "status": EXPORTED}), "unchanged": unchanged, "command": None}


def _delivered(e: Export, root: int) -> dict:
    base = _open_repo(e.dest)
    e.git_id = _dir_id(e.dest / ".git")
    e.tracked = set(_base_entries(e.dest, base))
    _finish(e, read_prior(e.t, root, e.dest))
    check_changed(e, root)
    stage(e)
    _record(e, {"status": STAGED, "commit": None, "branch": None})
    return _deliver_staged(e, root, base)


def _export(e: Export) -> dict:
    e.integration = _not_run("the export runs the check when it delivers")
    if not writable(e.dest):
        return _staged(e)
    print(f"recreate export: keep exclusive access to {e.dest} while the export runs. No program may hold a "
          "destination file open for writing, and no person may save there: such an edit can be lost while the "
          "export succeeds", file=sys.stderr)
    with _held_destination(e.dest) as root:
        return _delivered(e, root)


def _destination(t: task.Task, decision: dict, raw_dest: str | None) -> Path:
    approved = gate1.check_destination(decision["destination_path"], t)
    if raw_dest is not None and gate1.check_destination(raw_dest, t) != approved:
        raise ExportRefused(f"--dest {raw_dest} differs from the destination_path {approved} of the GATE 1 decision "
                            "in O. The operator decides the destination: decide GATE 1 again with the new "
                            "destination_path, or leave out --dest")
    return approved


def run(t: task.Task, raw_dest: str | None) -> dict:
    with state.transition(t):
        decision = gate1.require_gate1_approved(t)
        e = select(t, decision, _destination(t, decision, raw_dest))
    with _flock(task_lock(t), f"another export of task {t.id} runs now"):
        return _export(e)
