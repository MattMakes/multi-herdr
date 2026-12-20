from __future__ import annotations

import bisect
import hashlib
import os
import stat
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path
from typing import NamedTuple

from . import tokenizer

LANGUAGE = "javascript"
TYPESCRIPT = "typescript"
MAX_FILE_BYTES = 1 << 20
MAX_NESTING = 64
MAX_ROWS = 200_000
MAX_ALIAS = 8
WORK_PER_TOKEN = 64
WORK_FLOOR = 65536
DIR_FLAGS = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
FILE_FLAGS = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK
OPENERS = {"(": ")", "[": "]", "{": "}"}
CLOSERS = {")": "(", "]": "[", "}": "{"}
UNJOINED = frozenset("()[]{};,")
PUNCTUATORS = sorted((">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=",
                      "<=", ">=", "??", "?.", "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "**", "<<",
                      ">>", "&&", "||"), key=len, reverse=True)
ASSIGN_OPS = frozenset(("=", "+=", "-=", "*=", "/=", "%=", "**=", "<<=", ">>=", ">>>=", "&=", "|=", "^=", "&&=",
                        "||=", "??="))
UPDATE_OPS = frozenset(("++", "--"))
RESERVED = frozenset(("break", "case", "catch", "class", "const", "continue", "debugger", "default", "delete", "do",
                      "else", "export", "extends", "finally", "for", "function", "if", "import", "in", "instanceof",
                      "new", "return", "super", "switch", "this", "throw", "try", "typeof", "var", "void", "while",
                      "with", "yield", "let", "await", "enum", "implements", "interface", "package", "private",
                      "protected", "public"))
LITERAL_WORDS = frozenset(("true", "false", "null", "undefined", "NaN", "Infinity"))
VALUE_WORDS = frozenset(("return", "typeof", "case", "in", "of", "new", "delete", "void", "throw", "instanceof",
                         "yield", "await"))
CONTINUE_WORDS = VALUE_WORDS | {"extends", "else", "do"}
CONTROL_WORDS = frozenset(("if", "while", "for", "with", "switch", "catch"))
STATEMENT_WORDS = frozenset(("if", "for", "while", "do", "try", "switch", "with", "function", "class", "var", "let",
                             "const", "return", "throw", "break", "continue"))
STATEMENT_BEFORE = frozenset((";", "{", "}"))
DECLARED_AFTER = frozenset(("export", "default", "else", "do"))
BEFORE_STATEMENT = {"o": STATEMENT_BEFORE, "w": DECLARED_AFTER}
MODIFIERS = frozenset(("get", "set", "static", "async", "*"))
DECLARE_WORDS = frozenset(("var", "let", "const"))
LEXICAL_WORDS = frozenset(("let", "const"))
OBJECT_AFTER_WORDS = VALUE_WORDS | DECLARE_WORDS
ITERATION_WORDS = frozenset(("of", "in"))
JUMP_WORDS = frozenset(("break", "continue"))
TIMERS = frozenset(("setTimeout", "setInterval"))
ASI_BEFORE = frozenset(("{", "++", "--", "!", "~", "#"))
ASI_CONTINUE = frozenset(("in", "instanceof", "of"))
VALUE_END = frozenset((")", "]", "}", "++", "--"))
DOTS = frozenset((".", "?.", "#"))
MEMBER_DOTS = (".", "?.")
EXPR_STOPS = frozenset((")", "]", "}", ";"))
EXPR_STOPS_COMMA = EXPR_STOPS | {","}
CASE_STOPS = (";", "}")
PATTERN_OPENERS = ("[", "{")
GROUP_ENDS = ("]", ")", "}")
KEY_BEFORE = ("{", ",")
STATEMENT_KINDS = frozenset(("top", "block", "body"))
SUFFIX_MODES = ((".mjs", "esm"), (".cjs", "commonjs"))
BRACKET_STEP = {"(": 1, "[": 1, "{": 1, ")": -1, "]": -1, "}": -1}
DYNAMIC_GAPS = frozenset(("eval", "with", "arguments"))
KIND_REASONS = {"param": "parameter", "import": "import", "catch": "not-a-function"}
FOLLOW_REASONS = {"class": "class", "literal": "not-a-function", "none": "not-a-function"}
USE_OF_VIA = {"iteration": "iterated", "destructure": "destructured", "compound": "read"}
SECTIONS = ("functions", "bindings", "calls", "unknowns", "globals")
GLOBAL = "global"
DYNAMIC = "dynamic"


class SourceChanged(ValueError):
    pass


class FlowLimit(ValueError):
    pass


class Unread(Exception):
    def __init__(self, reason: str, at: int | None = None) -> None:
        super().__init__(reason)
        self.reason = reason
        self.at = at


class Tok(NamedTuple):
    kind: str
    value: str
    start: int
    end: int


def _parts(rel: str) -> list[str]:
    parts = rel.split("/")
    if rel.startswith("/") or "\0" in rel or any(p in ("", ".", "..") for p in parts):
        raise Unread("not-readable")
    return parts


def _open_beneath(anchor: Path, parts: list[str]) -> int:
    fd = os.open(anchor, DIR_FLAGS)
    try:
        for part in parts[:-1]:
            nxt = os.open(part, DIR_FLAGS, dir_fd=fd)
            os.close(fd)
            fd = nxt
        return os.open(parts[-1], FILE_FLAGS, dir_fd=fd)
    finally:
        os.close(fd)


def _read(anchor: Path, parts: list[str]) -> bytes:
    try:
        fd = _open_beneath(anchor, parts)
    except OSError:
        raise Unread("not-readable") from None
    with os.fdopen(fd, "rb") as fh:
        if not stat.S_ISREG(os.fstat(fh.fileno()).st_mode):
            raise Unread("not-readable")
        return fh.read(MAX_FILE_BYTES + 1)


def _without_shebang(text: str) -> str:
    if not text.startswith("#!"):
        return text
    end = text.find("\n")
    end = len(text) if end < 0 else end
    return " " * end + text[end:]


def _not_javascript(record: dict) -> bool:
    return record.get("language") != LANGUAGE


def _too_large(record: dict) -> bool:
    return record.get("bytes", 0) > MAX_FILE_BYTES


def _unhashed(record: dict) -> bool:
    return record.get("sha256") is None


READ_CHECKS = ((_not_javascript, TYPESCRIPT), (_too_large, "too-large"), (_unhashed, "not-readable"))


def _readable(record: dict) -> None:
    reason = next((reason for test, reason in READ_CHECKS if test(record)), None)
    if reason is not None:
        raise Unread(reason)


def _acquired(data: bytes, record: dict) -> bytes:
    if len(data) > MAX_FILE_BYTES:
        raise Unread("too-large")
    if hashlib.sha256(data).hexdigest() != record["sha256"]:
        raise SourceChanged(f"{record['path']} in the quarantine differs from its inventory record; "
                            "flow reads only the acquired bytes")
    return data


def _text(anchor: Path, prefix: tuple[str, ...], record: dict) -> str:
    _readable(record)
    data = _acquired(_read(anchor, [*prefix, *_parts(record["path"])]), record)
    return _without_shebang(data.decode("utf-8", errors="replace"))


def _lex(text: str) -> list[tokenizer.Token]:
    try:
        return tokenizer.tokens(LANGUAGE, text)
    except tokenizer.ScanLimit:
        raise Unread("work-limit") from None


def _significant(raw: list[tokenizer.Token]) -> tuple[list[Tok], list[bool]]:
    kept = [k for k, tok in enumerate(raw) if tok[0] != "n"]
    return [Tok(*raw[k]) for k in kept], [k > 0 and raw[k - 1][0] == "n" for k in kept]


def _joinable(prev: Tok, tok: Tok) -> bool:
    return (tok.kind == "o" and prev.kind == "o" and prev.end == tok.start
            and tok.value not in UNJOINED and prev.value not in UNJOINED)


def _punct_size(text: str, k: int, end: int) -> int:
    for p in PUNCTUATORS:
        if k + len(p) <= end and text.startswith(p, k) and not (p == "?." and text[k + 2:k + 3].isdigit()):
            return len(p)
    return 1


def _split(text: str, start: int, end: int) -> list[Tok]:
    out, k = [], start
    while k < end:
        size = _punct_size(text, k, end)
        out.append(Tok("o", text[k:k + size], k, k + size))
        k += size
    return out


def _run_end(toks: list[Tok], i: int) -> int:
    j = i + 1
    while j < len(toks) and _joinable(toks[j - 1], toks[j]):
        j += 1
    return j


def _pieces(text: str, toks: list[Tok], i: int, j: int) -> list[Tok]:
    return _split(text, toks[i].start, toks[j - 1].end) if toks[i].kind == "o" else [toks[i]]


def _runs(toks: list[Tok]):
    i = 0
    while i < len(toks):
        j = _run_end(toks, i)
        yield i, j
        i = j


def _flags(groups: list[tuple[bool, list[Tok]]]) -> list[bool]:
    return [flag for first, parts in groups for flag in [first] + [False] * (len(parts) - 1)]


def _merge(text: str, toks: list[Tok], nl: list[bool]) -> tuple[list[Tok], list[bool]]:
    groups = [(nl[i], _pieces(text, toks, i, j)) for i, j in _runs(toks)]
    return [tok for _, parts in groups for tok in parts], _flags(groups)


class _Brackets:
    def __init__(self, toks: list[Tok]) -> None:
        self.toks = toks
        self.pairs: dict[int, int] = {}
        self.stack: list[int] = []

    def see(self, i: int) -> None:
        value = self.toks[i].value
        if value in OPENERS:
            self.open(i)
        elif value in CLOSERS:
            self.close(i, CLOSERS[value])

    def open(self, i: int) -> None:
        self.stack.append(i)
        if len(self.stack) > MAX_NESTING:
            raise Unread("nesting", self.toks[i].start)

    def close(self, i: int, opener: str) -> None:
        if not self.stack or self.toks[self.stack[-1]].value != opener:
            raise Unread("unbalanced", self.toks[i].start)
        self.pairs[self.stack[-1]] = i
        self.pairs[i] = self.stack.pop()

    def finish(self) -> dict[int, int]:
        if self.stack:
            raise Unread("unbalanced", self.toks[self.stack[-1]].start)
        return self.pairs


def _match(toks: list[Tok]) -> dict[int, int]:
    brackets = _Brackets(toks)
    for i, tok in enumerate(toks):
        if tok.kind == "o":
            brackets.see(i)
    return brackets.finish()


class _Lines:
    def __init__(self, text: str) -> None:
        self.starts = [0] + [k + 1 for k, c in enumerate(text) if c == "\n"]

    def at(self, offset: int) -> tuple[int, int]:
        line = bisect.bisect_right(self.starts, offset)
        return line, offset - self.starts[line - 1] + 1


@dataclass(eq=False)
class _Fn:
    kind: str
    head: int
    plist: tuple[int, int]
    lo: int
    hi: int
    body: int | None = None
    concise: tuple[int, int] | None = None
    name_tok: int | None = None
    generator: bool = False
    start: int = -1
    name: str | None = None
    is_async: bool = False
    iife: bool = False
    complete: bool = False
    id: str = ""
    scope: _Scope | None = None
    params: list = field(default_factory=list)
    returns: list = field(default_factory=list)
    calls: list = field(default_factory=list)
    callers: list = field(default_factory=list)
    captures: set = field(default_factory=set)
    named_by: list = field(default_factory=list)


class _Class(NamedTuple):
    head: int
    name: int | None
    body: int
    close: int
    decl: bool


@dataclass(eq=False)
class _Scope:
    kind: str
    lo: int
    hi: int
    fn: _Fn | None = None
    names: dict = field(default_factory=dict)
    parent: _Scope | None = None
    owner: _Fn | None = None
    dynamic: bool = False

    def var_scope(self) -> _Scope:
        s = self
        while s.kind not in ("function", "module"):
            s = s.parent
        return s


@dataclass(eq=False)
class _Binding:
    name: str
    kind: str
    id: str
    scope: _Scope
    line: int
    column: int
    sources: list = field(default_factory=list)
    uses: list = field(default_factory=list)
    gaps: set = field(default_factory=set)
    exported: bool = False


@dataclass(eq=False)
class _Call:
    kind: str
    id: str
    paren: int | None
    callee: str | None
    fn: _Fn | None
    line: int
    column: int
    binding: object = None
    target: _Fn | None = None
    reason: str | None = None
    args: list = field(default_factory=list)
    spread: bool = False


def _scope_order(s: _Scope) -> tuple[int, int]:
    return s.lo, -s.hi


def _attach(s: _Scope, parent: _Scope | None) -> None:
    s.parent = parent
    s.owner = s.fn or (parent.owner if parent else None)


def _always(tok: Tok) -> bool:
    return True


def _plain_template(tok: Tok) -> bool:
    return "${" not in tok.value


def _literal_word(tok: Tok) -> bool:
    return tok.value[0].isdigit() or tok.value in LITERAL_WORDS


LITERAL_TESTS = {"s": _always, "r": _always, "t": _plain_template, "w": _literal_word}


def _declared_in(b: _Binding, fn: _Fn) -> bool:
    return fn.lo <= b.scope.lo and b.scope.hi <= fn.hi


def _parent_fn(fn: _Fn) -> _Fn | None:
    return fn.scope.parent.owner if fn.scope.parent else None


def _only_called(b: _Binding) -> bool:
    return not b.exported and not b.gaps and all(u["kind"] == "call" for u in b.uses)


def _param_bindings(fn: _Fn) -> list[_Binding]:
    return [b for _, _, bound in fn.params for b in bound]


def _argument(call: _Call, index: int) -> dict:
    return call.args[index] if index < len(call.args) else {"kind": "none", "line": call.line}


@dataclass(eq=False)
class _Js:
    path: str
    t: list
    nl: list
    match: dict
    lines: _Lines
    budget: int = 0
    mode: str = "script"
    module: _Scope | None = None
    role: dict = field(default_factory=dict)
    consumed: set = field(default_factory=set)
    labels: set = field(default_factory=set)
    brace: dict = field(default_factory=dict)
    fns: list = field(default_factory=list)
    fn_body: dict = field(default_factory=dict)
    fn_span: dict = field(default_factory=dict)
    classes: list = field(default_factory=list)
    class_body: set = field(default_factory=set)
    class_span: set = field(default_factory=set)
    with_heads: list = field(default_factory=list)
    scope_of: list = field(default_factory=list)
    bindings: list = field(default_factory=list)
    by_id: dict = field(default_factory=dict)
    refs: dict = field(default_factory=dict)
    order: list = field(default_factory=list)
    writes: dict = field(default_factory=dict)
    pending: list = field(default_factory=list)
    stores: list = field(default_factory=list)
    whole: dict = field(default_factory=dict)
    calls: list = field(default_factory=list)
    call_at: dict = field(default_factory=dict)
    call_span: dict = field(default_factory=dict)
    unknowns: list = field(default_factory=list)

    def __post_init__(self) -> None:
        self.budget = WORK_PER_TOKEN * len(self.t) + WORK_FLOOR

    @property
    def n(self) -> int:
        return len(self.t)

    def fail(self, reason: str, i: int) -> Unread:
        return Unread(reason, self.t[min(max(i, 0), self.n - 1)].start)

    def spend(self, work: int) -> None:
        self.budget -= work
        if self.budget < 0:
            raise Unread("work-limit")

    def v(self, i: int) -> str:
        return self.t[i].value if 0 <= i < self.n else ""

    def kind_at(self, i: int) -> str:
        return self.t[i].kind if 0 <= i < self.n else ""

    def op(self, i: int, value: str) -> bool:
        return self.kind_at(i) == "o" and self.t[i].value == value

    def op_in(self, i: int, values) -> bool:
        return self.kind_at(i) == "o" and self.t[i].value in values

    def op_value(self, i: int) -> str:
        return self.t[i].value if self.kind_at(i) == "o" else ""

    def word(self, i: int, value: str) -> bool:
        return self.kind_at(i) == "w" and self.t[i].value == value

    def word_in(self, i: int, values) -> bool:
        return self.kind_at(i) == "w" and self.t[i].value in values

    def ident(self, i: int) -> bool:
        return self.kind_at(i) == "w" and not _literal_word(self.t[i]) and self.t[i].value not in RESERVED

    def after_dot(self, i: int) -> bool:
        return self.op_in(i - 1, DOTS)

    def skip(self, k: int) -> int:
        return self.match[k] + 1 if self.op_in(k, OPENERS) else k + 1

    def value_end(self, i: int) -> bool:
        kind = self.kind_at(i)
        if kind == "w":
            return self.t[i].value not in CONTINUE_WORDS
        return kind in ("s", "r", "t") or self.op_in(i, VALUE_END)

    def asi(self, k: int) -> bool:
        if not self.value_end(k - 1):
            return False
        if self.kind_at(k) == "w":
            return self.t[k].value not in ASI_CONTINUE
        return self.kind_at(k) == "s" or self.op_in(k, ASI_BEFORE)

    def closes_statement(self, p: int) -> bool:
        return p in self.labels or self.t[p].value in BEFORE_STATEMENT.get(self.t[p].kind, ())

    def stmt_start(self, i: int) -> bool:
        p = i - 1
        return p < 0 or self.closes_statement(p) or (self.nl[i] and self.value_end(p))

    def ends_expr(self, k: int, lo: int, stops: frozenset) -> bool:
        if self.op_in(k, stops):
            return True
        return k > lo and self.nl[k] and self.asi(k)

    def expr_end(self, lo: int, commas: bool) -> int:
        stops = EXPR_STOPS_COMMA if commas else EXPR_STOPS
        k = lo
        while k < self.n and not self.ends_expr(k, lo, stops):
            k = self.skip(k)
            self.spend(1)
        return k

    def find(self, lo: int, hi: int, value: str) -> int | None:
        k = lo
        while k < hi and not self.op(k, value):
            k = self.skip(k)
        return k if k < hi else None

    def commas(self, lo: int, hi: int) -> list[int]:
        out, k = [], lo
        while k < hi:
            out += [k] if self.op(k, ",") else []
            k = self.skip(k)
            self.spend(1)
        return out

    def elements(self, lo: int, hi: int) -> list[tuple[int, int]]:
        cuts = [lo - 1, *self.commas(lo, hi), hi]
        return [(a + 1, b) for a, b in zip(cuts, cuts[1:]) if a + 1 < b]

    def pos(self, i: int) -> tuple[int, int]:
        return self.lines.at(self.t[i].start)

    def ident_of(self, prefix: str, i: int) -> str:
        line, col = self.pos(i)
        return f"{prefix}:{self.path}:{line}:{col}"

    def line_of(self, i: int) -> int:
        return self.pos(min(max(i, 0), self.n - 1))[0]

    def run(self) -> _Js:
        steps = (self.check_jsx, self.set_mode, self.find_functions, self.classify, self.class_members,
                 self.build_scopes, self.declare_all, self.resolve_all, self.find_calls, self.compute_values,
                 self.link)
        for step in steps if self.n else ():
            step()
        return self

    def check_jsx(self) -> None:
        for i in range(self.n):
            if self.jsx_at(i):
                raise self.fail("jsx", i)

    def glued(self, i: int) -> bool:
        return i + 1 < self.n and self.t[i + 1].start == self.t[i].end

    def jsx_at(self, i: int) -> bool:
        return self.op(i, "<") and self.glued(i) and (self.ident(i + 1) or self.op(i + 1, ">")) \
            and not self.value_end(i - 1)

    def set_mode(self) -> None:
        by_suffix = next((mode for suffix, mode in SUFFIX_MODES if self.path.endswith(suffix)), None)
        self.mode = by_suffix or ("esm" if self.has_module_statement() else "script")

    def depths(self) -> list[int]:
        out, depth = [], 0
        for tok in self.t:
            depth += BRACKET_STEP.get(tok.value, 0) if tok.kind == "o" else 0
            out.append(depth)
        return out

    def has_module_statement(self) -> bool:
        return any(depth == 0 and self.module_word(i) for i, depth in enumerate(self.depths()))

    def module_word(self, i: int) -> bool:
        if self.word(i, "export"):
            return not self.after_dot(i)
        return self.word(i, "import") and not self.after_dot(i) and not self.op_in(i + 1, ("(", "."))

    def find_functions(self) -> None:
        for i in range(self.n):
            handler = self.function_handler(i)
            if handler is not None:
                handler(i)

    def function_handler(self, i: int):
        if self.op(i, "=>"):
            return self.add_arrow
        if self.after_dot(i) or self.op(i + 1, ":"):
            return None
        return {"function": self.add_function, "class": self.add_class}.get(self.v(i)) if self.kind_at(i) == "w" \
            else None

    def async_at(self, k: int) -> bool:
        return self.word(k, "async") and not self.after_dot(k) and not self.nl[k + 1]

    def set_async(self, fn: _Fn, first: int) -> None:
        fn.is_async = self.async_at(first - 1)
        fn.start = first - 1 if fn.is_async else first

    def optional_name(self, j: int) -> int | None:
        return j if self.ident(j) else None

    def function_close(self, i: int, paren: int) -> int:
        if not self.op(paren, "(") or not self.op(self.match[paren] + 1, "{"):
            raise self.fail("unsupported", i)
        return self.match[paren]

    def function_kind(self, i: int, name: int | None) -> str:
        start = i - 1 if self.async_at(i - 1) else i
        return "declaration" if name is not None and self.stmt_start(start) else "expression"

    def add_function(self, i: int) -> None:
        generator = self.op(i + 1, "*")
        name = self.optional_name(i + 1 + generator)
        paren = i + 1 + generator + (name is not None)
        close = self.function_close(i, paren)
        fn = _Fn(self.function_kind(i, name), i, (paren + 1, close), paren, self.match[close + 1] + 1,
                 body=close + 1, name_tok=name, generator=generator)
        self.set_async(fn, i)
        self.add_fn(fn)

    def arrow_params(self, p: int) -> tuple[int, tuple[int, int]]:
        if self.op(p, ")"):
            return self.match[p], (self.match[p] + 1, p)
        if self.ident(p):
            return p, (p, p + 1)
        raise self.fail("unsupported", p)

    def arrow_body(self, i: int, lo: int, plist: tuple[int, int]) -> _Fn:
        if self.op(i + 1, "{"):
            return _Fn("arrow", lo, plist, lo, self.match[i + 1] + 1, body=i + 1)
        end = self.expr_end(i + 1, True)
        return _Fn("arrow", lo, plist, lo, end, concise=(i + 1, end))

    def add_arrow(self, i: int) -> None:
        lo, plist = self.arrow_params(i - 1)
        fn = self.arrow_body(i, lo, plist)
        self.set_async(fn, lo)
        self.add_fn(fn)

    def add_fn(self, fn: _Fn) -> None:
        fn.id = self.ident_of("fn", fn.head)
        self.fns.append(fn)
        self.by_id[fn.id] = fn
        self.fn_span[(fn.start, fn.hi)] = fn
        if fn.is_async:
            self.role[fn.start] = "modifier"
        if fn.body is not None:
            self.fn_body[fn.body] = fn

    def heritage_end(self, j: int) -> int:
        while j < self.n and not self.op(j, "{"):
            j = self.skip(j)
        return j

    def class_brace(self, j: int) -> int:
        j = self.heritage_end(j + 1) if self.word(j, "extends") else j
        if not self.op(j, "{"):
            raise self.fail("unsupported", j)
        return j

    def add_class(self, i: int) -> None:
        name = self.optional_name(i + 1)
        body = self.class_brace(i + 1 + (name is not None))
        c = _Class(i, name, body, self.match[body], name is not None and self.stmt_start(i))
        self.classes.append(c)
        self.class_body.add(body)
        self.class_span.add((i, c.close + 1))

    def classify(self) -> None:
        stack = ["top"]
        for i in range(self.n):
            self.classify_token(i, stack)

    def classify_token(self, i: int, stack: list[str]) -> None:
        kind = self.t[i].kind
        if kind == "w":
            self.word_role(i, stack[-1])
        elif kind == "o":
            self.classify_op(i, stack)

    def classify_op(self, i: int, stack: list[str]) -> None:
        value = self.t[i].value
        if value in OPENERS:
            stack.append(self.open_kind(i, stack[-1]))
        elif value in CLOSERS:
            stack.pop()
        elif value == ":" and stack[-1] in STATEMENT_KINDS:
            self.label_colon(i)

    def member_role(self, i: int) -> str | None:
        if not self.after_dot(i):
            return None
        return "private" if self.op(i - 1, "#") else "member"

    def key_role(self, i: int, top: str) -> str | None:
        return "key" if top == "object" and self.op(i + 1, ":") and self.op_in(i - 1, KEY_BEFORE) else None

    def label_role(self, i: int) -> str | None:
        return "label" if self.word_in(i - 1, JUMP_WORDS) and not self.nl[i] and self.ident(i) else None

    def case_word(self, i: int) -> bool:
        return self.word(i, "case") or (self.word(i, "default") and self.op(i + 1, ":"))

    def word_role(self, i: int, top: str) -> None:
        role = self.member_role(i) or self.key_role(i, top) or self.label_role(i)
        if role is not None:
            self.role[i] = role
        elif self.case_word(i):
            self.case_colon(i)

    def case_end(self, k: int, depth: int) -> bool:
        return k >= self.n or self.op_in(k, CASE_STOPS) or (depth == 0 and self.op(k, ":"))

    def case_colon(self, i: int) -> None:
        k, depth = i + 1, 0
        while not self.case_end(k, depth):
            depth += self.op(k, "?") - self.op(k, ":")
            k = self.skip(k)
        if self.op(k, ":"):
            self.labels.add(k)

    def label_colon(self, i: int) -> None:
        if self.ident(i - 1) and self.role.get(i - 1) is None and self.stmt_start(i - 1):
            self.labels.add(i)
            self.role[i - 1] = "label"

    def open_kind(self, i: int, top: str) -> str:
        value = self.t[i].value
        if value != "{":
            return "paren" if value == "(" else "bracket"
        self.brace[i] = self.brace_kind(i, top)
        return self.brace[i]

    def brace_kind(self, i: int, top: str) -> str:
        known = "body" if i in self.fn_body else "class" if i in self.class_body else None
        return known or self.brace_by_prev(i, top)

    def brace_by_prev(self, i: int, top: str) -> str:
        kind = self.kind_at(i - 1)
        if kind == "w":
            return "object" if self.t[i - 1].value in OBJECT_AFTER_WORDS else "block"
        return self.brace_after(i, top) if kind == "o" else "block"

    def brace_after(self, i: int, top: str) -> str:
        value = self.t[i - 1].value
        if value == ")":
            return self.method(i, top)
        if value in STATEMENT_BEFORE or value == "]" or (i - 1) in self.labels:
            return "block"
        return "object"

    def method(self, body: int, top: str) -> str:
        if top not in ("object", "class"):
            return "block"
        close = body - 1
        fn = _Fn("method", self.method_key(self.match[close] - 1), (self.match[close] + 1, close),
                 self.match[close], self.match[body] + 1, body=body, start=self.match[close])
        self.method_details(fn)
        self.add_fn(fn)
        return "body"

    def method_key(self, key: int) -> int:
        if self.op(key, "]"):
            return self.match[key]
        if self.kind_at(key) not in ("w", "s"):
            raise self.fail("unsupported", key)
        self.role[key] = "key"
        return key

    def method_name(self, key: int) -> str | None:
        if self.op(key, "["):
            return None
        return ("#" if self.op(key - 1, "#") else "") + self.t[key].value

    def modifier_at(self, k: int) -> bool:
        return self.kind_at(k) in ("w", "o") and self.t[k].value in MODIFIERS and not self.after_dot(k)

    def apply_modifier(self, fn: _Fn, k: int) -> None:
        self.role[k] = "modifier"
        fn.is_async = fn.is_async or self.t[k].value == "async"
        fn.generator = fn.generator or self.t[k].value == "*"

    def method_details(self, fn: _Fn) -> None:
        fn.name = self.method_name(fn.head)
        k = fn.head - 1 - self.op(fn.head - 1, "#")
        while k >= 0 and self.modifier_at(k):
            self.apply_modifier(fn, k)
            k -= 1

    def class_members(self) -> None:
        for c in self.classes:
            k = c.body + 1
            while k < c.close:
                k = self.class_member(k)

    def class_member(self, k: int) -> int:
        if self.kind_at(k) == "w":
            self.role.setdefault(k, "key")
        if not self.op(k, "="):
            return self.skip(k)
        self.consumed.add(k)
        end = self.expr_end(k + 1, False)
        self.stores.append((k + 1, end, "stored"))
        return end

    def function_scopes(self) -> list[_Scope]:
        out = [_Scope("function", f.lo, f.hi, f) for f in self.fns]
        for s in out:
            s.fn.scope = s
        return out

    def block_scopes(self) -> list[_Scope]:
        return [_Scope("block", i, self.match[i] + 1) for i, kind in self.brace.items() if kind == "block"]

    def build_scopes(self) -> None:
        self.module = _Scope("module", 0, self.n)
        self.nest([self.module, *self.function_scopes(), *self.block_scopes(), *self.head_scopes()])
        for i, _ in self.with_heads:
            self.unknown("with", i)

    def head_paren(self, i: int) -> int:
        return i + 1 + self.word(i + 1, "await")

    def head_word(self, i: int) -> bool:
        return self.word_in(i, CONTROL_WORDS) and not self.after_dot(i) and self.op(self.head_paren(i), "(")

    def head_scopes(self) -> list[_Scope]:
        found = [self.head_scope(i) for i in range(self.n) if self.head_word(i)]
        named = [_Scope("block", c.head, c.close + 1) for c in self.classes if c.name is not None and not c.decl]
        return [s for s in found if s is not None] + named

    def head_scope(self, i: int) -> _Scope | None:
        maker = {"for": self.for_scope, "catch": self.catch_scope, "with": self.with_scope}.get(self.t[i].value)
        return maker(i, self.match[self.head_paren(i)]) if maker else None

    def for_scope(self, i: int, close: int) -> _Scope | None:
        if not self.word_in(self.head_paren(i) + 1, LEXICAL_WORDS):
            return None
        return _Scope("block", i, self.statement_end(close + 1))

    def catch_scope(self, i: int, close: int) -> _Scope:
        return _Scope("block", i, self.statement_end(close + 1))

    def with_scope(self, i: int, close: int) -> _Scope:
        scope = _Scope("with", close, self.statement_end(close + 1), dynamic=True)
        self.with_heads.append((i, scope))
        return scope

    def statement_end(self, k: int) -> int:
        if self.op(k, "{"):
            return self.match[k] + 1
        if self.word_in(k, STATEMENT_WORDS):
            raise self.fail("unsupported", k)
        end = self.expr_end(k, False)
        return end + self.op(end, ";")

    def nest(self, scopes: list[_Scope]) -> None:
        stack: list[_Scope] = []
        self.scope_of = [self.module] * self.n
        for s in sorted(scopes, key=_scope_order):
            self.place(s, stack)

    def enclosing(self, s: _Scope, stack: list[_Scope]) -> _Scope | None:
        while stack and stack[-1].hi <= s.lo:
            stack.pop()
        if stack and s.hi > stack[-1].hi:
            raise self.fail("unsupported", s.lo)
        return stack[-1] if stack else None

    def place(self, s: _Scope, stack: list[_Scope]) -> None:
        _attach(s, self.enclosing(s, stack))
        stack.append(s)
        self.cover(s)

    def cover(self, s: _Scope) -> None:
        self.spend(s.hi - s.lo)
        self.scope_of[s.lo:s.hi] = [s] * (s.hi - s.lo)

    def fn_of(self, i: int) -> _Fn | None:
        return self.scope_of[min(max(i, 0), self.n - 1)].owner

    def new_binding(self, scope: _Scope, tok: int, kind: str) -> _Binding:
        b = _Binding(self.t[tok].value, kind, self.ident_of("b", tok), scope, *self.pos(tok))
        scope.names[b.name] = b
        self.bindings.append(b)
        self.by_id[b.id] = b
        return b

    def declare(self, scope: _Scope, tok: int, kind: str) -> _Binding:
        self.role[tok] = "decl"
        b = scope.names.get(self.t[tok].value) or self.new_binding(scope, tok, kind)
        if scope is self.module and self.mode == "script":
            b.gaps.add("shared-top-level")
        return b

    def exported(self, i: int) -> bool:
        return self.word(i - 1, "export") or (self.word(i - 1, "default") and self.word(i - 2, "export"))

    def declare_all(self) -> None:
        for f in self.fns:
            self.declare_fn(f)
        for c in self.classes:
            self.declare_class(c)
        handlers = self.statement_handlers()
        for i in range(self.n):
            self.declare_at(i, handlers)
        self.destructuring_assignments()

    def statement_handlers(self) -> dict:
        return {"var": self.declarators, "let": self.declarators, "const": self.declarators, "catch": self.catch,
                "import": self.import_stmt, "export": self.export_stmt, "for": self.for_existing}

    def declare_at(self, i: int, handlers: dict) -> None:
        handler = handlers.get(self.t[i].value) if self.kind_at(i) == "w" and not self.after_dot(i) else None
        if handler is not None:
            handler(i)

    def declare_fn_name(self, f: _Fn) -> None:
        f.name = self.t[f.name_tok].value
        scope = self.scope_of[f.name_tok] if f.kind == "declaration" else f.scope
        b = self.declare(scope, f.name_tok, "function")
        b.sources.append({"kind": "function", "line": self.line_of(f.head), "ref": f.id, "via": "declaration"})
        b.exported = b.exported or (f.kind == "declaration" and self.exported(f.start))

    def param_elements(self, f: _Fn) -> list[tuple[int, int]]:
        single = f.plist[1] - f.plist[0] == 1 and self.ident(f.plist[0])
        return [f.plist] if single else self.elements(*f.plist)

    def declare_fn(self, f: _Fn) -> None:
        if f.name_tok is not None:
            self.declare_fn_name(f)
        for index, (a, b) in enumerate(self.param_elements(f)):
            f.params.append((index, self.op(a, "..."), self.pattern_bindings(f.scope, a, b, "param")))

    def pattern_bindings(self, scope: _Scope, lo: int, hi: int, kind: str) -> list[_Binding]:
        found: list[tuple[int, tuple[int, int] | None]] = []
        self.target(lo, hi, found)
        out = []
        for tok, default in found:
            out.append(self.declare(scope, tok, kind))
            self.pending += [(out[-1], "default", *default)] if default is not None else []
        return out

    def declare_class(self, c: _Class) -> None:
        if c.name is None:
            return
        b = self.declare(self.scope_of[c.name] if c.decl else self.scope_of[c.body], c.name, "class")
        b.sources.append({"kind": "class", "line": self.line_of(c.head), "via": "declaration"})
        b.exported = b.exported or (c.decl and self.exported(c.head))

    def split_default(self, lo: int, hi: int) -> tuple[int, tuple[int, int] | None]:
        eq = self.find(lo, hi, "=")
        if eq is None:
            return hi, None
        self.consumed.add(eq)
        return eq, (eq + 1, hi)

    def nested_pattern(self, lo: int, hi: int, out: list) -> None:
        if not (hi - lo > 1 and self.op_in(lo, PATTERN_OPENERS) and self.match[lo] == hi - 1):
            raise self.fail("unsupported", lo)
        walker = self.object_pattern if self.op(lo, "{") else self.array_pattern
        walker(lo + 1, hi - 1, out)

    def target(self, lo: int, hi: int, out: list) -> None:
        self.spend(1)
        hi, default = self.split_default(lo, hi)
        lo += self.op(lo, "...")
        if hi - lo == 1 and self.ident(lo):
            out.append((lo, default))
        else:
            self.nested_pattern(lo, hi, out)

    def array_pattern(self, lo: int, hi: int, out: list) -> None:
        for a, b in self.elements(lo, hi):
            self.target(a, b, out)

    def object_pattern(self, lo: int, hi: int, out: list) -> None:
        for a, b in self.elements(lo, hi):
            colon = None if self.op(a, "...") else self.find(a, b, ":")
            if colon is not None:
                self.pattern_key(a, colon)
            self.target(a if colon is None else colon + 1, b, out)

    def pattern_key(self, a: int, colon: int) -> None:
        if colon - a == 1 and self.kind_at(a) in ("w", "s"):
            self.role[a] = "key"
        elif not (self.op(a, "[") and self.match[a] == colon - 1):
            raise self.fail("unsupported", a)

    def declarator_scope(self, i: int) -> _Scope:
        return self.scope_of[i].var_scope() if self.word(i, "var") else self.scope_of[i]

    def declarators(self, i: int) -> None:
        scope = self.declarator_scope(i)
        k = self.declarator(i, scope, i + 1)
        while self.op(k, ","):
            k = self.declarator(i, scope, k + 1)

    def pattern_end(self, k: int) -> int:
        return self.skip(k) if self.op_in(k, PATTERN_OPENERS) else k + 1

    def export_bound(self, bound: list[_Binding], i: int) -> None:
        exported = self.exported(i)
        for b in bound:
            b.exported = b.exported or exported

    def declarator(self, i: int, scope: _Scope, k: int) -> int:
        end = self.pattern_end(k)
        bound = self.pattern_bindings(scope, k, end, self.t[i].value)
        self.export_bound(bound, i)
        return self.initializer(end, bound, end - k == 1, self.t[i].value)

    def defer(self, bound: list[_Binding], via: str, lo: int, hi: int) -> int:
        self.pending += [(b, via, lo, hi) for b in bound]
        return hi

    def initializer(self, end: int, bound: list[_Binding], single: bool, kind: str) -> int:
        if self.op(end, "="):
            self.consumed.add(end)
            return self.defer(bound, "init" if single else "destructure", end + 1, self.expr_end(end + 1, True))
        if self.word_in(end, ITERATION_WORDS):
            self.role[end] = "keyword"
            return self.defer(bound, "iteration", end + 1, self.expr_end(end + 1, False))
        return self.defer(bound, "init", end, end) if kind == "let" else end

    def catch(self, i: int) -> None:
        if self.op(i + 1, "("):
            for b in self.pattern_bindings(self.scope_of[i + 1], i + 2, self.match[i + 1], "catch"):
                b.sources.append({"kind": "caught", "line": b.line, "via": "catch"})

    def static_import(self, i: int) -> bool:
        return self.scope_of[i] is self.module and not self.op_in(i + 1, ("(", ".")) and self.kind_at(i + 1) != "s"

    def statement_word(self, k: int, value: str) -> int:
        while k < self.n and not self.word(k, value) and not self.op(k, ";"):
            k = self.skip(k)
            self.spend(1)
        return k

    def import_source(self, i: int) -> int:
        frm = self.statement_word(i + 1, "from")
        if not self.word(frm, "from") or self.kind_at(frm + 1) != "s":
            raise self.fail("unsupported", i)
        return frm

    def import_stmt(self, i: int) -> None:
        if not self.static_import(i):
            return
        frm = self.import_source(i)
        self.role[frm] = "keyword"
        self.import_clause(i + 1, frm, self.t[frm + 1].value)

    def import_clause(self, k: int, frm: int, module: str) -> None:
        k = self.import_default(k, module)
        k = self.import_namespace(k, module) if self.op(k, "*") else self.import_named(k, module)
        if k != frm:
            raise self.fail("unsupported", k)

    def import_default(self, k: int, module: str) -> int:
        if not self.ident(k):
            return k
        self.import_binding(k, "default", module)
        return k + 1 + self.op(k + 1, ",")

    def import_namespace(self, k: int, module: str) -> int:
        if not (self.word(k + 1, "as") and self.ident(k + 2)):
            raise self.fail("unsupported", k)
        self.role[k + 1] = "keyword"
        self.import_binding(k + 2, "*", module)
        return k + 3

    def import_named(self, k: int, module: str) -> int:
        if not self.op(k, "{"):
            return k
        for a, b in self.elements(k + 1, self.match[k]):
            self.import_binding(self.import_local(a, b), self.t[a].value, module)
        return self.match[k] + 1

    def import_local(self, a: int, b: int) -> int:
        if b - a == 1 and self.ident(a):
            return a
        if b - a == 3 and self.word(a + 1, "as") and self.ident(a + 2):
            self.role[a], self.role[a + 1] = "key", "keyword"
            return a + 2
        raise self.fail("unsupported", a)

    def import_binding(self, tok: int, name: str, module: str) -> None:
        b = self.declare(self.module, tok, "import")
        b.sources.append({"kind": "import", "line": b.line, "module": module, "name": name, "via": "import"})

    def export_stmt(self, i: int) -> None:
        k = i + 1
        if self.word(k, "default") and not self.word_in(k + 1, ("function", "class", "async")):
            self.stores.append((k + 1, self.expr_end(k + 1, False), "exported"))
        elif self.op(k, "{"):
            self.export_clause(k, self.word(self.match[k] + 1, "from"))
        elif self.op(k, "*"):
            self.export_star(k)

    def export_clause(self, k: int, forwarded: bool) -> None:
        if forwarded:
            self.role[self.match[k] + 1] = "keyword"
        for a, b in self.elements(k + 1, self.match[k]):
            self.export_spec(a, b, forwarded)

    def export_spec(self, a: int, b: int, forwarded: bool) -> None:
        for j in range(a + 1, b):
            self.role[j] = "keyword" if self.word(j, "as") else "key"
        if forwarded:
            self.role[a] = "key"
        else:
            self.whole[a] = ("exported", None, None)

    def export_star(self, k: int) -> None:
        j = k + 1
        while self.kind_at(j) == "w":
            self.role[j] = "keyword"
            j += 1

    def mark_targets(self, found: list, write: tuple[str, int, int]) -> None:
        for tok, _ in found:
            self.role[tok] = "target"
            self.writes[tok] = write

    def for_existing(self, i: int) -> None:
        paren = self.head_paren(i)
        plain = self.op(paren, "(") and not self.word_in(paren + 1, DECLARE_WORDS)
        of = self.iteration_word(paren) if plain else None
        if of is not None:
            self.iteration_targets(paren, of)

    def iteration_targets(self, paren: int, of: int) -> None:
        found: list = []
        self.target(paren + 1, of, found)
        self.role[of] = "keyword"
        self.mark_targets(found, ("iteration", of + 1, self.expr_end(of + 1, False)))

    def iteration_word(self, paren: int) -> int | None:
        k = paren + 1
        while k < self.match[paren] and not self.word_in(k, ITERATION_WORDS) and not self.op(k, ";"):
            k = self.skip(k)
        return k if self.word_in(k, ITERATION_WORDS) and k < self.match[paren] else None

    def destructuring_assignments(self) -> None:
        for i in range(self.n):
            if self.op(i, "=") and i not in self.consumed and self.pattern_before(i):
                self.destructure_at(i)

    def destructure_at(self, i: int) -> None:
        self.consumed.add(i)
        found: list = []
        self.target(self.match[i - 1], i, found)
        self.mark_targets(found, ("destructure", i + 1, self.expr_end(i + 1, True)))

    def pattern_before(self, i: int) -> bool:
        if not self.op_in(i - 1, ("]", "}")):
            return False
        o = self.match[i - 1]
        return (self.op(o, "[") and not self.value_end(o - 1)) or self.brace.get(o) == "object"

    def is_ref(self, i: int) -> bool:
        return self.role.get(i, "target") == "target" and self.ident(i) and not self.after_dot(i)

    def resolve_all(self) -> None:
        self.order = [i for i in range(self.n) if self.is_ref(i)]
        for _, scope in self.with_heads:
            self.add_gaps(scope.parent, "with")
        for i in self.order:
            self.direct_eval(i)
        self.refs = {i: self.lookup(i) for i in self.order}
        self.assignments()

    def direct_eval(self, i: int) -> None:
        if self.word(i, "eval") and self.call_paren(i) is not None and self.lookup(i) is GLOBAL:
            self.scope_of[i].var_scope().dynamic = True
            self.unknown("eval", i)
            self.add_gaps(self.scope_of[i], "eval")

    def lookup(self, i: int) -> object:
        name, s, crossed = self.t[i].value, self.scope_of[i], False
        while s is not None and name not in s.names:
            crossed = crossed or s.dynamic
            s = s.parent
        if crossed:
            return DYNAMIC
        return GLOBAL if s is None else s.names[name]

    def add_gaps(self, scope: _Scope | None, gap: str) -> None:
        while scope is not None:
            for b in scope.names.values():
                b.gaps.add(gap)
            scope = scope.parent

    def assignments(self) -> None:
        for i in self.order:
            if i not in self.writes:
                self.write_at(i)
        for i in range(self.n):
            if self.op_value(i) in ASSIGN_OPS and i not in self.consumed:
                self.stores.append((i + 1, self.expr_end(i + 1, True), "stored"))

    def write_at(self, i: int) -> None:
        nxt = self.op_value(i + 1)
        if nxt in ASSIGN_OPS and i + 1 not in self.consumed:
            self.assignment(i, nxt)
        elif self.updated(i, nxt):
            self.writes[i] = ("update", i, i + 1)

    def assignment(self, i: int, op: str) -> None:
        self.consumed.add(i + 1)
        via = "assign" if op == "=" else "compound"
        self.writes[i] = (via, i + 2, self.expr_end(i + 2, True))

    def updated(self, i: int, nxt: str) -> bool:
        return (nxt in UPDATE_OPS and not self.nl[i + 1]) or self.prefix_update(i)

    def prefix_update(self, i: int) -> bool:
        return self.op_in(i - 1, UPDATE_OPS) and not self.nl[i]

    def unknown(self, form: str, i: int) -> None:
        line, col = self.pos(i)
        fn = self.fn_of(i)
        self.unknowns.append({"id": f"u:{self.path}:{line}:{col}:{form}", "file": self.path, "line": line,
                              "column": col, "form": form, "in": fn.id if fn else None})

    def call_paren(self, i: int) -> int | None:
        if self.op(i + 1, "("):
            return i + 1
        return i + 2 if self.op(i + 1, "?.") and self.op(i + 2, "(") else None

    def is_ref_token(self, i: int) -> bool:
        return i in self.refs

    def member_callee(self, i: int) -> bool:
        return self.role.get(i) == "member" and self.call_paren(i) is not None

    def template_with_code(self, i: int) -> bool:
        return self.kind_at(i) == "t" and not _plain_template(self.t[i])

    def import_paren(self, i: int) -> bool:
        return self.word(i, "import") and self.op(i + 1, "(")

    def group_callee(self, i: int) -> bool:
        return self.op_in(i, GROUP_ENDS) and self.call_paren(i) is not None

    def find_calls(self) -> None:
        checks = ((self.is_ref_token, self.ref_call), (self.member_callee, self.member_call),
                  (self.template_with_code, self.template), (self.import_paren, self.import_call),
                  (self.group_callee, self.group_call))
        for i in range(self.n):
            self.spend(1)
            handler = next((h for test, h in checks if test(i)), None)
            if handler is not None:
                handler(i)
        self.special_globals()

    def template(self, i: int) -> None:
        self.unknown("template", i)

    def new_before(self, i: int) -> bool:
        return self.word(i - 1, "new")

    def add_call(self, kind: str, anchor: int, lo: int | None, paren: int | None, callee: str | None) -> _Call:
        call = _Call(kind, self.ident_of("call", anchor), paren, callee, self.fn_of(anchor), *self.pos(anchor))
        self.register_call(call, lo, anchor)
        return call

    def call_end(self, paren: int | None, anchor: int) -> int:
        return self.match[paren] + 1 if paren is not None else anchor + 1

    def register_call(self, call: _Call, lo: int | None, anchor: int) -> None:
        if lo is not None:
            self.call_span[(lo, self.call_end(call.paren, anchor))] = call
        if call.fn is not None:
            call.fn.calls.append(call)
        self.calls.append(call)

    def ref_call_kind(self, i: int) -> str | None:
        if self.new_before(i):
            return "new"
        if self.call_paren(i) is not None:
            return "plain"
        return "tag" if self.kind_at(i + 1) == "t" and not self.nl[i + 1] else None

    def ref_call(self, i: int) -> None:
        kind = self.ref_call_kind(i)
        if kind is None:
            return
        call = self.add_call(kind, i, i - self.new_before(i), self.call_paren(i), self.t[i].value)
        call.binding = self.refs[i]
        self.call_at[i] = call

    def member_call(self, i: int) -> None:
        callee, start = self.chain(i)
        new = start is not None and self.new_before(start)
        self.add_call("new" if new else "member", i, None if start is None else start - new, self.call_paren(i),
                      callee)
        if self.t[i].value == "eval":
            self.unknown("eval", i)

    def chain_link(self, k: int) -> bool:
        return k >= 2 and self.op_in(k - 1, MEMBER_DOTS) and self.kind_at(k - 2) == "w"

    def chain(self, i: int) -> tuple[str | None, int | None]:
        parts, k = [self.t[i].value], i
        while self.chain_link(k):
            k -= 2
            parts.append(self.t[k].value)
            if self.role.get(k) != "member":
                return ".".join(reversed(parts)), k
        return None, None

    def group_call(self, i: int) -> None:
        handler = {"]": self.computed_call, ")": self.paren_call, "}": self.body_call}[self.t[i].value]
        handler(i, self.call_paren(i))

    def computed_call(self, i: int, paren: int) -> None:
        if self.value_end(self.match[i] - 1):
            self.add_call("computed", paren, None, paren, None)
            self.unknown("computed-call", paren)

    def set_iife(self, call: _Call, fn: _Fn | None) -> None:
        if fn is not None:
            call.target, fn.iife = fn, True

    def paren_call(self, i: int, paren: int) -> None:
        o = self.match[i]
        if self.word_in(o - 1, CONTROL_WORDS):
            return
        fn = self.fn_span.get((o + 1, i))
        call = self.add_call("iife" if fn else "expression", paren, o, paren, None)
        call.reason = None if fn else "callee-expression"
        self.set_iife(call, fn)

    def body_call(self, i: int, paren: int) -> None:
        fn = self.fn_body.get(self.match[i])
        if fn is not None and fn.kind == "expression":
            self.set_iife(self.add_call("iife", paren, fn.start, paren, None), fn)

    def import_call(self, i: int) -> None:
        paren = i + 1
        self.add_call("import", i, i, paren, "import").reason = "import"
        if not (self.match[paren] == paren + 2 and self.kind_at(paren + 1) == "s"):
            self.unknown("dynamic-import", i)

    def special_global(self, i: int, call: _Call) -> None:
        name = self.t[i].value
        if name == "Function":
            self.unknown("function-constructor", i)
        elif name in TIMERS and call.paren is not None and self.kind_at(call.paren + 1) in ("s", "t"):
            self.unknown("string-timer", i)

    def special_globals(self) -> None:
        for i, call in self.call_at.items():
            if call.binding is GLOBAL:
                self.special_global(i, call)
        seen: set[str] = set()
        for i in self.order:
            self.arguments_ref(i, seen)

    def arguments_owner(self, i: int) -> _Fn | None:
        if self.refs[i] is not GLOBAL or self.t[i].value != "arguments":
            return None
        return self.plain_function(self.fn_of(i))

    def arguments_ref(self, i: int, seen: set[str]) -> None:
        fn = self.arguments_owner(i)
        if fn is None or fn.id in seen:
            return
        seen.add(fn.id)
        self.unknown("arguments", i)
        for b in _param_bindings(fn):
            b.gaps.add("arguments")

    def plain_function(self, fn: _Fn | None) -> _Fn | None:
        while fn is not None and fn.kind == "arrow":
            fn = _parent_fn(fn)
        return fn

    def wrapped(self, lo: int, hi: int) -> bool:
        return self.word(lo, "await") or (self.op(lo, "(") and self.match[lo] == hi - 1)

    def unwrap(self, lo: int, hi: int) -> tuple[int, int]:
        while hi - lo > 1 and self.wrapped(lo, hi):
            hi -= self.op(lo, "(")
            lo += 1
        return lo, hi

    def value_line(self, lo: int, hi: int) -> int:
        return self.line_of(lo - 1 if lo >= hi else lo)

    def value(self, lo: int, hi: int, use: tuple) -> dict:
        ctx, line = self.fn_of(lo - 1), self.value_line(lo, hi)
        lo, hi = self.unwrap(lo, hi)
        self.spend(hi - lo + 1)
        if lo >= hi:
            return {"kind": "none", "line": line}
        return self.single(lo, line, use) if hi - lo == 1 else self.compound(lo, hi, line, ctx)

    def literal(self, k: int) -> bool:
        test = LITERAL_TESTS.get(self.t[k].kind)
        return test is not None and test(self.t[k])

    def ref_value(self, k: int) -> dict:
        b = self.refs[k]
        if isinstance(b, _Binding):
            return {"kind": "binding", "ref": b.id}
        return {"kind": "global", "name": self.t[k].value} if b is GLOBAL else {"kind": "unknown"}

    def single(self, k: int, line: int, use: tuple) -> dict:
        if self.literal(k):
            return {"kind": "literal", "line": line}
        if k not in self.refs:
            return {"kind": "expression", "line": line, "reads": []}
        self.whole.setdefault(k, use)
        return {**self.ref_value(k), "line": line}

    def known_value(self, lo: int, hi: int) -> dict | None:
        fn, call = self.fn_span.get((lo, hi)), self.call_span.get((lo, hi))
        if fn is not None:
            return {"kind": "function", "ref": fn.id}
        if call is not None:
            return {"kind": "call", "ref": call.id}
        return {"kind": "class"} if (lo, hi) in self.class_span else None

    def compound(self, lo: int, hi: int, line: int, ctx: _Fn | None) -> dict:
        known = self.known_value(lo, hi)
        if known is not None:
            return {**known, "line": line}
        return {"kind": "expression", "line": line, "reads": self.reads(lo, hi, ctx)}

    def reads(self, lo: int, hi: int, ctx: _Fn | None) -> list[str]:
        a, b = bisect.bisect_left(self.order, lo), bisect.bisect_left(self.order, hi)
        self.spend(b - a)
        found = {self.refs[k].id for k in self.order[a:b]
                 if isinstance(self.refs[k], _Binding) and self.fn_of(k) is ctx}
        return sorted(found)

    def add_source(self, b: _Binding, via: str, lo: int, hi: int) -> None:
        use = (USE_OF_VIA.get(via, "assigned"), b.id, None)
        b.sources.append({**self.value(lo, hi, use), "via": via})

    def compute_values(self) -> None:
        for b, via, lo, hi in self.pending:
            self.add_source(b, via, lo, hi)
        for i, (via, lo, hi) in sorted(self.writes.items()):
            self.write_source(i, via, lo, hi)
        for lo, hi, kind in self.stores:
            self.value(lo, hi, (kind, None, None))
        self.all_returns()
        for call in self.calls:
            self.call_args(call)

    def write_source(self, i: int, via: str, lo: int, hi: int) -> None:
        b = self.refs.get(i)
        if not isinstance(b, _Binding):
            return
        if via == "update":
            b.sources.append({"kind": "expression", "line": self.line_of(i), "reads": [b.id], "via": via})
        else:
            self.add_source(b, via, lo, hi)

    def all_returns(self) -> None:
        for fn in self.fns:
            if fn.concise is not None:
                fn.returns.append(self.value(*fn.concise, ("returned", fn.id, None)))
        for i in range(self.n):
            self.return_at(i)

    def return_at(self, i: int) -> None:
        fn = self.fn_of(i) if self.word(i, "return") and not self.after_dot(i) else None
        if fn is not None:
            fn.returns.append(self.return_value(i, fn))

    def return_value(self, i: int, fn: _Fn) -> dict:
        if i + 1 >= self.n or self.nl[i + 1] or self.op_in(i + 1, (";", "}")):
            return {"kind": "none", "line": self.line_of(i)}
        return self.value(i + 1, self.expr_end(i + 1, False), ("returned", fn.id, None))

    def call_args(self, call: _Call) -> None:
        if call.paren is None:
            return
        for index, (a, b) in enumerate(self.elements(call.paren + 1, self.match[call.paren])):
            call.args.append(self.argument_value(call, index, a, b))

    def argument_value(self, call: _Call, index: int, a: int, b: int) -> dict:
        if not self.op(a, "..."):
            return self.value(a, b, ("argument", call.id, index))
        call.spread = True
        return {"kind": "spread", "line": self.line_of(a), "reads": self.reads(a, b, call.fn)}

    def link(self) -> None:
        for call in self.calls:
            self.call_target(call)
        self.build_uses()
        self.mark_named()
        for fn in self.fns:
            self.fn_callers(fn)
        self.captures()

    def call_target(self, call: _Call) -> None:
        if call.kind in ("plain", "tag", "new"):
            call.target, call.reason = self.target_of(call.binding, 0)
        elif call.kind in ("member", "computed"):
            call.reason = call.kind
        if call.target is not None:
            call.target.callers.append(call)

    def blocked(self, b: _Binding) -> str | None:
        early = KIND_REASONS.get(b.kind)
        if early or b.gaps & DYNAMIC_GAPS:
            return early or "unknown-value"
        if len(b.sources) != 1:
            return "several-values" if b.sources else "unknown-value"
        return None

    def target_of(self, b: object, depth: int) -> tuple[_Fn | None, str | None]:
        if not isinstance(b, _Binding):
            return None, ("global" if b is GLOBAL else "dynamic")
        reason = self.blocked(b)
        return (None, reason) if reason else self.follow(b, b.sources[0], depth)

    def follow(self, b: _Binding, src: dict, depth: int) -> tuple[_Fn | None, str | None]:
        if src["kind"] == "function":
            return self.by_id[src["ref"]], "shared-top-level" if "shared-top-level" in b.gaps else None
        if src["kind"] == "binding" and depth < MAX_ALIAS:
            return self.target_of(self.by_id[src["ref"]], depth + 1)
        return None, FOLLOW_REASONS.get(src["kind"], "unknown-value")

    def build_uses(self) -> None:
        for i in self.order:
            b = self.refs[i]
            if isinstance(b, _Binding):
                b.uses.append(self.use(i))
                b.exported = b.exported or self.whole.get(i, ("",))[0] == "exported"

    def use(self, i: int) -> dict:
        line, col = self.pos(i)
        if i in self.writes:
            return {"kind": "written", "line": line, "column": col}
        if i in self.call_at:
            return {"kind": "call", "line": line, "column": col, "ref": self.call_at[i].id}
        kind, ref, index = self.whole.get(i, ("read", None, None))
        out = {"kind": kind, "line": line, "column": col, "ref": ref}
        return out if index is None else {**out, "index": index}

    def mark_named(self) -> None:
        for b in self.bindings:
            if len(b.sources) == 1 and b.sources[0]["kind"] == "function":
                fn = self.by_id[b.sources[0]["ref"]]
                fn.named_by.append(b)
                fn.name = fn.name or b.name

    def callers_complete(self, fn: _Fn) -> bool:
        if fn.iife:
            return not fn.named_by
        return bool(fn.named_by) and all(_only_called(b) for b in fn.named_by)

    def fn_callers(self, fn: _Fn) -> None:
        fn.complete = self.callers_complete(fn)
        spread = any(c.spread for c in fn.callers)
        for index, rest, bound in fn.params:
            self.param_flow(fn, (index, rest), bound, not fn.complete or spread or rest)

    def param_flow(self, fn: _Fn, place: tuple[int, bool], bound: list[_Binding], open_callers: bool) -> None:
        via = "argument" if len(bound) == 1 else "destructure"
        for b in bound:
            self.param_sources(fn, place, b, via)
            if open_callers:
                b.gaps.add("unknown-callers")

    def param_sources(self, fn: _Fn, place: tuple[int, bool], b: _Binding, via: str) -> None:
        index, rest = place
        for call in [] if rest else fn.callers:
            if call.paren is not None:
                b.sources.append({**_argument(call, index), "via": via, "call": call.id})

    def captures(self) -> None:
        for i in self.order:
            if isinstance(self.refs[i], _Binding):
                self.capture(self.refs[i], self.fn_of(i))

    def capture(self, b: _Binding, fn: _Fn | None) -> None:
        while fn is not None and not _declared_in(b, fn):
            self.spend(1)
            fn.captures.add(b.id)
            fn = _parent_fn(fn)

    def rows(self) -> dict:
        globals_ = Counter(self.t[i].value for i, b in self.refs.items() if b is GLOBAL)
        return {
            "file": {"path": self.path, "mode": self.mode},
            "functions": [self.fn_row(f) for f in sorted(self.fns, key=_fn_order)],
            "bindings": [self.binding_row(b) for b in self.bindings],
            "calls": [self.call_row(c) for c in self.calls],
            "unknowns": self.unknowns,
            "globals": [{"file": self.path, "name": k, "uses": v} for k, v in sorted(globals_.items())],
        }

    def fn_place(self, f: _Fn) -> dict:
        line, col = self.pos(f.head)
        parent = _parent_fn(f)
        return {"id": f.id, "file": self.path, "line": line, "column": col, "name": f.name, "kind": f.kind,
                "async": f.is_async, "generator": f.generator, "parent": parent.id if parent else None}

    def fn_row(self, f: _Fn) -> dict:
        return {**self.fn_place(f), "params": [b.id for b in _param_bindings(f)], "returns": f.returns,
                "calls": [c.id for c in f.calls], "callers": [c.id for c in f.callers],
                "callers_complete": f.complete, "captures": sorted(f.captures)}

    def binding_row(self, b: _Binding) -> dict:
        owner = b.scope.owner
        return {"id": b.id, "file": self.path, "line": b.line, "column": b.column, "name": b.name, "kind": b.kind,
                "function": owner.id if owner else None, "exported": b.exported, "sources": b.sources,
                "uses": b.uses, "gaps": sorted(b.gaps)}

    def call_row(self, c: _Call) -> dict:
        binding = c.binding.id if isinstance(c.binding, _Binding) else None
        return {"id": c.id, "file": self.path, "line": c.line, "column": c.column, "kind": c.kind,
                "callee": c.callee, "in": c.fn.id if c.fn else None, "binding": binding,
                "target": c.target.id if c.target else None, "reason": c.reason, "args": c.args}


def _fn_order(f: _Fn) -> int:
    return f.lo


def _build(path: str, text: str) -> _Js:
    toks, nl = _merge(text, *_significant(_lex(text)))
    return _Js(path, toks, nl, _match(toks), _Lines(text))


def _unread_row(path: str, e: Unread, text: str | None) -> dict:
    line = _Lines(text).at(e.at)[0] if text is not None and e.at is not None else None
    return {"path": path, "reason": e.reason, "line": line}


def _merge_part(doc: dict, part: dict) -> None:
    doc["files"].append(part["file"])
    for key in SECTIONS:
        doc[key] += part[key]


def _add_file(doc: dict, anchor: Path, prefix: tuple[str, ...], record: dict) -> None:
    text = None
    try:
        text = _text(anchor, prefix, record)
        _merge_part(doc, _build(record["path"], text).run().rows())
    except Unread as e:
        doc["unread"].append(_unread_row(record["path"], e, text))


def _rows(doc: dict) -> int:
    nested = sum(len(b["sources"]) + len(b["uses"]) for b in doc["bindings"])
    nested += sum(len(f["returns"]) for f in doc["functions"]) + sum(len(c["args"]) for c in doc["calls"])
    return nested + sum(len(doc[key]) for key in SECTIONS)


def _check_rows(doc: dict) -> None:
    rows = _rows(doc)
    if rows > MAX_ROWS:
        raise FlowLimit(f"the flow record would hold {rows} rows, over the limit of {MAX_ROWS}; "
                        "name fewer files with --file")


def _summary(doc: dict) -> dict:
    counted = ("files", "unread", "functions", "bindings", "calls", "unknowns")
    return {key: len(doc[key]) for key in counted}


def _path_of(record: dict) -> str:
    return record["path"]


def analyze(anchor: Path, prefix: tuple[str, ...], files: list[dict]) -> dict:
    doc = {"schema_version": 1, "files": [], "unread": [], **{key: [] for key in SECTIONS}}
    for record in sorted(files, key=_path_of):
        _add_file(doc, anchor, prefix, record)
    _check_rows(doc)
    doc["summary"] = _summary(doc)
    return doc


def query(doc: dict, name: str) -> dict:
    return {"name": name, "bindings": [b for b in doc["bindings"] if b["name"] == name],
            "functions": [f for f in doc["functions"] if f["name"] == name]}
