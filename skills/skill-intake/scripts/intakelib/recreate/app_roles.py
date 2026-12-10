from __future__ import annotations

import fcntl
import hashlib
import json
import os
import re
import shlex
import stat
import subprocess
import time
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path

from .. import domain, evidence, schema
from .. import task as tasklib
from ..roles import BAD_RESULT, BRIEF_LEAK, ROLE_ACTIVE, SPAWN_FAILED, SPAWNED, WRONG_MODE, RoleError
from ..task import Task, TaskError, now, write_json
from . import app_audit, app_domain, app_handoff, app_scan, app_triage, authority, gate1, graph, state

ROLES = ("observer", "auditor", "analyst", "sanitizer", "writer", "reviewer")
UNIT_ROLES = ("analyst", "sanitizer", "writer", "reviewer")
NEEDS_UNIT = ("analyst", "sanitizer", "reviewer")
BRIEF_SIDE = {"observer": "contaminated", "auditor": "contaminated", "analyst": "contaminated",
              "sanitizer": "drafts", "writer": "clean", "reviewer": "clean"}
STATUS_SIDE = {**BRIEF_SIDE, "analyst": "drafts"}
ID = re.compile(r"[a-z0-9][a-z0-9-]{0,63}")
CLEAN_ID = re.compile(r"u-[0-9a-f]{12}")
RUNNER_ID = re.compile(r"r-[0-9a-f]{16}")
CONTROLLER_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,63}")
ABSOLUTE = re.compile(r"(?<![\w.])/[^\s\"]+")
LOG = "roles.jsonl"
LOCK = "roles.lock"
HORCH_ENV = "APP_RECREATE_HORCH"
SPAWN_TIMEOUT = 300
READ_LIMIT = app_scan.MAX_ARTIFACT_BYTES
LOG_LIMIT = 64 * READ_LIMIT
ROLE_RESERVE = 64 * 1024
SNAPSHOT_LIMIT = authority.MAX_BYTES
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
STATUS_KEYS = {"role", "status", "outputs", "error"}
ERROR_MAX = 200
REASON_MAX = 2000
REPORTS = {"writer": "report.json", "reviewer": "review.json"}
EXCLUSIVE = os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW
PLACEHOLDER = "unit"
SCAFFOLD = app_domain.SCAFFOLD
STANDIN = app_domain.STANDIN
STANDIN_DRAFT = "D/standin/bundle.json"
CLEAN_ROLES = ("writer", "reviewer")
HTTP_SEAMS = frozenset({"http"})
NO_REPLAY = "none"
STANDIN_BUNDLE = Path("standin") / "bundle.json"
ROLE_FILES = state.SKILLS_ROOT / state.SKILL / "roles"
END_KEPT = ("draft_sha256", "report_sha256", "tree_sha256", "at_ns", "own_sha256", "plan_sha256")
VERIFY = "verify.json"
HASH_BLOCK = 1 << 20
RECORD_READERS = ("analyst", "observer", "auditor")


@dataclass(frozen=True)
class Claim:
    role: str
    unit: str | None = None
    run_id: str | None = None
    fix: bool = False

    @property
    def tag(self) -> str:
        if self.unit:
            return f"unit-{self.unit}"
        return f"run-{self.run_id}" if self.run_id else "task"


def _parts(path: Path, root: Path) -> tuple[str, ...]:
    rel = Path(os.path.relpath(path, root))
    if rel.is_absolute() or not rel.parts or rel.parts[0] in (os.curdir, os.pardir):
        raise app_scan.ArtifactError(f"{path.name} is not inside {root}")
    return rel.parts


def _walk_open(root: Path, parts: tuple[str, ...]) -> int:
    fd = os.open(root, DIR_FLAGS)
    try:
        for part in parts[:-1]:
            folder = os.open(part, DIR_FLAGS, dir_fd=fd)
            os.close(fd)
            fd = folder
        return os.open(parts[-1], app_scan.OPEN_FLAGS, dir_fd=fd)
    finally:
        os.close(fd)


def _open_under(path: Path, root: Path) -> int:
    parts = _parts(path, root)
    try:
        return _walk_open(root, parts)
    except OSError as e:
        raise app_scan.ArtifactError(f"cannot open {path.name} as a plain file under {root} ({e.strerror})") from e


def _read_regular(fd: int, name: str, limit: int) -> bytes:
    with os.fdopen(fd, "rb") as f:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            raise app_scan.ArtifactError(f"{name} is not a regular file")
        return f.read(limit + 1)


def read_plain(path: Path, root: Path, limit: int = READ_LIMIT) -> bytes:
    data = _read_regular(_open_under(path, root), path.name, limit)
    if len(data) > limit:
        raise app_scan.ArtifactError(f"{path.name} is larger than {limit} bytes")
    return data


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _file_digest(path: str) -> str:
    h = hashlib.sha256()
    try:
        with os.fdopen(os.open(path, app_scan.OPEN_FLAGS), "rb") as f:
            for block in iter(lambda: f.read(HASH_BLOCK), b""):
                h.update(block)
    except OSError:
        return "unreadable"
    return h.hexdigest()


def _entry_digest(path: str) -> str:
    return "link:" + sha256(os.readlink(path).encode()) if os.path.islink(path) else _file_digest(path)


def _tree_entries(root: Path):
    for folder, dirs, names in os.walk(root):
        links = [d for d in dirs if os.path.islink(os.path.join(folder, d))]
        yield from (os.path.join(folder, name) for name in names + links)


def entry_ns(t: Task, rel: str) -> int:
    try:
        return (state.authority_root(t) / authority.DIGESTS / f"{rel}{authority.SUFFIX}").stat().st_mtime_ns
    except OSError:
        return 0


def _clean_inputs(t: Task, unit: str) -> list[str]:
    spec = [] if unit == SCAFFOLD else [f"K/handoff/{unit}/spec.json"]
    standin = [f"K/{STANDIN_BUNDLE.as_posix()}"] if _http_unit(t, unit) else []
    return spec + ["K/contract-record.json", *standin]


def _reviewed_ns(t: Task, unit: str) -> int:
    ends = [w.get("at_ns", 0) for w in workers(t) if w.get("unit") == unit and w["role"] == "reviewer"
            and w["state"] == "done"]
    return max(ends, default=0)


def fresh_record(t: Task, unit: str, deps: list[str]) -> bool:
    stamps = [entry_ns(t, rel) for rel in _clean_inputs(t, unit)]
    if 0 in stamps:
        return False
    upstream = [entry_ns(t, f"C/units/{d}/{VERIFY}") for d in deps]
    return entry_ns(t, f"C/units/{unit}/{VERIFY}") > max(stamps + upstream + [_reviewed_ns(t, unit)])


def current_pass(t: Task, unit: str, layer: dict[str, list[str]]) -> bool:
    from . import gate2
    return gate2.Passes(t, layer).current(unit)


def clean_tree(t: Task, unit: str) -> str:
    root = t.k / app_domain.out_prefix(unit)
    rows = sorted([os.path.relpath(p, root), _entry_digest(p)] for p in _tree_entries(root))
    return sha256(json.dumps(rows).encode())


def read_doc(path: Path, root: Path, limit: int = READ_LIMIT):
    try:
        return app_scan.parse_json(read_plain(path, root, limit), path.name)
    except app_scan.ArtifactError:
        return None


def _unit_missing(c: Claim) -> bool:
    return c.role in NEEDS_UNIT and not c.unit


def _unit_unused(c: Claim) -> bool:
    return c.unit is not None and c.role not in UNIT_ROLES


def _run_missing(c: Claim) -> bool:
    return c.role == "observer" and not c.run_id


def _run_unused(c: Claim) -> bool:
    return c.run_id is not None and c.role != "observer"


def _run_reserved(c: Claim) -> bool:
    return bool(c.run_id and RUNNER_ID.fullmatch(c.run_id))


def _fix_unused(c: Claim) -> bool:
    return c.fix and not (c.role == "writer" and c.unit)


def _scaffold_drafted(c: Claim) -> bool:
    return c.unit == SCAFFOLD and c.role not in CLEAN_ROLES


def _standin_not_sanitized(c: Claim) -> bool:
    return c.unit == STANDIN and c.role != "sanitizer"


CLAIM_RULES = (
    (_unit_missing, "the analyst, sanitizer and reviewer need --unit"),
    (_unit_unused, "--unit is for the analyst, sanitizer, writer and reviewer"),
    (_scaffold_drafted, f"unit {SCAFFOLD} has no draft: only the writer and the reviewer take it"),
    (_standin_not_sanitized, f"unit {STANDIN} is the stand-in bundle: only the sanitizer takes it"),
    (_run_missing, "the observer needs --run-id"),
    (_run_unused, "--run-id is for the observer only"),
    (_run_reserved, "--run-id r-<16 hex> is the name of an observe-run folder"),
    (_fix_unused, "--fix is for a writer with --unit only"),
)


def _plain(flag: str, value: str | None) -> None:
    if value is not None and not ID.fullmatch(value):
        raise TaskError(f"{flag} must be a plain id ({ID.pattern}): {evidence.escape(value)}")


def check_claim(c: Claim) -> None:
    if c.role not in ROLES:
        raise TaskError(f"unknown role {c.role!r}; roles: {', '.join(ROLES)}")
    _plain("--unit", c.unit)
    _plain("--run-id", c.run_id)
    broken = next((message for rule, message in CLAIM_RULES if rule(c)), None)
    if broken:
        raise TaskError(broken)


def _graph_doc(t: Task) -> dict:
    body = authority.check(t, t.c / "graph.json")
    listing = authority.check(t, t.c / "capabilities.json")
    try:
        doc = json.loads(body)
    except ValueError as e:
        raise TaskError("refused: C/graph.json is not JSON; run recreate graph again") from e
    if not isinstance(doc, dict) or doc.get("capability_list_sha256") != sha256(listing):
        raise TaskError("refused: C/graph.json is not the graph of the current C/capabilities.json; "
                        "run recreate graph again")
    return doc


def _node_pair(node) -> tuple[str, list[str]] | None:
    if not isinstance(node, dict) or not isinstance(node.get("capability_id"), str):
        return None
    deps = node.get("depends_on")
    return node["capability_id"], [d for d in deps if isinstance(d, str)] if isinstance(deps, list) else []


def _graph_deps(t: Task) -> dict[str, list[str]]:
    units = _graph_doc(t).get("units")
    nodes = units.get("nodes") if isinstance(units, dict) else None
    if not isinstance(nodes, list):
        raise TaskError("refused: C/graph.json has no units.nodes list; run recreate graph again")
    return clean_deps(t, dict(p for p in map(_node_pair, nodes) if p))


def _capability_rows(t: Task) -> list[dict]:
    try:
        doc = json.loads(authority.check(t, t.c / "capabilities.json"))
    except ValueError as e:
        raise TaskError("refused: C/capabilities.json is not JSON; run recreate capabilities again") from e
    rows = doc.get("capabilities") if isinstance(doc, dict) else None
    if not isinstance(rows, list):
        raise TaskError("refused: C/capabilities.json has no capabilities list; run recreate capabilities again")
    return [r for r in rows if isinstance(r, dict) and isinstance(r.get("capability_id"), str)]


def _clean_id(row: dict) -> str | None:
    value = row.get("clean_id")
    return value if isinstance(value, str) and CLEAN_ID.fullmatch(value) else None


def unit_names(t: Task) -> dict[str, str | None]:
    return {r["capability_id"]: _clean_id(r) for r in _capability_rows(t)}


def unit_titles(t: Task) -> dict[str, str]:
    rows = ((_clean_id(r), r.get("title")) for r in _capability_rows(t))
    return {unit: evidence.escape(title) for unit, title in rows if unit and isinstance(title, str)}


def clean_deps(t: Task, known: dict[str, list[str]]) -> dict[str, list[str]]:
    names = unit_names(t)
    return {names.get(cap) or cap: [names.get(d) or d for d in deps] for cap, deps in known.items()}


def capability_of(t: Task, unit: str) -> str | None:
    path = state.authority_root(t) / state.CAPABILITY_IDS
    doc = read_doc(path, path.parent) if os.path.lexists(path) else None
    ids = doc.get("ids") if isinstance(doc, dict) else None
    cap = ids.get(unit) if isinstance(ids, dict) else None
    return cap if isinstance(cap, str) else None


def _reach(unit: str, known: dict[str, list[str]], build: set[str]) -> set[str]:
    seen, work, found = {unit}, list(known.get(unit, [])), set()
    while work:
        node = work.pop()
        if node in seen:
            continue
        seen.add(node)
        if node in build:
            found.add(node)
        else:
            work.extend(known.get(node, []))
    return found


def _unit_ids(names: dict[str, str | None], build: list[str]) -> list[str]:
    nameless = next((c for c in build if not names.get(c)), None)
    if nameless:
        raise TaskError(f"refused: the capability {nameless} marked build has no clean_id in C/capabilities.json; "
                        "run recreate capabilities again, then run recreate triage and decide GATE 1 again")
    units = sorted(names[c] for c in build)
    if len(set(units)) != len(units):
        raise TaskError("refused: 2 capabilities marked build have the same clean_id in C/capabilities.json")
    return units


def build_units(t: Task, decision: dict) -> list[str]:
    build = gate1.groups(decision)["build"]
    reserved = next((u for u in app_domain.RESERVED if u in build), None)
    if reserved:
        raise TaskError(f"the capability id {reserved} is reserved for a recreate unit; "
                        "rename the capability with recreate curate, then decide GATE 1 again")
    return _unit_ids(unit_names(t), build)


def _with_scaffold(build: list[str], layer: dict) -> dict:
    deps = {u: [SCAFFOLD, *sorted(layer["deps"][u])] for u in build}
    return {"units": build, "deps": {SCAFFOLD: [], **deps}, "wave": {SCAFFOLD: 0, **layer["wave"]},
            "waves": [[SCAFFOLD], *layer["waves"]]}


def plan(t: Task, decision: dict) -> dict:
    build = build_units(t, decision)
    if not build:
        return {"units": [], "deps": {}, "wave": {}, "waves": []}
    known = _graph_deps(t)
    edges = {u: _reach(u, known, set(build)) for u in build}
    return _with_scaffold(build, graph.layers(build, edges))


def trusted_doc(t: Task, path: Path):
    try:
        return app_scan.parse_json(authority.check(t, path), path.name)
    except (app_scan.ArtifactError, TaskError):
        return None


def _item_intact(t: Task, item) -> bool:
    if not isinstance(item, dict) or not all(isinstance(item.get(k), str) for k in ("unit_id", "file", "sha256")):
        return False
    try:
        body = authority.check(t, t.k / "handoff" / item["file"])
    except TaskError:
        return False
    return sha256(body) == item["sha256"]


def handed_off(t: Task) -> set[str]:
    package = trusted_doc(t, t.k / "handoff" / "package.json")
    items = package.get("items") if isinstance(package, dict) else None
    return {i["unit_id"] for i in items if _item_intact(t, i)} if isinstance(items, list) else set()


def _recorded(record, raw: bytes, units: list[str], generation: dict) -> bool:
    if not isinstance(record, dict) or not isinstance(record.get("units"), list):
        return False
    same = record.get("sha256") == sha256(raw) and record.get("generation") == generation
    return same and sorted(map(str, record["units"])) == sorted(units)


def contract_state(t: Task, units: list[str]) -> str:
    try:
        raw = read_plain(t.k / "contract.json", t.k)
    except app_scan.ArtifactError:
        return "missing"
    record = trusted_doc(t, t.k / "contract-record.json")
    return "recorded" if _recorded(record, raw, units, app_handoff.generation(t)) else "written"


def _folder(t: Task, side: str, c: Claim, kind: str) -> Path:
    root = t.root(side)
    if c.unit:
        return root / "units" / c.unit / kind
    return root / kind / "runs" / c.run_id if c.run_id else root / kind


def status_file(t: Task, c: Claim, n: int) -> Path:
    return _folder(t, STATUS_SIDE[c.role], c, "status") / f"{c.role}-{n}.json"


def role_file(role: str) -> Path:
    return ROLE_FILES / f"{role}.md"


def _every_reader(*names: str) -> tuple[tuple[str, tuple[str, ...]], ...]:
    return tuple((name, RECORD_READERS) for name in names)


def _package_records() -> tuple[tuple[str, tuple[str, ...]], ...]:
    from . import cmd_apk, cmd_apple_bundle, cmd_electron, cmd_unpack, unpack
    return _every_reader(cmd_unpack.RECORD, f"quarantine/{unpack.KEEP}", cmd_apk.RECORD, cmd_apple_bundle.RECORD,
                         cmd_electron.RECORD)


def _compiled_records() -> tuple[tuple[str, tuple[str, ...]], ...]:
    from . import cmd_binary, cmd_dotnet
    return _every_reader(cmd_dotnet.RECORD, cmd_binary.RECORD)


def _code_records() -> tuple[tuple[str, tuple[str, ...]], ...]:
    from . import cmd_app_graph, cmd_endpoints, cmd_flow, cmd_unbundle
    return _every_reader(cmd_flow.FLOW, cmd_app_graph.RECORD, cmd_endpoints.RECORD, cmd_unbundle.FOLDER)


def _curated_records() -> tuple[tuple[str, tuple[str, ...]], ...]:
    from . import cmd_contracts, cmd_routes, cmd_trace, contracts
    return (*_every_reader(cmd_routes.RECORD, cmd_contracts.RECORD), (cmd_trace.RECORD, ("analyst", "auditor")),
            *((name, ("analyst",)) for name in (cmd_trace.EDITS, cmd_routes.EDITS, contracts.EDITS_FILE)))


def _comparison_records() -> tuple[tuple[str, tuple[str, ...]], ...]:
    from . import cmd_compare_bundle, cmd_observe_compare, cmd_runtime_reconcile, compare_versions, scenario_compare
    from . import standin_probe
    return _every_reader(cmd_compare_bundle.RECORD, compare_versions.OWN, cmd_runtime_reconcile.RECORD,
                         cmd_observe_compare.FOLDER, scenario_compare.FOLDER, standin_probe.RECORD_REL)


def _evidence_records() -> tuple[tuple[str, tuple[str, ...]], ...]:
    from . import cmd_obligations, cmd_unknowns, evidence
    return ((evidence.RECORD, ("observer", "auditor")), (cmd_obligations.RECORD, ("analyst", "observer")),
            (cmd_unknowns.LEDGER, RECORD_READERS))


def _run_records() -> tuple[tuple[str, tuple[str, ...]], ...]:
    from . import capture_import, evidence, web_listeners, web_record
    names = (web_listeners.RECORD, web_record.RECORD, web_record.CAPTURE, capture_import.RECORD,
             evidence.RECORDS["scenario"], "a11y", evidence.RECORDS["run"])
    return tuple((f"runs/*/{name}", ("auditor",)) for name in names)


def _records_of(t: Task, role: str) -> list[Path]:
    rows = (*_package_records(), *_compiled_records(), *_code_records(), *_curated_records(), *_comparison_records(),
            *_evidence_records(), *_run_records())
    return [t.c / rel for rel, roles in rows if role in roles]


def _observer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    runs = t.c / "runs"
    return ([t.c / "quarantine" / "src", t.c / "inventory.json", t.c / "capabilities.json", runs,
             *_records_of(t, c.role)], [runs / f"{c.run_id}.json", runs / c.run_id])


def _auditor_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    sweep = t.c / "sweep"
    return ([t.c / "quarantine" / "src", sweep, t.c / "inventory.json", *_records_of(t, c.role)],
            [sweep / "audit.jsonl", sweep / "opaque"])


def _analyst_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    reads = [t.c / "quarantine" / "src", t.c / "inventory.json", t.c / "capabilities.json", t.c / "graph.json",
             t.c / app_handoff.SLOT_MAP, t.c / "sweep", t.c / "runs", t.d / "drafts" / c.unit,
             *_records_of(t, c.role), t.d / STANDIN_BUNDLE]
    return reads, [t.d / "drafts" / c.unit]


def _sanitizer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    folder = t.d / "standin" if c.unit == STANDIN else t.d / "drafts" / c.unit
    return [folder], [folder]


def _replay_seam(seam) -> bool:
    return isinstance(seam, dict) and seam.get("kind") in HTTP_SEAMS and seam.get("replay") != NO_REPLAY


def replayed(spec) -> bool:
    seams = spec.get("test_seams") if isinstance(spec, dict) else None
    return isinstance(seams, list) and any(_replay_seam(s) for s in seams)


def _http_unit(t: Task, unit: str) -> bool:
    return replayed(trusted_doc(t, t.k / "handoff" / unit / "spec.json"))


def standin_published(t: Task) -> bool:
    from . import gate2
    return gate2.load_standin(t) is not None


def _clean_reads(t: Task, c: Claim, deps: list[str]) -> list[Path]:
    upstream = [t.k / "units" / d / "out" for d in deps if d != SCAFFOLD]
    standin = [t.k / STANDIN_BUNDLE] if _http_unit(t, c.unit) else []
    return [t.k / "handoff" / c.unit, t.k / "context.json", t.k / "contract.json", t.k / "out", *upstream, *standin]


def _scaffold_reads(t: Task) -> list[Path]:
    return [t.k / "context.json", t.k / "contract.json"]


def _scaffold_writer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    unit = t.k / "units" / SCAFFOLD
    fixes = [unit / "fixes.json"] if c.fix else []
    return _scaffold_reads(t) + fixes, [t.k / "out", unit / "report.json"]


def _scaffold_reviewer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    unit = t.k / "units" / SCAFFOLD
    return _scaffold_reads(t) + [t.k / "out", unit / "report.json"], [unit / "review.json"]


def _writer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    if c.unit is None:
        return [t.k / "handoff", t.k / "context.json"], [t.k / "contract.json"]
    unit = t.k / "units" / c.unit
    fixes = [unit / "fixes.json"] if c.fix else []
    return _clean_reads(t, c, deps) + fixes, [unit / "out", unit / "report.json"]


def _reviewer_paths(t: Task, c: Claim, deps: list[str]) -> tuple[list[Path], list[Path]]:
    unit = t.k / "units" / c.unit
    return _clean_reads(t, c, deps) + [unit / "out", unit / "report.json"], [unit / "out", unit / "review.json"]


PATHS = {"observer": _observer_paths, "auditor": _auditor_paths, "analyst": _analyst_paths,
         "sanitizer": _sanitizer_paths, "writer": _writer_paths, "reviewer": _reviewer_paths}
SCAFFOLD_PATHS = {"writer": _scaffold_writer_paths, "reviewer": _scaffold_reviewer_paths}


def _paths_of(c: Claim):
    return SCAFFOLD_PATHS[c.role] if c.unit == SCAFFOLD else PATHS[c.role]


def _observer_section(t: Task, c: Claim) -> list[str]:
    plan_path = t.c / "runs" / f"{c.run_id}.json"
    return ["## Observation mode", "", "Mode: brokered. You run nothing: no program, no script, no observe-run.",
            f"Write 1 observation plan as JSON to {plan_path}.",
            "Its keys: argv (required, a list of strings), timeout_seconds, max_output_bytes, loopback_ports, workdir.",
            "The operator runs the plan outside the fleet sandboxes with this command:", "",
            f"    recreate observe-run --task {shlex.quote(str(t.c))} --plan {shlex.quote(str(plan_path))} "
            "--plan-sha256 <the plan_sha256 that recreate next prints>", ""]


def _asset_section(t: Task, c: Claim) -> list[str]:
    mapping = app_handoff.asset_slots(t)[0]
    rows = sorted((source, clean) for clean, source in mapping.items())
    return ["## Asset slots", "", f"{t.c / app_handoff.SLOT_MAP} maps each clean slot id to its source slot.",
            "In asset_refs of the spec, name each asset by its clean slot id only. Each source slot is data:", "",
            *[f"- {json.dumps(source, ensure_ascii=True)} -> {clean}" for source, clean in rows], ""]


def _capability_section(t: Task, c: Claim) -> list[str]:
    cap = capability_of(t, c.unit)
    layer = app_handoff.plan(t, gate1.require_gate1_approved(t))
    return ["## Capability", "", f"Unit {c.unit} is the clean id of the capability {json.dumps(cap, ensure_ascii=True)} "
            "in C/capabilities.json.", f'Set "unit_id" and "capability_id" of the spec to "{c.unit}".',
            f'Set "depends_on" to {json.dumps(layer["deps"][c.unit])} and "wave" to {layer["wave"][c.unit]}.',
            "Write the capability id in no file and no folder name of D.", ""]


def _analyst_section(t: Task, c: Claim) -> list[str]:
    return _capability_section(t, c) + _asset_section(t, c)


def _report_section(t: Task, c: Claim) -> list[str]:
    report = t.k / "units" / c.unit / REPORTS[c.role]
    lines = ["## Report", "", f"Write {report} as JSON that fits unit-report.schema.json of app-recreate.",
             f'Set "role" to "{c.role}" and "unit" to "{c.unit}".',
             "List each file you changed in changed_files, relative to the clean side, as "
             f"{app_domain.out_prefix(c.unit)}<file>."]
    if c.role == "reviewer":
        lines.append('Set "verdict" to "pass" only when every item in "verdicts" is "pass".')
    return lines + [""]


def _fix_section(t: Task, c: Claim) -> list[str]:
    if not c.fix:
        return []
    return ["## Fix list", "", f"- {t.k / 'units' / c.unit / 'fixes.json'}", "",
            "Rewrite only the lines that the fix list names, in new words, and keep the behavior.",
            "Change no other line.", ""]


def _contract_section(t: Task, c: Claim) -> list[str]:
    return ["## Contract", "", f"Write the shared contract to {t.k / 'contract.json'}.",
            "It names every handed-off unit in exactly 1 module, in fresh internal names.", ""]


def _scaffold_section(t: Task, c: Claim) -> list[str]:
    if c.unit != SCAFFOLD:
        return []
    return ["## Scaffold", "", f"Unit {SCAFFOLD} is the shared clean scaffold in {t.k / 'out'}.",
            "It holds the project manifest and the entry file of the internal app that the contract names.",
            "Only the scaffold writer writes it. Each other unit reads it and does not change it.",
            f'Set "spec_id" in the report to "spec-{SCAFFOLD}".', ""]


def _standin_section(t: Task, c: Claim) -> list[str]:
    if c.unit == SCAFFOLD or not _http_unit(t, c.unit):
        return []
    return ["## Stand-in backend", "", "Your unit has an http test seam. Run each test command of the unit like this:",
            "", f"    recreate standin test --bundle {shlex.quote(str(t.k / STANDIN_BUNDLE))} -- <test command>", "",
            "It serves the bundle on 127.0.0.1 and gives the test command RECREATE_STANDIN_URL.",
            "It stops the server when the test command ends, and exits with the exit code of the test command.", ""]


def _unit_clean_section(t: Task, c: Claim) -> list[str]:
    return _scaffold_section(t, c) + _report_section(t, c) + _standin_section(t, c) + _fix_section(t, c)


def _clean_section(t: Task, c: Claim) -> list[str]:
    return _unit_clean_section(t, c) if c.unit else _contract_section(t, c)


def _no_section(t: Task, c: Claim) -> list[str]:
    return []


SECTIONS = {"observer": _observer_section, "analyst": _analyst_section, "writer": _clean_section,
            "reviewer": _unit_clean_section}


def _header(t: Task, c: Claim, stem: str, controller: str | None) -> list[str]:
    lines = [f"# Brief {stem}", "", f"- Role: {c.role}", f"- Role file: {role_file(c.role)}", f"- Task: {t.id}",
             f"- Controller: {controller or 'none (plain session)'}"]
    lines += [f"- Unit: {c.unit}"] if c.unit else []
    lines += [f"- Run: {c.run_id}"] if c.run_id else []
    return lines + ["", f"Follow the {c.role} role file of the app-recreate skill. Do only what this brief says."]


def _path_lines(t: Task, c: Claim, deps: list[str], status: Path) -> list[str]:
    reads, writes = _paths_of(c)(t, c, deps)
    lines = ["", "## Read only these paths", ""] + [f"- {p}" for p in reads]
    return lines + ["", "## Write only these paths", ""] + [f"- {p}" for p in writes] + [f"- {status}", ""]


def _status_lines(role: str, status: Path) -> list[str]:
    return ["## Status file", "", f"- {status}", "",
            'Write it as JSON with exactly these keys: "role" ("' + role + '"), "status" ("ok" or "error"),'
            ' "outputs" (a list of the absolute paths you wrote), "error" (null, or 1 line).',
            "Put no source text in it.", "", "## When you finish", ""]


def _finish(role: str, status: Path, controller: str | None) -> list[str]:
    if not controller:
        return ["1. Write the status file.", "2. Stop. The controller reads the status file."]
    return ["1. Write the status file.", "2. Inside a ledger run, run horch ledger progress after each step.",
            f'3. Run: horch tell {controller} "[<your role>] DONE: {status}"',
            f'4. Run: horch done "{role} <status> {status}"']


def render(t: Task, c: Claim, n: int, deps: list[str], controller: str | None) -> str:
    status = status_file(t, c, n)
    section = SECTIONS.get(c.role, _no_section)(t, c)
    return "\n".join(_header(t, c, status.stem, controller) + _path_lines(t, c, deps, status) + section
                     + _status_lines(c.role, status) + _finish(c.role, status, controller)) + "\n"


def _outside_k(t: Task, text: str, role: str) -> list[str]:
    quoted_root = "'" + str(t.k).replace("'", "'\"'\"'")
    rest = text.replace(str(role_file(role)), "ROLE").replace(quoted_root, "'K")
    rest = re.sub(re.escape(str(t.k)) + r"(?=[/\s\"']|$)", "K", rest)
    return [f"names a path outside K: {evidence.escape(p)}" for p in ABSOLUTE.findall(rest)]


def leaks(t: Task, text: str, template: str, role: str) -> list[str]:
    own = set(re.findall(r"[A-Za-z0-9_]+", template))
    found = app_scan.scan_clean_text(text.replace(f"- Role file: {role_file(role)}\n", "\n", 1), t, own)
    return _outside_k(t, text, role) + [f"{f.check}: {evidence.escape(f.detail)}" for f in found
                                        if f.severity == "block"]


def _controller() -> str | None:
    name = os.environ.get("HORCH_ROLE") if tasklib.fleet_mode() else None
    if name is not None and not CONTROLLER_NAME.fullmatch(name):
        raise TaskError(f"HORCH_ROLE must be a plain name: {evidence.escape(name)}")
    return name


def _next_number(folder: Path, role: str) -> int:
    names = os.listdir(folder) if folder.is_dir() else []
    used = [int(m.group(1)) for name in names if (m := re.fullmatch(rf"{role}-(\d+)\.md", name))]
    return max(used, default=0) + 1


def audit_digest(t: Task) -> str | None:
    try:
        return app_audit.digest(t.c)
    except (app_audit.AuditError, OSError):
        return "unreadable"


def packet_audit(t: Task) -> str | None:
    packet = trusted_doc(t, t.c / app_triage.PACKET)
    audit = packet.get("audit") if isinstance(packet, dict) else None
    return audit.get("sha256") if isinstance(audit, dict) else None


def _approved_unit(t: Task, c: Claim) -> dict:
    decision = gate1.require_gate1_approved(t)
    if audit_digest(t) != packet_audit(t):
        raise TaskError(f"refused: C/{app_audit.LOG} changed after the GATE 1 packet; the approval does not "
                        "cover the new audit entries")
    build_units(t, decision)
    if c.unit not in (None, *app_domain.RESERVED) and not _built_unit(t, decision, c.unit):
        raise TaskError(f"unit {c.unit} is not the clean id of a capability marked build at GATE 1; "
                        "recreate status names each unit by its clean id")
    return decision


def _built_unit(t: Task, decision: dict, unit: str) -> bool:
    cap = capability_of(t, unit)
    built = cap is not None and decision["capabilities"].get(cap) == "build"
    return built and unit_names(t).get(cap) == unit


def _fixes_doc(t: Task, unit: str) -> dict | None:
    doc = trusted_doc(t, t.k / "units" / unit / "fixes.json")
    valid = isinstance(doc, dict) and not schema.validate(doc, state.load_schema("unit-fixes"))
    return doc if valid and doc["unit"] == unit and doc["fixes"] else None


def _line_range(lines) -> bool:
    numbers = isinstance(lines, list) and len(lines) == 2 and all(type(n) is int for n in lines)
    return numbers and lines[0] <= lines[1]


def _bad_fix(entry: dict, unit: str) -> bool:
    return not app_domain.contained(entry["file"], app_domain.out_prefix(unit)) or not _line_range(entry["lines"])


def _unit_fixes(t: Task, c: Claim) -> None:
    doc = _fixes_doc(t, c.unit)
    if doc is None:
        raise TaskError(f"--fix needs a valid, non-empty K/units/{c.unit}/fixes.json for this unit")
    if any(_bad_fix(e, c.unit) for e in doc["fixes"]):
        raise TaskError(f"--fix: K/units/{c.unit}/fixes.json names a file outside the unit or a bad range")


def _context(t: Task) -> None:
    try:
        authority.check(t, t.k / "context.json")
    except TaskError as e:
        raise TaskError(f"refused: K/context.json is missing or changed after recreate handoff ({e}); "
                        "run recreate handoff again") from e


def _ready_contract(t: Task, c: Claim, units: list[str], deps: list[str]) -> None:
    if not handed_off(t):
        raise TaskError("the contract writer needs a handed-off unit; run recreate handoff first")
    refused = app_handoff.generation(t).get("refused")
    if refused:
        raise TaskError(f"refused: the handoff generation is refused ({refused}); run recreate handoff again")
    _context(t)


def _waiting(t: Task, deps: list[str]) -> list[str]:
    from . import gate2
    passes = gate2.Passes(t, plan(t, gate1.require_gate1_approved(t))["deps"])
    return [d for d in deps if not passes.current(d)]


def _upstream(t: Task, unit: str, deps: list[str]) -> None:
    waiting = _waiting(t, deps)
    if waiting:
        raise TaskError(f"refused: upstream unit {', '.join(waiting)} has not passed GATE 2, or its GATE 2 "
                        f"record is older than its inputs; unit {unit} waits for it")


def _standin_ready(t: Task, unit: str) -> None:
    if unit != SCAFFOLD and _http_unit(t, unit) and not standin_published(t):
        raise TaskError(f"refused: unit {unit} replays its http seam and K/standin/bundle.json is not published; "
                        "run recreate standin build and recreate standin publish first")


def _ready_unit(t: Task, c: Claim, units: list[str], deps: list[str]) -> None:
    _upstream(t, c.unit, deps)
    if c.unit != SCAFFOLD and c.unit not in handed_off(t):
        raise TaskError(f"unit {c.unit} is not handed off; run recreate handoff first")
    if contract_state(t, units) != "recorded":
        raise TaskError("K/contract.json is not recorded for every build unit, or it changed after recreate contract "
                        "recorded it; run recreate contract first")
    _context(t)
    _standin_ready(t, c.unit)


def _ready(t: Task, c: Claim, decision: dict | None, deps: list[str]) -> None:
    if decision is not None and BRIEF_SIDE[c.role] == "clean":
        check = _ready_unit if c.unit else _ready_contract
        check(t, c, build_units(t, decision), deps)


@dataclass(frozen=True)
class Brief:
    claim: Claim
    path: Path
    number: int
    text: str

    @property
    def id(self) -> str:
        return f"{self.claim.role}-{self.number}@{self.claim.tag}"


def _not_halted(t: Task, c: Claim) -> None:
    if app_domain.halted(t):
        raise TaskError(f"refused: task {t.id} has an unresolved task-level domain incident in "
                        "C/contaminated/incidents/; recreate status shows the halt")
    if c.unit and app_domain.unit_incident(t, c.unit):
        raise TaskError(f"refused: unit {c.unit} has a domain incident in C/units/{c.unit}/incidents/")


def _not_decided(t: Task, c: Claim) -> None:
    if c.role == "auditor" and os.path.lexists(gate1.decision_path(t)):
        raise TaskError("refused: the operator root holds a GATE 1 decision; an auditor starts only before it")


def _scanned(t: Task, c: Claim) -> None:
    if c.role == "sanitizer" and c.unit != STANDIN and not app_scan.draft_scan_passed(t, c.unit):
        raise TaskError(f"refused: a file in D/drafts/{c.unit}/ has no passed scan of its current bytes; "
                        "run recreate scan first")


def _admit(t: Task, c: Claim) -> dict | None:
    check_claim(c)
    _not_halted(t, c)
    _not_decided(t, c)
    _scanned(t, c)
    decision = _approved_unit(t, c) if c.role not in ("observer", "auditor") else None
    if c.fix:
        _unit_fixes(t, c)
    return decision


def _deps(t: Task, c: Claim, decision: dict | None) -> list[str]:
    return plan(t, decision)["deps"].get(c.unit, []) if decision and c.unit else []


def _draft_brief(t: Task, c: Claim, deps: list[str], controller: str | None) -> Brief:
    folder = _folder(t, BRIEF_SIDE[c.role], c, "briefs")
    n = _next_number(folder, c.role)
    return Brief(c, folder / f"{c.role}-{n}.md", n, render(t, c, n, deps, controller))


def _guard_clean(t: Task, b: Brief, controller: str | None) -> None:
    c = b.claim
    if BRIEF_SIDE[c.role] != "clean":
        return
    neutral = Claim(c.role, c.unit if c.unit in (None, SCAFFOLD) else PLACEHOLDER, None, c.fix)
    problems = leaks(t, b.text, render(t, neutral, b.number, [], controller), c.role)
    if problems:
        raise RoleError(BRIEF_LEAK, "the clean brief failed the leakage checks: " + "; ".join(problems))


def compose(t: Task, c: Claim) -> Brief:
    decision = _admit(t, c)
    controller = _controller()
    deps = _deps(t, c, decision)
    b = _draft_brief(t, c, deps, controller)
    _guard_clean(t, b, controller)
    _ready(t, c, decision, deps)
    return b


def _safe_folder(t: Task, folder: Path, side: str) -> None:
    root = t.root(side)
    current = root
    for part in folder.relative_to(root).parts:
        current = current / part
        if current.is_symlink() or (current.exists() and not current.is_dir()):
            raise TaskError(f"refused: {current} is not a plain folder")
        current.mkdir(mode=0o700, exist_ok=True)


def publish(t: Task, b: Brief) -> None:
    _safe_folder(t, b.path.parent, BRIEF_SIDE[b.claim.role])
    if b.claim.role == "analyst":
        app_handoff.write_slot_map(t)
    try:
        fd = os.open(b.path, EXCLUSIVE, 0o600)
    except OSError as e:
        raise TaskError(f"refused: cannot create the brief {b.path} ({e.strerror})") from e
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.write(b.text)


@contextmanager
def locked(t: Task):
    fd = os.open(state.private_root(state.authority_root(t)) / LOCK, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def brief(t: Task, c: Claim) -> dict:
    with state.transition(t), locked(t):
        b = compose(t, c)
        publish(t, b)
    return {"brief": str(b.path), "status_file": str(status_file(t, c, b.number))}


def _record_line(ln) -> bool:
    if not isinstance(ln, dict) or not isinstance(ln.get("id"), str):
        return False
    return ln.get("kind") != "start" or (ln.get("role") in ROLES and isinstance(ln.get("status_file"), str))


def _parse_log(text: str) -> list[dict]:
    lines = [json.loads(ln) for ln in text.splitlines() if ln.strip()]
    if not all(_record_line(ln) for ln in lines):
        raise ValueError("a line is not a role record")
    return lines


def log_path(t: Task) -> Path:
    return state.authority_root(t) / LOG


def _log_lines(t: Task) -> list[dict]:
    path = log_path(t)
    if not path.exists():
        return []
    try:
        return _parse_log(read_plain(path, path.parent, LOG_LIMIT).decode("utf-8"))
    except (app_scan.ArtifactError, ValueError, RecursionError) as e:
        raise TaskError(f"refused: {LOG} is not a valid role log: {evidence.escape(str(e))}") from e


def append_line(t: Task, line: dict) -> None:
    data = (json.dumps(line, ensure_ascii=True) + "\n").encode("utf-8")
    fd = os.open(log_path(t), os.O_WRONLY | os.O_APPEND | os.O_CREAT | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "ab") as f:
        if os.fstat(fd).st_size + len(data) > LOG_LIMIT:
            raise TaskError(f"refused: {LOG} would pass its read limit of {LOG_LIMIT} bytes")
        f.write(data)


def _require_room(t: Task) -> None:
    path = log_path(t)
    size = path.stat().st_size if path.exists() else 0
    running = sum(1 for w in workers(t) if w["state"] == "running")
    if size + (running + 1) * ROLE_RESERVE > LOG_LIMIT:
        raise TaskError(f"refused: {LOG} has no room for 1 more role and the end records of {running} active "
                        f"role(s); its limit is {LOG_LIMIT} bytes, and this task cannot start more roles")


def ends_path(t: Task, worker_id: str) -> Path:
    return state.authority_root(t) / "ends" / f"{worker_id}.json"


def own_digests(t: Task, worker_id: str) -> dict:
    path = ends_path(t, worker_id)
    doc = read_doc(path, state.authority_root(t), SNAPSHOT_LIMIT) if os.path.lexists(path) else None
    own = doc.get("own_sha256") if isinstance(doc, dict) else None
    return own if isinstance(own, dict) else {}


@dataclass(frozen=True)
class Log:
    ends: dict[str, tuple[int, dict]]
    panes: dict[str, str | None]

    @classmethod
    def of(cls, lines: list[dict]) -> Log:
        ends = {ln["id"]: (i, ln) for i, ln in enumerate(lines) if ln.get("kind") == "end"}
        return cls(ends, {ln["id"]: ln.get("worker") for ln in lines if ln.get("kind") == "worker"})

    def worker(self, i: int, start: dict) -> dict:
        end_at, end = self.ends.get(start["id"], (None, {}))
        kept = {k: end[k] for k in END_KEPT if k in end}
        pane = self.panes.get(start["id"], start.get("worker"))
        return {**start, "worker": pane, "state": end.get("state", "running"), **kept, "started_at": i,
                "ended_at": end_at}


def workers(t: Task) -> list[dict]:
    lines = _log_lines(t)
    log = Log.of(lines)
    return [log.worker(i, ln) for i, ln in enumerate(lines) if ln.get("kind") == "start"]


def _contract_clash(w: dict, c: Claim) -> bool:
    clean = ("writer", "reviewer")
    contract = (c.role == "writer" and c.unit is None) or (w["role"] == "writer" and w.get("unit") is None)
    return contract and w["role"] in clean and c.role in clean


def _same_scope(w: dict, c: Claim) -> bool:
    if c.unit or w.get("unit"):
        return w.get("unit") == c.unit
    return w["role"] == c.role and w.get("run_id") == c.run_id


def _scaffold_writer(role: str, unit: str | None) -> bool:
    return role == "writer" and unit == SCAFFOLD


def _capability_clean(role: str, unit: str | None) -> bool:
    return role in CLEAN_ROLES and unit not in (None, SCAFFOLD)


def _scaffold_clash(w: dict, c: Claim) -> bool:
    a, b = (w["role"], w.get("unit")), (c.role, c.unit)
    return (_scaffold_writer(*a) and _capability_clean(*b)) or (_scaffold_writer(*b) and _capability_clean(*a))


CLASHES = (_contract_clash, _scaffold_clash, _same_scope)


def _conflicts(w: dict, c: Claim) -> bool:
    return w["state"] == "running" and any(clash(w, c) for clash in CLASHES)


def _layer(t: Task, c: Claim) -> dict[str, list[str]]:
    if not _capability_clean(c.role, c.unit):
        return {}
    try:
        return plan(t, gate1.require_gate1_approved(t))["deps"]
    except TaskError:
        return {}


def _linked(w: dict, c: Claim, layer: dict[str, list[str]]) -> bool:
    unit = w.get("unit")
    if w["state"] != "running" or not _capability_clean(w["role"], unit):
        return False
    return unit in layer.get(c.unit, []) or c.unit in layer.get(unit, [])


def require_free(t: Task, c: Claim) -> None:
    layer = _layer(t, c)
    busy = next((w for w in workers(t) if _conflicts(w, c) or _linked(w, c, layer)), None)
    if busy:
        raise RoleError(ROLE_ACTIVE, f"refused: {busy['role']} {busy['id']} ({busy.get('worker')}) is active on "
                                     f"the same scope and has no role-result yet")


def snapshot_path(t: Task, worker_id: str) -> Path:
    return state.authority_root(t) / "snapshots" / f"{worker_id}.json"


def horch_argv(role: str, brief_path: Path) -> list[str]:
    binary = os.environ.get(HORCH_ENV) or tasklib.horch_bin()
    return [binary, "spawn", f"intake-{role}", "--exact", f"Read and follow {brief_path} exactly."]


def _run_spawn(role: str, brief_path: Path) -> str | None:
    try:
        r = subprocess.run(horch_argv(role, brief_path), stdin=subprocess.DEVNULL, capture_output=True, text=True,
                           timeout=SPAWN_TIMEOUT)
    except (OSError, subprocess.TimeoutExpired) as e:
        raise RoleError(SPAWN_FAILED, f"horch spawn failed: {evidence.escape(str(e))}") from e
    if r.returncode != 0:
        raise RoleError(SPAWN_FAILED, f"horch spawn exited {r.returncode}: {evidence.escape(r.stderr.strip())}")
    m = SPAWNED.search(r.stderr + "\n" + r.stdout)
    return m.group(1) if m else None


def trusted_sha(t: Task, path: Path) -> str | None:
    try:
        return authority.trusted(t, path).sha256
    except TaskError:
        return None


def _spec_item(t: Task, unit: str) -> str | None:
    package = trusted_doc(t, t.k / "handoff" / "package.json")
    items = package.get("items") if isinstance(package, dict) else None
    found = [i["sha256"] for i in items if _item_intact(t, i) and i["unit_id"] == unit] if isinstance(items, list) else []
    return found[0] if len(found) == 1 else None


def _review_deps(t: Task, unit: str) -> list[str]:
    try:
        return plan(t, gate1.require_gate1_approved(t))["deps"].get(unit, [])
    except TaskError:
        return []


def _standin_sha(t: Task, unit: str) -> str | None:
    from . import standin
    return trusted_sha(t, standin.publish_path(t)) if unit != SCAFFOLD and _http_unit(t, unit) else None


def _read_trees(t: Task, unit: str) -> dict:
    return {"trees": {d: clean_tree(t, d) for d in _review_deps(t, unit)}, "standin_sha256": _standin_sha(t, unit)}


def review_inputs(t: Task, unit: str) -> dict:
    return {"spec_sha256": _spec_item(t, unit), "contract_sha256": trusted_sha(t, t.k / "contract-record.json"),
            **_read_trees(t, unit)}


def current_review(t: Task, unit: str) -> dict | None:
    ended = [w for w in workers(t) if w.get("unit") == unit and w["role"] == "reviewer" and w["state"] != "running"]
    last = max(ended, key=lambda w: w["ended_at"], default=None)
    return last if last is not None and last["state"] == "done" else None


def review_bound(t: Task, unit: str, data: bytes | None) -> bool:
    last = current_review(t, unit)
    if last is None or data is None or last.get("report_sha256") != sha256(data):
        return False
    return last.get("tree_sha256") == clean_tree(t, unit) and last.get("inputs") == review_inputs(t, unit)


def _start_inputs(t: Task, c: Claim) -> dict:
    return {"inputs": review_inputs(t, c.unit)} if c.role == "reviewer" else {}


def _start_line(t: Task, b: Brief, worker: str | None) -> dict:
    c = b.claim
    return {"kind": "start", "id": b.id, "role": c.role, "unit": c.unit, "run_id": c.run_id, "fix": c.fix,
            "worker": worker, "brief": str(b.path), "status_file": str(status_file(t, c, b.number)),
            "snapshot": str(snapshot_path(t, b.id)), "started": now(), "mode": "fleet", **_start_inputs(t, c)}


def _walk_error(error: OSError) -> None:
    raise error


def _readable_sides(t: Task) -> None:
    for side in tasklib.SIDES:
        for _ in os.walk(t.root(side), onerror=_walk_error):
            pass


def take(t: Task) -> dict:
    try:
        _readable_sides(t)
        return domain.take(t)
    except OSError as e:
        raise RoleError(BAD_RESULT, f"the domain snapshot failed: {evidence.escape(str(e))}") from e


def _write_snapshot(t: Task, worker_id: str) -> None:
    body = (json.dumps(take(t), indent=2) + "\n").encode("utf-8")
    if len(body) > SNAPSHOT_LIMIT:
        raise RoleError(SPAWN_FAILED, f"the domain snapshot is larger than {SNAPSHOT_LIMIT} bytes")
    path = snapshot_path(t, worker_id)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(body)


def _launch(t: Task, b: Brief) -> dict:
    _write_snapshot(t, b.id)
    line = _start_line(t, b, None)
    append_line(t, line)
    try:
        worker = _run_spawn(b.claim.role, b.path)
    except RoleError as e:
        append_line(t, error_end(b.id, str(e)))
        raise
    append_line(t, {"kind": "worker", "id": b.id, "worker": worker})
    return {**line, "worker": worker}


def spawn(t: Task, c: Claim) -> dict:
    if not tasklib.fleet_mode():
        raise RoleError(WRONG_MODE, "refused: recreate spawn runs in fleet mode only")
    with state.transition(t), locked(t):
        check_claim(c)
        require_free(t, c)
        _require_room(t)
        b = compose(t, c)
        publish(t, b)
        return _launch(t, b)


def _task_root(status: Path) -> Path | None:
    for folder in status.parents:
        if folder.parent.name in tasklib.SIDES and (folder.parent.parent / "contaminated" / folder.name).is_dir():
            return folder.parent.parent / "contaminated" / folder.name
    return None


def task_of(paths: tuple[Path, Path]) -> Task:
    root = _task_root(paths[1]) or _task_root(paths[0])
    if root is None:
        raise RoleError(BAD_RESULT, f"not a status file of an app-recreate task: {paths[1]}")
    return state.load(str(root))


def _running(t: Task, paths: tuple[Path, ...]) -> dict:
    names = {str(p) for p in paths}
    match = [w for w in workers(t) if w["status_file"] in names and w["state"] == "running"]
    if not match:
        raise RoleError(BAD_RESULT, f"no running role in task {t.id} has the status file {paths[-1]}")
    return match[-1]


def _with_own(t: Task, s: dict) -> dict:
    if s["ended_at"] is None or "own_sha256" in s:
        return s
    return {**s, "own_sha256": own_digests(t, s["id"])}


def siblings(t: Task, w: dict) -> list[dict]:
    found = [s for s in workers(t) if s["id"] != w["id"] and (s["ended_at"] is None or s["ended_at"] > w["started_at"])]
    return [_with_own(t, s) for s in found]


def _key_problems(doc: dict, w: dict) -> list[str]:
    extra, missing = set(doc) - STATUS_KEYS, STATUS_KEYS - set(doc)
    problems = [f"extra field(s): {evidence.escape(', '.join(sorted(extra)))}"] if extra else []
    problems += [f"missing field(s): {', '.join(sorted(missing))}"] if missing else []
    return problems + ([f"role is not {w['role']}"] if doc.get("role") != w["role"] else [])


def _bad_status(doc: dict) -> bool:
    return doc.get("status") not in ("ok", "error")


def _error_with_ok(doc: dict) -> bool:
    return doc.get("status") == "ok" and doc.get("error") is not None


def _no_error_line(doc: dict) -> bool:
    err = doc.get("error")
    return doc.get("status") == "error" and not (isinstance(err, str) and err.strip())


def _error_not_text(doc: dict) -> bool:
    return doc.get("error") is not None and not isinstance(doc.get("error"), str)


def _error_too_long(doc: dict) -> bool:
    err = doc.get("error")
    return isinstance(err, str) and (len(err) > ERROR_MAX or "\n" in err or "\r" in err)


ERROR_RULES = (
    (_bad_status, "status is not ok or error"),
    (_error_with_ok, "error must be null when status is ok"),
    (_no_error_line, "error must be 1 line when status is error"),
    (_error_not_text, "error is not null or a string"),
    (_error_too_long, f"error is more than 1 line or over {ERROR_MAX} characters"),
)


def _output_problems(t: Task, w: dict, outputs) -> list[str]:
    if not isinstance(outputs, list) or not all(isinstance(p, str) for p in outputs):
        return ["outputs is not a list of paths"]
    allowed = app_domain.write_set(t, w)
    bad = [p for p in outputs if not os.path.isabs(p)
           or not app_domain.matches_any(app_domain.relative(t, Path(os.path.normpath(p))) or "", allowed)]
    return [f"output outside the {w['role']} write set: {evidence.escape(p)}" for p in bad]


def status_problems(t: Task, w: dict, doc) -> list[str]:
    if not isinstance(doc, dict):
        return ["the status file is not a JSON object"]
    errors = [message for rule, message in ERROR_RULES if rule(doc)]
    return _key_problems(doc, w) + errors + _output_problems(t, w, doc.get("outputs"))


@dataclass(frozen=True)
class Window:
    t: Task
    before: dict | None
    after: dict
    since: int | None

    def written(self, rel: str) -> bool:
        if self.before is None or self.since is None or rel not in self.after["files"]:
            return False
        try:
            info = app_domain.absolute(self.t, rel).lstat()
        except OSError:
            return False
        return stat.S_ISREG(info.st_mode) and info.st_mtime_ns > self.since


def _verdict_problems(report: dict, role: str) -> list[str]:
    verdict, items = report.get("verdict"), [v["result"] for v in report.get("verdicts", [])]
    checks = [
        (role == "writer" and ("verdict" in report or "verdicts" in report), "a writer report has no verdict"),
        (role == "reviewer" and verdict is None, "a reviewer report needs a verdict"),
        (verdict == "pass" and "fail" in items, "a pass verdict has an item that fails"),
    ]
    return [message for bad, message in checks if bad]


def _read_report(t: Task, w: dict) -> tuple[dict | None, str]:
    name = REPORTS[w["role"]]
    report = read_doc(t.k / "units" / w["unit"] / name, t.k)
    if not isinstance(report, dict):
        return None, f"K/units/{w['unit']}/{name} is missing or not JSON"
    errors = schema.validate(report, state.load_schema("unit-report"))
    return (None, f"{name}: {evidence.escape(errors[0])}") if errors else (report, "")


def _scope_problems(report: dict, w: dict) -> list[str]:
    prefix = app_domain.out_prefix(w["unit"])
    stray = [f for f in report["changed_files"] if not app_domain.contained(f, prefix)]
    checks = [
        (report["role"] != w["role"], f"the report role is not {w['role']}"),
        (report["unit"] != w["unit"], f"the report unit is not {w['unit']}"),
        (bool(stray), f"the report names a file outside {prefix}"),
    ]
    return [message for bad, message in checks if bad]


def report_path(w: dict) -> str:
    return f"K/units/{w['unit']}/{REPORTS[w['role']]}"


def _unwritten(window: Window, rel: str) -> list[str]:
    return [] if window.written(rel) else [f"{rel} was not written by this role"]


def report_problems(t: Task, w: dict, window: Window) -> list[str]:
    stale = _unwritten(window, report_path(w))
    if stale:
        return stale
    report, problem = _read_report(t, w)
    if report is None:
        return [problem]
    return _scope_problems(report, w) + _verdict_problems(report, w["role"])


def contract_problems(t: Task, w: dict, window: Window) -> list[str]:
    if read_doc(t.k / "contract.json", t.k) is None:
        return ["the contract writer wrote no K/contract.json"]
    return _unwritten(window, "K/contract.json")


def _check_plan(t: Task, rel: str) -> None:
    from . import runner

    plan = runner.parse_plan(rel, runner.read_under(t.c, rel, runner.PLAN_LIMIT))
    runner.make_request(plan["argv"], plan.get("timeout_seconds", runner.DEFAULT_TIMEOUT),
                        plan.get("max_output_bytes", runner.DEFAULT_OUTPUT), plan.get("loopback_ports", []),
                        plan.get("workdir"), plan=rel)


def plan_problems(t: Task, w: dict, window: Window) -> list[str]:
    try:
        _check_plan(t, f"runs/{w['run_id']}.json")
    except (TaskError, OSError, ValueError, TypeError) as e:
        return [f"the observation plan is not valid: {evidence.escape(str(e))}"]
    return []


ARTIFACT_CHECKS = {"writer": report_problems, "reviewer": report_problems, "scaffold": report_problems,
                   "scaffold-review": report_problems, "contract": contract_problems, "observer": plan_problems}


def _result_problems(t: Task, w: dict, doc, window: Window) -> list[str]:
    problems = status_problems(t, w, doc)
    if problems or doc.get("status") != "ok":
        return problems
    check = ARTIFACT_CHECKS.get(app_domain.set_key(w["role"], w.get("unit")))
    return check(t, w, window) if check else []


def _read_status(t: Task, w: dict, path: Path) -> tuple[object, list[str]]:
    try:
        return app_scan.parse_json(read_plain(path, t.root(STATUS_SIDE[w["role"]])), path.name), []
    except app_scan.ArtifactError as e:
        return None, [f"unreadable status file: {evidence.escape(str(e))}"]


def _checked_status(t: Task, w: dict, path: Path, window: Window) -> tuple[object, list[str]]:
    doc, problems = _read_status(t, w, path)
    return doc, problems or _result_problems(t, w, doc, window)


def _since(t: Task, w: dict) -> int | None:
    try:
        return snapshot_path(t, w["id"]).stat().st_mtime_ns
    except OSError:
        return None


def _before(t: Task, w: dict) -> dict | None:
    before = read_doc(snapshot_path(t, w["id"]), state.authority_root(t), SNAPSHOT_LIMIT)
    return before if isinstance(before, dict) and isinstance(before.get("files"), dict) else None


def _listed(t: Task, outputs) -> set[str]:
    paths = [p for p in outputs if isinstance(p, str) and os.path.isabs(p)] if isinstance(outputs, list) else []
    return {r for r in (app_domain.relative(t, Path(os.path.normpath(p))) for p in paths) if r}


def _reported(t: Task, w: dict) -> set[str]:
    report = read_doc(t.k / "units" / w["unit"] / REPORTS[w["role"]], t.k) if w.get("unit") else None
    files = report.get("changed_files") if isinstance(report, dict) else None
    return {f"K/{f}" for f in files if isinstance(f, str)} if isinstance(files, list) else set()


def claims(t: Task, w: dict, doc) -> frozenset:
    listed = _listed(t, doc.get("outputs") if isinstance(doc, dict) else None)
    reported = _reported(t, w) | {report_path(w)} if w["role"] in REPORTS and w.get("unit") else set()
    status = app_domain.relative(t, Path(w["status_file"]))
    return frozenset(listed | reported | ({status} if status else set()))


def _domain_check(t: Task, w: dict, window: Window, doc) -> list[dict]:
    if window.before is None:
        return [app_domain.missing_snapshot(t, w)]
    return app_domain.check(t, w, siblings(t, w), window.before, window.after, claims(t, w, doc))


def _drafted(w: dict, path: str) -> bool:
    return path == STANDIN_DRAFT if w["unit"] == STANDIN else path.startswith(f"D/drafts/{w['unit']}/")


def _draft_digests(t: Task, w: dict, after: dict) -> dict:
    files = after["files"].items()
    return {"draft_sha256": {p: d for p, d in sorted(files) if _drafted(w, p) and not d.startswith("link:")}}


def _report_digest(t: Task, w: dict, after: dict) -> dict:
    return {"report_sha256": after["files"].get(report_path(w))}


def _review_digests(t: Task, w: dict, after: dict) -> dict:
    return {**_report_digest(t, w, after), "tree_sha256": clean_tree(t, w["unit"])}


def _plan_digest(t: Task, w: dict, after: dict) -> dict:
    return {"plan_sha256": after["files"].get(f"C/runs/{w['run_id']}.json")}


def _no_digests(t: Task, w: dict, after: dict) -> dict:
    return {}


END_DIGESTS = {"sanitizer": _draft_digests, "standin-sanitizer": _draft_digests, "writer": _report_digest,
               "scaffold": _report_digest, "reviewer": _review_digests, "scaffold-review": _review_digests, "observer": _plan_digest}


def error_end(worker_id: str, reason: str) -> dict:
    return {"kind": "end", "id": worker_id, "state": "error", "at": now(), "at_ns": time.time_ns(), "incidents": [],
            "reason": reason[:REASON_MAX]}


def _end_digests(t: Task, w: dict, after: dict, ok: bool) -> dict:
    digests = END_DIGESTS.get(app_domain.set_key(w["role"], w.get("unit")), _no_digests) if ok else _no_digests
    write_json(ends_path(t, w["id"]), {"id": w["id"], "own_sha256": app_domain.own_digests(t, w, after)})
    return digests(t, w, after)


def _end_line(t: Task, w: dict, ok: bool, incidents: list[dict], after: dict) -> dict:
    return {"kind": "end", "id": w["id"], "state": "done" if ok else "error", "at": now(), "at_ns": time.time_ns(),
            "incidents": [i["incident_id"] for i in incidents], **_end_digests(t, w, after, ok)}


def _window(t: Task, w: dict) -> Window:
    try:
        return Window(t, _before(t, w), take(t), _since(t, w))
    except RoleError as e:
        append_line(t, error_end(w["id"], str(e)))
        raise


def _incident_line(incident: dict) -> str:
    return f"domain incident {incident['incident_id']}: {incident['notes']}"


def _close(t: Task, w: dict, window: Window, doc: dict, problems: list[str]) -> list[str]:
    incidents = _domain_check(t, w, window, doc)
    problems += map(_incident_line, incidents)
    append_line(t, _end_line(t, w, not problems and doc.get("status") == "ok", incidents, window.after))
    return problems


def _settle(t: Task, paths: tuple[Path, ...]) -> tuple[dict, dict, list[str]]:
    w = _running(t, paths)
    window = _window(t, w)
    doc, problems = _checked_status(t, w, Path(w["status_file"]), window)
    return w, doc, _close(t, w, window, doc, problems)


def status_paths(raw: str) -> tuple[Path, Path]:
    path = Path(os.path.abspath(os.path.expanduser(raw)))
    return tasklib.resolve(path.parent) / path.name, path


def role_result(raw: str) -> dict:
    paths = status_paths(raw)
    t = task_of(paths)
    with state.transition(t), locked(t):
        w, doc, problems = _settle(t, paths)
    if problems:
        raise RoleError(BAD_RESULT, "bad role result: " + "; ".join(problems))
    return _result(w, doc)


def _result(w: dict, doc: dict) -> dict:
    return {"id": w["id"], "role": w["role"], "unit": w.get("unit"), "run_id": w.get("run_id"),
            "worker": w.get("worker"), "status": doc["status"], "outputs": doc["outputs"],
            "error": evidence.escape(doc["error"]) if doc["error"] else None}
