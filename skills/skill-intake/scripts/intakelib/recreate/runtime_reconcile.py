from __future__ import annotations

import posixpath
import re
from collections import Counter, defaultdict
from typing import NamedTuple

KNOWN_ROLES = ("source", "generated")
WEB_SOURCES = ("live", "har")
LAUNCHED = ("exited", "timeout", "output_limit")
MAP_MISSING = ("error", "unavailable")
STATES = ("loaded", "ambiguous", "bundled_only", "never_seen")
SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*://[^/]*")
QUARANTINE = "quarantine"
SOURCE_DIR = "src/"


def normalize(name: str) -> str | None:
    text = SCHEME.sub("", name).split("?", 1)[0].split("#", 1)[0]
    clean = posixpath.normpath("/" + text).lstrip("/")
    return clean if clean and ("/" in clean or "." in clean) else None


class Inputs(NamedTuple):
    inventory: dict
    graph: dict | None
    captures: list[dict]
    runs: list[dict]
    quarantine: tuple[str, ...]


class Lookup:
    def __init__(self, files: list[dict]) -> None:
        self.paths = {f["path"] for f in files}
        self.by_sha: dict[str, list[str]] = defaultdict(list)
        self.by_base: dict[str, list[str]] = defaultdict(list)
        for f in sorted(files, key=lambda f: f["path"]):
            if f["sha256"]:
                self.by_sha[f["sha256"]].append(f["path"])
            self.by_base[posixpath.basename(f["path"])].append(f["path"])

    def named(self, name: str) -> list[str] | None:
        n = normalize(name)
        if n is None:
            return None
        hits = [p for p in self.by_base.get(posixpath.basename(n), ()) if p == n or p.endswith("/" + n)]
        return [n] if n in hits else hits


class Match(NamedTuple):
    hits: list[tuple[str, str]]
    ambiguous: list[str]
    unmatched_names: int


def _names(script: dict) -> list[str]:
    summary = script["source_map"]["summary"] or {"sources": []}
    return [s["name"] for s in summary["sources"]] + [m["id"] for m in script["modules"]["modules"]]


def _digest_hits(ix: Lookup, script: dict) -> list[tuple[str, str]]:
    own = [(p, "sha256") for p in ix.by_sha.get(script["sha256"], ())]
    return own + [(p, "original") for o in script["originals"] for p in ix.by_sha.get(o["sha256"], ())]


def _single(found: list[list[str]]) -> list[tuple[str, str]]:
    return [(paths[0], "name") for paths in found if len(paths) == 1]


def _several(found: list[list[str]]) -> list[str]:
    return [p for paths in found if len(paths) > 1 for p in paths]


def match(ix: Lookup, script: dict) -> Match:
    found = [paths for paths in map(ix.named, _names(script)) if paths is not None]
    return Match(_digest_hits(ix, script) + _single(found), _several(found), found.count([]))


class Book:
    def __init__(self) -> None:
        self.evidence: dict[str, list[dict]] = defaultdict(list)
        self.ambiguous: set[str] = set()

    def add(self, path: str, source: str, side: str, how: str) -> None:
        row = {"input": source, "side": side, "how": how}
        if row not in self.evidence[path]:
            self.evidence[path].append(row)

    def sides(self, path: str) -> set[str]:
        return {e["side"] for e in self.evidence.get(path, ())}


def _web(captures: list[dict]) -> list[dict]:
    return [c for c in captures if c["source"] in WEB_SOURCES]


def _bundles(captures: list[dict]) -> list[dict]:
    return [c for c in captures if c["source"] == "bundle"]


def _book_scripts(ix: Lookup, book: Book, capture: dict, side: str) -> None:
    for script in capture["scripts"]:
        m = match(ix, script)
        for path, how in m.hits:
            book.add(path, capture["capture_id"], side, how)
        if side == "runtime":
            book.ambiguous.update(m.ambiguous)


def _run_base(workdir: str) -> str | None:
    if workdir == QUARANTINE:
        return ""
    return workdir[len(QUARANTINE) + 1:] if workdir.startswith(QUARANTINE + "/") else None


def _argv_rel(arg: str, base: str | None, roots: tuple[str, ...]) -> str | None:
    for root in roots:
        if arg.startswith(root + "/"):
            return arg[len(root) + 1:]
    return None if base is None or arg.startswith("/") else posixpath.normpath(posixpath.join(base, arg))


def argv_paths(run: dict, known: set[str], roots: tuple[str, ...]) -> list[str]:
    base = _run_base(run["workdir"])
    rels = [_argv_rel(arg, base, roots) for arg in run["argv"]]
    inner = [r[len(SOURCE_DIR):] for r in rels if r and r.startswith(SOURCE_DIR)]
    return sorted({p for p in inner if p in known})


def _book_runs(inp: Inputs, ix: Lookup, book: Book) -> None:
    for run in inp.runs:
        if run["status"] in LAUNCHED:
            for path in argv_paths(run, ix.paths, inp.quarantine):
                book.add(path, run["run_id"], "runtime", "argv")


def book_all(inp: Inputs, ix: Lookup) -> Book:
    book = Book()
    for capture in _bundles(inp.captures):
        _book_scripts(ix, book, capture, "bundle")
    for capture in _web(inp.captures):
        _book_scripts(ix, book, capture, "runtime")
    _book_runs(inp, ix, book)
    return book


def _gap(source: str, kind: str, reason: str) -> dict:
    return {"input": source, "kind": kind, "reason": reason}


def _capture_gaps(capture: dict, kind: str) -> list[dict]:
    flags = {"dropped": capture["dropped"] > 0, "lost": capture.get("lost", 0) > 0,
             "failures": bool(capture.get("failures")), "coverage-unknowns": bool(capture["coverage_unknowns"])}
    return [_gap(capture["capture_id"], kind, reason) for reason, on in flags.items() if on]


def _map_gaps(capture: dict) -> list[dict]:
    missing = any(s["source_map"]["status"] in MAP_MISSING for s in capture["scripts"])
    return [_gap(capture["capture_id"], "attribution", "source-map-missing")] if missing else []


def _unmatched_row(capture: dict, script: dict, m: Match, bundled: set[str]) -> dict | None:
    attributed = bool(m.hits or m.ambiguous) or script["sha256"] in bundled
    if attributed and not m.unmatched_names:
        return None
    return {"capture_id": capture["capture_id"], "seq": script["seq"], "sha256": script["sha256"],
            "bytes": script["bytes"], "attributed": attributed, "unmatched_names": m.unmatched_names}


def unmatched(inp: Inputs, ix: Lookup, bundled: set[str]) -> list[dict]:
    rows = (_unmatched_row(c, s, match(ix, s), bundled) for c in _web(inp.captures) for s in c["scripts"])
    return [r for r in rows if r is not None]


def _unattributed_gaps(rows: list[dict]) -> list[dict]:
    sources = dict.fromkeys(r["capture_id"] for r in rows if not r["attributed"])
    return [_gap(s, "attribution", "unattributed-script") for s in sources]


def _run_gaps(runs: list[dict]) -> list[dict]:
    return [_gap(r["run_id"], "run", "run-not-launched") for r in runs if r["status"] not in LAUNCHED]


def gaps(inp: Inputs, rows: list[dict]) -> list[dict]:
    found = [g for c in _web(inp.captures) for g in _capture_gaps(c, "capture") + _map_gaps(c)]
    found += [g for c in _bundles(inp.captures) for g in _capture_gaps(c, "bundle")]
    return found + _unattributed_gaps(rows) + _run_gaps(inp.runs)


class Context(NamedTuple):
    web_runs: bool
    gaps: list[dict]

    def has(self, kind: str) -> bool:
        return any(g["kind"] == kind for g in self.gaps)


UNSEEN = {"ambiguous": "ambiguous", "never_seen": "not-in-bundle"}


def _blocker(is_file: bool, ctx: Context) -> str | None:
    blocks = ((not ctx.web_runs, "no-web-run"), (ctx.has("capture"), "capture-gap"),
              (is_file and ctx.has("attribution"), "attribution-gap"))
    return next((why for on, why in blocks if on), None)


def verdict(state: str, is_file: bool, ctx: Context) -> dict:
    if state == "loaded":
        return {"dead_candidate": False, "unknown_reason": None}
    why = UNSEEN.get(state) or _blocker(is_file, ctx)
    return {"dead_candidate": None if why else True, "unknown_reason": why}


def _file_state(path: str, book: Book) -> str:
    sides = book.sides(path)
    if "runtime" in sides:
        return "loaded"
    if path in book.ambiguous:
        return "ambiguous"
    return "bundled_only" if "bundle" in sides else "never_seen"


def _imports(nodes: list[dict], tests: set[str]) -> Counter:
    return Counter(dep for n in nodes if n["path"] not in tests for dep in n["depends_on"])


def importers(inp: Inputs) -> dict[str, int] | None:
    if inp.graph is None:
        return None
    nodes = inp.graph["files"]["nodes"]
    counts = _imports(nodes, {f["path"] for f in inp.inventory["files"] if f["role"] == "test"})
    return {n["path"]: counts[n["path"]] for n in nodes}


def _file_row(f: dict, book: Book, ctx: Context, counts: dict[str, int] | None) -> dict:
    state = _file_state(f["path"], book)
    return {"path": f["path"], "language": f["language"], "role": f["role"], "state": state,
            "evidence": book.evidence.get(f["path"], []), "importers": (counts or {}).get(f["path"]),
            **verdict(state, True, ctx)}


def file_rows(inp: Inputs, book: Book, ctx: Context) -> list[dict]:
    counts = importers(inp)
    known = sorted((f for f in inp.inventory["files"] if f["role"] in KNOWN_ROLES), key=lambda f: f["path"])
    return [_file_row(f, book, ctx, counts) for f in known]


def _bundle_index(inp: Inputs) -> dict[str, dict]:
    out: dict[str, dict] = {}
    for capture in _bundles(inp.captures):
        for s in capture["scripts"]:
            row = out.setdefault(s["sha256"], {"sha256": s["sha256"], "bytes": s["bytes"], "captures": []})
            row["captures"] += [] if capture["capture_id"] in row["captures"] else [capture["capture_id"]]
    return out


def _bundle_row(row: dict, seen: set[str], ctx: Context) -> dict:
    state = "loaded" if row["sha256"] in seen else "bundled_only"
    return {**row, "state": state, **verdict(state, False, ctx)}


def bundle_rows(inp: Inputs, index: dict[str, dict], ctx: Context) -> list[dict]:
    seen = {s["sha256"] for c in _web(inp.captures) for s in c["scripts"]}
    return [_bundle_row(index[digest], seen, ctx) for digest in sorted(index)]


def _counts(rows: list[dict]) -> dict[str, int]:
    return {s: sum(1 for r in rows if r["state"] == s) for s in STATES}


def summary(doc: dict) -> dict:
    rows = doc["files"] + doc["bundle_scripts"]
    return {"files": _counts(doc["files"]), "bundle_scripts": _counts(doc["bundle_scripts"]),
            "dead_candidates": sum(1 for r in rows if r["dead_candidate"]),
            "unmatched_runtime": len(doc["unmatched_runtime"]), "gaps": len(doc["gaps"])}


def reconcile(inp: Inputs) -> dict:
    ix = Lookup(inp.inventory["files"])
    index = _bundle_index(inp)
    rows = unmatched(inp, ix, set(index))
    ctx = Context(bool(_web(inp.captures)), gaps(inp, rows))
    doc = {"files": file_rows(inp, book_all(inp, ix), ctx), "bundle_scripts": bundle_rows(inp, index, ctx),
           "unmatched_runtime": rows, "gaps": ctx.gaps}
    return {**doc, "summary": summary(doc)}
