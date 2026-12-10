from __future__ import annotations

import hashlib
import hmac
import json
import posixpath
import re
import tomllib
from collections import Counter, defaultdict
from operator import itemgetter
from pathlib import Path, PurePosixPath
from typing import Callable, NamedTuple

from .. import index
from ..task import TaskError
from . import acquire_app, app_scan, tokenizer

SCHEMA_VERSION = 1
CONTAINERS = frozenset(("src", "lib", "app", "apps", "pkg", "internal", "cmd", "source", "services", "packages",
                        "modules", "crates", "components"))
MAX_SYMBOLS = 10
ID_MAX = 64
TOKEN_SPLIT = re.compile(r"[/_.\-]+")
ENTRY_ID = "entry-points"
RESERVED_IDS = frozenset(("scaffold", "standin"))
FOLDER_EXCLUDED_IDS = RESERVED_IDS | {ENTRY_ID}
CLEAN_HEX = 12
OFFERED = frozenset(("feature", "entry"))
DOCS_NAMES = frozenset(("docs", "doc", "documentation", "website", "site", "www", "examples", "example"))
TOOLING_NAMES = frozenset(("scripts", "script", "tools", "tooling", "build", "ci", "github", "config", "configs",
                           "bench", "benchmarks"))
TEST_TOOLS = frozenset(("vitest", "jest", "eslint", "prettier", "babel", "webpack", "rollup", "vite", "playwright",
                        "karma", "mocha", "cypress", "tsup", "esbuild", "stryker", "commitlint", "conftest",
                        "noxfile", "gulpfile", "gruntfile", "rakefile", "setup"))
SUPPORT_NAMES = frozenset(("utils", "util", "common", "shared", "helpers", "types", "constants"))
TOOLING_SUFFIXES = ("-config", "-conf")
ENTRY_MANIFESTS = ("package.json", "pyproject.toml", "Cargo.toml")


class Placement(NamedTuple):
    key: str
    rule: str
    layer: str | None


class Entry(NamedTuple):
    manifest: str
    kind: str
    name: str
    target: str | None


class Declared(NamedTuple):
    manifest: str
    kind: str
    name: str
    candidates: tuple[str, ...]


PY_ROOTS = ("", "src/")
PY_ENDS = (".py", "/__init__.py")


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")[:ID_MAX].strip("-") or "module"


def _tagged(base: str, tag: str) -> str:
    return f"{base[:ID_MAX - len(tag) - 1].strip('-')}-{tag}"


def unreserved(cid: str) -> str:
    return _tagged(cid, "module") if cid in FOLDER_EXCLUDED_IDS else cid


def _raw_digest(raw: str) -> str:
    return hashlib.sha256(raw.encode("utf-8", "surrogateescape")).hexdigest()[:6]


def _groups(raws: set[str]) -> dict[str, list[str]]:
    groups: dict[str, list[str]] = defaultdict(list)
    for raw in sorted(raws):
        groups[unreserved(slug(raw))].append(raw)
    return groups


def _first_ids(raws: set[str]) -> dict[str, str]:
    return {raw: base if len(members) == 1 else _tagged(base, _raw_digest(raw))
            for base, members in _groups(raws).items() for raw in members}


def id_map(raws: set[str]) -> dict[str, str]:
    first = _first_ids(raws)
    taken = Counter(first.values())
    ids = {raw: cid if taken[cid] == 1 else _tagged(cid, _raw_digest(raw)) for raw, cid in first.items()}
    final = Counter(ids.values())
    repeated = sorted(raw for raw, cid in ids.items() if final[cid] > 1)
    if repeated:
        raise TaskError(f"the folder names {', '.join(repeated)} give the same capability id: rename 1 of them")
    return ids


def _scoped(part: str, scope: frozenset[str]) -> bool:
    return part in CONTAINERS or slug(part) in scope


def _parts(rel: str, scope: frozenset[str]) -> list[str]:
    parts = list(PurePosixPath(rel).parts)
    while len(parts) > 1 and _scoped(parts[0], scope):
        parts = parts[1:]
    return parts


def _top(parts: list[str]) -> str:
    return parts[0] if len(parts) > 1 else PurePosixPath(parts[0]).stem


def _sub(parts: list[str]) -> str | None:
    return parts[1] if len(parts) > 2 and parts[1] not in CONTAINERS else None


def _layers_of(tops: dict[str, str], subs: dict[str, str | None]) -> dict[str, set[str]]:
    out: dict[str, set[str]] = defaultdict(set)
    for rel, sub in subs.items():
        if sub:
            out[sub].add(tops[rel])
    return out


def _merges(top: str, sub: str | None, names: set[str], layers_of: dict[str, set[str]]) -> bool:
    return sub is not None and sub != top and (sub in names or len(layers_of[sub]) > 1)


class _Shape(NamedTuple):
    depth: dict[str, int]
    tops: dict[str, str]
    subs: dict[str, str | None]
    names: set[str]
    layers_of: dict[str, set[str]]
    ids: dict[str, str]


def _shape(sources: list[str], scope: frozenset[str]) -> _Shape:
    parts = {rel: _parts(rel, scope) for rel in sources}
    tops = {rel: _top(p) for rel, p in parts.items()}
    subs = {rel: _sub(p) for rel, p in parts.items()}
    return _Shape({rel: len(p) for rel, p in parts.items()}, tops, subs, set(tops.values()), _layers_of(tops, subs),
                  _ids(tops, subs))


def _raws(tops: dict[str, str], subs: dict[str, str | None]) -> set[str]:
    return set(tops.values()) | {s for s in subs.values() if s}


def _ids(tops: dict[str, str], subs: dict[str, str | None]) -> dict[str, str]:
    return id_map(_raws(tops, subs))


COLLISION = ("The folder names {names} give the same id {base}, so their capabilities take the ids {ids}. "
             "A new folder whose name gives an existing id changes that id: the comparison then shows 1 removal "
             "and 1 addition. Pair them with --map or a curate rename.")


def collision_unknowns(sources: list[str], scope: frozenset[str]) -> list[str]:
    shape = _shape(sources, scope)
    groups = _groups(_raws(shape.tops, shape.subs))
    return [COLLISION.format(names=", ".join(f"`{m}`" for m in members), base=base,
                             ids=", ".join(shape.ids[m] for m in members))
            for base, members in sorted(groups.items()) if len(members) > 1]


def _home(shape: _Shape, rel: str) -> Placement:
    top, sub = shape.tops[rel], shape.subs[rel]
    if _merges(top, sub, shape.names, shape.layers_of):
        return Placement(shape.ids[sub], "layer", shape.ids[top])
    return Placement(shape.ids[top], "folder" if shape.depth[rel] > 1 else "file", None)


def place(sources: list[str], scope: frozenset[str] = frozenset()) -> dict[str, Placement]:
    shape = _shape(sources, scope)
    return {rel: _home(shape, rel) for rel in sources}


def tests_for(key: str, tests: list[str]) -> list[str]:
    needle = "_" + key.replace("-", "_") + "_"
    return sorted(t for t in tests if needle in "_" + "_".join(TOKEN_SPLIT.split(t.lower())) + "_")


def _is_entry(key: str, layers: set[str]) -> bool:
    return key == ENTRY_ID


def _is_docs(key: str, layers: set[str]) -> bool:
    return key in DOCS_NAMES


def _is_tooling(key: str, layers: set[str]) -> bool:
    return key in TOOLING_NAMES or key.split("-")[0] in TEST_TOOLS or key.endswith(TOOLING_SUFFIXES)


def _is_support(key: str, layers: set[str]) -> bool:
    return key in layers or key in SUPPORT_NAMES


KIND_RULES = (("entry", _is_entry), ("docs", _is_docs), ("tooling", _is_tooling), ("support", _is_support))


def kind_of(key: str, layers: set[str]) -> str:
    return next((kind for kind, matches in KIND_RULES if matches(key, layers)), "feature")


def default_decision(kind: str) -> str:
    return "pending" if kind in OFFERED else "later"


def _title(key: str) -> str:
    return key.replace("-", " ").capitalize()


def _symbols(text: str, lang: str) -> list[str]:
    return sorted(set(index.SYMBOL_RE.findall(text)) | set(tokenizer.exports(lang, text)))


def _behavior(rel: str, text: str | None, lang: str) -> str:
    if text is None:
        return f"`{rel}` is over the read cap; its behavior is not analysed."
    symbols = _symbols(text, lang)
    if not symbols:
        return f"`{rel}` holds {lang} code with no named definition found."
    shown = ", ".join(symbols[:MAX_SYMBOLS])
    more = f" and {len(symbols) - MAX_SYMBOLS} more" if len(symbols) > MAX_SYMBOLS else ""
    return f"`{rel}` defines {shown}{more}."


NO_TESTS = "No test file covers this capability, so its expected results are not confirmed."
RULES_UNKNOWN = "The behavior rules are not authored: the behaviors list static evidence only."
TESTS_BY_NAME = " test file(s) match this capability by name only; no test assertion is tied to a behavior yet."
EMPTY_DEPENDS = "depends_on is empty: no import graph has run for this task."
FIXED_UNKNOWNS = ("Static analysis only: no run of the outside app was observed.", EMPTY_DEPENDS)
COUNTED_UNKNOWNS = (
    ("unread", "{} file(s) exceed the read cap, so the tree digest is omitted."),
    ("skipped", "{} symlink(s) or special file(s) were skipped at acquisition."),
    ("unknown_roles", "{} file(s) have no known role."),
    ("submodules", "{} empty submodule folder(s) hold no code, so their code is not analysed."),
)
NO_SOURCE = "No source file was found, so no capability is listed."
WEB_SOURCE = ("The target is a live web origin with no source, so the list starts empty: "
              "add each capability from a web capture with recreate curate (op add).")
ASSET_MANIFEST = "asset-manifest.json"


def _asset_slots(texts: list[str | None], assets: list[dict]) -> list[str]:
    found = [t for t in texts if t]
    return sorted(a["slot_id"] for a in assets if any(PurePosixPath(a["path"]).name in t for t in found))


def test_unknown(tests: list[str]) -> str:
    if not tests:
        return NO_TESTS
    return f"{len(tests)}{TESTS_BY_NAME}"


def _unknowns(tests: list[str], texts: list[str | None]) -> list[str]:
    unread = texts.count(None)
    out = [RULES_UNKNOWN, test_unknown(tests)]
    if unread:
        out.append(f"{unread} evidence file(s) exceed the read cap and are not analysed.")
    return out


def criteria(title: str) -> list[str]:
    return [f"A capability test shows that the internal app provides each behavior of {title}.",
            f"For the same inputs, the internal app gives the same observable results as {title}."]


def clean_namer(secret: bytes) -> Callable[[str], str]:
    def name(cid: str) -> str:
        return "u-" + hmac.new(secret, cid.encode("utf-8"), hashlib.sha256).hexdigest()[:CLEAN_HEX]
    return name


def _description(key: str, files: list[str], languages: dict) -> dict:
    langs = ", ".join(sorted({languages[rel] for rel in files})) or "no language"
    return {"title": _title(key), "summary": f"The {key} module: {len(files)} source file(s) in {langs}."}


def _analysis(files: list[str], texts: list[str | None], ctx: dict) -> dict:
    behaviors = [_behavior(rel, text, ctx["languages"][rel]) for rel, text in zip(files, texts)]
    return {"behaviors": behaviors, "asset_slots": _asset_slots(texts, ctx["assets"])}


def _placement_row(rel: str, p: Placement) -> dict:
    return {"path": rel, "rule": p.rule, **({"layer": p.layer} if p.layer else {})}


def _identity(key: str, kind: str, files: list[str], ctx: dict) -> dict:
    return {"capability_id": key, "clean_id": ctx["clean"](key), "kind": kind,
            **_description(key, files, ctx["languages"]),
            "decision": default_decision(kind), "decision_source": "default"}


def _evidence(key: str, placed: dict[str, Placement], tests: list[str], texts: list[str | None]) -> dict:
    return {"acceptance_criteria": criteria(_title(key)), "depends_on": [],
            "evidence_files": sorted([*placed, *tests]), "unknowns": _unknowns(tests, texts),
            "placements": [_placement_row(rel, placed[rel]) for rel in sorted(placed)]}


def _texts(files: list[str], ctx: dict) -> list[str | None]:
    return [acquire_app.read_text(ctx["root"] / rel, ctx["read_cap"]) for rel in files]


def capability(key: str, kind: str, placed: dict[str, Placement], tests: list[str], ctx: dict) -> dict:
    texts = _texts(sorted(placed), ctx)
    return {**_identity(key, kind, sorted(placed), ctx), **_analysis(sorted(placed), texts, ctx),
            **_evidence(key, placed, tests, texts)}


def _unknown_counts(inv: dict) -> dict:
    cov = inv["coverage"]
    return {"unread": len(cov["unread"]), "skipped": len(cov["skipped"]),
            "unknown_roles": inv["roles"].get("unknown", 0), "submodules": len(cov.get("submodules") or [])}


def _manifest_unknowns(inv: dict) -> list[str]:
    return [f"`{row['path']}` is not assessed ({row['reason']}), so its licence and dependency declarations "
            "are unknown." for row in inv["coverage"].get("manifest_errors") or []]


def global_unknowns(inv: dict, sources: list[str]) -> list[str]:
    counts = _unknown_counts(inv)
    out = [*FIXED_UNKNOWNS, *(text.format(counts[key]) for key, text in COUNTED_UNKNOWNS if counts[key]),
           *_manifest_unknowns(inv)]
    if inv["source"]["kind"] == "web":
        return [*out, WEB_SOURCE]
    return out if sources else [*out, NO_SOURCE]


def _norm(manifest: str, target: object) -> str | None:
    if not isinstance(target, str) or not target.strip():
        return None
    joined = posixpath.normpath(posixpath.join(posixpath.dirname(manifest), target.strip()))
    return None if joined.startswith(("../", "/")) or joined == ".." else joined


def _candidates(manifest: str, *targets: object) -> tuple[str, ...]:
    return tuple(c for c in (_norm(manifest, t) for t in targets) if c)


def _npm_bins(manifest: str, data: dict) -> list[Declared]:
    bins = data.get("bin")
    if isinstance(bins, str):
        bins = {str(data.get("name") or posixpath.basename(bins)): bins}
    bins = bins if isinstance(bins, dict) else {}
    return [Declared(manifest, "command", str(name), _candidates(manifest, path)) for name, path in sorted(bins.items())]


def _npm_main(manifest: str, data: dict) -> list[Declared]:
    main = data.get("main")
    return [Declared(manifest, "main", str(main), _candidates(manifest, main))] if main else []


def _npm_scripts(manifest: str, data: dict) -> list[Declared]:
    scripts = data.get("scripts")
    return [Declared(manifest, "script", str(n), ()) for n in sorted(scripts)] if isinstance(scripts, dict) else []


def _npm_entries(manifest: str, text: str) -> list[Declared]:
    data = json.loads(text)
    app_scan.require_shallow(data)
    if not isinstance(data, dict):
        raise ValueError("not an object")
    return [*_npm_bins(manifest, data), *_npm_main(manifest, data), *_npm_scripts(manifest, data)]


def _module_paths(manifest: str, spec: object) -> tuple[str, ...]:
    module = spec.split(":")[0].strip().replace(".", "/") if isinstance(spec, str) else ""
    if not module:
        return ()
    return _candidates(manifest, *(f"{root}{module}{end}" for root in PY_ROOTS for end in PY_ENDS))


def _py_entries(manifest: str, text: str) -> list[Declared]:
    scripts = tomllib.loads(text).get("project", {}).get("scripts", {})
    return [Declared(manifest, "command", str(n), _module_paths(manifest, s)) for n, s in sorted(scripts.items())]


def _bin_paths(manifest: str, item: dict, package: object) -> tuple[str, ...]:
    if item.get("path"):
        return _candidates(manifest, item.get("path"))
    name = str(item["name"])
    main = ["src/main.rs"] if name == package else []
    return _candidates(manifest, f"src/bin/{name}.rs", f"src/bin/{name}/main.rs", *main)


def _cargo_entries(manifest: str, text: str) -> list[Declared]:
    data = tomllib.loads(text)
    package = (data.get("package") or {}).get("name")
    bins = [b for b in data.get("bin", []) if isinstance(b, dict) and b.get("name")]
    return [Declared(manifest, "command", str(b["name"]), _bin_paths(manifest, b, package)) for b in bins]


ENTRY_READERS = {"package.json": _npm_entries, "pyproject.toml": _py_entries, "Cargo.toml": _cargo_entries}


def _manifests(files: list[dict]) -> list[str]:
    return sorted(f["path"] for f in files
                  if f["role"] == "manifest" and posixpath.basename(f["path"]) in ENTRY_MANIFESTS)


def _read_entries(rel: str, ctx: dict) -> list[Declared] | None:
    text = acquire_app.read_text(ctx["root"] / rel, ctx["read_cap"])
    try:
        return ENTRY_READERS[posixpath.basename(rel)](rel, text) if text is not None else None
    except (ValueError, AttributeError, TypeError, RecursionError):
        return None


def _resolved(d: Declared, known: dict) -> Entry:
    return Entry(d.manifest, d.kind, d.name, next((c for c in d.candidates if c in known), None))


def entries(files: list[dict], ctx: dict) -> tuple[list[Entry], list[str]]:
    found, broken = [], []
    for rel in _manifests(files):
        read = _read_entries(rel, ctx)
        found += [_resolved(d, ctx["languages"]) for d in read or []]
        broken += [] if read is not None else [rel]
    return found, broken


def entry_targets(root: Path, files: list[dict], read_cap: int) -> tuple[set[str], list[str]]:
    ctx = {"root": root, "read_cap": read_cap, "languages": {f["path"]: f["language"] for f in files}}
    found, broken = entries(files, ctx)
    return {e.target for e in found if e.target and e.kind != "script"}, broken


def _unplaced_line(e: Entry, roles: dict[str, str]) -> str | None:
    if e.kind == "script" or roles.get(e.target or "") == "source":
        return None
    if e.target is None:
        return f"The entry `{e.name}` that `{e.manifest}` declares has no file in the inventory, so its code is not placed."
    return (f"The entry `{e.name}` that `{e.manifest}` declares runs `{e.target}`, which has the role "
            f"{roles[e.target]} and not source, so its code is not placed.")


def unplaced(found: list[Entry], roles: dict[str, str]) -> list[str]:
    return [line for line in (_unplaced_line(e, roles) for e in found) if line]


def _subcommand_lines(e: Entry, ctx: dict) -> list[str]:
    lang = ctx["languages"].get(e.target or "")
    text = acquire_app.read_text(ctx["root"] / e.target, ctx["read_cap"]) if lang else None
    found = tokenizer.subcommands(lang, text) if text else []
    return [f"`{e.name} {sub}` is a subcommand that `{e.target}` names." for sub in found]


def _entry_lines(e: Entry, ctx: dict) -> list[str]:
    if e.kind == "script":
        return [f"`{e.manifest}` declares the package script `{e.name}`."]
    if e.kind == "main":
        return [f"`{e.manifest}` declares the main module `{e.target or e.name}`."]
    runs = f", which runs `{e.target}`" if e.target else ""
    return [f"`{e.manifest}` declares the command `{e.name}`{runs}.", *_subcommand_lines(e, ctx)]


def _entry_capability(found: list[Entry], placed: dict[str, Placement], tests: list[str], ctx: dict) -> dict:
    cap = capability(ENTRY_ID, "entry", placed, tests, ctx)
    cap["behaviors"] = [line for e in found for line in _entry_lines(e, ctx)] + cap["behaviors"]
    cap["evidence_files"] = sorted(set(cap["evidence_files"]) | {e.manifest for e in found})
    cap["summary"] = (f"The entry points that {len(found)} manifest declaration(s) name: "
                      f"{len(placed)} source file(s).")
    return cap


def _paths(files: list[dict], wanted: str) -> list[str]:
    return [f["path"] for f in files if f["role"] == wanted]


def _target(inv: dict) -> dict:
    kind = "web" if inv["source"]["kind"] == "web" else "repo"
    return {"kind": kind, "source": inv["source"], "tree_sha256": inv["tree_sha256"],
            "primary_language": inv["primary_language"], "languages": inv["languages"]}


def _placements(sources: list[str], found: list[Entry], scope: frozenset[str]) -> dict[str, Placement]:
    placed = place(sources, scope)
    targets = {e.target for e in found if e.kind != "script"}
    return {rel: Placement(ENTRY_ID, "entry", None) if rel in targets else p for rel, p in placed.items()}


def _by_key(placed: dict[str, Placement]) -> dict[str, dict[str, Placement]]:
    out: dict[str, dict[str, Placement]] = defaultdict(dict)
    for rel, p in placed.items():
        out[p.key][rel] = p
    return out


def _folder_capabilities(groups: dict[str, dict[str, Placement]], tests: list[str], ctx: dict) -> list[dict]:
    layers = {p.layer for members in groups.values() for p in members.values() if p.layer}
    return [capability(key, kind_of(key, layers), members, tests_for(key, tests), ctx)
            for key, members in groups.items() if key != ENTRY_ID]


def _capabilities(files: list[dict], found: list[Entry], ctx: dict) -> list[dict]:
    tests = _paths(files, "test")
    groups = _by_key(_placements(_paths(files, "source"), found, ctx["scope"]))
    entry = [_entry_capability(found, groups.get(ENTRY_ID, {}), tests_for(ENTRY_ID, tests), ctx)] if found else []
    return sorted(_folder_capabilities(groups, tests, ctx) + entry, key=itemgetter("capability_id"))


def _broken_unknowns(broken: list[str]) -> list[str]:
    return [f"`{rel}` cannot be parsed, so its declared entries are not listed." for rel in broken]


def _package_name(rel: str, text: str) -> object:
    if rel == "package.json":
        data = json.loads(text)
        app_scan.require_shallow(data)
        return str(data.get("name") or "").rsplit("/", 1)[-1] if isinstance(data, dict) else None
    data = tomllib.loads(text)
    return (data.get("project") or data.get("package") or {}).get("name")


def _declared_name(rel: str, ctx: dict) -> object:
    text = acquire_app.read_text(ctx["root"] / rel, ctx["read_cap"])
    try:
        return _package_name(rel, text or "")
    except (ValueError, AttributeError, RecursionError):
        return None


def package_scope(files: list[dict], ctx: dict) -> frozenset[str]:
    rels = [f["path"] for f in files if f["path"] in ENTRY_MANIFESTS and f["sha256"] is not None]
    names = [_declared_name(rel, ctx) for rel in rels]
    return frozenset(slug(n) for n in names if isinstance(n, str) and n.strip())


def _context(root: Path, inv: dict, assets: dict, read_cap: int, clean: Callable[[str], str]) -> dict:
    ctx = {"root": root, "read_cap": read_cap, "assets": assets["assets"], "clean": clean,
           "languages": {f["path"]: f["language"] for f in inv["files"]}}
    ctx["scope"] = package_scope(inv["files"], ctx)
    return ctx


def build(task_id: str, root: Path, inv: dict, assets: dict, read_cap: int, clean: Callable[[str], str]) -> dict:
    return _document(task_id, inv, _context(root, inv, assets, read_cap, clean))


def _document(task_id: str, inv: dict, ctx: dict) -> dict:
    found, broken = entries(inv["files"], ctx)
    return {
        "schema_version": SCHEMA_VERSION, "task_id": task_id, "target": _target(inv),
        "licence": inv["licence"], "asset_manifest": ASSET_MANIFEST,
        "unknowns": (global_unknowns(inv, _paths(inv["files"], "source")) + _broken_unknowns(broken)
                     + unplaced(found, {f["path"]: f["role"] for f in inv["files"]})
                     + collision_unknowns(_paths(inv["files"], "source"), ctx["scope"])),
        "capabilities": _capabilities(inv["files"], found, ctx),
    }


SUMMARY_IDS = 30


def _capped(ids: list[str]) -> list[str]:
    return ids if len(ids) <= SUMMARY_IDS else [*ids[:SUMMARY_IDS], f"and {len(ids) - SUMMARY_IDS} more"]


def summary(path: Path, doc: dict) -> dict:
    caps = doc["capabilities"]
    kinds: dict[str, int] = defaultdict(int)
    for cap in caps:
        kinds[cap.get("kind", "feature")] += 1
    offered = [c["capability_id"] for c in caps if c.get("kind", "feature") in OFFERED]
    return {"artifact": str(path), "capabilities": len(caps), "kinds": dict(sorted(kinds.items())),
            "decisions": decisions(doc), "offered_for_build": _capped(offered),
            "global_unknowns": len(doc["unknowns"])}


def decisions(doc: dict) -> dict[str, int]:
    counts: dict[str, int] = defaultdict(int)
    for cap in doc["capabilities"]:
        counts[cap["decision"]] += 1
    return dict(sorted(counts.items()))


def brief(data: dict) -> str:
    rows = [f"  {json.dumps(k)}: {json.dumps(v, sort_keys=True)}" for k, v in sorted(data.items())]
    return "{\n" + ",\n".join(rows) + "\n}"
