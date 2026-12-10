from __future__ import annotations

import bisect
import hashlib
import os
import stat
from collections import Counter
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
MODIFIERS = frozenset(("get", "set", "static", "async", "*"))
DECLARE_WORDS = frozenset(("var", "let", "const"))
ITERATION_WORDS = frozenset(("of", "in"))
TIMERS = frozenset(("setTimeout", "setInterval"))
ASI_BEFORE = frozenset(("{", "++", "--", "!", "~", "#"))
VALUE_END = frozenset((")", "]", "}", "++", "--"))
DOTS = frozenset((".", "?.", "#"))
DYNAMIC_GAPS = frozenset(("eval", "with", "arguments"))
USE_OF_VIA = {"iteration": "iterated", "destructure": "destructured", "compound": "read"}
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


def _text(anchor: Path, prefix: tuple[str, ...], record: dict) -> str:
    if record.get("bytes", 0) > MAX_FILE_BYTES:
        raise Unread("too-large")
    if record.get("sha256") is None:
        raise Unread("not-readable")
    data = _read(anchor, [*prefix, *_parts(record["path"])])
    if len(data) > MAX_FILE_BYTES:
        raise Unread("too-large")
    if hashlib.sha256(data).hexdigest() != record["sha256"]:
        raise SourceChanged(f"{record['path']} in the quarantine differs from its inventory record; "
                            "flow reads only the acquired bytes")
    return _without_shebang(data.decode("utf-8", errors="replace"))


def _lex(text: str) -> list[tokenizer.Token]:
    try:
        return tokenizer._lexed(LANGUAGE, text)
    except tokenizer.ScanLimit:
        raise Unread("work-limit") from None


def _significant(raw: list[tokenizer.Token]) -> tuple[list[Tok], list[bool]]:
    toks: list[Tok] = []
    nl: list[bool] = []
    gap = False
    for kind, value, start, end in raw:
        if kind == "n":
            gap = True
            continue
        toks.append(Tok(kind, value, start, end))
        nl.append(gap)
        gap = False
    return toks, nl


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


def _merge(text: str, toks: list[Tok], nl: list[bool]) -> tuple[list[Tok], list[bool]]:
    out: list[Tok] = []
    flags: list[bool] = []
    i = 0
    while i < len(toks):
        j = i + 1
        while j < len(toks) and _joinable(toks[j - 1], toks[j]):
            j += 1
        parts = _split(text, toks[i].start, toks[j - 1].end) if toks[i].kind == "o" else [toks[i]]
        out += parts
        flags += [nl[i]] + [False] * (len(parts) - 1)
        i = j
    return out, flags


def _match(toks: list[Tok]) -> dict[int, int]:
    pairs: dict[int, int] = {}
    stack: list[int] = []
    for i, tok in enumerate(toks):
        if tok.kind != "o":
            continue
        if tok.value in OPENERS:
            stack.append(i)
            if len(stack) > MAX_NESTING:
                raise Unread("nesting", tok.start)
        elif tok.value in CLOSERS:
            if not stack or toks[stack[-1]].value != CLOSERS[tok.value]:
                raise Unread("unbalanced", tok.start)
            pairs[stack[-1]] = i
            pairs[i] = stack.pop()
    if stack:
        raise Unread("unbalanced", toks[stack[-1]].start)
    return pairs


class _Lines:
    def __init__(self, text: str) -> None:
        self.starts = [0] + [k + 1 for k, c in enumerate(text) if c == "\n"]

    def at(self, offset: int) -> tuple[int, int]:
        line = bisect.bisect_right(self.starts, offset)
        return line, offset - self.starts[line - 1] + 1


class _Fn:
    def __init__(self, kind: str, head: int, plist: tuple[int, int], lo: int, hi: int) -> None:
        self.kind, self.head, self.plist, self.lo, self.hi = kind, head, plist, lo, hi
        self.start = head if kind != "arrow" else lo
        self.name: str | None = None
        self.name_tok: int | None = None
        self.body: int | None = None
        self.concise: tuple[int, int] | None = None
        self.is_async = self.generator = self.iife = False
        self.id = ""
        self.scope: _Scope | None = None
        self.params: list[tuple[int, bool, list]] = []
        self.returns: list[dict] = []
        self.callers: list[_Call] = []
        self.captures: set[str] = set()
        self.named_by: list[_Binding] = []
        self.complete = False


class _Class(NamedTuple):
    head: int
    name: int | None
    body: int
    close: int
    decl: bool


class _Scope:
    def __init__(self, kind: str, lo: int, hi: int, fn: _Fn | None = None) -> None:
        self.kind, self.lo, self.hi, self.fn = kind, lo, hi, fn
        self.names: dict[str, _Binding] = {}
        self.parent: _Scope | None = None
        self.owner: _Fn | None = fn
        self.dynamic = False

    def var_scope(self) -> _Scope:
        s = self
        while s.kind not in ("function", "module"):
            s = s.parent
        return s


class _Binding:
    def __init__(self, name: str, kind: str, bid: str, scope: _Scope) -> None:
        self.name, self.kind, self.id, self.scope = name, kind, bid, scope
        self.sources: list[dict] = []
        self.uses: list[dict] = []
        self.gaps: set[str] = set()
        self.exported = False
        self.line = self.column = 0


class _Call:
    def __init__(self, kind: str, cid: str, paren: int | None, callee: str | None, fn: _Fn | None) -> None:
        self.kind, self.id, self.paren, self.callee, self.fn = kind, cid, paren, callee, fn
        self.binding: object = None
        self.target: _Fn | None = None
        self.reason: str | None = None
        self.args: list[dict] = []
        self.spread = False
        self.line = self.column = 0


class _Js:
    def __init__(self, path: str, text: str) -> None:
        self.path = path
        self.lines = _Lines(text)
        toks, nl = _significant(_lex(text))
        self.t, self.nl = _merge(text, toks, nl)
        self.n = len(self.t)
        self.match = _match(self.t)
        self.budget = WORK_PER_TOKEN * self.n + WORK_FLOOR
        self.role: dict[int, str] = {}
        self.consumed: set[int] = set()
        self.labels: set[int] = set()
        self.brace: dict[int, str] = {}
        self.fns: list[_Fn] = []
        self.fn_body: dict[int, _Fn] = {}
        self.fn_span: dict[tuple[int, int], _Fn] = {}
        self.classes: list[_Class] = []
        self.class_body: set[int] = set()
        self.scopes: list[_Scope] = []
        self.scope_of: list[_Scope] = []
        self.bindings: list[_Binding] = []
        self.by_id: dict[str, object] = {}
        self.refs: dict[int, object] = {}
        self.order: list[int] = []
        self.writes: dict[int, tuple[str, int, int]] = {}
        self.pending: list[tuple[_Binding, str, int, int]] = []
        self.stores: list[tuple[int, int, str]] = []
        self.whole: dict[int, tuple] = {}
        self.calls: list[_Call] = []
        self.call_at: dict[int, _Call] = {}
        self.call_span: dict[tuple[int, int], _Call] = {}
        self.unknowns: list[dict] = []
        self.mode = "script"
        self.with_heads: list[tuple[int, _Scope]] = []
        self.class_span: set[tuple[int, int]] = set()

    def fail(self, reason: str, i: int) -> Unread:
        return Unread(reason, self.t[min(max(i, 0), self.n - 1)].start if self.n else None)

    def spend(self, work: int) -> None:
        self.budget -= work
        if self.budget < 0:
            raise Unread("work-limit")

    def v(self, i: int) -> str:
        return self.t[i].value if 0 <= i < self.n else ""

    def op(self, i: int, value: str) -> bool:
        return 0 <= i < self.n and self.t[i].kind == "o" and self.t[i].value == value

    def word(self, i: int, value: str) -> bool:
        return 0 <= i < self.n and self.t[i].kind == "w" and self.t[i].value == value

    def ident(self, i: int) -> bool:
        if not 0 <= i < self.n or self.t[i].kind != "w":
            return False
        value = self.t[i].value
        return not value[0].isdigit() and value not in RESERVED and value not in LITERAL_WORDS

    def after_dot(self, i: int) -> bool:
        return i > 0 and self.t[i - 1].kind == "o" and self.t[i - 1].value in DOTS

    def opener(self, i: int) -> bool:
        return self.t[i].kind == "o" and self.t[i].value in OPENERS

    def skip(self, k: int) -> int:
        return self.match[k] + 1 if self.opener(k) else k + 1

    def value_end(self, i: int) -> bool:
        if i < 0:
            return False
        tok = self.t[i]
        if tok.kind == "w":
            return tok.value not in CONTINUE_WORDS
        return tok.kind in ("s", "r", "t") or tok.value in VALUE_END

    def asi(self, k: int) -> bool:
        tok = self.t[k]
        if not self.value_end(k - 1):
            return False
        if tok.kind == "w":
            return tok.value not in ("in", "instanceof", "of")
        return tok.kind == "s" or tok.value in ASI_BEFORE

    def stmt_start(self, i: int) -> bool:
        p = i - 1
        if p < 0 or (self.t[p].kind == "o" and self.t[p].value in STATEMENT_BEFORE) or p in self.labels:
            return True
        if self.t[p].kind == "w" and self.t[p].value in DECLARED_AFTER:
            return True
        return self.nl[i] and self.value_end(p)

    def expr_end(self, lo: int, commas: bool) -> int:
        k = lo
        while k < self.n:
            tok = self.t[k]
            if tok.kind == "o" and (tok.value in CLOSERS or tok.value == ";" or (commas and tok.value == ",")):
                break
            if k > lo and self.nl[k] and self.asi(k):
                break
            k = self.skip(k)
            self.spend(1)
        return k

    def find(self, lo: int, hi: int, value: str) -> int | None:
        k = lo
        while k < hi:
            if self.op(k, value):
                return k
            k = self.skip(k)
        return None

    def elements(self, lo: int, hi: int) -> list[tuple[int, int]]:
        out, start, k = [], lo, lo
        while k < hi:
            if self.op(k, ","):
                out.append((start, k))
                start = k + 1
            k = self.skip(k)
            self.spend(1)
        out.append((start, hi))
        return [(a, b) for a, b in out if a < b]

    def pos(self, i: int) -> tuple[int, int]:
        return self.lines.at(self.t[i].start)

    def ident_of(self, prefix: str, i: int) -> str:
        line, col = self.pos(i)
        return f"{prefix}:{self.path}:{line}:{col}"

    def line_of(self, i: int) -> int:
        return self.pos(min(max(i, 0), self.n - 1))[0]

    def run(self) -> _Js:
        if self.n:
            self.check_jsx()
            self.mode = self.module_mode()
            self.find_functions()
            self.classify()
            self.class_members()
            self.build_scopes()
            self.declare_all()
            self.resolve_all()
            self.find_calls()
            self.compute_values()
            self.link()
        return self

    def check_jsx(self) -> None:
        for i, tok in enumerate(self.t):
            nxt = self.t[i + 1] if i + 1 < self.n else None
            if tok.value == "<" and tok.kind == "o" and nxt is not None and nxt.start == tok.end \
                    and (self.ident(i + 1) or nxt.value == ">") and not self.value_end(i - 1):
                raise self.fail("jsx", i)

    def module_mode(self) -> str:
        if self.path.endswith(".mjs"):
            return "esm"
        if self.path.endswith(".cjs"):
            return "commonjs"
        depth = 0
        for i, tok in enumerate(self.t):
            depth += (tok.value in OPENERS) - (tok.value in CLOSERS) if tok.kind == "o" else 0
            if depth == 0 and self.module_word(i):
                return "esm"
        return "script"

    def module_word(self, i: int) -> bool:
        if self.word(i, "export"):
            return not self.after_dot(i)
        return self.word(i, "import") and not self.after_dot(i) and self.v(i + 1) not in ("(", ".")

    def find_functions(self) -> None:
        for i, tok in enumerate(self.t):
            if tok.kind == "w" and tok.value == "function" and not self.after_dot(i):
                self.add_fn(self.function_at(i))
            elif tok.kind == "o" and tok.value == "=>":
                self.add_fn(self.arrow_at(i))
            elif tok.kind == "w" and tok.value == "class" and not self.after_dot(i):
                self.add_class(self.class_at(i))

    def async_at(self, k: int) -> bool:
        return self.word(k, "async") and not self.after_dot(k) and not self.nl[k + 1]

    def function_at(self, i: int) -> _Fn:
        j = i + 1
        generator = self.op(j, "*")
        j += generator
        name = j if self.ident(j) else None
        j += name is not None
        if not self.op(j, "(") or not self.op(self.match[j] + 1, "{"):
            raise self.fail("unsupported", i)
        body = self.match[j] + 1
        start = i - 1 if self.async_at(i - 1) else i
        kind = "declaration" if name is not None and self.stmt_start(start) else "expression"
        fn = _Fn(kind, i, (j + 1, self.match[j]), j, self.match[body] + 1)
        fn.body, fn.name_tok, fn.generator, fn.is_async, fn.start = body, name, generator, start != i, start
        return fn

    def arrow_at(self, i: int) -> _Fn:
        p = i - 1
        if self.op(p, ")"):
            lo, plist = self.match[p], (self.match[p] + 1, p)
        elif self.ident(p):
            lo, plist = p, (p, p + 1)
        else:
            raise self.fail("unsupported", i)
        if self.op(i + 1, "{"):
            fn = _Fn("arrow", lo, plist, lo, self.match[i + 1] + 1)
            fn.body = i + 1
        else:
            fn = _Fn("arrow", lo, plist, lo, self.expr_end(i + 1, True))
            fn.concise = (i + 1, fn.hi)
        fn.is_async = self.async_at(lo - 1)
        fn.start = lo - 1 if fn.is_async else lo
        return fn

    def add_fn(self, fn: _Fn) -> None:
        if fn.is_async:
            self.role[fn.start] = "modifier"
        fn.id = self.ident_of("fn", fn.head)
        self.fns.append(fn)
        self.by_id[fn.id] = fn
        self.fn_span[(fn.start, fn.hi)] = fn
        if fn.body is not None:
            self.fn_body[fn.body] = fn

    def class_at(self, i: int) -> _Class:
        j = i + 1
        name = j if self.ident(j) else None
        j += name is not None
        if self.word(j, "extends"):
            j += 1
            while j < self.n and not self.op(j, "{"):
                j = self.skip(j)
        if not self.op(j, "{"):
            raise self.fail("unsupported", i)
        return _Class(i, name, j, self.match[j], name is not None and self.stmt_start(i))

    def add_class(self, c: _Class) -> None:
        self.classes.append(c)
        self.class_body.add(c.body)
        self.class_span.add((c.head, c.close + 1))

    def classify(self) -> None:
        stack: list[str] = []
        for i, tok in enumerate(self.t):
            top = stack[-1] if stack else "top"
            if tok.kind == "w":
                self.word_role(i, top)
            elif tok.value in OPENERS:
                stack.append(self.open_kind(i, top))
            elif tok.value in CLOSERS:
                stack.pop()
            elif tok.value == ":" and top in ("top", "block", "body"):
                self.label_colon(i)

    def word_role(self, i: int, top: str) -> None:
        if self.after_dot(i):
            self.role[i] = "private" if self.op(i - 1, "#") else "member"
        elif top == "object" and self.op(i + 1, ":") and self.v(i - 1) in ("{", ","):
            self.role[i] = "key"
        elif self.v(i - 1) in ("break", "continue") and not self.nl[i] and self.ident(i):
            self.role[i] = "label"
        elif self.word(i, "case") or (self.word(i, "default") and self.op(i + 1, ":")):
            self.case_colon(i)

    def case_colon(self, i: int) -> None:
        k, depth = i + 1, 0
        while k < self.n and not (self.op(k, ";") or self.op(k, "}")):
            if self.op(k, ":") and depth == 0:
                self.labels.add(k)
                return
            depth += self.op(k, "?") - self.op(k, ":")
            k = self.skip(k)

    def label_colon(self, i: int) -> None:
        if self.ident(i - 1) and self.role.get(i - 1) is None and self.stmt_start(i - 1):
            self.labels.add(i)
            self.role[i - 1] = "label"

    def open_kind(self, i: int, top: str) -> str:
        value = self.t[i].value
        if value != "{":
            return "paren" if value == "(" else "bracket"
        kind = self.brace_kind(i, top)
        self.brace[i] = kind
        return kind

    def brace_kind(self, i: int, top: str) -> str:
        if i in self.fn_body:
            return "body"
        if i in self.class_body:
            return "class"
        prev = self.t[i - 1] if i else None
        if prev is None or prev.kind in ("s", "r", "t"):
            return "block"
        if prev.kind == "w":
            return "object" if prev.value in VALUE_WORDS or prev.value in DECLARE_WORDS else "block"
        return self.brace_after(i, top)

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
                 self.match[close], self.match[body] + 1)
        fn.body, fn.start = body, fn.lo
        self.method_details(fn)
        self.add_fn(fn)
        return "body"

    def method_key(self, key: int) -> int:
        if self.op(key, "]"):
            return self.match[key]
        if self.t[key].kind not in ("w", "s") and not self.t[key].value[:1].isdigit():
            raise self.fail("unsupported", key)
        self.role[key] = "key"
        return key

    def method_details(self, fn: _Fn) -> None:
        key = fn.head
        fn.name = None if self.op(key, "[") else ("#" if self.op(key - 1, "#") else "") + self.t[key].value
        k = key - 1 - self.op(key - 1, "#")
        while k >= 0 and self.t[k].kind in ("w", "o") and self.t[k].value in MODIFIERS and not self.after_dot(k):
            self.role[k] = "modifier"
            fn.is_async = fn.is_async or self.t[k].value == "async"
            fn.generator = fn.generator or self.t[k].value == "*"
            k -= 1

    def class_members(self) -> None:
        for c in self.classes:
            k = c.body + 1
            while k < c.close:
                k = self.class_member(k)

    def class_member(self, k: int) -> int:
        tok = self.t[k]
        if tok.kind == "w":
            self.role.setdefault(k, "key")
        if self.op(k, "="):
            self.consumed.add(k)
            end = self.expr_end(k + 1, False)
            self.stores.append((k + 1, end, "stored"))
            return end
        return self.skip(k)

    def build_scopes(self) -> None:
        self.module = _Scope("module", 0, self.n)
        scopes = [self.module] + [_Scope("function", f.lo, f.hi, f) for f in self.fns]
        scopes += [_Scope("block", i, self.match[i] + 1) for i, kind in self.brace.items() if kind == "block"]
        scopes += self.head_scopes()
        self.nest(scopes)
        for s in scopes:
            if s.fn is not None:
                s.fn.scope = s
        for i, _ in self.with_heads:
            self.unknown("with", i)

    def head_scopes(self) -> list[_Scope]:
        out = []
        for i, tok in enumerate(self.t):
            if tok.kind == "w" and not self.after_dot(i):
                scope = self.head_scope(i, tok.value)
                out += [scope] if scope is not None else []
        out += [_Scope("block", c.head, c.close + 1) for c in self.classes if c.name is not None and not c.decl]
        return out

    def head_scope(self, i: int, value: str) -> _Scope | None:
        paren = i + 1 + self.word(i + 1, "await")
        if not self.op(paren, "("):
            return None
        close = self.match[paren]
        if value == "for" and self.v(paren + 1) in ("let", "const"):
            return _Scope("block", i, self.statement_end(close + 1))
        if value == "catch":
            return _Scope("block", i, self.statement_end(close + 1))
        if value == "with":
            scope = _Scope("with", close, self.statement_end(close + 1))
            scope.dynamic = True
            self.with_heads.append((i, scope))
            return scope
        return None

    def statement_end(self, k: int) -> int:
        if self.op(k, "{"):
            return self.match[k] + 1
        if self.t[k].kind == "w" and self.t[k].value in STATEMENT_WORDS:
            raise self.fail("unsupported", k)
        end = self.expr_end(k, False)
        return end + 1 if self.op(end, ";") else end

    def nest(self, scopes: list[_Scope]) -> None:
        ordered = sorted(scopes, key=lambda s: (s.lo, -s.hi))
        stack: list[_Scope] = []
        self.scope_of = [self.module] * self.n
        for s in ordered:
            while stack and stack[-1].hi <= s.lo:
                stack.pop()
            if stack and s.hi > stack[-1].hi:
                raise self.fail("unsupported", s.lo)
            s.parent = stack[-1] if stack else None
            s.owner = s.fn or (s.parent.owner if s.parent else None)
            stack.append(s)
            self.spend(s.hi - s.lo)
            self.scope_of[s.lo:s.hi] = [s] * (s.hi - s.lo)
        self.scopes = ordered

    def fn_of(self, i: int) -> _Fn | None:
        return self.scope_of[min(max(i, 0), self.n - 1)].owner

    def declare(self, scope: _Scope, tok: int, kind: str) -> _Binding:
        name = self.t[tok].value
        self.role[tok] = "decl"
        b = scope.names.get(name)
        if b is None:
            b = _Binding(name, kind, self.ident_of("b", tok), scope)
            b.line, b.column = self.pos(tok)
            scope.names[name] = b
            self.bindings.append(b)
            self.by_id[b.id] = b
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
        handlers = {"var": self.declarators, "let": self.declarators, "const": self.declarators,
                    "catch": self.catch, "import": self.import_stmt, "export": self.export_stmt,
                    "for": self.for_existing}
        for i, tok in enumerate(self.t):
            if tok.kind == "w" and tok.value in handlers and not self.after_dot(i):
                handlers[tok.value](i)
        self.destructuring_assignments()

    def declare_fn(self, f: _Fn) -> None:
        if f.name_tok is not None:
            f.name = self.t[f.name_tok].value
            scope = self.scope_of[f.name_tok] if f.kind == "declaration" else f.scope
            b = self.declare(scope, f.name_tok, "function")
            b.sources.append({"kind": "function", "line": self.line_of(f.head), "ref": f.id, "via": "declaration"})
            b.exported = b.exported or (f.kind == "declaration" and self.exported(f.start))
        elements = [f.plist] if f.plist[1] - f.plist[0] == 1 and self.ident(f.plist[0]) else \
            self.elements(*f.plist)
        for index, (a, b) in enumerate(elements):
            f.params.append((index, self.op(a, "..."), self.pattern_bindings(f.scope, a, b, "param")))

    def pattern_bindings(self, scope: _Scope, lo: int, hi: int, kind: str) -> list[_Binding]:
        found: list[tuple[int, tuple[int, int] | None]] = []
        self.target(lo, hi, found)
        out = []
        for tok, default in found:
            b = self.declare(scope, tok, kind)
            if default is not None:
                self.pending.append((b, "default", *default))
            out.append(b)
        return out

    def declare_class(self, c: _Class) -> None:
        if c.name is None:
            return
        b = self.declare(self.scope_of[c.name] if c.decl else self.scope_of[c.body], c.name, "class")
        b.sources.append({"kind": "class", "line": self.line_of(c.head), "via": "declaration"})
        b.exported = b.exported or (c.decl and self.exported(c.head))

    def target(self, lo: int, hi: int, out: list) -> None:
        self.spend(1)
        eq = self.find(lo, hi, "=")
        default = None
        if eq is not None:
            self.consumed.add(eq)
            default, hi = (eq + 1, hi), eq
        lo += self.op(lo, "...")
        if hi - lo == 1 and self.ident(lo):
            out.append((lo, default))
        elif hi - lo > 1 and self.v(lo) in ("[", "{") and self.match[lo] == hi - 1:
            (self.object_pattern if self.op(lo, "{") else self.array_pattern)(lo + 1, hi - 1, out)
        else:
            raise self.fail("unsupported", lo)

    def array_pattern(self, lo: int, hi: int, out: list) -> None:
        for a, b in self.elements(lo, hi):
            self.target(a, b, out)

    def object_pattern(self, lo: int, hi: int, out: list) -> None:
        for a, b in self.elements(lo, hi):
            colon = None if self.op(a, "...") else self.find(a, b, ":")
            if colon is not None:
                self.pattern_key(a, colon)
                a = colon + 1
            self.target(a, b, out)

    def pattern_key(self, a: int, colon: int) -> None:
        if colon - a == 1 and self.t[a].kind in ("w", "s"):
            self.role[a] = "key"
        elif not (self.op(a, "[") and self.match[a] == colon - 1):
            raise self.fail("unsupported", a)

    def declarators(self, i: int) -> None:
        kind = self.t[i].value
        scope = self.scope_of[i].var_scope() if kind == "var" else self.scope_of[i]
        k = i + 1
        while True:
            end = self.skip(k) if k < self.n and self.v(k) in ("[", "{") else k + 1
            single = end - k == 1
            bound = self.pattern_bindings(scope, k, end, kind)
            for b in bound:
                b.exported = b.exported or self.exported(i)
            k = self.initializer(end, bound, single, kind)
            if not self.op(k, ","):
                return
            k += 1

    def initializer(self, end: int, bound: list[_Binding], single: bool, kind: str) -> int:
        if self.op(end, "="):
            self.consumed.add(end)
            stop = self.expr_end(end + 1, True)
            self.pending += [(b, "init" if single else "destructure", end + 1, stop) for b in bound]
            return stop
        if end < self.n and self.t[end].kind == "w" and self.t[end].value in ITERATION_WORDS:
            self.role[end] = "keyword"
            stop = self.expr_end(end + 1, False)
            self.pending += [(b, "iteration", end + 1, stop) for b in bound]
            return stop
        if kind == "let":
            self.pending += [(b, "init", end, end) for b in bound]
        return end

    def catch(self, i: int) -> None:
        if self.op(i + 1, "("):
            for b in self.pattern_bindings(self.scope_of[i + 1], i + 2, self.match[i + 1], "catch"):
                b.sources.append({"kind": "caught", "line": b.line, "via": "catch"})

    def import_stmt(self, i: int) -> None:
        if self.v(i + 1) in ("(", ".") or self.scope_of[i] is not self.module:
            return
        if self.t[i + 1].kind == "s":
            return
        source = self.find(i + 1, self.n, ";") or self.n
        self.spend(source - i)
        frm = next((k for k in range(i + 1, source) if self.word(k, "from")), None)
        if frm is None or frm + 1 >= self.n or self.t[frm + 1].kind != "s":
            raise self.fail("unsupported", i)
        self.role[frm] = "keyword"
        self.import_clause(i + 1, frm, self.t[frm + 1].value)

    def import_clause(self, k: int, frm: int, module: str) -> None:
        if self.ident(k):
            self.import_binding(k, "default", module)
            k += 1 + self.op(k + 1, ",")
        if self.op(k, "*") and self.word(k + 1, "as") and self.ident(k + 2):
            self.role[k + 1] = "keyword"
            self.import_binding(k + 2, "*", module)
            k += 3
        elif self.op(k, "{"):
            for a, b in self.elements(k + 1, self.match[k]):
                self.import_spec(a, b, module)
            k = self.match[k] + 1
        if k != frm:
            raise self.fail("unsupported", k)

    def import_spec(self, a: int, b: int, module: str) -> None:
        if b - a == 1 and self.ident(a):
            self.import_binding(a, self.t[a].value, module)
        elif b - a == 3 and self.word(a + 1, "as") and self.ident(a + 2):
            self.role[a], self.role[a + 1] = "key", "keyword"
            self.import_binding(a + 2, self.t[a].value, module)
        else:
            raise self.fail("unsupported", a)

    def import_binding(self, tok: int, name: str, module: str) -> None:
        b = self.declare(self.module, tok, "import")
        b.sources.append({"kind": "import", "line": b.line, "module": module, "name": name, "via": "import"})

    def export_stmt(self, i: int) -> None:
        k = i + 1
        if self.word(k, "default") and self.v(k + 1) not in ("function", "class", "async"):
            self.stores.append((k + 1, self.expr_end(k + 1, False), "exported"))
        elif self.op(k, "{"):
            self.export_clause(k, self.word(self.match[k] + 1, "from"))
        elif self.op(k, "*"):
            self.export_star(k)

    def export_clause(self, k: int, forwarded: bool) -> None:
        if forwarded:
            self.role[self.match[k] + 1] = "keyword"
        for a, b in self.elements(k + 1, self.match[k]):
            for j in range(a + 1, b):
                self.role[j] = "keyword" if self.word(j, "as") else "key"
            if forwarded:
                self.role[a] = "key"
            else:
                self.whole[a] = ("exported", None, None)

    def export_star(self, k: int) -> None:
        j = k + 1
        while j < self.n and self.t[j].kind == "w":
            self.role[j] = "keyword"
            j += 1

    def for_existing(self, i: int) -> None:
        paren = i + 1 + self.word(i + 1, "await")
        if not self.op(paren, "(") or self.v(paren + 1) in ("var", "let", "const"):
            return
        found: list = []
        of = self.iteration_word(paren)
        if of is None:
            return
        self.target(paren + 1, of, found)
        self.role[of] = "keyword"
        end = self.expr_end(of + 1, False)
        for tok, _ in found:
            self.role[tok] = "target"
            self.writes[tok] = ("iteration", of + 1, end)

    def iteration_word(self, paren: int) -> int | None:
        k = paren + 1
        while k < self.match[paren]:
            if self.t[k].kind == "w" and self.t[k].value in ITERATION_WORDS:
                return k
            if self.op(k, ";"):
                return None
            k = self.skip(k)
        return None

    def destructuring_assignments(self) -> None:
        for i, tok in enumerate(self.t):
            if tok.kind == "o" and tok.value == "=" and i not in self.consumed and self.pattern_before(i):
                self.consumed.add(i)
                found: list = []
                self.target(self.match[i - 1], i, found)
                end = self.expr_end(i + 1, True)
                for k, _ in found:
                    self.role[k] = "target"
                    self.writes[k] = ("destructure", i + 1, end)

    def pattern_before(self, i: int) -> bool:
        if self.v(i - 1) not in ("]", "}") or self.t[i - 1].kind != "o":
            return False
        o = self.match[i - 1]
        return (self.op(o, "[") and not self.value_end(o - 1)) or self.brace.get(o) == "object"

    def resolve_all(self) -> None:
        candidates = [i for i in range(self.n) if self.is_ref(i)]
        for _, scope in self.with_heads:
            self.add_gaps(scope.parent, "with")
        for i in candidates:
            if self.word(i, "eval") and self.call_paren(i) is not None and self.lookup(i) is GLOBAL:
                self.scope_of[i].var_scope().dynamic = True
                self.unknown("eval", i)
                self.add_gaps(self.scope_of[i], "eval")
        for i in candidates:
            self.refs[i] = self.lookup(i)
        self.order = candidates
        self.assignments()

    def is_ref(self, i: int) -> bool:
        return self.role.get(i, "target") == "target" and self.ident(i) and not self.after_dot(i)

    def lookup(self, i: int) -> object:
        name, s, crossed = self.t[i].value, self.scope_of[i], False
        while s is not None:
            b = s.names.get(name)
            if b is not None:
                return DYNAMIC if crossed else b
            crossed = crossed or s.dynamic
            s = s.parent
        return DYNAMIC if crossed else GLOBAL

    def add_gaps(self, scope: _Scope | None, gap: str) -> None:
        while scope is not None:
            for b in scope.names.values():
                b.gaps.add(gap)
            scope = scope.parent

    def assignments(self) -> None:
        for i in self.order:
            if i in self.writes:
                continue
            nxt = self.v(i + 1) if self.t[i + 1:i + 2] and self.t[i + 1].kind == "o" else ""
            if nxt in ASSIGN_OPS and i + 1 not in self.consumed:
                self.consumed.add(i + 1)
                self.writes[i] = ("assign" if nxt == "=" else "compound", i + 2, self.expr_end(i + 2, True))
            elif (nxt in UPDATE_OPS and not self.nl[i + 1]) or self.prefix_update(i):
                self.writes[i] = ("update", i, i + 1)
        for i, tok in enumerate(self.t):
            if tok.kind == "o" and tok.value in ASSIGN_OPS and i not in self.consumed:
                self.stores.append((i + 1, self.expr_end(i + 1, True), "stored"))

    def prefix_update(self, i: int) -> bool:
        return i > 0 and self.t[i - 1].kind == "o" and self.t[i - 1].value in UPDATE_OPS and not self.nl[i]

    def unknown(self, form: str, i: int) -> None:
        line, col = self.pos(i)
        fn = self.fn_of(i) if self.scope_of else None
        self.unknowns.append({"id": f"u:{self.path}:{line}:{col}:{form}", "file": self.path, "line": line,
                              "column": col, "form": form, "in": fn.id if fn else None})

    def call_paren(self, i: int) -> int | None:
        if self.op(i + 1, "("):
            return i + 1
        return i + 2 if self.op(i + 1, "?.") and self.op(i + 2, "(") else None

    def find_calls(self) -> None:
        for i, tok in enumerate(self.t):
            self.spend(1)
            if i in self.refs:
                self.ref_call(i)
            elif self.role.get(i) == "member" and self.call_paren(i) is not None:
                self.member_call(i)
            elif tok.kind == "o" and tok.value in ("]", ")", "}") and self.call_paren(i) is not None:
                self.group_call(i, tok.value)
            elif self.word(i, "import") and self.op(i + 1, "("):
                self.import_call(i)
            elif tok.kind == "t" and "${" in tok.value:
                self.unknown("template", i)
        self.special_globals()

    def new_before(self, i: int) -> bool:
        return self.word(i - 1, "new")

    def add_call(self, kind: str, anchor: int, lo: int | None, paren: int | None, callee: str | None) -> _Call:
        call = _Call(kind, self.ident_of("call", anchor), paren, callee, self.fn_of(anchor))
        call.line, call.column = self.pos(anchor)
        hi = self.match[paren] + 1 if paren is not None else anchor + 1
        if lo is not None:
            self.call_span[(lo, hi)] = call
        self.calls.append(call)
        return call

    def ref_call(self, i: int) -> None:
        paren = self.call_paren(i)
        new = self.new_before(i)
        tag = paren is None and i + 1 < self.n and self.t[i + 1].kind == "t" and not self.nl[i + 1]
        if paren is None and not new and not tag:
            return
        kind = "new" if new else "tag" if tag else "plain"
        call = self.add_call(kind, i, i - new, paren, self.t[i].value)
        call.binding = self.refs[i]
        self.call_at[i] = call

    def member_call(self, i: int) -> None:
        callee, start = self.chain(i)
        lo = None if start is None else start - self.new_before(start)
        kind = "new" if start is not None and self.new_before(start) else "member"
        self.add_call(kind, i, lo, self.call_paren(i), callee)
        if self.t[i].value == "eval":
            self.unknown("eval", i)

    def chain(self, i: int) -> tuple[str | None, int | None]:
        parts, k = [self.t[i].value], i
        while self.v(k - 1) in (".", "?.") and k >= 2 and self.t[k - 2].kind == "w":
            k -= 2
            parts.append(self.t[k].value)
            if self.role.get(k) != "member":
                return ".".join(reversed(parts)), k
        return None, None

    def group_call(self, i: int, value: str) -> None:
        paren = self.call_paren(i)
        o = self.match[i]
        if value == "]" and self.value_end(o - 1):
            self.add_call("computed", paren, None, paren, None)
            self.unknown("computed-call", paren)
        elif value == ")" and not (self.t[o - 1:o] and self.t[o - 1].value in CONTROL_WORDS):
            self.paren_call(i, o, paren)
        elif value == "}" and i in self.match and self.match[i] in self.fn_body:
            self.body_call(self.fn_body[self.match[i]], paren)

    def paren_call(self, i: int, o: int, paren: int) -> None:
        fn = self.fn_span.get((o + 1, i))
        call = self.add_call("iife" if fn else "expression", paren, o, paren, None)
        call.target, call.reason = (fn, None) if fn else (None, "callee-expression")
        if fn:
            fn.iife = True

    def body_call(self, fn: _Fn, paren: int) -> None:
        if fn.kind != "expression":
            return
        call = self.add_call("iife", paren, fn.start, paren, None)
        call.target, fn.iife = fn, True

    def import_call(self, i: int) -> None:
        paren = i + 1
        call = self.add_call("import", i, i, paren, "import")
        call.reason = "import"
        if not (self.match[paren] == paren + 2 and self.t[paren + 1].kind == "s"):
            self.unknown("dynamic-import", i)

    def special_globals(self) -> None:
        for i, call in self.call_at.items():
            if call.binding is not GLOBAL:
                continue
            name = self.t[i].value
            if name == "Function":
                self.unknown("function-constructor", i)
            elif name in TIMERS and call.paren is not None and self.t[call.paren + 1].kind in ("s", "t"):
                self.unknown("string-timer", i)
        self.arguments_refs()

    def arguments_refs(self) -> None:
        seen: set[int] = set()
        for i, b in self.refs.items():
            fn = self.plain_function(self.fn_of(i)) if b is GLOBAL and self.t[i].value == "arguments" else None
            if fn is not None and id(fn) not in seen:
                seen.add(id(fn))
                self.unknown("arguments", i)
                for _, _, bound in fn.params:
                    for p in bound:
                        p.gaps.add("arguments")

    def plain_function(self, fn: _Fn | None) -> _Fn | None:
        while fn is not None and fn.kind == "arrow":
            fn = fn.scope.parent.owner
        return fn

    def unwrap(self, lo: int, hi: int) -> tuple[int, int]:
        while hi - lo > 1 and (self.word(lo, "await") or (self.op(lo, "(") and self.match[lo] == hi - 1)):
            lo, hi = (lo + 1, hi) if self.word(lo, "await") else (lo + 1, hi - 1)
        return lo, hi

    def value(self, lo: int, hi: int, use: tuple) -> dict:
        ctx = self.fn_of(lo - 1)
        line = self.line_of(lo - 1 if lo >= hi else lo)
        lo, hi = self.unwrap(lo, hi)
        self.spend(hi - lo + 1)
        if lo >= hi:
            return {"kind": "none", "line": line}
        if hi - lo == 1:
            return self.single(lo, line, use)
        return self.compound(lo, hi, line, ctx)

    def single(self, k: int, line: int, use: tuple) -> dict:
        tok = self.t[k]
        if tok.kind in ("s", "r") or (tok.kind == "t" and "${" not in tok.value):
            return {"kind": "literal", "line": line}
        if tok.kind == "w" and (tok.value[0].isdigit() or tok.value in LITERAL_WORDS):
            return {"kind": "literal", "line": line}
        if k not in self.refs:
            return {"kind": "expression", "line": line, "reads": []}
        self.whole.setdefault(k, use)
        b = self.refs[k]
        if isinstance(b, _Binding):
            return {"kind": "binding", "line": line, "ref": b.id}
        if b is GLOBAL:
            return {"kind": "global", "line": line, "name": tok.value}
        return {"kind": "unknown", "line": line}

    def compound(self, lo: int, hi: int, line: int, ctx: _Fn | None) -> dict:
        fn = self.fn_span.get((lo, hi))
        if fn is not None:
            return {"kind": "function", "line": line, "ref": fn.id}
        call = self.call_span.get((lo, hi))
        if call is not None:
            return {"kind": "call", "line": line, "ref": call.id}
        if (lo, hi) in self.class_span:
            return {"kind": "class", "line": line}
        return {"kind": "expression", "line": line, "reads": self.reads(lo, hi, ctx)}

    def reads(self, lo: int, hi: int, ctx: _Fn | None) -> list[str]:
        a, b = bisect.bisect_left(self.order, lo), bisect.bisect_left(self.order, hi)
        self.spend(b - a)
        found = {self.refs[k].id for k in self.order[a:b]
                 if isinstance(self.refs[k], _Binding) and self.fn_of(k) is ctx}
        return sorted(found)

    def compute_values(self) -> None:
        for b, via, lo, hi in self.pending:
            b.sources.append({**self.value(lo, hi, (USE_OF_VIA.get(via, "assigned"), b.id, None)), "via": via})
        for i, (via, lo, hi) in sorted(self.writes.items()):
            self.write_source(i, via, lo, hi)
        for lo, hi, kind in self.stores:
            self.value(lo, hi, (kind, None, None))
        for fn in self.fns:
            self.fn_returns(fn)
        for i, tok in enumerate(self.t):
            if self.word(i, "return") and not self.after_dot(i) and self.fn_of(i) is not None:
                self.return_value(i, self.fn_of(i))
        for call in self.calls:
            self.call_args(call)

    def write_source(self, i: int, via: str, lo: int, hi: int) -> None:
        b = self.refs.get(i)
        if not isinstance(b, _Binding):
            return
        if via == "update":
            b.sources.append({"kind": "expression", "line": self.line_of(i), "reads": [b.id], "via": via})
        else:
            b.sources.append({**self.value(lo, hi, (USE_OF_VIA.get(via, "assigned"), b.id, None)), "via": via})

    def fn_returns(self, fn: _Fn) -> None:
        if fn.concise is not None:
            fn.returns.append(self.value(*fn.concise, ("returned", fn.id, None)))

    def return_value(self, i: int, fn: _Fn) -> None:
        if i + 1 >= self.n or self.nl[i + 1] or self.v(i + 1) in (";", "}"):
            fn.returns.append({"kind": "none", "line": self.line_of(i)})
        else:
            fn.returns.append(self.value(i + 1, self.expr_end(i + 1, False), ("returned", fn.id, None)))

    def call_args(self, call: _Call) -> None:
        if call.paren is None:
            return
        for index, (a, b) in enumerate(self.elements(call.paren + 1, self.match[call.paren])):
            if self.op(a, "..."):
                call.spread = True
                call.args.append({"kind": "spread", "line": self.line_of(a), "reads": self.reads(a, b, call.fn)})
            else:
                call.args.append(self.value(a, b, ("argument", call.id, index)))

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
        elif call.kind in ("member", "computed") and call.reason is None:
            call.reason = call.kind if call.kind == "computed" else "member"
        if call.target is not None:
            call.target.callers.append(call)

    def target_of(self, b: object, depth: int) -> tuple[_Fn | None, str | None]:
        if not isinstance(b, _Binding):
            return None, "global" if b is GLOBAL else "dynamic"
        early = {"param": "parameter", "import": "import", "catch": "not-a-function"}.get(b.kind)
        if early or b.gaps & DYNAMIC_GAPS:
            return None, early or "unknown-value"
        if len(b.sources) != 1:
            return None, "several-values" if b.sources else "unknown-value"
        return self.follow(b, b.sources[0], depth)

    def follow(self, b: _Binding, src: dict, depth: int) -> tuple[_Fn | None, str | None]:
        if src["kind"] == "function":
            return self.by_id[src["ref"]], "shared-top-level" if "shared-top-level" in b.gaps else None
        if src["kind"] == "binding" and depth < MAX_ALIAS:
            return self.target_of(self.by_id[src["ref"]], depth + 1)
        reasons = {"class": "class", "literal": "not-a-function", "none": "not-a-function"}
        return None, reasons.get(src["kind"], "unknown-value")

    def build_uses(self) -> None:
        for i in self.order:
            b = self.refs[i]
            if isinstance(b, _Binding):
                b.uses.append(self.use(i))
                b.exported = b.exported or self.whole.get(i, ("",))[0] == "exported"

    def use(self, i: int) -> dict:
        line, col = self.pos(i)
        out = {"line": line, "column": col}
        if i in self.writes:
            return {"kind": "written", **out}
        if i in self.call_at:
            return {"kind": "call", **out, "ref": self.call_at[i].id}
        kind, ref, index = self.whole.get(i, ("read", None, None))
        out = {"kind": kind, **out, "ref": ref}
        return out if index is None else {**out, "index": index}

    def mark_named(self) -> None:
        for b in self.bindings:
            if len(b.sources) == 1 and b.sources[0]["kind"] == "function":
                fn = self.by_id[b.sources[0]["ref"]]
                fn.named_by.append(b)
                fn.name = fn.name or b.name

    def fn_callers(self, fn: _Fn) -> None:
        named = fn.named_by
        fn.complete = fn.iife and not named or (bool(named) and not fn.iife and all(
            not b.exported and not b.gaps and all(u["kind"] == "call" for u in b.uses) for b in named))
        spread = any(c.spread for c in fn.callers)
        for index, rest, bound in fn.params:
            for b in bound:
                self.param_sources(fn, index, rest, b, len(bound) == 1)
                if not fn.complete or spread or rest:
                    b.gaps.add("unknown-callers")

    def param_sources(self, fn: _Fn, index: int, rest: bool, b: _Binding, single: bool) -> None:
        if rest:
            return
        for call in fn.callers:
            if call.kind == "iife" or call.paren is not None:
                arg = call.args[index] if index < len(call.args) else {"kind": "none", "line": call.line}
                b.sources.append({**arg, "via": "argument" if single else "destructure", "call": call.id})

    def captures(self) -> None:
        for i in self.order:
            b = self.refs[i]
            fn = self.fn_of(i)
            while isinstance(b, _Binding) and fn is not None and not (fn.lo <= b.scope.lo and b.scope.hi <= fn.hi):
                self.spend(1)
                fn.captures.add(b.id)
                fn = fn.scope.parent.owner if fn.scope.parent else None

    def rows(self) -> dict:
        globals_ = Counter(self.t[i].value for i, b in self.refs.items() if b is GLOBAL)
        return {
            "file": {"path": self.path, "mode": self.mode},
            "functions": [self.fn_row(f) for f in sorted(self.fns, key=lambda f: f.lo)],
            "bindings": [self.binding_row(b) for b in self.bindings],
            "calls": [self.call_row(c) for c in self.calls],
            "unknowns": self.unknowns,
            "globals": [{"file": self.path, "name": k, "uses": v} for k, v in sorted(globals_.items())],
        }

    def fn_row(self, f: _Fn) -> dict:
        line, col = self.pos(f.head)
        parent = f.scope.parent.owner if f.scope.parent else None
        return {"id": f.id, "file": self.path, "line": line, "column": col, "name": f.name, "kind": f.kind,
                "async": f.is_async, "generator": f.generator, "parent": parent.id if parent else None,
                "params": [b.id for _, _, bound in f.params for b in bound], "returns": f.returns,
                "calls": [c.id for c in self.calls if c.fn is f], "callers": [c.id for c in f.callers],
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


SECTIONS = ("functions", "bindings", "calls", "unknowns", "globals")


def _unread_row(path: str, e: Unread, text: str | None) -> dict:
    line = _Lines(text).at(e.at)[0] if text is not None and e.at is not None else None
    return {"path": path, "reason": e.reason, "line": line}


def _add_file(doc: dict, anchor: Path, prefix: tuple[str, ...], record: dict) -> None:
    path, text = record["path"], None
    try:
        if record.get("language") != LANGUAGE:
            raise Unread(TYPESCRIPT)
        text = _text(anchor, prefix, record)
        part = _Js(path, text).run().rows()
    except Unread as e:
        doc["unread"].append(_unread_row(path, e, text))
        return
    doc["files"].append(part["file"])
    for key in SECTIONS:
        doc[key] += part[key]


def _rows(doc: dict) -> int:
    nested = sum(len(b["sources"]) + len(b["uses"]) for b in doc["bindings"])
    nested += sum(len(f["returns"]) for f in doc["functions"]) + sum(len(c["args"]) for c in doc["calls"])
    return nested + sum(len(doc[key]) for key in SECTIONS)


def analyze(anchor: Path, prefix: tuple[str, ...], files: list[dict]) -> dict:
    doc = {"schema_version": 1, "files": [], "unread": [], **{key: [] for key in SECTIONS}}
    for record in sorted(files, key=lambda r: r["path"]):
        _add_file(doc, anchor, prefix, record)
    rows = _rows(doc)
    if rows > MAX_ROWS:
        raise FlowLimit(f"the flow record would hold {rows} rows, over the limit of {MAX_ROWS}; "
                        "name fewer files with --file")
    doc["summary"] = {"files": len(doc["files"]), "unread": len(doc["unread"]),
                      **{key: len(doc[key]) for key in SECTIONS if key != "globals"}}
    return doc


def query(doc: dict, name: str) -> dict:
    return {"name": name, "bindings": [b for b in doc["bindings"] if b["name"] == name],
            "functions": [f for f in doc["functions"] if f["name"] == name]}
