from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, NamedTuple

from .. import schema
from ..task import Task, TaskError
from . import app_roles, apple_bundle, authority, cmd_status, gate1, scenario_compare, state, unpack

HELP = "print only the next runnable actions of a task: operator steps first, then units in wave order"
INVENTORY = "inventory.json"
CAPABILITIES = "capabilities.json"
MAX_CAPTURES = 16
GRAPH_LANGUAGES = ("javascript", "typescript")
DOTNET_SUFFIXES = (".dll", ".exe", ".winmd", ".netmodule")
CONTRACT_SUFFIXES = (".json", ".yaml", ".yml", ".graphql", ".graphqls", ".gql")
COMPARED = "observe-compare"
SCENARIO_COMPARE = scenario_compare.KIND


def add_arguments(p) -> None:
    cmd_status.add_arguments(p)


@dataclass(frozen=True)
class Facts:
    t: Task
    recorded: frozenset[str]
    files: tuple[dict, ...]

    def has(self, name: str) -> bool:
        return f"C/{name}" in self.recorded

    def runs(self, name: str) -> list[Path]:
        rels = (r for r in self.recorded if r.startswith("C/runs/") and r.endswith(f"/{name}"))
        return [self.t.c / r[2:] for r in sorted(rels)]

    def paths(self, *names: str) -> list[Path]:
        return [self.t.c / n for n in names if self.has(n)]

    def any_path(self, test: Callable[[str], bool]) -> bool:
        return any(test(f["path"].lower()) for f in self.files)

    def languages(self) -> set[str]:
        return {f.get("language") for f in self.files}

    def gate_open(self) -> bool:
        return self.t.manifest.get("gate1") not in (gate1.APPROVED, gate1.STOPPED)

    def web(self) -> bool:
        doc = app_roles.trusted_doc(self.t, self.t.c / "task.json")
        return isinstance(doc, dict) and isinstance(doc.get("web"), dict)


def _no_flags(_: Facts) -> list[str]:
    return []


@dataclass(frozen=True)
class Offer:
    step: str
    output: str
    wanted: Callable[[Facts], bool]
    inputs: Callable[[Facts], list[Path]]
    flags: Callable[[Facts], list[str]] = _no_flags


def _mtime(path: Path) -> int:
    try:
        return path.lstat().st_mtime_ns
    except OSError:
        return 0


def _drafts(f: Facts, name: str) -> list[Path]:
    root = f.t.d / "drafts"
    return sorted(root.glob(f"*/{name}")) if root.is_dir() and not root.is_symlink() else []


def _inventory(f: Facts) -> list[Path]:
    return f.paths(INVENTORY)


def _with_captures(f: Facts) -> list[Path]:
    return f.paths(INVENTORY) + f.runs("capture.json")


def _listing(f: Facts) -> list[Path]:
    return f.paths(CAPABILITIES, INVENTORY) + f.runs("capture.json")


def _contract_inputs(f: Facts) -> list[Path]:
    return f.paths(CAPABILITIES, INVENTORY)


def _observed(f: Facts) -> list[Path]:
    return _with_captures(f) + f.runs("run.json")


def _verified(f: Facts) -> list[Path]:
    rels = (r for r in f.recorded if r.startswith("C/units/") and r.endswith("/verify.json"))
    return [f.t.c / r[2:] for r in sorted(rels)]


def _claimed(f: Facts) -> list[Path]:
    runs = f.runs("capture.json") + f.runs("scenario.json") + f.runs("run.json")
    package = [f.t.k / "handoff" / "package.json"]
    return f.paths(CAPABILITIES) + runs + _drafts(f, "claims.json") + package + _verified(f)


def _drafted(f: Facts) -> list[Path]:
    return f.paths(CAPABILITIES) + _drafts(f, "spec.json")


def _capture_flags(f: Facts) -> list[str]:
    return [arg for p in f.runs("capture.json")[:MAX_CAPTURES] for arg in ("--capture", str(p))]


def _extract(_: Facts) -> list[str]:
    return ["--extract"]


def _packed(f: Facts) -> bool:
    return f.any_path(lambda p: unpack.kind_of(p) is not None)


def _android(f: Facts) -> bool:
    return f.any_path(lambda p: p.endswith(".apk"))


def _apple(f: Facts) -> bool:
    return bool(apple_bundle.discover(list(f.files)))


def _asar(f: Facts) -> bool:
    return f.any_path(lambda p: p.endswith(".asar"))


def _managed(f: Facts) -> bool:
    return f.any_path(lambda p: p.endswith(DOTNET_SUFFIXES))


def _javascript(f: Facts) -> bool:
    return "javascript" in f.languages()


def _graphable(f: Facts) -> bool:
    return bool(f.languages() & set(GRAPH_LANGUAGES)) or bool(f.runs("capture.json"))


def _listed(f: Facts) -> bool:
    return f.has(CAPABILITIES)


def _routable(f: Facts) -> bool:
    return f.gate_open() and f.has(CAPABILITIES)


def _declared(f: Facts) -> bool:
    return _routable(f) and not f.web() and f.any_path(lambda p: p.endswith(CONTRACT_SUFFIXES))


def _always(_: Facts) -> bool:
    return True


def _run_or_capture(f: Facts) -> bool:
    return bool(f.runs("capture.json") or f.runs("run.json"))


def _shipped(f: Facts) -> bool:
    return bool(f.files) and bool(f.runs("capture.json"))


OFFERS = (
    Offer("unpack", "unpack.json", _packed, _inventory, _extract),
    Offer("apk", "apk.json", _android, _inventory),
    Offer("apple-bundle", "apple-bundle.json", _apple, _inventory),
    Offer("electron", "electron.json", _asar, _inventory),
    Offer("dotnet", "dotnet.json", _managed, _inventory),
    Offer("flow", "flow.json", _javascript, _inventory),
    Offer("app-graph", "app-graph.json", _graphable, _with_captures),
    Offer("routes", "routes.json", _routable, _listing),
    Offer("contracts", "contracts.json", _declared, _contract_inputs),
    Offer("endpoints", "endpoints.json", _always, _with_captures, _capture_flags),
    Offer("runtime-reconcile", "runtime-reconcile.json", _run_or_capture, _observed),
    Offer("compare-bundle", "compare-bundle.json", _shipped, _with_captures),
    Offer("obligations", "obligations.json", _listed, _claimed),
    Offer("evidence", "evidence.json", _listed, _drafted),
)


def _stale(f: Facts, offer: Offer) -> bool:
    if not f.has(offer.output):
        return True
    newest = max((_mtime(p) for p in offer.inputs(f)), default=0)
    return _mtime(f.t.c / offer.output) < newest


def _offered(f: Facts, offer: Offer) -> dict:
    argv = [offer.step, "--task", str(f.t.c), *offer.flags(f)]
    return cmd_status.action(offer.step, None, None, argv)


def _effects(f: Facts, path: Path) -> bool:
    doc = app_roles.trusted_doc(f.t, path)
    return isinstance(doc, dict) and "effects" in doc


def _compare_steps(f: Facts) -> list[dict]:
    runs = sorted((p for p in f.runs("run.json") if _effects(f, p)), key=_mtime)
    if len(runs) < 2:
        return []
    left, right = runs[-2].parent.name, runs[-1].parent.name
    if f.has(f"{COMPARED}/{left}.{right}.json"):
        return []
    argv = [COMPARED, "--task", str(f.t.c), "--left", left, "--right", right]
    return [cmd_status.action(COMPARED, None, None, argv)]


class Run(NamedTuple):
    path: Path
    doc: dict


def _scenario_runs(f: Facts) -> list[Run]:
    rule = state.load_schema(scenario_compare.SCENARIO_KIND)
    found = ((p, app_roles.trusted_doc(f.t, p)) for p in f.runs("scenario.json"))
    return [Run(p, d) for p, d in found if isinstance(d, dict) and not schema.validate(d, rule)]


def _navigations(run: Run) -> list[str | None]:
    steps = run.doc["steps"]
    return [scenario_compare.origin_of((s.get("inputs") or {}).get("url")) for s in steps if s["action"] == "navigate"]


def _reference(run: Run, outside: str) -> bool:
    return _navigations(run)[:1] == [outside] and any(map(scenario_compare.is_page_check, run.doc["steps"]))


def _candidate(run: Run, outside: str) -> bool:
    found = _navigations(run)
    return bool(found) and bool(found[0]) and outside not in found


def _created(run: Run) -> tuple[str, str]:
    return run.doc["created"], str(run.path)


def _newest_candidate(ref: Run, runs: list[Run], outside: str) -> Run | None:
    found = [r for r in runs if r.doc["name"] == ref.doc["name"] and _candidate(r, outside)]
    return max(found, key=_created, default=None)


def _page_records(t: Task) -> tuple[str, set[str]] | None:
    try:
        return scenario_compare.web_origin(t), set(scenario_compare.page_verdicts(t).records)
    except TaskError:
        return None


def _scenario_compare_offer(f: Facts, ref: Run, cand: Run) -> dict:
    argv = [SCENARIO_COMPARE, "--task", str(f.t.c), "--reference", str(ref.path), "--candidate", str(cand.path)]
    return cmd_status.action(SCENARIO_COMPARE, None, None, argv)


def _scenario_compare_steps(f: Facts) -> list[dict]:
    found = _page_records(f.t)
    if found is None:
        return []
    outside, current = found
    runs = _scenario_runs(f)
    refs = [r for r in runs if _reference(r, outside) and r.path.relative_to(f.t.c).as_posix() not in current]
    pairs = ((r, _newest_candidate(r, runs, outside)) for r in refs)
    return [_scenario_compare_offer(f, r, c) for r, c in pairs if c]


def _facts(t: Task) -> Facts | None:
    doc = app_roles.trusted_doc(t, t.c / INVENTORY)
    rows = doc.get("files") if isinstance(doc, dict) else None
    if not isinstance(rows, list):
        return None
    files = tuple(r for r in rows if isinstance(r, dict) and isinstance(r.get("path"), str))
    return Facts(t, frozenset(authority.recorded(t)), files)


def analysis_actions(t: Task) -> list[dict]:
    f = _facts(t)
    if f is None:
        return []
    due = [_offered(f, o) for o in OFFERS if o.wanted(f) and _stale(f, o)]
    return due + _compare_steps(f) + _scenario_compare_steps(f)


def run(args) -> int:
    t = state.load(args.task)
    report = cmd_status.report(t)
    analysis = [] if report["halted"] else analysis_actions(t)
    print(json.dumps({"task": str(t.c), "next": report["next"], "analysis": analysis}, indent=2))
    return 0
