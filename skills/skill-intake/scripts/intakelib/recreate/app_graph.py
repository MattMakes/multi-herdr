from __future__ import annotations

import hashlib
import json
import os
import posixpath
import re
import stat
from collections import Counter, deque
from pathlib import Path
from typing import NamedTuple

from . import app_scan

MAX_MODULE_BYTES = 4 * 1024 * 1024
MAX_CONFIG_BYTES = 1024 * 1024
MAX_SCRIPT_BYTES = 32 * 1024 * 1024
MAX_MODULES = 20000
MAX_EXTENDS = 8
CLAUSE_LIMIT = 400
ARG_LIMIT = 16
COMMENT_ENDS = {"/": ("\n", 0), "*": ("*/", 2)}
DEPTH = {"(": 1, "{": 1, "[": 1, ")": -1, "}": -1, "]": -1}
CODE_SUFFIXES = (".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts")
MODULE_EXTS = (".ts", ".tsx", ".d.ts", ".js", ".jsx", ".mjs", ".cjs", ".mts", ".cts")
TS_FOR_JS = {".js": (".ts", ".tsx", ".d.ts"), ".jsx": (".tsx",), ".mjs": (".mts",), ".cjs": (".cts",)}
CONFIG_NAMES = ("tsconfig.json", "jsconfig.json")
HTML_SUFFIXES = (".html", ".htm")
SKIPPED_ROLES = frozenset(("vendor",))
NODE_BUILTINS = frozenset((
    "assert", "async_hooks", "buffer", "child_process", "cluster", "console", "constants", "crypto", "dgram",
    "diagnostics_channel", "dns", "domain", "events", "fs", "http", "http2", "https", "inspector", "module", "net",
    "os", "path", "perf_hooks", "process", "punycode", "querystring", "readline", "repl", "stream",
    "string_decoder", "sys", "timers", "tls", "trace_events", "tty", "url", "util", "v8", "vm", "wasi",
    "worker_threads", "zlib"))
REGEX_AFTER_WORDS = frozenset(("return", "typeof", "case", "do", "else", "in", "of", "new", "delete", "void",
                               "throw", "instanceof", "yield", "await"))
CLAUSE_STOPS = frozenset((";", "(", "=", "import", "export"))
IPC_METHODS = {
    "ipcMain": {"handle": "ipc-handle", "handleOnce": "ipc-handle", "on": "ipc-handle", "once": "ipc-handle"},
    "ipcRenderer": {"invoke": "ipc-send", "send": "ipc-send", "sendSync": "ipc-send", "on": "ipc-listen",
                    "once": "ipc-listen"},
    "webContents": {"send": "ipc-send"},
}
SIGNALS = {"ipcMain": "main", "contextBridge": "preload", "ipcRenderer": "renderer"}
FORK_RECEIVERS = frozenset(("child_process", "utilityProcess", "cp"))
WORKER_CLASSES = frozenset(("Worker", "SharedWorker"))
IMPORT_KINDS = frozenset(("import", "dynamic-import"))
WORD = re.compile(r"(?:[^\W\d]|\$)[\w$]*")
NUMBER = re.compile(r"\d[\w.]*")
SPACE = re.compile(r"[^\S\n]+")
STRING_BODY = {q: re.compile(r"(?:\\[\s\S]|[^\\\n%s])*" % q) for q in "'\""}
REGEX_BODY = re.compile(r"(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n\[])*")
REGEX_FLAGS = re.compile(r"[\w$]*")
JSONC_COMMENT = re.compile(r'"(?:\\.|[^"\\])*"|//[^\n]*|/\*[\s\S]*?(?:\*/|\Z)')
JSONC_COMMA = re.compile(r'"(?:\\.|[^"\\])*"|,(?=\s*[}\]])')
SCRIPT_SRC = re.compile(r"""<script\b[^>]*?\bsrc\s*=\s*["']([^"']+)["']""", re.I)
GYP_TARGET = re.compile(r"""['"]target_name['"]\s*:\s*['"]([^'"\n]+)['"]""")
SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:/*")
CAPTURE_FILE = re.compile(r"^runs/(w-[0-9a-f]{16})/scripts/[0-9a-f]{64}\.(js|src)\Z")
HEX64 = re.compile(r"^[0-9a-f]{64}\Z")


class Refused(ValueError):
    pass


class Tok(NamedTuple):
    kind: str
    value: str
    line: int


class Root(NamedTuple):
    anchor: Path
    prefix: tuple[str, ...]


def _dir(path: str) -> str:
    return posixpath.dirname(path)


def _plus(base: str, rel: str) -> str:
    return f"{base}/{rel}" if base else rel


def _join(base: str, rel: str) -> str | None:
    p = posixpath.normpath(posixpath.join(base, rel)) if (base or rel) else "."
    if p == ".":
        return ""
    return None if p == ".." or p.startswith(("../", "/")) else p


def _line_of(text: str, offset: int) -> int:
    return text.count("\n", 0, max(offset, 0)) + 1


def _open_dir(name, parent: int | None) -> int:
    return os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)


def _open_beneath(root: Root, parts: list[str]) -> int:
    fd = _open_dir(root.anchor, None)
    try:
        for part in [*root.prefix, *parts[:-1]]:
            nxt = _open_dir(part, fd)
            os.close(fd)
            fd = nxt
        return os.open(parts[-1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fd)
    finally:
        os.close(fd)


def _read_fd(fd: int, limit: int) -> bytes | None:
    with os.fdopen(fd, "rb") as fh:
        if not stat.S_ISREG(os.fstat(fh.fileno()).st_mode):
            return None
        data = fh.read(limit + 1)
    return None if len(data) > limit else data


def _parts(rel: str) -> list[str] | None:
    parts = rel.split("/")
    return None if any(p in ("", ".", "..") for p in parts) or "\0" in rel else parts


def read_beneath(root: Root, rel: str, limit: int) -> bytes | None:
    parts = _parts(rel)
    try:
        return _read_fd(_open_beneath(root, parts), limit) if parts else None
    except OSError:
        return None


def _verified(root: Root, rel: str, digest: str, limit: int, what: str) -> str | None:
    data = read_beneath(root, rel, limit)
    if data is not None and hashlib.sha256(data).hexdigest() != digest:
        raise Refused(f"{rel} {what}; app-graph reads only the recorded bytes")
    return None if data is None else data.decode("utf-8", errors="replace")


class _Lexer:
    def __init__(self, text: str) -> None:
        self.text = text
        self.pos = 0
        self.line = 1
        self.out: list[Tok] = []

    def run(self) -> list[Tok]:
        while self.pos < len(self.text):
            self.pos = self.step(self.text[self.pos])
        return self.out

    def step(self, ch: str) -> int:
        handler = LEX_HANDLERS.get(ch)
        return handler(self) if handler else self.other(ch)

    def advance(self, end: int) -> int:
        self.line += self.text.count("\n", self.pos, end)
        return end

    def emit(self, kind: str, value: str, end: int) -> int:
        self.out.append(Tok(kind, value, self.line))
        return self.advance(end)

    def newline(self) -> int:
        self.line += 1
        return self.pos + 1

    def other(self, ch: str) -> int:
        for pattern, kind in ((SPACE, None), (WORD, "w"), (NUMBER, "v")):
            m = pattern.match(self.text, self.pos)
            if m and m.end() > self.pos:
                return self.emit(kind, m.group(0), m.end()) if kind else m.end()
        return self.emit("o", ch, self.pos + 1)

    def string(self) -> int:
        quote = self.text[self.pos]
        end = STRING_BODY[quote].match(self.text, self.pos + 1).end()
        close = end + 1 if self.text[end:end + 1] == quote else end
        return self.emit("s", self.text[self.pos + 1:end], close)

    def template(self) -> int:
        end, dynamic = _template_end(self.text, self.pos + 1)
        value = self.text[self.pos + 1:max(end - 1, self.pos + 1)]
        return self.emit("x" if dynamic else "s", value, end)

    def slash(self) -> int:
        comment = COMMENT_ENDS.get(self.text[self.pos + 1:self.pos + 2])
        if comment:
            return self.comment(*comment)
        return self.regex() if _regex_allowed(self.out) else self.emit("o", "/", self.pos + 1)

    def comment(self, close: str, kept: int) -> int:
        end = self.text.find(close, self.pos + 2)
        return self.advance(len(self.text) if end < 0 else end + kept)

    def regex(self) -> int:
        end = REGEX_BODY.match(self.text, self.pos + 1).end()
        if self.text[end:end + 1] != "/":
            return self.emit("o", "/", self.pos + 1)
        return self.emit("r", self.text[self.pos:end + 1], REGEX_FLAGS.match(self.text, end + 1).end())


LEX_HANDLERS = {"\n": _Lexer.newline, "'": _Lexer.string, '"': _Lexer.string, "`": _Lexer.template,
                "/": _Lexer.slash}


def _regex_allowed(out: list[Tok]) -> bool:
    if not out:
        return True
    last = out[-1]
    if last.kind == "o":
        return last.value not in (")", "]")
    return last.kind == "w" and last.value in REGEX_AFTER_WORDS


def _brace_end(text: str, i: int) -> int:
    depth = 1
    while i < len(text) and depth:
        depth += {"{": 1, "}": -1}.get(text[i], 0)
        i += 1
    return i


def _template_end(text: str, i: int) -> tuple[int, bool]:
    dynamic = False
    while i < len(text) and text[i] != "`":
        if text.startswith("${", i):
            dynamic = True
            i = _brace_end(text, i + 2)
        else:
            i += 2 if text[i] == "\\" else 1
    return min(i + 1, len(text)), dynamic


def lex(text: str) -> list[Tok]:
    return _Lexer(text).run()


class Facts(NamedTuple):
    imports: list
    ipc: list
    seeds: list
    spawns: list
    preloads: list
    natives: list


def _v(toks: list[Tok], i: int) -> str:
    return toks[i].value if 0 <= i < len(toks) else ""


def _k(toks: list[Tok], i: int) -> str:
    return toks[i].kind if 0 <= i < len(toks) else ""


def _free(toks: list[Tok], i: int) -> bool:
    return _v(toks, i - 1) != "." or _k(toks, i - 1) != "o"


def _literal(toks: list[Tok], i: int) -> str | None:
    return toks[i].value if _k(toks, i) == "s" else None


def _call_literal(toks: list[Tok], j: int) -> str | None:
    return _literal(toks, j + 1) if _v(toks, j + 2) in (")", ",") else None


def _from_clause(toks: list[Tok], j: int) -> str | None:
    for k in range(j, min(len(toks), j + CLAUSE_LIMIT)):
        if toks[k].kind in ("o", "w") and toks[k].value in CLAUSE_STOPS:
            return None
        if toks[k].kind == "w" and toks[k].value == "from" and _k(toks, k + 1) == "s":
            return toks[k + 1].value
    return None


def _ends_value(tok: Tok, depth: int, stops: tuple[str, ...]) -> bool:
    return depth < 0 or (depth == 0 and tok.kind == "o" and tok.value in stops)


def _value_string(toks: list[Tok], j: int, stops: tuple[str, ...]) -> str | None:
    depth = 0
    for k in range(j, min(len(toks), j + ARG_LIMIT)):
        depth += DEPTH.get(toks[k].value, 0) if toks[k].kind == "o" else 0
        if toks[k].kind == "s":
            return toks[k].value
        if _ends_value(toks[k], depth, stops):
            return None
    return None


def _import_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    j = i + 1
    if _v(toks, j) == ".":
        return
    if _v(toks, j) == "(":
        facts.imports.append((_call_literal(toks, j), toks[i].line, "dynamic-import"))
        return
    spec = _literal(toks, j) or _from_clause(toks, j)
    if spec is not None:
        facts.imports.append((spec, toks[i].line, "import"))


def _export_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    j = i + 1 + (_v(toks, i + 1) == "type")
    if _v(toks, j) in ("*", "{"):
        spec = _from_clause(toks, j)
        if spec is not None:
            facts.imports.append((spec, toks[i].line, "import"))


def _bindings_name(toks: list[Tok], j: int) -> str | None:
    return _call_literal(toks, j + 3) if _v(toks, j + 3) == "(" else None


def _require_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    if _v(toks, i + 1) != "(":
        return
    spec = _call_literal(toks, i + 1)
    facts.imports.append((spec, toks[i].line, "import"))
    if spec == "bindings":
        facts.natives.append((_bindings_name(toks, i + 1), toks[i].line))


def _ipc_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    kind = IPC_METHODS[toks[i].value].get(_v(toks, i + 2)) if _v(toks, i + 1) == "." else None
    if kind and _v(toks, i + 3) == "(":
        facts.ipc.append((kind, _literal(toks, i + 4), toks[i].line))


def _signal_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    facts.seeds.append((SIGNALS[toks[i].value], toks[i].line))
    if toks[i].value in IPC_METHODS:
        _ipc_reader(toks, i, facts)


def _new_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    name = _v(toks, i + 1)
    if name == "BrowserWindow":
        facts.seeds.append(("main", toks[i].line))
    elif name in WORKER_CLASSES and _v(toks, i + 2) == "(":
        facts.spawns.append((_value_string(toks, i + 3, (",", ")")), toks[i].line))


def _register_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    if _v(toks, i - 2) == "serviceWorker" and _v(toks, i + 1) == "(":
        facts.spawns.append((_value_string(toks, i + 2, (",", ")")), toks[i].line))


def _fork_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    member = not _free(toks, i)
    if _v(toks, i + 1) == "(" and (not member or _v(toks, i - 2) in FORK_RECEIVERS):
        facts.spawns.append((_value_string(toks, i + 2, (",", ")")), toks[i].line))


def _dlopen_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    if _v(toks, i - 2) == "process" and _v(toks, i + 1) == "(":
        facts.natives.append((None, toks[i].line))


def _preload_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    if _v(toks, i + 1) == ":":
        facts.preloads.append((_value_string(toks, i + 2, (",", "}")), toks[i].line))


def _webcontents_reader(toks: list[Tok], i: int, facts: Facts) -> None:
    _ipc_reader(toks, i, facts)


FREE_READERS = {"import": _import_reader, "export": _export_reader, "require": _require_reader,
                "new": _new_reader, "fork": _fork_reader, "preload": _preload_reader,
                "webContents": _webcontents_reader,
                **dict.fromkeys(SIGNALS, _signal_reader)}
MEMBER_READERS = {"register": _register_reader, "fork": _fork_reader, "dlopen": _dlopen_reader,
                  "webContents": _webcontents_reader, **dict.fromkeys(SIGNALS, _signal_reader)}


def _reader(toks: list[Tok], i: int):
    if toks[i].kind != "w":
        return None
    return (FREE_READERS if _free(toks, i) else MEMBER_READERS).get(toks[i].value)


def facts_of(text: str) -> Facts:
    toks = lex(text)
    facts = Facts([], [], [], [], [], [])
    for i in range(len(toks)):
        reader = _reader(toks, i)
        if reader:
            reader(toks, i, facts)
    return facts


def _jsonc(text: str) -> object:
    plain = JSONC_COMMENT.sub(lambda m: m.group(0) if m.group(0).startswith('"') else " ", text)
    doc = json.loads(JSONC_COMMA.sub(lambda m: m.group(0) if m.group(0).startswith('"') else "", plain))
    app_scan.require_shallow(doc)
    return doc


def _candidates(base: str) -> list[str]:
    stem, ext = posixpath.splitext(base)
    swapped = [stem + e for e in TS_FOR_JS.get(ext, ())]
    return [base, *swapped, *(base + e for e in MODULE_EXTS), *(_plus(base, "index" + e) for e in MODULE_EXTS)]


def expand(paths, base: str | None) -> str | None:
    if base is None:
        return None
    return next((c for c in _candidates(base) if c in paths), None)


def _relative(spec: str) -> bool:
    return spec in (".", "..") or spec.startswith(("./", "../"))


def package_name(spec: str) -> str:
    parts = spec.split("/")
    return "/".join(parts[:2]) if spec.startswith("@") else parts[0]


def builtin(name: str) -> bool:
    return name.startswith("node:") or name in NODE_BUILTINS


def _star(pattern: str, spec: str) -> str | None:
    if "*" not in pattern:
        return "" if pattern == spec else None
    pre, _, post = pattern.partition("*")
    middle = spec[len(pre):][::-1][len(post):][::-1]
    return middle if pre + middle + post == spec else None


def _best_pattern(patterns, spec: str) -> tuple[str, str] | None:
    hits = [(p, s) for p in patterns for s in [_star(p, spec)] if s is not None]
    if not hits:
        return None
    return max(hits, key=lambda h: ("*" not in h[0], len(h[0].partition("*")[0]), h[0]))


def _leaves(value) -> list[str]:
    if isinstance(value, str):
        return [value]
    items = value.values() if isinstance(value, dict) else value if isinstance(value, list) else ()
    return [leaf for item in items for leaf in _leaves(item)]


def _subpaths(exports) -> dict:
    if isinstance(exports, dict) and any(isinstance(k, str) and k.startswith(".") for k in exports):
        return exports
    return {".": exports}


def export_targets(exports, sub: str) -> list[str]:
    mapping = _subpaths(exports)
    best = _best_pattern([k for k in mapping if isinstance(k, str)], "./" + sub if sub else ".")
    if best is None:
        return []
    return [leaf.replace("*", best[1], 1) for leaf in _leaves(mapping[best[0]])]


class Options(NamedTuple):
    base_url: str | None = None
    paths: tuple = ()
    paths_dir: str = ""


class Unknowns:
    def __init__(self) -> None:
        self.rows: dict[tuple, dict] = {}

    def add(self, kind: str, origin: str | None, path: str | None, reason: str, line: int | None = None) -> None:
        row = {"kind": kind, "origin": origin, "path": path, "line": line, "reason": reason}
        self.rows.setdefault((kind, origin or "", path or "", line or 0, reason), row)

    def sorted(self) -> list[dict]:
        return [self.rows[k] for k in sorted(self.rows)]


class TreeFiles:
    def __init__(self, root: Root, records: dict[str, dict], unknowns: Unknowns) -> None:
        self.root = root
        self.records = records
        self.unknowns = unknowns

    def text(self, path: str, limit: int) -> str | None:
        record = self.records.get(path)
        if record is None or record.get("sha256") is None or record.get("bytes", 0) > limit:
            return None
        return _verified(self.root, path, record["sha256"], limit,
                         "in the quarantine differs from its inventory record")

    def config(self, path: str) -> object | None:
        text = self.text(path, MAX_CONFIG_BYTES)
        if text is None:
            self.unknowns.add("config", "tree", path, "the file is not in the inventory, is linked or is over "
                                                      "the size limit; its options are not read")
            return None
        return self._parsed(path, text)

    def _parsed(self, path: str, text: str) -> object | None:
        try:
            return _jsonc(text)
        except ValueError as e:
            self.unknowns.add("config", "tree", path, f"the file is not valid JSON ({e}); its options are not read")
            return None


class Configs:
    def __init__(self, files: TreeFiles, paths: list[str]) -> None:
        self.files = files
        self.by_dir = {_dir(p): p for p in sorted(paths) if posixpath.basename(p) in CONFIG_NAMES}
        self.cache: dict[str, Options] = {}
        self.used: set[str] = set()
        for path in sorted(self.by_dir.values()):
            self._chain(path, 0)

    def for_file(self, src: str) -> Options | None:
        folder = _dir(src)
        while folder not in self.by_dir:
            if not folder:
                return None
            folder = _dir(folder)
        return self._chain(self.by_dir[folder], 0)

    def _chain(self, path: str, depth: int) -> Options:
        if path not in self.cache:
            doc = self.files.config(path)
            doc = doc if isinstance(doc, dict) else {}
            self.used.add(path)
            self.cache[path] = self._own(path, doc, self._parents(path, doc, depth))
        return self.cache[path]

    def _parents(self, path: str, doc: dict, depth: int) -> Options:
        found = Options()
        raw = doc.get("extends")
        for ext in [raw] if isinstance(raw, str) else raw if isinstance(raw, list) else []:
            target = self._extends(path, ext, depth)
            found = _merge(found, self._chain(target, depth + 1)) if target else found
        return found

    def _extends(self, path: str, ext, depth: int) -> str | None:
        reason = _extends_problem(ext, depth)
        target = _join(_dir(path), ext) if reason is None else None
        if reason is None and target is None:
            reason = "it names a file outside the tree"
        if reason:
            self.files.unknowns.add("config", "tree", path, f"extends is not followed: {reason}")
            return None
        return target if target.endswith(".json") else target + ".json"

    def _own(self, path: str, doc: dict, inherited: Options) -> Options:
        options = doc.get("compilerOptions")
        options = options if isinstance(options, dict) else {}
        base_url = options.get("baseUrl")
        found = inherited
        if isinstance(base_url, str):
            found = found._replace(base_url=_join(_dir(path), base_url))
        if isinstance(options.get("paths"), dict):
            found = found._replace(paths=_path_rules(options["paths"]), paths_dir=_dir(path))
        return found


def _extends_problem(ext, depth: int) -> str | None:
    if not isinstance(ext, str):
        return "it is not a string"
    if depth >= MAX_EXTENDS:
        return f"the chain is longer than {MAX_EXTENDS} files"
    return None if _relative(ext) else "it names a package config, which is not in the tree"


def _merge(first: Options, later: Options) -> Options:
    return Options(later.base_url if later.base_url is not None else first.base_url,
                   later.paths or first.paths, later.paths_dir if later.paths else first.paths_dir)


def _path_rules(paths: dict) -> tuple:
    return tuple((k, tuple(t for t in v if isinstance(t, str))) for k, v in sorted(paths.items())
                 if isinstance(v, list))


class Workspace(NamedTuple):
    name: str
    folder: str
    doc: dict


class Hit(NamedTuple):
    kind: str
    value: str | None
    rule: str | None = None


class Module(NamedTuple):
    origin: str
    path: str
    text: str | None
    evidence: str

    @property
    def id(self) -> str:
        return f"module:{self.origin}:{self.path}"


class Resolver:
    def __init__(self, spaces: dict[str, frozenset], configs: Configs, workspaces: dict[str, Workspace]) -> None:
        self.spaces = spaces
        self.configs = configs
        self.workspaces = workspaces

    def resolve(self, module: Module, spec: str | None) -> Hit:
        if spec is None:
            return Hit("dynamic", None)
        clean = spec.split("?", 1)[0]
        if _relative(clean):
            return _local(expand(self.spaces[module.origin], _join(_dir(module.path), clean)), "relative")
        return self._nonrelative(module, clean)

    def _nonrelative(self, module: Module, spec: str) -> Hit:
        if spec.startswith(("/", "#")):
            return Hit("missing-local", None)
        if module.origin != "tree":
            return Hit("package", package_name(spec))
        return self._bare(module.path, spec, self.spaces["tree"])

    def _bare(self, src: str, spec: str, paths: frozenset) -> Hit:
        options = self.configs.for_file(src) or Options()
        for rule, target in (("tsconfig-paths", lambda: _by_paths(options, spec, paths)),
                             ("base-url", lambda: _by_base_url(options, spec, paths)),
                             ("workspace", lambda: self._by_workspace(spec, paths))):
            hit = target()
            if hit is not None:
                return _local(hit or None, rule)
        return Hit("package", package_name(spec))

    def _by_workspace(self, spec: str, paths: frozenset) -> str | None:
        name = package_name(spec)
        ws = self.workspaces.get(name)
        if ws is None:
            return None
        sub = spec[len(name):].lstrip("/")
        for target in _workspace_targets(ws, sub):
            hit = expand(paths, _join(ws.folder, target))
            if hit:
                return hit
        return ""


def _local(target: str | None, rule: str) -> Hit:
    return Hit("module", target, rule) if target else Hit("missing-local", None)


def _by_paths(options: Options, spec: str, paths: frozenset) -> str | None:
    rules = dict(options.paths)
    best = _best_pattern(list(rules), spec)
    if best is None:
        return None
    base = options.base_url if options.base_url is not None else options.paths_dir
    hits = (expand(paths, _join(base, t.replace("*", best[1], 1))) for t in rules[best[0]])
    return next((h for h in hits if h), "")


def _by_base_url(options: Options, spec: str, paths: frozenset) -> str | None:
    return None if options.base_url is None else expand(paths, _join(options.base_url, spec))


def _main_fields(doc: dict) -> list[str]:
    return [doc[k] for k in ("types", "module", "main") if isinstance(doc.get(k), str)] + ["index"]


def _workspace_targets(ws: Workspace, sub: str) -> list[str]:
    if ws.doc.get("exports") is not None:
        return export_targets(ws.doc["exports"], sub)
    return [sub] if sub else _main_fields(ws.doc)


class Graph:
    def __init__(self, unknowns: Unknowns) -> None:
        self.nodes: dict[str, dict] = {}
        self.edges: dict[tuple, dict] = {}
        self.unresolved: list[dict] = []
        self.unknowns = unknowns
        self.counts: Counter = Counter()

    def node(self, nid: str, kind: str, name: str, **extra) -> str:
        self.nodes.setdefault(nid, {"id": nid, "kind": kind, "name": name, **extra})
        return nid

    def edge(self, src: str, dst: str, kind: str, evidence: tuple, resolution: str | None = None) -> None:
        row = self.edges.setdefault((src, dst, kind), {"evidence": set(), "resolution": resolution})
        row["evidence"].add(evidence)

    def edge_rows(self) -> list[dict]:
        return [{"from": a, "to": b, "kind": k, "resolution": row["resolution"],
                 "evidence": [_evidence(e) for e in sorted(row["evidence"], key=_evidence_key)]}
                for (a, b, k), row in sorted(self.edges.items())]


def _evidence(e: tuple) -> dict:
    return {"origin": e[0], "path": e[1], "line": e[2]}


def _evidence_key(e: tuple) -> tuple:
    return e[0], e[1], e[2] or 0


def _package_node(graph: Graph, name: str) -> str:
    return graph.node(f"package:{name}", "package", name, builtin=builtin(name), workspace=False)


def _native_node(graph: Graph, name: str, path: str | None = None, line: int | None = None) -> str:
    return graph.node(f"native:{name}", "native-binding", name, path=path, line=line)


class Spawn(NamedTuple):
    spec: str | None
    line: int
    kind: str
    process: str


class Builder:
    def __init__(self, graph: Graph, resolver: Resolver) -> None:
        self.graph = graph
        self.resolver = resolver
        self.seeds: dict[str, dict[str, tuple]] = {}

    def seed(self, module_id: str, process: str, evidence: tuple) -> None:
        self.seeds.setdefault(module_id, {}).setdefault(process, evidence)

    def module(self, module: Module, language: str | None) -> None:
        self.graph.node(module.id, "module", module.path, origin=module.origin, path=module.path, language=language)
        self.graph.counts["modules"] += 1
        if module.text is None:
            self.graph.counts["unread"] += 1
            self.graph.unknowns.add("unread", module.origin, module.path,
                                    "the file is linked, unreadable or over the size limit; it has no facts")
            return
        self.graph.counts["read"] += 1
        self._facts(module, facts_of(module.text))

    def _facts(self, module: Module, facts: Facts) -> None:
        for spec, line, form in facts.imports:
            self._import(module, spec, line, form)
        for kind, channel, line in facts.ipc:
            self._ipc(module, kind, channel, line)
        self._processes(module, facts)
        for name, line in facts.natives:
            self._native(module, name, line)

    def _processes(self, module: Module, facts: Facts) -> None:
        for process, line in _effective_seeds(facts.seeds):
            self.seed(module.id, process, self._at(module, line))
        for spec, line in facts.spawns:
            self._spawn(module, Spawn(spec, line, "spawns", "worker"))
        for spec, line in facts.preloads:
            self._spawn(module, Spawn(_as_relative(spec), line, "preload", "preload"))

    @staticmethod
    def _at(module: Module, line: int | None) -> tuple:
        return module.origin, module.evidence, line

    def _import(self, module: Module, spec: str | None, line: int, form: str) -> None:
        self.graph.counts["imports"] += 1
        if spec is not None and spec.split("?", 1)[0].endswith(".node"):
            self._native_file(module, spec, line)
            return
        hit = self.resolver.resolve(module, spec)
        HIT_HANDLERS[hit.kind](self, module, hit, spec, self._at(module, line), form)

    def _native_file(self, module: Module, spec: str, line: int) -> None:
        clean = spec.split("?", 1)[0]
        name = (_join(_dir(module.path), clean) or clean) if _relative(clean) else clean
        self.graph.counts["native_loads"] += 1
        self.graph.edge(module.id, _native_node(self.graph, name), "loads-native", self._at(module, line))

    def _resolved(self, module: Module, hit: Hit, spec, at: tuple, form: str) -> None:
        self.graph.counts["resolved"] += 1
        self.graph.counts[f"resolved_by:{hit.rule}"] += 1
        self.graph.edge(module.id, f"module:{module.origin}:{hit.value}", form, at, hit.rule)

    def _unresolved(self, module: Module, hit: Hit, spec, at: tuple, form: str) -> None:
        self.graph.counts[f"unresolved_{UNRESOLVED_COUNTS[hit.kind]}"] += 1
        self.graph.unresolved.append({"origin": at[0], "path": at[1], "line": at[2], "specifier": spec,
                                      "class": hit.kind, "form": form})
        if hit.kind == "package":
            self.graph.edge(module.id, _package_node(self.graph, hit.value), form, at)

    def _ipc(self, module: Module, kind: str, channel: str | None, line: int) -> None:
        if channel is None:
            self.graph.unknowns.add("ipc", module.origin, module.evidence,
                                    "the IPC channel is not a string literal", line)
            return
        nid = self.graph.node(f"ipc:{channel}", "ipc-channel", channel)
        self.graph.edge(module.id, nid, kind, self._at(module, line))

    def _spawn_target(self, module: Module, spec: str | None) -> str | None:
        hit = self.resolver.resolve(module, spec) if spec is None or _relative(spec) else None
        return f"module:{module.origin}:{hit.value}" if hit and hit.kind == "module" else None

    def _spawn(self, module: Module, spawn: Spawn) -> None:
        target = self._spawn_target(module, spawn.spec)
        if target is None:
            self.graph.unknowns.add("spawn", module.origin, module.evidence,
                                    f"the {spawn.process} target is not a literal path of a module", spawn.line)
            return
        self.graph.edge(module.id, target, spawn.kind, self._at(module, spawn.line))
        self.seed(target, spawn.process, self._at(module, spawn.line))

    def _native(self, module: Module, name: str | None, line: int) -> None:
        if name is None:
            self.graph.unknowns.add("native", module.origin, module.evidence,
                                    "the native binding is not named by a string literal", line)
            return
        self.graph.counts["native_loads"] += 1
        self.graph.edge(module.id, _native_node(self.graph, name), "loads-native", self._at(module, line))


UNRESOLVED_COUNTS = {"package": "package", "missing-local": "local", "dynamic": "dynamic"}
HIT_HANDLERS = {"module": Builder._resolved, "package": Builder._unresolved,
                "missing-local": Builder._unresolved, "dynamic": Builder._unresolved}


def _as_relative(spec: str | None) -> str | None:
    if spec is None or _relative(spec):
        return spec
    return None if spec.startswith("/") else "./" + spec


def _effective_seeds(seeds: list) -> list:
    processes = {p for p, _ in seeds}
    drop = "renderer" if "preload" in processes else None
    first: dict[str, int] = {}
    for process, line in seeds:
        if process != drop:
            first.setdefault(process, line)
    return sorted(first.items())


def _import_adjacency(graph: Graph) -> dict[str, list]:
    out: dict[str, list] = {}
    for (src, dst, kind), row in sorted(graph.edges.items()):
        if kind in IMPORT_KINDS and dst in graph.nodes and graph.nodes[dst]["kind"] == "module":
            out.setdefault(src, []).append((dst, min(row["evidence"], key=_evidence_key)))
    return out


def _fresh(adjacency: dict[str, list], module_id: str, reached: set[str]) -> list:
    found = [(dst, ev) for dst, ev in adjacency.get(module_id, ()) if dst not in reached]
    reached.update(dst for dst, _ in found)
    return found


def _reach(starts: list, adjacency: dict[str, list]) -> list[tuple[str, tuple]]:
    reached = {m for m, _ in starts}
    order = list(starts)
    queue = deque(starts)
    while queue:
        fresh = _fresh(adjacency, queue.popleft()[0], reached)
        order += fresh
        queue.extend(fresh)
    return order


def _by_process(seeds: dict[str, dict[str, tuple]]) -> dict[str, list]:
    grouped: dict[str, list] = {}
    for module_id in sorted(seeds):
        for process, evidence in sorted(seeds[module_id].items()):
            grouped.setdefault(process, []).append((module_id, evidence))
    return grouped


def _unplaced(graph: Graph) -> int:
    placed = {src for (src, _, kind) in graph.edges if kind == "runs-in"}
    return sum(1 for n in graph.nodes.values() if n["kind"] == "module" and n["id"] not in placed)


def processes(graph: Graph, seeds: dict[str, dict[str, tuple]]) -> None:
    adjacency = _import_adjacency(graph)
    for process, starts in sorted(_by_process(seeds).items()):
        pid = graph.node(f"process:{process}", "process", process)
        for module_id, evidence in _reach(starts, adjacency):
            graph.edge(module_id, pid, "runs-in", evidence)
    missing = graph.counts["modules_without_process"] = _unplaced(graph)
    if missing:
        graph.unknowns.add("process", None, None, f"{missing} modules have no process signal and no importer "
                                                  "with one; their process is not known")


def _is_module(record: dict) -> bool:
    return record["path"].endswith(CODE_SUFFIXES) and record.get("role") not in SKIPPED_ROLES


def _selected(files: list[dict], test) -> list[dict]:
    return sorted((f for f in files if test(f) and f.get("role") not in SKIPPED_ROLES), key=lambda f: f["path"])


def _named(name: str):
    return lambda f: posixpath.basename(f["path"]) == name


def _key_line(text: str, *keys: str) -> int:
    at = 0
    for key in keys:
        found = text.find(json.dumps(key), at)
        at = found if found >= 0 else at
    return _line_of(text, at)


def _workspaces(files: TreeFiles, manifests: list[dict], unknowns: Unknowns) -> dict[str, Workspace]:
    found: dict[str, Workspace] = {}
    for record in manifests:
        doc = files.config(record["path"])
        name = _package_field(doc)
        if name in found:
            unknowns.add("config", "tree", record["path"], "another package.json in the tree has the same name; "
                                                           "imports of the name resolve to the first one")
        elif name:
            found[name] = Workspace(name, _dir(record["path"]), doc)
    return found


def _package_field(doc) -> str | None:
    name = doc.get("name") if isinstance(doc, dict) else None
    return name if isinstance(name, str) and name else None


def _bin_fields(bins) -> list[tuple[str, tuple, list[str]]]:
    if isinstance(bins, str):
        return [("bin", ("bin",), [bins])]
    items = sorted(bins.items()) if isinstance(bins, dict) else []
    return [(f"bin:{k}", ("bin", k), [v]) for k, v in items if isinstance(v, str)]


def _export_fields(exports) -> list[tuple[str, tuple, list[str]]]:
    items = sorted(_subpaths(exports).items()) if exports is not None else []
    return [(f"exports:{k}", ("exports",), _leaves(v)) for k, v in items if isinstance(k, str) and "*" not in k]


def _entry_fields(doc: dict) -> list[tuple[str, tuple, list[str]]]:
    rows = [(k, (k,), [doc[k]]) for k in ("main", "module", "browser") if isinstance(doc.get(k), str)]
    return rows + _bin_fields(doc.get("bin")) + _export_fields(doc.get("exports"))


def _first_module(paths: frozenset, folder: str, targets: list[str]) -> str | None:
    return next((h for h in (expand(paths, _join(folder, t)) for t in targets) if h), None)


def _link_entry(graph: Graph, entry: tuple[str, str], target: str | None, at: tuple) -> bool:
    eid, label = entry
    if target is None:
        graph.unknowns.add("entry", *at[:2], f"the {label} target is not a module in the tree", at[2])
        return False
    graph.edge(graph.node(eid, "entry", label, path=at[1]), f"module:tree:{target}", "entry", at)
    return True


class Manifest(NamedTuple):
    path: str
    doc: dict
    text: str


def _manifest_entry(graph: Graph, paths: frozenset, manifest: Manifest, row: tuple) -> None:
    at = ("tree", manifest.path, _key_line(manifest.text, *row[1]))
    target = _first_module(paths, _dir(manifest.path), row[2])
    _link_entry(graph, (f"entry:{manifest.path}#{row[0]}", row[0]), target, at)


def _entries(graph: Graph, builder: Builder, files: TreeFiles, path: str) -> None:
    doc = files.config(path)
    if not isinstance(doc, dict):
        return
    manifest = Manifest(path, doc, files.text(path, MAX_CONFIG_BYTES) or "")
    for row in _entry_fields(doc):
        _manifest_entry(graph, builder.resolver.spaces["tree"], manifest, row)


def _html_entries(graph: Graph, builder: Builder, files: TreeFiles, path: str) -> None:
    text = files.text(path, MAX_CONFIG_BYTES)
    if text is None:
        graph.unknowns.add("entry", "tree", path, "the page is linked, unreadable or over the size limit")
        return
    for n, m in enumerate(SCRIPT_SRC.finditer(text), 1):
        _html_script(graph, builder, Script(path, n, m.group(1), _line_of(text, m.start())))


class Script(NamedTuple):
    page: str
    n: int
    src: str
    line: int


def _script_module(paths: frozenset, page: str, src: str) -> str | None:
    if "//" in src:
        return None
    return expand(paths, _join(_dir(page), src.split("?", 1)[0].lstrip("/")))


def _html_script(graph: Graph, builder: Builder, script: Script) -> None:
    target = _script_module(builder.resolver.spaces["tree"], script.page, script.src)
    at = ("tree", script.page, script.line)
    if _link_entry(graph, (f"entry:{script.page}#{script.n}", "script"), target, at):
        builder.seed(f"module:tree:{target}", "renderer", at)


def _gyp_bindings(graph: Graph, files: TreeFiles, path: str) -> None:
    text = files.text(path, MAX_CONFIG_BYTES)
    if text is None:
        graph.unknowns.add("native", "tree", path, "the file is linked, unreadable or over the size limit")
        return
    for m in GYP_TARGET.finditer(text):
        _native_node(graph, m.group(1), path, _line_of(text, m.start()))


class Capture(NamedTuple):
    capture_id: str
    doc: dict


class Original(NamedTuple):
    chunk: str
    name: str
    path: str
    text: str


def _damaged(cid: str, why: str) -> Refused:
    return Refused(f"runs/{cid}/capture.json is damaged: {why}")


def _file_row(cid: str, row, keys: tuple[str, ...]) -> dict:
    if not isinstance(row, dict) or any(not isinstance(row.get(k), str) for k in keys):
        raise _damaged(cid, f"a row has no string {' or '.join(keys)}")
    m = CAPTURE_FILE.match(row["path"])
    if not m or m.group(1) != cid or not HEX64.match(row["sha256"]):
        raise _damaged(cid, f"the row path {row['path']!r} or its sha256 is not of this capture")
    return row


def _rows(cid: str, value, keys: tuple[str, ...]) -> list[dict]:
    if not isinstance(value, list):
        raise _damaged(cid, "a list of rows is missing")
    return [_file_row(cid, row, keys) for row in value]


def normalized_name(name: str) -> str:
    rest = SCHEME.sub("", name)
    rest = rest.split("/./", 1)[1] if "/./" in rest else rest
    parts = [p for p in posixpath.normpath("/" + rest).split("/") if p]
    return "/".join(parts)


def map_original(name: str, tree: list[str]) -> list[str]:
    hits = [p for p in tree if p == name or name.endswith("/" + p) or p.endswith("/" + name)]
    if name in hits:
        return [name]
    longest = max((len(p) for p in hits), default=0)
    return [p for p in hits if len(p) == longest]


class CaptureReader:
    def __init__(self, root: Root, graph: Graph) -> None:
        self.root = root
        self.graph = graph

    def body(self, row: dict) -> str | None:
        text = _verified(self.root, row["path"], row["sha256"], MAX_SCRIPT_BYTES, "differs from its capture record")
        if text is None:
            self.graph.unknowns.add("unread", None, row["path"], "the stored body is missing, linked or over "
                                                                 "the size limit")
        return text

    def originals(self, capture: Capture) -> list[Original]:
        cid = capture.capture_id
        found: list[Original] = []
        for row in _rows(cid, capture.doc.get("scripts"), ("path", "sha256")):
            chunk = self._chunk(cid, row)
            for orig in _rows(cid, row.get("originals", []), ("name", "path", "sha256")):
                text = self.body(orig)
                found += [Original(chunk, orig["name"], orig["path"], text)] if text is not None else []
        return found

    def _chunk(self, cid: str, row: dict) -> str:
        self.body(row)
        self.graph.counts["chunks"] += 1
        url = row.get("url") if isinstance(row.get("url"), str) else ""
        return self.graph.node(f"chunk:{cid}:{row['sha256'][:16]}", "chunk", url, origin=cid, path=row["path"])


def _tree_original(graph: Graph, cid: str, orig: Original, mapped: list[str]) -> None:
    if len(mapped) > 1:
        graph.unknowns.add("original", cid, orig.path, f"the source-map name fits {len(mapped)} tree files")
        return
    graph.counts["originals_mapped"] += 1
    graph.edge(orig.chunk, f"module:tree:{mapped[0]}", "contains", (cid, orig.path, None))


def _own_original(graph: Graph, cid: str, orig: Original, modules: dict[str, Module]) -> None:
    norm = normalized_name(orig.name)
    if norm and norm not in modules:
        modules[norm] = Module(cid, norm, orig.text, orig.path)
        graph.edge(orig.chunk, modules[norm].id, "contains", (cid, orig.path, None))


def _capture_modules(graph: Graph, cid: str, originals: list[Original], tree: list[str]) -> list[Module]:
    modules: dict[str, Module] = {}
    for orig in originals:
        graph.counts["originals"] += 1
        mapped = map_original(normalized_name(orig.name), tree)
        if mapped:
            _tree_original(graph, cid, orig, mapped)
        else:
            _own_original(graph, cid, orig, modules)
    return [modules[k] for k in sorted(modules)]


class Inputs(NamedTuple):
    c: Path
    files: list[dict]
    captures: list[Capture]


def _tree_modules(files: TreeFiles, records: list[dict]) -> list[tuple[Module, str]]:
    if len(records) > MAX_MODULES:
        raise Refused(f"the tree holds more than {MAX_MODULES} modules, the limit of app-graph")
    return [(Module("tree", r["path"], files.text(r["path"], MAX_MODULE_BYTES), r["path"]), r["language"])
            for r in records]


def _summary_counts(graph: Graph) -> dict:
    c = graph.counts
    keys = ("modules", "read", "unread", "imports", "resolved", "unresolved_package", "unresolved_local",
            "unresolved_dynamic", "native_loads", "modules_without_process", "captures", "chunks", "originals",
            "originals_mapped")
    by_rule = {rule: c[f"resolved_by:{rule}"] for rule in ("relative", "tsconfig-paths", "base-url", "workspace")}
    return {**{k: c[k] for k in keys}, "resolved_by": by_rule}


def _sources(inputs: Inputs, configs: Configs, workspaces: dict[str, Workspace]) -> dict:
    return {"tree": bool(inputs.files), "configs": sorted(configs.used),
            "workspaces": [{"name": n, "path": w.folder} for n, w in sorted(workspaces.items())],
            "captures": sorted(c.capture_id for c in inputs.captures)}


class _Tree(NamedTuple):
    files: TreeFiles
    modules: list[tuple[Module, str]]
    configs: Configs
    workspaces: dict[str, Workspace]


def _tree(inputs: Inputs, unknowns: Unknowns) -> _Tree:
    files = TreeFiles(Root(inputs.c, ("quarantine", "src")), {f["path"]: f for f in inputs.files}, unknowns)
    modules = _tree_modules(files, _selected(inputs.files, _is_module))
    configs = Configs(files, [f["path"] for f in _selected(inputs.files, lambda f: True)])
    workspaces = _workspaces(files, _selected(inputs.files, _named("package.json")), unknowns)
    return _Tree(files, modules, configs, workspaces)


def _all_modules(graph: Graph, inputs: Inputs, tree: _Tree) -> list[tuple[Module, str | None]]:
    own = _captured_modules(CaptureReader(Root(inputs.c, ()), graph), inputs.captures,
                            [m.path for m, _ in tree.modules])
    return [*tree.modules, *((m, None) for m in own)]


def _captured_modules(reader: CaptureReader, captures: list[Capture], tree_paths: list[str]) -> list[Module]:
    ordered = sorted(captures, key=lambda c: c.capture_id)
    return [m for capture in ordered for m in _one_capture(reader, capture, tree_paths)]


def _one_capture(reader: CaptureReader, capture: Capture, tree_paths: list[str]) -> list[Module]:
    reader.graph.counts["captures"] += 1
    return _capture_modules(reader.graph, capture.capture_id, reader.originals(capture), tree_paths)


def _is_page(record: dict) -> bool:
    return record["path"].lower().endswith(HTML_SUFFIXES)


def _tree_entries(graph: Graph, builder: Builder, inputs: Inputs, tree: _Tree) -> None:
    for record in _selected(inputs.files, _named("package.json")):
        _entries(graph, builder, tree.files, record["path"])
    for record in _selected(inputs.files, _is_page):
        _html_entries(graph, builder, tree.files, record["path"])


def _spaces(modules: list[tuple[Module, str | None]]) -> dict[str, frozenset]:
    grouped: dict[str, set[str]] = {"tree": set()}
    for m, _ in modules:
        grouped.setdefault(m.origin, set()).add(m.path)
    return {origin: frozenset(paths) for origin, paths in grouped.items()}


def _unresolved_key(row: dict) -> tuple:
    return row["origin"], row["path"], row["line"], row["specifier"] or ""


def _record(graph: Graph, sources: dict) -> dict:
    return {"schema_version": 1, "sources": sources, "nodes": [graph.nodes[k] for k in sorted(graph.nodes)],
            "edges": graph.edge_rows(), "unresolved": sorted(graph.unresolved, key=_unresolved_key),
            "coverage": _summary_counts(graph), "unknowns": graph.unknowns.sorted()}


def _module_graph(graph: Graph, inputs: Inputs, tree: _Tree) -> Builder:
    modules = _all_modules(graph, inputs, tree)
    builder = Builder(graph, Resolver(_spaces(modules), tree.configs, tree.workspaces))
    for module, language in modules:
        builder.module(module, language)
    return builder


def _workspace_nodes(graph: Graph, workspaces: dict[str, Workspace]) -> None:
    for name, ws in sorted(workspaces.items()):
        graph.node(f"package:{name}", "package", name, builtin=False, workspace=True, path=ws.folder)


def build(inputs: Inputs) -> dict:
    graph = Graph(Unknowns())
    tree = _tree(inputs, graph.unknowns)
    for record in _selected(inputs.files, _named("binding.gyp")):
        _gyp_bindings(graph, tree.files, record["path"])
    builder = _module_graph(graph, inputs, tree)
    _tree_entries(graph, builder, inputs, tree)
    _workspace_nodes(graph, tree.workspaces)
    processes(graph, builder.seeds)
    return _record(graph, _sources(inputs, tree.configs, tree.workspaces))
