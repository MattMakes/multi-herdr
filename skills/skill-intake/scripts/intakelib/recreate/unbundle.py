from __future__ import annotations

import bisect
import re
from array import array
from collections import defaultdict
from typing import NamedTuple

from ..task import TaskError
from .tokenizer import JS_KEYWORDS

MAX_BUNDLE_BYTES = 8 << 20
MAX_TOKENS = 4_000_000
MAX_MODULES = 5000
MAX_OUTPUT_BYTES = 64 << 20
MAX_TEMPLATE_NESTING = 32
MAX_INDENT = 32
MIN_MODULES = 2
SPACE = re.compile(r"[\s\ufeff]*")
LINE_END = re.compile(r"[\n\r\u2028\u2029]")
WORD = re.compile(r"(?:[^\W\d]|\$)[\w$]*")
NUMBER = re.compile(r"0[xXbBoO][\da-fA-F_]+n?|(?:\d[\d_]*(?:\.[\d_]*)?|\.\d[\d_]*)(?:[eE][+-]?\d+)?n?")
PUNCT = re.compile(r">>>=|\.\.\.|===|!==|\*\*=|<<=|>>=|>>>|&&=|\|\|=|\?\?=|=>|==|!=|<=|>=|&&|\|\||\?\?"
                   r"|\?\.(?!\d)|\+\+|--|[-+*/%&|^]=|\*\*|<<|>>|\S")
STRINGS = {q: re.compile(q + r"(?:[^" + q + r"\\\n\r]|\\[\s\S])*" + q) for q in ("'", '"')}
REGEX = re.compile(r"/(?:[^/\\\[\n\r]|\\[^\n\r]|\[(?:[^\]\\\n\r]|\\[^\n\r])*\])+/[\w$]*")
TEMPLATE_STOP = re.compile(r"[`\\]|\$\{")
VALUE_END = frozenset((")", "]", "}", "++", "--"))
OPEN = {"(": ")", "[": "]", "{": "}"}
CLOSE = {v: k for k, v in OPEN.items()}
STATEMENT_BEFORE = frozenset(("", ";", "{", "}", ","))
NO_BREAK_AFTER_CLOSE = frozenset((")", "]", ",", ";", ".", "?.", "(", "else", "catch", "finally", "while"))
MODULE_PATH = re.compile(r"(?:\.{1,2}/)?[\w@$.+-]+(?:/[\w@$.+-]+)*\.(?:[cm]?[jt]sx?|vue|svelte|json)")
CONCATENATED = re.compile(r"CONCATENATED MODULE:\s*(\S+)")
MARKER_TRIM = " \t*!"
UNKNOWN_SHAPE = "the bundle shape is not recognized; whole.js holds the whole bundle, formatted"


class Refused(TaskError):
    def __init__(self, code: str, message: str):
        super().__init__(f"{code}: {message}")
        self.code = code


class OutFile(NamedTuple):
    path: str
    kind: str
    key: str | None
    ranges: list[tuple[int, int]]
    text: str


class Result(NamedTuple):
    shape: str
    files: list[OutFile]
    unknowns: list[str]


class Piece(NamedTuple):
    kind: str
    key: str | None
    ranges: list[tuple[int, int]]


def _damaged(what: str, pos: int) -> Refused:
    return Refused("bundle_damaged", f"{what} at character {pos}")


def _line_end(text: str, pos: int) -> int:
    m = LINE_END.search(text, pos)
    return m.start() if m else len(text)


def _block_end(text: str, pos: int) -> int:
    end = text.find("*/", pos + 2)
    if end < 0:
        raise _damaged("an unterminated block comment", pos)
    return end + 2


def _matched_end(pattern: re.Pattern, text: str, pos: int, what: str) -> int:
    m = pattern.match(text, pos)
    if not m:
        raise _damaged(f"an unterminated {what}", pos)
    return m.end()


def _regex_allowed(prev: tuple[str, str] | None) -> bool:
    if prev is None:
        return True
    kind, value = prev
    if kind == "w":
        return value in JS_KEYWORDS
    return kind == "p" and value not in VALUE_END


def _number_start(text: str, pos: int) -> bool:
    return text[pos].isdigit() or (text[pos] == "." and text[pos + 1:pos + 2].isdigit())


def _plain(text: str, pos: int) -> tuple[str, int]:
    if _number_start(text, pos):
        return "n", NUMBER.match(text, pos).end()
    m = WORD.match(text, pos)
    if m:
        return "w", m.end()
    return "p", PUNCT.match(text, pos).end()


class Tokens:
    def __init__(self) -> None:
        self.kinds: list[str] = []
        self.starts = array("q")
        self.ends = array("q")
        self.comments: list[tuple[int, int]] = []

    def add(self, kind: str, start: int, end: int) -> None:
        if kind == "c":
            self.comments.append((start, end))
            return
        if len(self.kinds) >= MAX_TOKENS:
            raise Refused("too_many_tokens", f"the bundle holds more than {MAX_TOKENS} tokens")
        self.kinds.append(kind)
        self.starts.append(start)
        self.ends.append(end)


def _discard(kind: str, start: int, end: int) -> None:
    return None


class _Seen:
    def __init__(self, closing: bool) -> None:
        self.closing = closing
        self.braces = 0
        self.prev: tuple[str, str] | None = None

    def stops(self, value: str) -> bool:
        if self.closing and value == "}" and not self.braces:
            return True
        self.braces += (value == "{") - (value == "}")
        return False

    def saw(self, kind: str, value: str) -> None:
        if kind != "c":
            self.prev = (kind, value)


class _Lexer:
    def __init__(self, text: str) -> None:
        self.text = text
        self.nesting = 0

    def _comment(self, pos: int) -> int | None:
        head = self.text[pos:pos + 2]
        if head == "//" or (head == "#!" and pos == 0):
            return _line_end(self.text, pos)
        return _block_end(self.text, pos) if head == "/*" else None

    def _token(self, pos: int, prev: tuple[str, str] | None) -> tuple[str, int]:
        end = self._comment(pos)
        if end is not None:
            return "c", end
        return self._literal(pos, prev) or _plain(self.text, pos)

    def _literal(self, pos: int, prev: tuple[str, str] | None) -> tuple[str, int] | None:
        ch = self.text[pos]
        if ch in STRINGS:
            return "s", _matched_end(STRINGS[ch], self.text, pos, "string")
        if ch == "`":
            return "t", self._template_end(pos)
        return self._regex(pos, prev) if ch == "/" else None

    def _regex(self, pos: int, prev: tuple[str, str] | None) -> tuple[str, int] | None:
        return ("r", _matched_end(REGEX, self.text, pos, "regular expression")) if _regex_allowed(prev) else None

    def _nest(self, start: int) -> None:
        self.nesting += 1
        if self.nesting > MAX_TEMPLATE_NESTING:
            raise Refused("template_nesting", f"template literals nest deeper than {MAX_TEMPLATE_NESTING} at {start}")

    def _template_step(self, pos: int, start: int) -> tuple[int, bool]:
        m = TEMPLATE_STOP.search(self.text, pos)
        if not m:
            raise _damaged("an unterminated template literal", start)
        if m.group() == "`":
            return m.end(), True
        return (m.start() + 2 if m.group() == "\\" else self.scan(m.end(), _discard, True) + 1), False

    def _template_end(self, start: int) -> int:
        self._nest(start)
        pos, done = start + 1, False
        while not done:
            pos, done = self._template_step(pos, start)
        self.nesting -= 1
        return pos

    def _step(self, pos: int, sink, seen: _Seen) -> int | None:
        kind, end = self._token(pos, seen.prev)
        value = self.text[pos:end] if kind in "pw" else ""
        if seen.stops(value):
            return None
        sink(kind, pos, end)
        seen.saw(kind, value)
        return end

    def scan(self, pos: int, sink, closing: bool) -> int:
        seen = _Seen(closing)
        while True:
            pos = SPACE.match(self.text, pos).end()
            if pos >= len(self.text):
                return _scan_end(pos, closing)
            end = self._step(pos, sink, seen)
            if end is None:
                return pos
            pos = end


def _scan_end(pos: int, closing: bool) -> int:
    if closing:
        raise _damaged("an unterminated template substitution", pos)
    return pos


class Parsed:
    def __init__(self, text: str, tokens: Tokens) -> None:
        self.text = text
        self.toks = tokens
        self.size = len(tokens.kinds)
        self.match: dict[int, int] = {}
        self.parent = array("q")
        self.commas: dict[int, list[int]] = defaultdict(list)
        self._pair()
        self.opener = {close: open_ for open_, close in self.match.items()}

    def val(self, i: int) -> str:
        if 0 <= i < self.size and self.toks.kinds[i] in "pw":
            return self.text[self.toks.starts[i]:self.toks.ends[i]]
        return ""

    def _close(self, stack: list[int], i: int, value: str) -> None:
        if not stack or self.val(stack[-1]) != CLOSE[value]:
            raise _damaged(f"an unbalanced {value!r}", self.toks.starts[i])
        self.match[stack.pop()] = i

    def _open(self, stack: list[int], i: int, value: str) -> None:
        if value == "," and stack:
            self.commas[stack[-1]].append(i)
        if value in OPEN:
            stack.append(i)

    def _visit(self, stack: list[int], i: int, value: str) -> None:
        if value in CLOSE:
            self._close(stack, i, value)
        self.parent.append(stack[-1] if stack else -1)
        self._open(stack, i, value)

    def _pair(self) -> None:
        stack: list[int] = []
        for i in range(self.size):
            self._visit(stack, i, self.val(i))
        if stack:
            raise _damaged(f"an unclosed {self.val(stack[-1])!r}", self.toks.starts[stack[-1]])

    def token_text(self, i: int) -> str:
        return self.text[self.toks.starts[i]:self.toks.ends[i]]

    def span(self, first: int, last: int) -> tuple[int, int]:
        return self.toks.starts[first], self.toks.ends[last]

    def members(self, opener: int) -> list[tuple[int, int]]:
        cuts = [opener, *self.commas.get(opener, []), self.match[opener]]
        return [(a + 1, b) for a, b in zip(cuts, cuts[1:])]

    def enclosing(self, pos: int) -> int:
        i = bisect.bisect_left(self.toks.starts, pos)
        if i >= self.size:
            return -1
        return self.opener[i] if self.val(i) in CLOSE else self.parent[i]


def parse(text: str) -> Parsed:
    tokens = Tokens()
    _Lexer(text).scan(0, tokens.add, False)
    return Parsed(text, tokens)


def _function_at(p: Parsed, k: int) -> bool:
    k += p.val(k) == "async"
    value = p.val(k)
    if value == "function":
        return True
    if value == "(":
        return p.val(p.match[k] + 1) == "=>"
    return k < p.size and p.toks.kinds[k] == "w" and p.val(k + 1) == "=>"


def _key_text(p: Parsed, k: int) -> str:
    raw = p.text[p.toks.starts[k]:p.toks.ends[k]]
    return raw[1:-1] if p.toks.kinds[k] == "s" else raw


def _wrapped_function(p: Parsed, a: int) -> tuple[int, int] | None:
    if p.val(a) == "[" and _function_at(p, a + 1):
        first, stop = p.members(a)[0]
        return first, stop - 1
    return None


def _keyed(p: Parsed, a: int, stop: int) -> bool:
    return stop - a >= 3 and p.toks.kinds[a] in "ns" and p.val(a + 1) == ":"


def _value_span(p: Parsed, k: int, stop: int) -> tuple[int, int] | None:
    return (k, stop - 1) if _function_at(p, k) else _wrapped_function(p, k)


def _object_entry(p: Parsed, member: tuple[int, int]) -> tuple[str, int, int] | None:
    a, stop = member
    span = _value_span(p, a + 2, stop) if _keyed(p, a, stop) else None
    return (_key_text(p, a), *span) if span else None


def _array_entry(p: Parsed, n: int, member: tuple[int, int]) -> tuple[str, int, int] | None:
    a, stop = member
    return (str(n), a, stop - 1) if _function_at(p, a) else None


def _entries(p: Parsed, opener: int) -> list[tuple[str, int, int] | None]:
    members = list(enumerate(p.members(opener)))
    kind = p.val(opener)
    if kind == "{":
        return [_object_entry(p, m) for n, m in members if m[0] < m[1]]
    return [_array_entry(p, n, m) for n, m in members if m[0] < m[1]] if kind == "[" else []


def _table_entries(p: Parsed, opener: int) -> list[tuple[str, int, int]] | None:
    entries = _entries(p, opener)
    return entries if len(entries) >= MIN_MODULES and None not in entries else None


def _table_pieces(p: Parsed, entries: list[tuple[str, int, int]]) -> list[Piece]:
    return [Piece("module", key, [p.span(a, b)]) for key, a, b in entries]


def _tables(p: Parsed) -> list[Piece]:
    pieces: list[Piece] = []
    inside = -1
    for opener in sorted(p.match):
        entries = None if opener < inside else _table_entries(p, opener)
        if entries:
            inside = p.match[opener]
            pieces += _table_pieces(p, entries)
    return pieces


def _marker_key(body: str) -> str | None:
    found = CONCATENATED.search(body)
    if found:
        return found.group(1)
    trimmed = body.strip(MARKER_TRIM)
    return trimmed if MODULE_PATH.fullmatch(trimmed) else None


def _comment_body(text: str, start: int, end: int) -> str:
    raw = text[start:end]
    return raw[2:-2] if raw.startswith("/*") else raw[2:]


def _largest(groups: dict) -> list:
    best = max(groups.values(), key=len, default=[])
    return best if len(best) >= MIN_MODULES else []


def _marker_groups(p: Parsed) -> dict[int, list[tuple[int, str]]]:
    groups: dict[int, list[tuple[int, str]]] = defaultdict(list)
    for start, end in p.toks.comments:
        key = _marker_key(_comment_body(p.text, start, end))
        if key is not None:
            groups[p.enclosing(start)].append((start, key))
    return groups


def _markers(p: Parsed) -> list[Piece]:
    best = _largest(_marker_groups(p))
    stops = [start for start, _ in best[1:]] + [len(p.text)]
    return [Piece("module", key, [(start, stop)]) for (start, key), stop in zip(best, stops)]


def _callee_end(p: Parsed, i: int) -> int:
    while p.val(i + 1) == "." and p.toks.kinds[i + 2:i + 3] == ["w"]:
        i += 2
    return i + 1


def _statement_start(p: Parsed, i: int) -> bool:
    parent = p.parent[i]
    return p.val(i - 1) in STATEMENT_BEFORE and (parent < 0 or p.val(parent) == "{")


def _function_argument(p: Parsed, paren: int) -> bool:
    return any(_function_at(p, a) for a, b in p.members(paren) if a < b)


def _call_paren(p: Parsed, i: int) -> int | None:
    if p.toks.kinds[i] != "w" or not _statement_start(p, i):
        return None
    paren = _callee_end(p, i)
    return paren if p.val(paren) == "(" and _function_argument(p, paren) else None


def _wrapper_call(p: Parsed, i: int) -> tuple[tuple[int, str], int] | None:
    paren = _call_paren(p, i)
    if paren is None:
        return None
    return (p.parent[i], p.text[p.toks.starts[i]:p.toks.ends[paren - 1]]), p.match[paren]


def _first_literal(p: Parsed, paren: int) -> str | None:
    found = (a for a, b in p.members(paren) if b == a + 1 and p.toks.kinds[a] in "ns")
    first = next(found, None)
    return None if first is None else _key_text(p, first)


def _wrappers(p: Parsed) -> list[Piece]:
    groups: dict[tuple[int, str], list[tuple[int, int]]] = defaultdict(list)
    for i in range(p.size):
        call = _wrapper_call(p, i)
        if call:
            groups[call[0]].append((i, call[1]))
    best = _largest(groups)
    return [Piece("module", _first_literal(p, _callee_end(p, i)), [p.span(i, close)]) for i, close in best]


def _rest(text: str, modules: list[Piece]) -> list[Piece]:
    spans = sorted(r for piece in modules for r in piece.ranges)
    edges = [0, *(x for span in spans for x in span), len(text)]
    gaps = [(a, b) for a, b in zip(edges[::2], edges[1::2]) if text[a:b].strip()]
    return [Piece("rest", None, gaps)] if gaps else []


def split(p: Parsed) -> tuple[str, list[Piece]]:
    for shape, finder in (("module-table", _tables), ("marker-comments", _markers), ("wrapper-calls", _wrappers)):
        modules = finder(p)
        if modules:
            return shape, modules + _rest(p.text, modules)
    return "unknown", [Piece("whole", None, [(0, len(p.text))])]


class _Writer:
    def __init__(self) -> None:
        self.parts: list[str] = []
        self.indent = 0
        self.parens: list[int] = [0]
        self.newline = False
        self.soft = False

    def _break(self) -> None:
        self.parts.append("\n" + "  " * min(self.indent, MAX_INDENT))
        self.newline = self.soft = False

    def gap(self, gap: str, value: str) -> None:
        if self.soft and value not in NO_BREAK_AFTER_CLOSE:
            self.newline = True
        self.soft = False
        body = gap.strip()
        if body:
            self._space(gap[:len(gap) - len(gap.lstrip())])
            self.parts.append(body)
            gap = gap[len(gap.rstrip()):]
        self._space(gap)

    def _space(self, gap: str) -> None:
        if self.newline or LINE_END.search(gap):
            self._break()
        elif gap and self.parts:
            self.parts.append(" ")

    def before(self, value: str) -> None:
        if value == "}":
            self.indent = max(self.indent - 1, 0)
            self.newline = True

    def _opened(self) -> None:
        self.indent += 1
        self.parens.append(0)
        self.newline = True

    def _closed(self) -> None:
        self.parens = self.parens[:-1] or [0]
        self.soft = True

    def _open_paren(self) -> None:
        self.parens[-1] += 1

    def _close_paren(self) -> None:
        self.parens[-1] = max(self.parens[-1] - 1, 0)

    def _statement_end(self) -> None:
        self.newline = self.newline or not self.parens[-1]

    def after(self, value: str) -> None:
        action = AFTER.get(value)
        if action:
            action(self)

    def emit(self, gap: str, value: str, token: str) -> None:
        self.before(value)
        self.gap(gap, value)
        self.parts.append(token)
        self.after(value)

    def text(self) -> str:
        return "".join(self.parts).strip() + "\n"


AFTER = {"{": _Writer._opened, "}": _Writer._closed, ";": _Writer._statement_end,
         "(": _Writer._open_paren, ")": _Writer._close_paren}


def _indexes(p: Parsed, start: int, end: int) -> range:
    return range(bisect.bisect_left(p.toks.starts, start), bisect.bisect_left(p.toks.starts, end))


def _format_range(p: Parsed, start: int, end: int, out: _Writer) -> None:
    at = start
    for i in _indexes(p, start, end):
        out.emit(p.text[at:p.toks.starts[i]], p.val(i), p.token_text(i))
        at = p.toks.ends[i]
    out.gap(p.text[at:end], "")


def format_piece(p: Parsed, ranges: list[tuple[int, int]]) -> str:
    texts = []
    for start, end in ranges:
        out = _Writer()
        _format_range(p, start, end, out)
        texts.append(out.text())
    return "\n".join(texts)


def _byte_offsets(text: str, points: set[int]) -> dict[int, int]:
    found, at, size = {}, 0, 0
    for point in sorted(points):
        size += len(text[at:point].encode("utf-8"))
        found[point], at = size, point
    return found


def _decoded(raw: bytes) -> str:
    if len(raw) > MAX_BUNDLE_BYTES:
        raise Refused("bundle_too_large", f"the bundle holds {len(raw)} bytes; the limit is {MAX_BUNDLE_BYTES}")
    if b"\0" in raw:
        raise Refused("bundle_binary", "the bundle holds a NUL byte; it is not JavaScript text")
    try:
        return raw.decode("utf-8")
    except UnicodeDecodeError as e:
        raise Refused("bundle_not_utf8", f"the bundle is not UTF-8 text (byte {e.start})") from None


def _name(kind: str, n: int) -> str:
    return f"modules/m-{n:04d}.js" if kind == "module" else f"{kind}.js"


class _Budget:
    def __init__(self) -> None:
        self.used = 0

    def spend(self, f: OutFile) -> OutFile:
        self.used += len(f.text.encode("utf-8"))
        if self.used > MAX_OUTPUT_BYTES:
            raise Refused("output_too_large", f"the formatted modules hold more than {MAX_OUTPUT_BYTES} bytes")
        return f


def _byte_ranges(offsets: dict[int, int], piece: Piece) -> list[tuple[int, int]]:
    return [(offsets[a], offsets[b]) for a, b in piece.ranges]


def _out_file(p: Parsed, offsets: dict[int, int], n: int, piece: Piece) -> OutFile:
    return OutFile(_name(piece.kind, n), piece.kind, piece.key, _byte_ranges(offsets, piece),
                   format_piece(p, piece.ranges))


def _files(p: Parsed, pieces: list[Piece]) -> list[OutFile]:
    offsets = _byte_offsets(p.text, {x for piece in pieces for r in piece.ranges for x in r})
    budget = _Budget()
    return [budget.spend(_out_file(p, offsets, n, piece)) for n, piece in enumerate(pieces, 1)]


def unbundle(raw: bytes) -> Result:
    p = parse(_decoded(raw))
    shape, pieces = split(p)
    if sum(piece.kind == "module" for piece in pieces) > MAX_MODULES:
        raise Refused("too_many_modules", f"the bundle holds more than {MAX_MODULES} modules")
    return Result(shape, _files(p, pieces), [UNKNOWN_SHAPE] if shape == "unknown" else [])
