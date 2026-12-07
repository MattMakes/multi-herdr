from __future__ import annotations

import os
import posixpath
import re
import stat
from collections import defaultdict, deque
from pathlib import Path

from . import tokenizer

NODE_ROLES = ("source", "test")
MAX_FILE_BYTES = 4 * 1024 * 1024
GO_MODULE = re.compile(r"^\s*module\s+\"?([^\s\"]+)", re.M)
JS_EXTENSIONS = (".ts", ".tsx", ".js", ".jsx", ".mjs", ".cjs")
SHELL_VAR_PREFIX = re.compile(r"^\$(?:\{[^}]*\}|\w+|\((?:[^()]|\([^()]*\))*\))/(.+)$")


def _dir(path: str) -> str:
    return posixpath.dirname(path)


def _plus(base: str, rel: str) -> str:
    return f"{base}/{rel}" if base else rel


def _join(base: str, rel: str) -> str | None:
    p = posixpath.normpath(posixpath.join(base, rel)) if (base or rel) else "."
    return None if p in (".", "..") or p.startswith(("../", "/")) else p


def _up(path: str, levels: int) -> str | None:
    for _ in range(levels):
        if not path:
            return None
        path = _dir(path)
    return path


def _read(root: Path, rel: str) -> str | None:
    path = root / rel
    try:
        if not stat.S_ISREG(os.lstat(path).st_mode):
            return None
        with open(path, "rb") as fh:
            data = fh.read(MAX_FILE_BYTES + 1)
    except OSError:
        return None
    return None if len(data) > MAX_FILE_BYTES else data.decode("utf-8", errors="replace")


class _Index:
    def __init__(self, nodes: dict[str, str], scans: dict[str, tokenizer.Scan], go_modules: dict[str, str]) -> None:
        self.paths = set(nodes)
        self.languages = nodes
        self.go_modules = sorted(go_modules.items(), key=lambda kv: (-len(kv[0]), kv[0]))
        self.by_dir: dict[str, list[str]] = defaultdict(list)
        self.by_name: dict[str, list[str]] = defaultdict(list)
        self.packages: dict[str, list[str]] = defaultdict(list)
        self.types: dict[str, list[str]] = defaultdict(list)
        self.swift_modules: dict[str, list[str]] = defaultdict(list)
        for path in sorted(nodes):
            self._add(path, nodes[path], scans.get(path))

    def _add(self, path: str, language: str, found: tokenizer.Scan | None) -> None:
        self.by_dir[_dir(path)].append(path)
        self.by_name[posixpath.basename(path)].append(path)
        stem = posixpath.splitext(posixpath.basename(path))[0]
        package = found.package if found else None
        sep = "\\" if language == "php" else "."
        family = {"kotlin": "java"}.get(language, language)
        if package:
            self.packages[f"{family}:{package}"].append(path)
        self.types[f"{family}:{_plus_sep(package, stem, sep)}"].append(path)
        if language == "swift":
            for segment in path.split("/")[:-1]:
                self.swift_modules[segment].append(path)

    def first(self, candidates) -> list[str]:
        for c in candidates:
            if c is not None and c in self.paths:
                return [c]
        return []

    def suffix(self, spec: str, src: str) -> list[str]:
        hits = [p for p in self.by_name.get(posixpath.basename(spec), ()) if p == spec or p.endswith("/" + spec)]
        if not hits:
            return []
        return [min(hits, key=lambda p: (-_shared(p, src), p))]

    def go_dir(self, spec: str) -> str | None:
        for module, folder in self.go_modules:
            if spec == module or spec.startswith(module + "/"):
                return _join(folder, spec[len(module):].lstrip("/")) or folder
        return None



def _plus_sep(package: str | None, stem: str, sep: str) -> str:
    return f"{package}{sep}{stem}" if package else stem


def _shared(a: str, b: str) -> int:
    n = 0
    for x, y in zip(a.split("/")[:-1], b.split("/")[:-1]):
        if x != y:
            break
        n += 1
    return n


def _others(paths, src: str) -> list[str]:
    return [p for p in paths if p != src]


def _r_js(ix: _Index, spec: str, src: str) -> list[str]:
    if not (spec in (".", "..") or spec.startswith(("./", "../"))):
        return []
    base = _join(_dir(src), spec)
    if base is None:
        return []
    stem = re.sub(r"\.(?:js|jsx|mjs|cjs)$", "", base)
    return ix.first([base, *(stem + e for e in JS_EXTENSIONS), *(base + "/index" + e for e in JS_EXTENSIONS)])


def _py_module(ix: _Index, bases: list[str | None], path: str) -> list[str]:
    for base in bases:
        if base is None:
            continue
        stem = (_join(base, path) if path else base) or ""
        hit = ix.first([stem + ".py", _plus(stem, "__init__.py")] if stem else ["__init__.py"])
        if hit:
            return hit
    return []


def _r_py(ix: _Index, spec: str, src: str) -> list[str]:
    module, _, names = spec.partition(":")
    level = len(module) - len(module.lstrip("."))
    bases = [_up(_dir(src), level - 1)] if level else list(dict.fromkeys(["", "src", _dir(src)]))
    path = module[level:].replace(".", "/")
    found = [p for name in names.split(",") if name for p in _py_module(ix, bases, _plus(path, name))]
    return found or _py_module(ix, bases, path)


def _rs_self_dir(src: str) -> str:
    stem = posixpath.splitext(posixpath.basename(src))[0]
    return _dir(src) if stem in ("main", "lib", "mod") else _plus(_dir(src), stem)


def _rs_crate_dir(ix: _Index, src: str) -> str | None:
    folder: str | None = _dir(src)
    while folder is not None:
        if ix.first([_plus(folder, "lib.rs"), _plus(folder, "main.rs")]):
            return folder
        folder = _up(folder, 1)
    return None


def _rs_module_file(ix: _Index, folder: str) -> list[str]:
    return ix.first([folder + ".rs" if folder else None, *(_plus(folder, n) for n in ("mod.rs", "lib.rs", "main.rs"))])


def _rs_walk(ix: _Index, folder: str | None, rest: list[str], fallback: bool) -> list[str]:
    if folder is None:
        return []
    for k in range(len(rest), 0, -1):
        p = _plus(folder, "/".join(rest[:k]))
        hit = ix.first([p + ".rs", p + "/mod.rs"])
        if hit:
            return hit
    return _rs_module_file(ix, folder) if fallback else []


def _r_rs_mod(ix: _Index, name: str, src: str) -> list[str]:
    folder = _rs_self_dir(src)
    return ix.first([_plus(folder, name + ".rs"), _plus(folder, name + "/mod.rs")])


def _r_rs_use(ix: _Index, spec: str, src: str) -> list[str]:
    segs = spec.split("::")
    while segs and segs[-1] == "self":
        segs.pop()
    if not segs:
        return []
    if segs[0] == "crate":
        return _rs_walk(ix, _rs_crate_dir(ix, src), segs[1:], True)
    folder: str | None = _rs_self_dir(src)
    supers = 0
    while segs and segs[0] in ("self", "super"):
        supers += segs.pop(0) == "super"
    folder = _up(folder, supers)
    return _rs_walk(ix, folder, segs, supers > 0)


def _r_go(ix: _Index, spec: str, src: str) -> list[str]:
    folder = _join(_dir(src), spec) if spec.startswith(("./", "../")) else ix.go_dir(spec)
    if folder is None:
        return []
    return _others((p for p in ix.by_dir.get(folder, ()) if p.endswith(".go") and not p.endswith("_test.go")), src)


def _typed(ix: _Index, family: str, spec: str, sep: str) -> list[str]:
    parts = spec.split(sep)
    for k in range(len(parts), 0, -1):
        hit = ix.types.get(f"{family}:{sep.join(parts[:k])}")
        if hit:
            return list(hit)
    return []


def _r_jvm(ix: _Index, spec: str, src: str) -> list[str]:
    if spec.endswith(".*"):
        return _others(ix.packages.get("java:" + spec[:-2]) or ix.types.get("java:" + spec[:-2], []), src)
    hit = _typed(ix, "java", spec, ".") if "." in spec else []
    if not hit and ix.languages[src] == "kotlin":
        hit = ix.packages.get("java:" + spec.rpartition(".")[0], [])
    return _others(hit, src)


def _r_swift(ix: _Index, spec: str, src: str) -> list[str]:
    own = set(src.split("/")[:-1])
    return [] if spec in own else _others(ix.swift_modules.get(spec, []), src)


def _r_cs(ix: _Index, spec: str, src: str) -> list[str]:
    return _others(ix.packages.get("csharp:" + spec) or _typed(ix, "csharp", spec, "."), src)


def _r_php_use(ix: _Index, spec: str, src: str) -> list[str]:
    return _others(_typed(ix, "php", spec.lstrip("\\"), "\\"), src)


def _r_php_file(ix: _Index, spec: str, src: str) -> list[str]:
    return ix.first([_join(_dir(src), spec), _join("", spec)])


def _r_php_dir(ix: _Index, spec: str, src: str) -> list[str]:
    return ix.first([_join(_dir(src), spec.lstrip("/"))])


def _r_c(ix: _Index, spec: str, src: str) -> list[str]:
    return ix.first([_join(_dir(src), spec), _join("", spec)]) or ix.suffix(spec, src)


def _r_rb_rel(ix: _Index, spec: str, src: str) -> list[str]:
    path = _join(_dir(src), spec)
    return ix.first([path if path is None or path.endswith(".rb") else path + ".rb"])


def _r_rb(ix: _Index, spec: str, src: str) -> list[str]:
    parts = src.split("/")[:-1]
    libs = ["/".join(parts[:i + 1]) for i, part in enumerate(parts) if part == "lib"]
    name = spec if spec.endswith(".rb") else spec + ".rb"
    return ix.first(_join(base, name) for base in dict.fromkeys(["", "lib", *libs]))


def _r_lua(ix: _Index, spec: str, src: str) -> list[str]:
    path = spec.replace(".", "/")
    bases = dict.fromkeys(["", "lua", "src", _dir(src)])
    return ix.first(c for base in bases for c in (_join(base, path + ".lua"), _join(base, path + "/init.lua")))


def _r_lua_file(ix: _Index, spec: str, src: str) -> list[str]:
    return ix.first([_join(_dir(src), spec), _join("", spec)])


def _r_sh(ix: _Index, spec: str, src: str) -> list[str]:
    m = SHELL_VAR_PREFIX.match(spec)
    if m:
        return ix.first([_join(_dir(src), m.group(1))])
    if "$" in spec:
        return []
    return ix.first([_join(_dir(src), spec), _join("", spec)])


RESOLVERS = {
    "js": _r_js, "py": _r_py, "rs-mod": _r_rs_mod, "rs-use": _r_rs_use, "go": _r_go, "jvm": _r_jvm,
    "swift": _r_swift, "cs": _r_cs, "php-use": _r_php_use, "php-file": _r_php_file, "php-dir": _r_php_dir,
    "c": _r_c, "rb-rel": _r_rb_rel, "rb": _r_rb, "lua": _r_lua, "lua-file": _r_lua_file, "sh": _r_sh,
}


class _Components:
    def __init__(self, edges: dict[str, set[str]]) -> None:
        self.edges = edges
        self.index: dict[str, int] = {}
        self.low: dict[str, int] = {}
        self.stack: list[str] = []
        self.on_stack: set[str] = set()
        self.found: list[list[str]] = []

    def run(self, nodes: list[str]) -> list[list[str]]:
        for root in nodes:
            if root not in self.index:
                self._visit(root)
        return self.found

    def _open(self, node: str, work: list) -> None:
        self.index[node] = self.low[node] = len(self.index)
        self.stack.append(node)
        self.on_stack.add(node)
        work.append((node, iter(sorted(self.edges.get(node, ())))))

    def _visit(self, root: str) -> None:
        work: list = []
        self._open(root, work)
        while work:
            node, successors = work[-1]
            nxt = next(successors, None)
            if nxt is None:
                work.pop()
                self._close(node, work[-1][0] if work else None)
            elif nxt not in self.index:
                self._open(nxt, work)
            elif nxt in self.on_stack:
                self.low[node] = min(self.low[node], self.index[nxt])

    def _close(self, node: str, parent: str | None) -> None:
        if parent is not None:
            self.low[parent] = min(self.low[parent], self.low[node])
        if self.low[node] != self.index[node]:
            return
        component = []
        while True:
            member = self.stack.pop()
            self.on_stack.discard(member)
            component.append(member)
            if member == node:
                break
        self.found.append(sorted(component))


def _back_edges(members: list[str], edges: dict[str, set[str]]) -> list[tuple[str, str]]:
    inside = set(members)
    state: dict[str, int] = {}
    out = []
    for root in members:
        if root in state:
            continue
        state[root] = 1
        work = [(root, iter(sorted(edges.get(root, set()) & inside)))]
        while work:
            node, successors = work[-1]
            nxt = next(successors, None)
            if nxt is None:
                state[node] = 2
                work.pop()
            elif state.get(nxt) == 1:
                out.append((node, nxt))
            elif nxt not in state:
                state[nxt] = 1
                work.append((nxt, iter(sorted(edges.get(nxt, set()) & inside))))
    return out


def _waves(nodes: list[str], deps: dict[str, set[str]]) -> dict[str, int]:
    waiting = {n: len(deps[n]) for n in nodes}
    needed_by: dict[str, list[str]] = defaultdict(list)
    for n in nodes:
        for d in deps[n]:
            needed_by[d].append(n)
    wave = dict.fromkeys(nodes, 1)
    ready = deque(n for n in nodes if not waiting[n])
    while ready:
        done = ready.popleft()
        for n in needed_by[done]:
            wave[n] = max(wave[n], wave[done] + 1)
            waiting[n] -= 1
            if not waiting[n]:
                ready.append(n)
    return wave


def layers(nodes: list[str], edges: dict[str, set[str]]) -> dict:
    cycles = sorted(c for c in _Components(edges).run(nodes) if len(c) > 1 or c[0] in edges.get(c[0], ()))
    breaks = sorted(b for c in cycles for b in _back_edges(c, edges))
    broken = set(breaks)
    deps = {n: {d for d in edges.get(n, ()) if (n, d) not in broken} for n in nodes}
    wave = _waves(nodes, deps)
    groups: dict[int, list[str]] = defaultdict(list)
    for n in nodes:
        groups[wave[n]].append(n)
    return {
        "cycles": cycles,
        "breaks": [{"from": a, "to": b} for a, b in breaks],
        "waves": [groups[w] for w in sorted(groups)],
        "deps": deps,
        "wave": wave,
    }


def _scan_nodes(root: Path, files: list[dict], nodes: dict[str, str]) -> tuple[dict, list[str]]:
    records = {f["path"]: f for f in files}
    scans, unread = {}, []
    for path in sorted(nodes):
        rec = records[path]
        text = None if rec.get("sha256") is None or rec.get("bytes", 0) > MAX_FILE_BYTES else _read(root, path)
        if text is None:
            unread.append(path)
        else:
            scans[path] = tokenizer.scan(nodes[path], text)
    return scans, unread


def _go_modules(root: Path, files: list[dict]) -> dict[str, str]:
    out = {}
    for f in sorted(files, key=lambda f: f["path"]):
        if posixpath.basename(f["path"]) == "go.mod":
            m = GO_MODULE.search(_read(root, f["path"]) or "")
            if m:
                out.setdefault(m.group(1), _dir(f["path"]))
    return out


def _file_edges(ix: _Index, scans: dict[str, tokenizer.Scan]) -> tuple[dict[str, set[str]], dict[str, int]]:
    edges: dict[str, set[str]] = {p: set() for p in ix.languages}
    misses = dict.fromkeys(ix.languages, 0)
    for path, found in scans.items():
        for kind, spec in found.imports:
            hit = RESOLVERS[kind](ix, spec, path)
            edges[path].update(hit)
            misses[path] += not hit
    return edges, misses


def _owners(capabilities: list[dict], paths: list[str]) -> dict[str, set[str]]:
    by_entry: dict[str, set[str]] = defaultdict(set)
    for cap in capabilities:
        for entry in cap["evidence_files"]:
            by_entry[entry.strip("/")].add(cap["capability_id"])
    owners = {}
    for path in paths:
        parts = path.split("/")
        found: set[str] = set()
        for k in range(len(parts), 0, -1):
            found |= by_entry.get("/".join(parts[:k]), set())
        owners[path] = found
    return owners


def _unit_edges(capabilities: list[dict], owners: dict[str, set[str]], file_edges: dict[str, set[str]]) -> dict:
    ids = {c["capability_id"] for c in capabilities}
    edges: dict[tuple[str, str], dict] = defaultdict(lambda: {"kinds": set(), "via": set()})
    for src, targets in file_edges.items():
        for dst in targets:
            for a in owners[src]:
                for b in owners[dst] - owners[src]:
                    edges[(a, b)]["kinds"].add("import")
                    edges[(a, b)]["via"].add((src, dst))
    for cap in capabilities:
        for dep in cap["depends_on"]:
            if dep in ids and dep != cap["capability_id"]:
                edges[(cap["capability_id"], dep)]["kinds"].add("declared")
    return edges


def _units(capabilities: list[dict], file_edges: dict[str, set[str]]) -> dict:
    ids = sorted({c["capability_id"] for c in capabilities})
    owners = _owners(capabilities, sorted(file_edges))
    edges = _unit_edges(capabilities, owners, file_edges)
    adjacency: dict[str, set[str]] = defaultdict(set)
    for a, b in edges:
        adjacency[a].add(b)
    layer = layers(ids, adjacency)
    nodes = [{"capability_id": c, "depends_on": sorted(layer["deps"][c]), "wave": layer["wave"][c],
              "files": sorted(p for p, o in owners.items() if c in o)} for c in ids]
    edge_rows = [{"from": a, "to": b, "kinds": sorted(e["kinds"]),
                  "via": [{"from": s, "to": d} for s, d in sorted(e["via"])]} for (a, b), e in sorted(edges.items())]
    return {"nodes": nodes, "edges": edge_rows, "cycles": layer["cycles"], "breaks": layer["breaks"],
            "waves": layer["waves"]}


def analyze(root: Path, files: list[dict], capabilities: list[dict]) -> dict:
    nodes = {f["path"]: f["language"] for f in files
             if f["role"] in NODE_ROLES and f["language"] in tokenizer.LANGUAGES}
    scans, unread = _scan_nodes(root, files, nodes)
    ix = _Index(nodes, scans, _go_modules(root, files))
    file_edges, misses = _file_edges(ix, scans)
    paths = sorted(nodes)
    layer = layers(paths, file_edges)
    units = _units(capabilities, file_edges)
    return {
        "schema_version": 1,
        "summary": {
            "files": len(paths), "edges": sum(len(v) for v in file_edges.values()),
            "unresolved": sum(misses.values()), "unread": len(unread), "file_cycles": len(layer["cycles"]),
            "unit_cycles": len(units["cycles"]), "waves": len(units["waves"]),
        },
        "files": {
            "nodes": [{"path": p, "language": nodes[p], "depends_on": sorted(file_edges[p]), "unresolved": misses[p]}
                      for p in paths],
            "unread": unread, "cycles": layer["cycles"], "breaks": layer["breaks"], "waves": layer["waves"],
        },
        "units": units,
    }
