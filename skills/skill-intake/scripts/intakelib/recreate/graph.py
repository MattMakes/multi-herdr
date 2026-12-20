from __future__ import annotations

import hashlib
import os
import posixpath
import re
import stat
from collections import defaultdict
from functools import partial
from pathlib import Path
from typing import NamedTuple

from . import tokenizer

NODE_ROLES = ("source", "test")
MAX_FILE_BYTES = 4 * 1024 * 1024
GO_MODULE = re.compile(r"^\s*module\s+\"?([^\s\"]+)", re.M)
JS_EXTENSIONS = (".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs")
JS_SUFFIX = re.compile(r"\.(?:js|jsx|mjs|cjs)$")
SHELL_VAR_PREFIX = re.compile(r"^\$(?:\{[^}]*\}|\w+|\((?:[^()]|\([^()]*\))*\))/(.+)$")
RUST_ROOT_FILES = ("mod.rs", "lib.rs", "main.rs")
PY_INIT = "__init__.py"


class SourceChanged(ValueError):
    pass


def _dir(path: str) -> str:
    return posixpath.dirname(path)


def _plus(base: str, rel: str) -> str:
    return f"{base}/{rel}" if base else rel


def _join(base: str, rel: str) -> str | None:
    p = posixpath.normpath(posixpath.join(base, rel)) if (base or rel) else "."
    if p == ".":
        return ""
    return None if p == ".." or p.startswith(("../", "/")) else p


def _up(path: str | None, levels: int) -> str | None:
    for _ in range(levels):
        path = _dir(path) if path else None
    return path


def _stem(path: str) -> str:
    return posixpath.splitext(posixpath.basename(path))[0]


def _parts(rel: str) -> list[str] | None:
    parts = rel.split("/")
    if rel.startswith("/") or any(p in ("", ".", "..") for p in parts) or "\0" in rel:
        return None
    return parts


def _open_dir(name, parent: int | None) -> int:
    return os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)


class Tree(NamedTuple):
    anchor: Path
    prefix: tuple[str, ...]


def _open_beneath(root: Tree, parts: list[str]) -> int:
    fd = _open_dir(root.anchor, None)
    try:
        for part in [*root.prefix, *parts[:-1]]:
            nxt = _open_dir(part, fd)
            os.close(fd)
            fd = nxt
        return os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fd)
    finally:
        os.close(fd)


def _read_fd(fd: int) -> bytes | None:
    with os.fdopen(fd, "rb") as fh:
        if not stat.S_ISREG(os.fstat(fh.fileno()).st_mode):
            return None
        return fh.read(MAX_FILE_BYTES + 1)


def _read(root: Tree, rel: str) -> bytes | None:
    parts = _parts(rel)
    try:
        data = _read_fd(_open_beneath(root, parts)) if parts else None
    except OSError:
        return None
    return None if data is None or len(data) > MAX_FILE_BYTES else data


def _family(language: str) -> str:
    return "java" if language == "kotlin" else language


def _type_key(path: str, language: str, package: str | None) -> str:
    sep = "\\" if language == "php" else "."
    name = f"{package}{sep}{_stem(path)}" if package else _stem(path)
    return f"{_family(language)}:{name}"


def _group(paths, key) -> dict[str, list[str]]:
    out: dict[str, list[str]] = defaultdict(list)
    for p in sorted(paths):
        out[key(p)].append(p)
    return out


def _declarations(nodes: dict[str, str], scans: dict) -> tuple[dict, dict]:
    packages: dict[str, list[str]] = defaultdict(list)
    types: dict[str, list[str]] = defaultdict(list)
    for path in sorted(nodes):
        package = scans[path].package if path in scans else None
        types[_type_key(path, nodes[path], package)].append(path)
        if package:
            packages[f"{_family(nodes[path])}:{package}"].append(path)
    return packages, types


def _swift_modules(nodes: dict[str, str]) -> dict[str, list[str]]:
    out: dict[str, list[str]] = defaultdict(list)
    for path in sorted(p for p, language in nodes.items() if language == "swift"):
        for segment in path.split("/")[:-1]:
            out[segment].append(path)
    return out


def _shared(a: str, b: str) -> int:
    n = 0
    for x, y in zip(a.split("/")[:-1], b.split("/")[:-1]):
        if x != y:
            break
        n += 1
    return n


class _Index:
    def __init__(self, nodes: dict[str, str], scans: dict, go_modules: dict[str, str]) -> None:
        self.paths = set(nodes)
        self.languages = nodes
        self.go_modules = sorted(go_modules.items(), key=lambda kv: (-len(kv[0]), kv[0]))
        self.by_dir = _group(nodes, _dir)
        self.by_name = _group(nodes, posixpath.basename)
        self.packages, self.types = _declarations(nodes, scans)
        self.swift_modules = _swift_modules(nodes)

    def first(self, candidates) -> list[str]:
        for c in candidates:
            if c is not None and c in self.paths:
                return [c]
        return []

    def suffix(self, spec: str, src: str) -> list[str]:
        hits = [p for p in self.by_name.get(posixpath.basename(spec), ()) if p == spec or p.endswith("/" + spec)]
        return [min(hits, key=lambda p: (-_shared(p, src), p))] if hits else []

    def go_dir(self, spec: str) -> str | None:
        for module, folder in self.go_modules:
            if spec == module or spec.startswith(module + "/"):
                return _join(folder, spec[len(module):].lstrip("/")) or folder
        return None


def _others(paths, src: str) -> list[str]:
    return [p for p in paths if p != src]


def _r_js(ix: _Index, spec: str, src: str) -> list[str]:
    relative = spec in (".", "..") or spec.startswith(("./", "../"))
    base = _join(_dir(src), spec) if relative else None
    if base is None:
        return []
    stem = JS_SUFFIX.sub("", base)
    files = [base, *(stem + e for e in JS_EXTENSIONS)] if base else []
    return ix.first([*files, *(_plus(base, "index" + e) for e in JS_EXTENSIONS)])


def _py_candidates(base: str, path: str) -> list[str | None]:
    stem = (_join(base, path) if path else base) or ""
    return [stem + ".py", _plus(stem, "__init__.py")] if stem else ["__init__.py"]


def _py_target(spec: str, src: str) -> tuple[list[str | None], str, list[str]]:
    module, names = spec.split(":", 1)
    level = len(module) - len(module.lstrip("."))
    bases = [_up(_dir(src), level - 1)] if level else list(dict.fromkeys(["", "src", _dir(src)]))
    return bases, module[level:].replace(".", "/"), [name for name in names.split(",") if name]


class _PyHit(NamedTuple):
    base: str
    path: str
    named: list[list[str]]
    module: list[str]
    symbols: bool


def _py_in(ix: _Index, base: str, path: str, names: list[str]) -> _PyHit | None:
    named = [ix.first(_py_candidates(base, _plus(path, name))) for name in names]
    module = ix.first(_py_candidates(base, path))
    if not (module or any(named)):
        return None
    return _PyHit(base, path, named, module, not names or not all(named))


def _py_root(ix: _Index, spec: str, src: str) -> _PyHit | None:
    bases, path, names = _py_target(spec, src)
    for base in bases:
        hit = _py_in(ix, base, path, names) if base is not None else None
        if hit:
            return hit
    return None


def _py_packages(ix: _Index, base: str, path: str) -> list[str]:
    segments = path.split("/") if path else []
    return [p for k in range(1, len(segments)) for p in ix.first([_plus(_plus(base, "/".join(segments[:k])), PY_INIT)])]


def _own_package(target: str, src: str) -> bool:
    folder = _dir(target)
    return posixpath.basename(target) == PY_INIT and (not folder or src.startswith(folder + "/"))


def _py_edges(ix: _Index, hit: _PyHit, src: str) -> list[str]:
    inferred = [*([] if hit.symbols else hit.module), *_py_packages(ix, hit.base, hit.path)]
    kept = [p for p in inferred if not _own_package(p, src)]
    named = [p for paths in hit.named for p in paths]
    return list(dict.fromkeys([*named, *(hit.module if hit.symbols else []), *kept]))


def _r_py(ix: _Index, spec: str, src: str) -> list[str]:
    hit = _py_root(ix, spec, src)
    return _py_edges(ix, hit, src) if hit else []


def _rs_self_dir(src: str) -> str:
    return _dir(src) if _stem(src) in ("main", "lib", "mod") else _plus(_dir(src), _stem(src))


def _rs_crate_dir(ix: _Index, src: str) -> str | None:
    folder: str | None = _dir(src)
    while folder is not None and not ix.first([_plus(folder, "lib.rs"), _plus(folder, "main.rs")]):
        folder = _up(folder, 1)
    return folder


def _rs_module_file(ix: _Index, folder: str) -> list[str]:
    return ix.first([folder + ".rs" if folder else None, *(_plus(folder, n) for n in RUST_ROOT_FILES)])


def _rs_walk(ix: _Index, folder: str | None, rest: list[str], fallback: bool) -> list[str]:
    if folder is None:
        return []
    for k in range(len(rest), 0, -1):
        hit = ix.first([_plus(folder, "/".join(rest[:k])) + ".rs", _plus(folder, "/".join(rest[:k])) + "/mod.rs"])
        if hit:
            return hit
    return _rs_module_file(ix, folder) if fallback else []


def _r_rs_mod(ix: _Index, name: str, src: str) -> list[str]:
    folder = _rs_self_dir(src)
    return ix.first([_plus(folder, name + ".rs"), _plus(folder, name + "/mod.rs")])


def _rs_segments(spec: str) -> list[str]:
    segs = spec.split("::")
    while segs and segs[-1] == "self":
        segs.pop()
    return segs


def _rs_relative(segs: list[str]) -> tuple[int, list[str]]:
    n = 0
    while n < len(segs) and segs[n] in ("self", "super"):
        n += 1
    return segs[:n].count("super"), segs[n:]


def _r_rs_use(ix: _Index, spec: str, src: str) -> list[str]:
    segs = _rs_segments(spec)
    if segs[:1] == ["crate"]:
        return _rs_walk(ix, _rs_crate_dir(ix, src), segs[1:], True)
    supers, rest = _rs_relative(segs)
    return _rs_walk(ix, _up(_rs_self_dir(src), supers), rest, supers > 0)


def _go_files(ix: _Index, folder: str | None) -> list[str]:
    files = ix.by_dir.get(folder, ()) if folder is not None else ()
    return [p for p in files if p.endswith(".go") and not p.endswith("_test.go")]


def _r_go(ix: _Index, spec: str, src: str) -> list[str]:
    folder = _join(_dir(src), spec) if spec.startswith(("./", "../")) else ix.go_dir(spec)
    return _others(_go_files(ix, folder), src)


def _typed(ix: _Index, family: str, spec: str, sep: str) -> list[str]:
    parts = spec.split(sep)
    for k in range(len(parts), 0, -1):
        hit = ix.types.get(f"{family}:{sep.join(parts[:k])}")
        if hit:
            return list(hit)
    return []


def _jvm_wildcard(ix: _Index, name: str) -> list[str]:
    return ix.packages.get("java:" + name) or ix.types.get("java:" + name, [])


def _kotlin_package(ix: _Index, spec: str, src: str) -> list[str]:
    return ix.packages.get("java:" + spec.rpartition(".")[0], []) if ix.languages[src] == "kotlin" else []


def _r_jvm(ix: _Index, spec: str, src: str) -> list[str]:
    if spec.endswith(".*"):
        return _others(_jvm_wildcard(ix, spec[:-2]), src)
    return _others(_typed(ix, "java", spec, ".") or _kotlin_package(ix, spec, src), src)


def _r_swift(ix: _Index, spec: str, src: str) -> list[str]:
    return [] if spec in src.split("/")[:-1] else _others(ix.swift_modules.get(spec, []), src)


def _r_cs(ix: _Index, spec: str, src: str) -> list[str]:
    return _others(ix.packages.get("csharp:" + spec) or _typed(ix, "csharp", spec, "."), src)


def _r_php_use(ix: _Index, spec: str, src: str) -> list[str]:
    return _others(_typed(ix, "php", spec.lstrip("\\"), "\\"), src)


def _r_beside(ix: _Index, spec: str, src: str) -> list[str]:
    return ix.first([_join(_dir(src), spec), _join("", spec)])


def _r_php_dir(ix: _Index, spec: str, src: str) -> list[str]:
    return ix.first([_join(_dir(src), spec.lstrip("/"))])


def _r_c(ix: _Index, spec: str, src: str) -> list[str]:
    return _r_beside(ix, spec, src) or ix.suffix(spec, src)


def _r_rb_rel(ix: _Index, spec: str, src: str) -> list[str]:
    return ix.first([_join(_dir(src), spec if spec.endswith(".rb") else spec + ".rb")])


def _ruby_bases(src: str) -> list[str]:
    parts = src.split("/")[:-1]
    libs = ["/".join(parts[:i + 1]) for i, part in enumerate(parts) if part == "lib"]
    return list(dict.fromkeys(["", "lib", *libs]))


def _r_rb(ix: _Index, spec: str, src: str) -> list[str]:
    name = spec if spec.endswith(".rb") else spec + ".rb"
    return ix.first(_join(base, name) for base in _ruby_bases(src))


def _r_lua(ix: _Index, spec: str, src: str) -> list[str]:
    path = spec.replace(".", "/")
    bases = dict.fromkeys(["", "lua", "src", _dir(src)])
    return ix.first(c for base in bases for c in (_join(base, path + ".lua"), _join(base, path + "/init.lua")))


def _r_sh(ix: _Index, spec: str, src: str) -> list[str]:
    m = SHELL_VAR_PREFIX.match(spec)
    if m:
        return ix.first([_join(_dir(src), m.group(1))])
    return [] if "$" in spec else _r_beside(ix, spec, src)


RESOLVERS = {
    "js": _r_js, "py": _r_py, "rs-mod": _r_rs_mod, "rs-use": _r_rs_use, "go": _r_go, "jvm": _r_jvm,
    "swift": _r_swift, "cs": _r_cs, "php-use": _r_php_use, "php-file": _r_beside, "php-dir": _r_php_dir,
    "c": _r_c, "rb-rel": _r_rb_rel, "rb": _r_rb, "lua": _r_lua, "lua-file": _r_beside, "sh": _r_sh,
}


def _successors(edges: dict[str, set[str]], node: str) -> list[str]:
    return sorted(edges.get(node, ()))


def _inside(edges: dict[str, set[str]], members: frozenset, node: str) -> list[str]:
    return sorted(edges.get(node, set()) & members)


def _reverse(edges: dict[str, set[str]]) -> dict[str, set[str]]:
    out: dict[str, set[str]] = defaultdict(set)
    for a, targets in edges.items():
        for b in targets:
            out[b].add(a)
    return out


def _first_unseen(nodes, seen: set[str]) -> str | None:
    for n in nodes:
        if n not in seen:
            return n
    return None


class _Postorder:
    def __init__(self, successors) -> None:
        self.successors = successors
        self.seen: set[str] = set()

    def tree(self, root: str) -> list[str]:
        order: list[str] = []
        work: list = []
        self._enter(root, work)
        while work:
            self._advance(work, order)
        return order

    def _enter(self, node: str, work: list) -> None:
        self.seen.add(node)
        work.append((node, iter(self.successors(node))))

    def _advance(self, work: list, order: list[str]) -> None:
        node, rest = work[-1]
        nxt = _first_unseen(rest, self.seen)
        if nxt is None:
            order.append(node)
            work.pop()
        else:
            self._enter(nxt, work)


def _forest(roots, successors) -> list[list[str]]:
    walk = _Postorder(successors)
    return [walk.tree(r) for r in roots if r not in walk.seen]


def _components(nodes: list[str], edges: dict[str, set[str]]) -> list[list[str]]:
    order = [n for tree in _forest(nodes, partial(_successors, edges)) for n in tree]
    return [sorted(tree) for tree in _forest(reversed(order), partial(_successors, _reverse(edges)))]


class _BackEdges:
    def __init__(self, successors) -> None:
        self.successors = successors
        self.seen: set[str] = set()
        self.active: set[str] = set()
        self.found: list[tuple[str, str]] = []

    def run(self, members: list[str]) -> list[tuple[str, str]]:
        for root in members:
            if root not in self.seen:
                self._search(root)
        return self.found

    def _push(self, node: str, work: list) -> None:
        self.seen.add(node)
        self.active.add(node)
        work.append((node, iter(self.successors(node))))

    def _search(self, root: str) -> None:
        work: list = []
        self._push(root, work)
        while work:
            self._step(work)

    def _step(self, work: list) -> None:
        node, rest = work[-1]
        nxt = next(rest, None)
        if nxt is None:
            self.active.discard(node)
            work.pop()
        elif nxt in self.active:
            self.found.append((node, nxt))
        elif nxt not in self.seen:
            self._push(nxt, work)


def _is_cycle(component: list[str], edges: dict[str, set[str]]) -> bool:
    return len(component) > 1 or component[0] in edges.get(component[0], ())


def _breaks(cycles: list[list[str]], edges: dict[str, set[str]]) -> list[tuple[str, str]]:
    return sorted(b for c in cycles for b in _BackEdges(partial(_inside, edges, frozenset(c))).run(c))


def _without(nodes: list[str], edges: dict[str, set[str]], broken: set) -> dict[str, set[str]]:
    return {n: {d for d in edges.get(n, ()) if (n, d) not in broken} for n in nodes}


def _waves(nodes: list[str], deps: dict[str, set[str]]) -> dict[str, int]:
    wave: dict[str, int] = {}
    for tree in _forest(nodes, partial(_successors, deps)):
        for n in tree:
            wave[n] = 1 + max((wave[d] for d in deps[n]), default=0)
    return wave


def _grouped(nodes: list[str], wave: dict[str, int]) -> list[list[str]]:
    groups: dict[int, list[str]] = defaultdict(list)
    for n in nodes:
        groups[wave[n]].append(n)
    return [groups[w] for w in sorted(groups)]


def _pairs(pairs) -> list[dict]:
    return [{"from": a, "to": b} for a, b in pairs]


def layers(nodes: list[str], edges: dict[str, set[str]]) -> dict:
    cycles = sorted(c for c in _components(nodes, edges) if _is_cycle(c, edges))
    breaks = _breaks(cycles, edges)
    deps = _without(nodes, edges, set(breaks))
    wave = _waves(nodes, deps)
    return {"cycles": cycles, "breaks": _pairs(breaks), "waves": _grouped(nodes, wave), "deps": deps, "wave": wave}


def _node_text(root: Tree, record: dict) -> str | None:
    if record.get("sha256") is None or record.get("bytes", 0) > MAX_FILE_BYTES:
        return None
    data = _read(root, record["path"])
    if data is not None and hashlib.sha256(data).hexdigest() != record["sha256"]:
        raise SourceChanged(f"{record['path']} in the quarantine differs from its inventory record; "
                            "the graph reads only the acquired bytes")
    return None if data is None else data.decode("utf-8", errors="replace")


def _scan_one(language: str, text: str | None) -> tokenizer.Scan | None:
    if text is None:
        return None
    try:
        return tokenizer.scan(language, text)
    except tokenizer.ScanLimit:
        return None


def _scan_nodes(root: Tree, records: dict[str, dict], nodes: dict[str, str]) -> dict:
    scans = {p: _scan_one(nodes[p], _node_text(root, records[p])) for p in sorted(nodes)}
    return {p: s for p, s in scans.items() if s is not None}


def _go_modules(root: Tree, files: list[dict]) -> dict[str, str]:
    out: dict[str, str] = {}
    for record in sorted((f for f in files if posixpath.basename(f["path"]) == "go.mod"), key=lambda f: f["path"]):
        m = GO_MODULE.search(_node_text(root, record) or "")
        if m:
            out.setdefault(m.group(1), _dir(record["path"]))
    return out


def _resolve_file(ix: _Index, path: str, found) -> tuple[set[str], int]:
    hits = [RESOLVERS[kind](ix, spec, path) for kind, spec in (found.imports if found else ())]
    return {p for hit in hits for p in hit}, sum(1 for hit in hits if not hit)


def _file_edges(ix: _Index, scans: dict) -> tuple[dict[str, set[str]], dict[str, int]]:
    results = {p: _resolve_file(ix, p, scans.get(p)) for p in sorted(ix.languages)}
    return {p: r[0] for p, r in results.items()}, {p: r[1] for p, r in results.items()}


def _evidence_index(capabilities: list[dict]) -> dict[str, set[str]]:
    by_entry: dict[str, set[str]] = defaultdict(set)
    for cap in capabilities:
        for entry in cap["evidence_files"]:
            by_entry[entry.strip("/")].add(cap["capability_id"])
    return by_entry


def _owners_of(path: str, by_entry: dict[str, set[str]]) -> set[str]:
    parts = path.split("/")
    return set().union(*(by_entry.get("/".join(parts[:k]), set()) for k in range(1, len(parts) + 1)))


def _owners(capabilities: list[dict], paths: list[str]) -> dict[str, set[str]]:
    by_entry = _evidence_index(capabilities)
    return {p: _owners_of(p, by_entry) for p in paths}


def _new_edge() -> dict:
    return {"kinds": set(), "via": set()}


def _mark(edges: dict, pair: tuple[str, str], kind: str, via: tuple[str, str] | None) -> None:
    edges[pair]["kinds"].add(kind)
    if via:
        edges[pair]["via"].add(via)


def _reach_of(path: str, owners: dict[str, set[str]], reach: dict[str, set[str]]) -> set[str]:
    return {path} if owners[path] else reach[path]


def _leaving(component: list[str], file_edges: dict[str, set[str]]) -> set[str]:
    return {d for m in component for d in file_edges[m]} - set(component)


def _component_reach(component: list[str], file_edges: dict[str, set[str]], owners: dict[str, set[str]],
                     reach: dict[str, set[str]]) -> set[str]:
    return set().union(*(_reach_of(d, owners, reach) for d in _leaving(component, file_edges)))


def _owned_reach(file_edges: dict[str, set[str]], owners: dict[str, set[str]]) -> dict[str, set[str]]:
    free = frozenset(p for p in file_edges if not owners[p])
    free_edges = {p: file_edges[p] & free for p in free}
    reach: dict[str, set[str]] = {}
    for component in reversed(_components(sorted(free), free_edges)):
        found = _component_reach(component, file_edges, owners, reach)
        reach.update(dict.fromkeys(component, found))
    return reach


def _owned_targets(src: str, file_edges: dict[str, set[str]], owners: dict[str, set[str]],
                   reach: dict[str, set[str]]) -> list[str]:
    return sorted(set().union(*(_reach_of(d, owners, reach) for d in file_edges[src])))


def _file_pairs(file_edges: dict[str, set[str]], owners: dict[str, set[str]]) -> list[tuple[str, str]]:
    reach = _owned_reach(file_edges, owners)
    return [(s, d) for s in sorted(file_edges) if owners[s] for d in _owned_targets(s, file_edges, owners, reach)]


def _owner_pairs(src_owners: set[str], dst_owners: set[str]) -> list[tuple[str, str]]:
    return [(a, b) for a in sorted(src_owners) for b in sorted(dst_owners - src_owners)]


def _declared_pairs(capabilities: list[dict]) -> list[tuple[str, str]]:
    ids = {c["capability_id"] for c in capabilities}
    return [(c["capability_id"], d) for c in capabilities for d in c["depends_on"]
            if d in ids and d != c["capability_id"]]


def _unit_edges(capabilities: list[dict], owners: dict[str, set[str]], file_edges: dict[str, set[str]]) -> dict:
    edges: dict = defaultdict(_new_edge)
    for src, dst in _file_pairs(file_edges, owners):
        for pair in _owner_pairs(owners[src], owners[dst]):
            _mark(edges, pair, "import", (src, dst))
    for pair in _declared_pairs(capabilities):
        _mark(edges, pair, "declared", None)
    return edges


def _adjacency(edges: dict) -> dict[str, set[str]]:
    out: dict[str, set[str]] = defaultdict(set)
    for a, b in edges:
        out[a].add(b)
    return out


def _files_by_owner(owners: dict[str, set[str]]) -> dict[str, list[str]]:
    out: dict[str, list[str]] = defaultdict(list)
    for path in sorted(owners):
        for cap in owners[path]:
            out[cap].append(path)
    return out


def _unit_node(cid: str, layer: dict, files: dict[str, list[str]]) -> dict:
    return {"capability_id": cid, "depends_on": sorted(layer["deps"][cid]), "wave": layer["wave"][cid],
            "files": files.get(cid, [])}


def _edge_row(pair: tuple[str, str], edge: dict) -> dict:
    return {"from": pair[0], "to": pair[1], "kinds": sorted(edge["kinds"]), "via": _pairs(sorted(edge["via"]))}


def _test_only(edge: dict, tests: frozenset) -> bool:
    return edge["kinds"] == {"import"} and all(src in tests for src, _ in edge["via"])


def _rows(edges: dict, test_only: bool, tests: frozenset) -> list[dict]:
    return [_edge_row(pair, e) for pair, e in sorted(edges.items()) if _test_only(e, tests) == test_only]


def _runtime(edges: dict, tests: frozenset) -> dict[str, set[str]]:
    return _adjacency({pair: e for pair, e in edges.items() if not _test_only(e, tests)})


def _unit_nodes(ids: list[str], layer: dict, owners: dict[str, set[str]]) -> list[dict]:
    files = _files_by_owner(owners)
    return [_unit_node(c, layer, files) for c in ids]


def _units(capabilities: list[dict], file_edges: dict[str, set[str]], tests: frozenset) -> dict:
    owners = _owners(capabilities, sorted(file_edges))
    edges = _unit_edges(capabilities, owners, file_edges)
    ids = sorted({c["capability_id"] for c in capabilities})
    layer = layers(ids, _runtime(edges, tests))
    return {"nodes": _unit_nodes(ids, layer, owners), "edges": _rows(edges, False, tests),
            "test_only_edges": _rows(edges, True, tests),
            "cycles": layer["cycles"], "breaks": layer["breaks"], "waves": layer["waves"]}


class FileGraph(NamedTuple):
    nodes: dict[str, str]
    edges: dict[str, set[str]]
    misses: dict[str, int]
    unread: list[str]


def _file_nodes(fg: FileGraph) -> list[dict]:
    return [{"path": p, "language": fg.nodes[p], "depends_on": sorted(fg.edges[p]), "unresolved": fg.misses[p]}
            for p in sorted(fg.nodes)]


def _summary(fg: FileGraph, cycles: int, units: dict) -> dict:
    return {"files": len(fg.edges), "edges": sum(map(len, fg.edges.values())),
            "unresolved": sum(fg.misses.values()), "unread": len(fg.unread), "file_cycles": cycles,
            "unit_cycles": len(units["cycles"]), "waves": len(units["waves"])}


def _graph_nodes(files: list[dict]) -> dict[str, str]:
    return {f["path"]: f["language"] for f in files
            if f["role"] in NODE_ROLES and f["language"] in tokenizer.LANGUAGES}


def _file_section(fg: FileGraph) -> dict:
    layer = layers(sorted(fg.nodes), fg.edges)
    return {"nodes": _file_nodes(fg), "unread": fg.unread, "cycles": layer["cycles"], "breaks": layer["breaks"],
            "waves": layer["waves"]}


def _file_graph(root: Tree, files: list[dict]) -> FileGraph:
    nodes = _graph_nodes(files)
    scans = _scan_nodes(root, {f["path"]: f for f in files}, nodes)
    edges, misses = _file_edges(_Index(nodes, scans, _go_modules(root, files)), scans)
    return FileGraph(nodes, edges, misses, [p for p in sorted(nodes) if p not in scans])


def _breaks_by_cycle(section: dict) -> dict[int, list[dict]]:
    index = {node: k for k, members in enumerate(section["cycles"]) for node in members}
    grouped: dict[int, list[dict]] = defaultdict(list)
    for b in section["breaks"]:
        k = index.get(b["from"])
        if k is not None and index.get(b["to"]) == k:
            grouped[k].append(b)
    return grouped


def _cycle_rows(level: str, section: dict) -> list[dict]:
    grouped = _breaks_by_cycle(section)
    return [{"level": level, "members": members, "breaks": grouped[k]}
            for k, members in enumerate(section["cycles"])]


def analyze(root: Path, files: list[dict], capabilities: list[dict], anchor: Path | None = None) -> dict:
    top = root if anchor is None else anchor
    fg = _file_graph(Tree(top, root.relative_to(top).parts), files)
    units = _units(capabilities, fg.edges, frozenset(f["path"] for f in files if f["role"] == "test"))
    section = _file_section(fg)
    return {"schema_version": 1, "summary": _summary(fg, len(section["cycles"]), units), "files": section,
            "units": units, "cycles": _cycle_rows("files", section) + _cycle_rows("units", units)}
