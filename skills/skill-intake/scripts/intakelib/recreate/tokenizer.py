from __future__ import annotations

import re
from functools import partial
from itertools import islice
from typing import NamedTuple

Token = tuple[str, str, int, int]

WORD = re.compile(r"(?:[^\W\d]|\$)[\w$]*|\d(?:[\w.]|'(?=\w))*")
SHELL_WORD = re.compile(r"(?:[^\s;&|()<>'\"`\\]|\\.)+")
JOINED_OPS = ("::", "&&", "||")
JS_KEYWORDS = frozenset(("return", "typeof", "case", "do", "else", "in", "of", "new", "delete", "void", "throw",
                         "instanceof", "yield", "await"))
LINE_END = "\r?(?=\n|\\Z)"
PHP_HEREDOC_END = "(?![\\w])"
RUBY_PAIRS = {"(": ")", "[": "]", "{": "}", "<": ">"}
PHP_OPEN = re.compile(r"<\?(?:php\b|=)?")
NO_TOKEN = ("o", "", 0, 0)
VALUE_KINDS = ("s", "r", "t")
NESTED_MARK = re.compile(r"/\*|\*/")


WORK_PER_TOKEN = 32
WORK_FLOOR = 65536
MAX_NESTING = 64
CONTROL_WORDS = frozenset(("if", "while", "for", "with"))
BRACE_VALUE_WORDS = JS_KEYWORDS - {"do", "else"}
BLOCK_BEFORE = frozenset(("", ";", "{", "}", ")", ">"))
CLOSERS = {")": "(", "}": "{"}
OPENERS = frozenset(CLOSERS.values())
EXPORT_DECLARATIONS = frozenset(("let", "const", "var", "function", "class", "default", "async", "enum",
                                 "interface", "abstract", "declare", "namespace", "module"))


class ScanLimit(ValueError):
    pass


class Scan(NamedTuple):
    imports: tuple[tuple[str, str], ...]
    package: str | None


class _Tokens(list):
    def __init__(self, tokens: list[Token]) -> None:
        super().__init__(tokens)
        self.budget = WORK_PER_TOKEN * len(tokens) + WORK_FLOOR


def _spend(toks: _Tokens, work: int) -> None:
    toks.budget -= work
    if toks.budget < 0:
        raise ScanLimit("the file needs more parse work than the limit allows")


class Quote(NamedTuple):
    close: str
    escapes: bool = True
    multiline: bool = False
    doubled: bool = False


def _next_line(t: str, k: int) -> int:
    eol = t.find("\n", k)
    return len(t) if eol < 0 else eol + 1


def _heredoc_stop(t: str, j: int, end: re.Pattern) -> tuple[int, int]:
    k = j
    while k < len(t):
        m = end.match(t, k)
        if m:
            return k, m.end()
        k = _next_line(t, k)
    return len(t), len(t)


def _escaped(t: str, start: int, k: int) -> bool:
    n = 0
    while k - n - 1 >= start and t[k - n - 1] == "\\":
        n += 1
    return n % 2 == 1


def _line_break(t: str, j: int, stop: int, escapes: bool) -> int:
    k = t.find("\n", j, stop)
    while escapes and k >= 0 and _continued(t, j, k):
        k = t.find("\n", k + 1, stop)
    return k


def _continued(t: str, start: int, k: int) -> bool:
    return _escaped(t, start, k - 1 if t[k - 1:k] == "\r" else k)


def _escaped_stop(t: str, j: int, close: str) -> int:
    k = t.find(close, j)
    while k >= 0 and _escaped(t, j, k):
        k = t.find(close, k + 1)
    return len(t) if k < 0 else k


def _raw_stop(t: str, j: int, quote: Quote) -> int:
    width = len(quote.close)
    k = t.find(quote.close, j)
    while quote.doubled and k >= 0 and t.startswith(quote.close, k + width):
        k = t.find(quote.close, k + 2 * width)
    return len(t) if k < 0 else k


def _scan_until(t: str, j: int, stop: str, step) -> int:
    while j < len(t) and t[j] != stop:
        j = step(j)
    return min(j, len(t))


class _Nesting:
    def __init__(self) -> None:
        self.open: dict[str, list[bool]] = {c: [] for c in OPENERS}
        self.value_ends: set[int] = set()

    def push(self, c: str, closes_value: bool) -> None:
        self.open[c].append(closes_value)

    def pop(self, c: str, i: int) -> None:
        stack = self.open[CLOSERS[c]]
        if stack and stack.pop():
            self.value_ends.add(i)


class _Lexer:
    def __init__(self, text: str, rules: dict, word: re.Pattern) -> None:
        self.text = text
        self.rules = rules
        self.word = word
        self.out: list[Token] = []
        self.pending: list[re.Pattern] = []
        self.nesting = _Nesting()
        self.significant = (-1, -1)
        self.line_end = -1
        self.budget = WORK_PER_TOKEN * len(text) + WORK_FLOOR

    def run(self, i: int) -> list[Token]:
        while i < len(self.text):
            i = self.step(i)
        return self.out

    def step(self, i: int) -> int:
        end = self.by_rule(i)
        return self.plain(i) if end is None else end

    def spend(self, work: int) -> None:
        self.budget -= work
        if self.budget < 0:
            raise ScanLimit("the file needs more lexing work than the limit allows")

    def rest_of_line(self, i: int) -> int:
        if self.line_end < i:
            k = self.text.find("\n", i)
            self.line_end = len(self.text) if k < 0 else k
        return self.line_end - i + 1

    def by_rule(self, i: int) -> int | None:
        for rx, handler, wide in self.rules.get(self.text[i], ()):
            m = rx.match(self.text, i)
            self.spend(m.end() - i + 1 if m else self.rest_of_line(i) if wide else 1)
            end = handler(self, m) if m else None
            if end is not None:
                return end
        return None

    def plain(self, i: int) -> int:
        c = self.text[i]
        if c == "\n":
            return self.newline(i)
        if c.isspace():
            return i + 1
        return i + 2 if self.text.startswith("\\\n", i) else self.token(i)

    def token(self, i: int) -> int:
        m = self.word.match(self.text, i)
        if m:
            return self.emit("w", m.group(), i, m.end())
        size = 2 if self.text[i:i + 2] in JOINED_OPS else 1
        self.track_paren(self.text[i], i)
        return self.emit("o", self.text[i:i + size], i, i + size)

    def at(self, k: int) -> Token:
        return self.out[k] if k >= 0 else NO_TOKEN

    def last(self) -> tuple[Token, bool]:
        k, before = self.significant
        return self.at(k), self.at(before)[1] == "."

    def track_paren(self, c: str, i: int) -> None:
        if c in OPENERS:
            self.nesting.push(c, self.closes_value(c))
        elif c in CLOSERS:
            self.nesting.pop(c, i)

    def closes_value(self, c: str) -> bool:
        last, member = self.last()
        kind, value = last[:2]
        if c == "(":
            return not (kind == "w" and value in CONTROL_WORDS and not member)
        if kind == "w":
            return value in BRACE_VALUE_WORDS
        return kind == "o" and value not in BLOCK_BEFORE

    def emit(self, kind: str, value: str, start: int, end: int) -> int:
        if kind != "n":
            self.significant = (len(self.out), self.significant[0])
        self.out.append((kind, value, start, end))
        return end

    def after_value(self, lines: bool = False) -> bool:
        last, member = self.last() if lines else (self.at(len(self.out) - 1), False)
        kind, value, start = last[:3]
        if kind == "w":
            return member or value not in JS_KEYWORDS
        if value in CLOSERS:
            return start in self.nesting.value_ends
        return kind in VALUE_KINDS or value == "]"

    def newline(self, i: int) -> int:
        self.emit("n", "\n", i, i + 1)
        j = i + 1
        while self.pending:
            j = self.heredoc_body(j, self.pending.pop(0))
        return j

    def heredoc_body(self, j: int, end: re.Pattern) -> int:
        stop, after = _heredoc_stop(self.text, j, end)
        self.emit("s", self.text[j:stop], j, stop)
        return after

    def find_close(self, j: int, quote: Quote) -> tuple[int, int]:
        t = self.text
        stop = _escaped_stop(t, j, quote.close) if quote.escapes else _raw_stop(t, j, quote)
        newline = -1 if quote.multiline else _line_break(t, j, stop, quote.escapes)
        if newline >= 0:
            return newline, newline
        return stop, min(stop + len(quote.close), len(t))

    def quoted(self, start: int, j: int, quote: Quote) -> int:
        stop, end = self.find_close(j, quote)
        return self.emit("s", self.text[j:stop], start, end)

    def delimited(self, start: int, j: int, stop: int) -> int:
        return self.emit("s", self.text[j:stop], start, min(stop + 1, len(self.text)))

    def block_end(self, j: int, close: str) -> int:
        k = self.text.find(close, j)
        return len(self.text) if k < 0 else k + len(close)

    def nested_end(self, j: int) -> int:
        depth = 1
        for m in NESTED_MARK.finditer(self.text, j):
            depth += 1 if m.group() == "/*" else -1
            if not depth:
                return m.end()
        return len(self.text)

    def brace_step(self, j: int) -> tuple[int, int]:
        c = self.text[j]
        if c in "'\"`":
            return self.find_close(j + 1, Quote(c, True, c == "`"))[1], 0
        return j + 1, (c == "{") - (c == "}")

    def skip_braces(self, j: int) -> int:
        depth = 1
        while j < len(self.text) and depth:
            j, change = self.brace_step(j)
            depth += change
        return j


def _line_comment(lexer: _Lexer, m: re.Match) -> int:
    k = lexer.text.find("\n", m.end())
    return len(lexer.text) if k < 0 else k


def _php_comment(lexer: _Lexer, m: re.Match) -> int:
    end = _line_comment(lexer, m)
    k = lexer.text.find("?>", m.end(), end)
    return end if k < 0 else k


def _block(close: str):
    def handler(lexer: _Lexer, m: re.Match) -> int:
        return lexer.block_end(m.end(), close)
    return handler


def _nested_block(lexer: _Lexer, m: re.Match) -> int:
    return lexer.nested_end(m.end())


def _long_bracket(lexer: _Lexer, m: re.Match) -> int:
    close = "]" + m.group(1) + "]"
    if m.group().startswith("-"):
        return lexer.block_end(m.end(), close)
    return lexer.quoted(m.start(), m.end(), Quote(close, False, True))


def _string(quote: Quote):
    def handler(lexer: _Lexer, m: re.Match) -> int:
        return lexer.quoted(m.start(), m.end(), quote)
    return handler


def _delimiter(prefix: str, suffix: str):
    def handler(lexer: _Lexer, m: re.Match) -> int:
        return lexer.quoted(m.start(), m.end(), Quote(prefix + m.group(1) + suffix, False, True))
    return handler


def _python_string(lexer: _Lexer, m: re.Match) -> int:
    quote = m.group(2)
    return lexer.quoted(m.start(), m.end(), Quote(quote, True, len(quote) == 3))


def _literal(lexer: _Lexer, m: re.Match) -> int:
    return lexer.emit("s", m.group(), m.start(), m.end())


def _operator(lexer: _Lexer, m: re.Match) -> int:
    return lexer.emit("o", m.group(), m.start(), m.end())


def _js_regex(lexer: _Lexer, m: re.Match) -> int | None:
    return None if lexer.after_value(lines=True) else lexer.emit("r", m.group(), m.start(), m.end())


def _template_step(lexer: _Lexer, j: int) -> int:
    t = lexer.text
    if t[j] == "\\":
        return j + 2
    return lexer.skip_braces(j + 2) if t.startswith("${", j) else j + 1


def _template_stop(lexer: _Lexer, j: int) -> tuple[int, bool]:
    t, fixed = lexer.text, True
    while j < len(t) and t[j] != "`":
        fixed = fixed and not t.startswith("${", j)
        j = _template_step(lexer, j)
    return min(j, len(t)), fixed


def _template(lexer: _Lexer, m: re.Match) -> int:
    stop, fixed = _template_stop(lexer, m.end())
    return lexer.emit("s" if fixed else "t", lexer.text[m.end():stop], m.start(), min(stop + 1, len(lexer.text)))


def _ruby_operand(lexer: _Lexer, m: re.Match) -> bool:
    spaced = m.start() > 0 and lexer.text[m.start() - 1].isspace()
    return spaced or not lexer.after_value()


def _ruby_percent(lexer: _Lexer, m: re.Match) -> int | None:
    return _percent_body(lexer, m) if _ruby_operand(lexer, m) else None


def _percent_body(lexer: _Lexer, m: re.Match) -> int:
    opener = m.group(1)
    close = RUBY_PAIRS.get(opener)
    if close is None:
        return lexer.quoted(m.start(), m.end(), Quote(opener, True, True))
    return lexer.delimited(m.start(), m.end(), _paired_stop(lexer.text, m.end(), opener, close))


def _paired_stop(t: str, j: int, opener: str, close: str) -> int:
    depth = 1
    while j < len(t):
        c = t[j]
        depth += (c == opener) - (c == close)
        if depth == 0:
            return j
        j += 2 if c == "\\" else 1
    return len(t)


def _heredoc(indent: str, tail: str, plain: str = ""):
    def handler(lexer: _Lexer, m: re.Match) -> int:
        lead = indent if m.group("indent") else plain
        lexer.pending.append(re.compile(lead + re.escape(m.group("word")) + tail))
        return lexer.emit("s", "", m.start(), m.end())
    return handler


def _ruby_plain_heredoc(lexer: _Lexer, m: re.Match) -> int | None:
    return RUBY_HEREDOC(lexer, m) if _ruby_operand(lexer, m) else None


def _shell_comment(lexer: _Lexer, m: re.Match) -> int | None:
    before = lexer.text[m.start() - 1] if m.start() else " "
    if before.isspace() or before in ";&|()":
        return _line_comment(lexer, m)
    return None


def _shell_subst(t: str, j: int) -> int:
    depth = 1
    while j < len(t) and depth:
        step = 2 if t[j] == "\\" else 1
        depth += (t[j] == "(") - (t[j] == ")")
        j += step
    return j


def _shell_double_step(t: str, j: int) -> int:
    if t[j] == "\\":
        return j + 2
    return _shell_subst(t, j + 2) if t.startswith("$(", j) else j + 1


def _shell_double(lexer: _Lexer, m: re.Match) -> int:
    stop = _scan_until(lexer.text, m.end(), '"', partial(_shell_double_step, lexer.text))
    return lexer.delimited(m.start(), m.end(), stop)


def _c_include(lexer: _Lexer, m: re.Match) -> int:
    lexer.emit("w", "#include", m.start(), m.start() + 1)
    if m.group(1) is not None:
        lexer.emit("s", m.group(1), m.start(1), m.end(1))
    return m.end()


def _php_close(lexer: _Lexer, m: re.Match) -> int:
    k = lexer.text.find("<?", m.end())
    if k < 0:
        return len(lexer.text)
    lexer.emit("o", ";", m.start(), m.end())
    return PHP_OPEN.match(lexer.text, k).end()


def _rules(*entries) -> dict:
    table: dict[str, list] = {}
    for keys, pattern, handler, *wide in entries:
        rx = re.compile(pattern, re.S | re.M)
        for key in keys:
            table.setdefault(key, []).append((rx, handler, bool(wide)))
    return table


RUBY_HEREDOC = _heredoc("[ \t]*", LINE_END)
WIDE = True


SLASH_COMMENTS = (("/", r"//", _line_comment), ("/", r"/\*", _block("*/")))
NESTED_COMMENTS = (("/", r"//", _line_comment), ("/", r"/\*", _nested_block))
DOUBLE = ('"', '"', _string(Quote('"')))
SINGLE = ("'", "'", _string(Quote("'")))
CHAR = ("'", r"'(?:\\.[^'\n]{0,9}|[^\\'\n])'", _literal)
TRIPLE = ('"', '"""', _string(Quote('"""', True, True)))
MULTILINE_DOUBLE = ('"', '"', _string(Quote('"', True, True)))
MULTILINE_SINGLE = ("'", "'", _string(Quote("'", True, True)))
C_INCLUDE = ("#", r"#[ \t]*include(?:[ \t]|/\*.*?\*/)*(?:<([^>\n]*)>)?", _c_include)

JS_RULES = _rules(
    *SLASH_COMMENTS,
    ("/", r"/(?![*/])(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n\[])+/[A-Za-z]*", _js_regex, WIDE),
    DOUBLE, SINGLE, ("`", "`", _template),
)
LANG_RULES = {
    "python": _rules(("#", "#", _line_comment), ("rbufRBUF'\"", r"([rbufRBUF]{0,2})('''|\"\"\"|'|\")", _python_string)),
    "javascript": JS_RULES,
    "typescript": JS_RULES,
    "rust": _rules(
        *NESTED_COMMENTS,
        ("bcr", r"[bc]?r(#*)\"", _delimiter('"', "")),
        ("bc", r"[bc]\"", _string(Quote('"', True, True))),
        ("'b", r"b?'(?:\\[^'\n]{1,10}|[^\\'\n])'", _literal),
        MULTILINE_DOUBLE,
    ),
    "go": _rules(*SLASH_COMMENTS, ("`", "`", _string(Quote("`", False, True))), DOUBLE, CHAR),
    "java": _rules(*SLASH_COMMENTS, TRIPLE, DOUBLE, CHAR),
    "kotlin": _rules(*NESTED_COMMENTS, ('"', '"""', _string(Quote('"""', False, True))), DOUBLE, CHAR),
    "swift": _rules(*NESTED_COMMENTS, ("#", r"#(#*)\"", _delimiter('"#', ""), WIDE), TRIPLE, DOUBLE),
    "c": _rules(*SLASH_COMMENTS, C_INCLUDE, DOUBLE, CHAR),
    "cpp": _rules(
        *SLASH_COMMENTS, C_INCLUDE,
        ("uULR", r"(?:u8|[uUL])?R\"([^()\\\s]{0,16})\(", _delimiter(")", '"')),
        DOUBLE, CHAR,
    ),
    "csharp": _rules(
        *SLASH_COMMENTS,
        ("$@", r"\$*@\$*\"", _string(Quote('"', False, True, True)), WIDE),
        ('$"', r"\$*(\"{3,})", _delimiter("", ""), WIDE),
        ("$", r"\$+\"", _string(Quote('"')), WIDE),
        DOUBLE, CHAR,
    ),
    "ruby": _rules(
        ("#", "#", _line_comment),
        ("=", r"^=begin\b", _block("\n=end")),
        ("<", r"<<(?P<indent>[~-])(['\"]?)(?P<word>[A-Za-z_]\w*)\2", _heredoc("[ \t]*", LINE_END)),
        ("<", r"<<(?P<indent>)(['\"]?)(?P<word>[A-Z_][A-Z0-9_]*)\2(?!\w)", RUBY_HEREDOC),
        ("<", r"<<(?P<indent>)(['\"]?)(?P<word>[A-Za-z_]\w*)\2", _ruby_plain_heredoc),
        ("%", r"%[qQwWiIr]?([(\[{<|!/])", _ruby_percent),
        MULTILINE_DOUBLE, MULTILINE_SINGLE, ("`", "`", _string(Quote("`", True, True))),
    ),
    "php": _rules(
        ("/", r"//", _php_comment), ("/", r"/\*", _block("*/")),
        ("#", r"#(?!\[)", _php_comment),
        ("?", r"\?>", _php_close),
        ("<", r"<<<[ \t]*(['\"]?)(?P<word>[A-Za-z_]\w*)\1(?P<indent>)", _heredoc("", PHP_HEREDOC_END, "[ \t]*")),
        MULTILINE_DOUBLE, MULTILINE_SINGLE,
    ),
    "lua": _rules(
        ("-", r"--\[(=*)\[", _long_bracket), ("-", r"--", _line_comment),
        ("[", r"\[(=*)\[", _long_bracket), DOUBLE, SINGLE,
    ),
    "shell": _rules(
        ("#", "#", _shell_comment),
        ("<", r"<<<", _operator),
        ("<", r"<<(?P<indent>-?)[ \t]*(['\"]?)(?P<word>\w+)\2", _heredoc("\t*", LINE_END)),
        ("$", r"\$'", _string(Quote("'", True, True))),
        ("'", "'", _string(Quote("'", False, True))),
        ('"', '"', _shell_double),
    ),
}


def _lexed(language: str, text: str) -> list[Token]:
    word = SHELL_WORD if language == "shell" else WORD
    lexer = _Lexer(text, LANG_RULES[language], word)
    if language != "php":
        return lexer.run(0)
    m = PHP_OPEN.search(text)
    return lexer.run(m.end()) if m else []


def _tokens(language: str, text: str) -> _Tokens:
    return _Tokens(_lexed(language, text))


def _val(toks: list[Token], i: int) -> str:
    return toks[i][1] if 0 <= i < len(toks) else ""


def _kind(toks: list[Token], i: int) -> str:
    return toks[i][0] if 0 <= i < len(toks) else ""


def _starts(toks: list[Token], i: int, extra: tuple[str, ...] = ()) -> bool:
    return i == 0 or toks[i - 1][0] == "n" or toks[i - 1][1] in (";", *extra)


def _before_lines(toks: list[Token], i: int) -> int:
    while _kind(toks, i) == "n":
        _spend(toks, 1)
        i -= 1
    return i


def _member(toks: list[Token], i: int) -> bool:
    return _val(toks, i - 1) in (".", "->", "::", ":") or _val(toks, _before_lines(toks, i - 1)) == "."


def _word(toks: list[Token], i: int, value: str) -> bool:
    return toks[i][:2] == ("w", value)


def _free_word(toks: list[Token], i: int) -> bool:
    return toks[i][0] == "w" and not _member(toks, i)


def _until(toks: list[Token], i: int, stops: tuple[str, ...]):
    for k in range(max(i, 0), len(toks)):
        _spend(toks, 1)
        if toks[k][1] in stops:
            return
        yield toks[k]


def _dotted(toks: list[Token], i: int, sep: str = ".") -> tuple[str, int]:
    parts = []
    while _kind(toks, i) == "w":
        _spend(toks, 1)
        parts.append(toks[i][1])
        if _val(toks, i + 1) != sep:
            return sep.join(parts), i + 1
        i += 2
    return sep.join(parts), i


def _string_after(toks: list[Token], i: int) -> str | None:
    j = i + (_val(toks, i) == "(")
    return toks[j][1] if _kind(toks, j) == "s" else None


def _py_import(toks: list[Token], i: int) -> list[tuple[str, str]]:
    refs = []
    name, i = _dotted(toks, i)
    while name:
        refs.append(("py", name + ":"))
        i += 2 if _val(toks, i) == "as" else 0
        if _val(toks, i) != ",":
            break
        name, i = _dotted(toks, i + 1)
    return refs


def _clause_heads(clauses) -> list[str]:
    heads: list[str] = []
    fresh = True
    for tok in clauses:
        if tok[0] == "w" and fresh:
            heads.append(tok[1])
        fresh = tok[1] == "," or (fresh and tok[0] != "w")
    return heads


def _py_names(toks: list[Token], i: int) -> list[str]:
    paren = _val(toks, i) == "("
    return _clause_heads(_until(toks, i + paren, (")",) if paren else ("\n", ";", ")")))


def _py_source(toks: list[Token], i: int) -> tuple[int, str, int]:
    level = 0
    while _val(toks, i + level) == ".":
        level += 1
    if level and _word(toks, i + level, "import"):
        return level, "", i + level
    return (level, *_dotted(toks, i + level))


def _py_from(toks: list[Token], i: int) -> list[tuple[str, str]]:
    level, name, j = _py_source(toks, i)
    if _val(toks, j) != "import" or not (level or name):
        return []
    return [("py", "." * level + name + ":" + ",".join(_py_names(toks, j + 1)))]


PY_READERS = {"import": _py_import, "from": _py_from}


def _python(toks: list[Token], i: int) -> list[tuple[str, str]]:
    reader = PY_READERS.get(toks[i][1]) if toks[i][0] == "w" and _starts(toks, i, (":",)) else None
    return reader(toks, i + 1) if reader else []


JS_CLAUSE_MARKS = frozenset((",", "*"))
JS_BRACES = {"{": 1, "}": -1}


def _skip_lines(toks: list[Token], i: int) -> int:
    while _kind(toks, i) == "n":
        _spend(toks, 1)
        i += 1
    return i


def _js_call(toks: list[Token], i: int) -> str | None:
    j = _skip_lines(toks, i + 1)
    if _val(toks, i) != "(" or _kind(toks, j) != "s":
        return None
    return toks[j][1] if _val(toks, _skip_lines(toks, j + 1)) in (")", ",") else None


def _js_source(toks: list[Token], k: int, seen: bool) -> str | None:
    j = _skip_lines(toks, k + 1)
    return toks[j][1] if seen and _word(toks, k, "from") and _kind(toks, j) == "s" else None


def _js_clause_token(tok: Token, depth: int) -> bool:
    return tok[0] in ("w", "n") or tok[1] in JS_CLAUSE_MARKS or tok[1] in JS_BRACES or (tok[0] == "s" and depth > 0)


class _Clause(NamedTuple):
    seen: bool = False
    depth: int = 0
    closed: bool = False


def _js_clause_ends(tok: Token, clause: _Clause) -> bool:
    after_braces = clause.closed and clause.depth == 0 and tok[0] != "n"
    return after_braces or not _js_clause_token(tok, clause.depth)


def _js_advance(clause: _Clause, tok: Token) -> _Clause:
    depth = clause.depth + JS_BRACES.get(tok[1], 0)
    return _Clause(clause.seen or tok[0] != "n", depth, clause.closed or (depth == 0 and tok[1] == "}"))


def _js_from(toks: list[Token], i: int) -> str | None:
    clause = _Clause()
    for k in range(i, len(toks)):
        _spend(toks, 1)
        source = _js_source(toks, k, clause.seen)
        if source is not None or _js_clause_ends(toks[k], clause):
            return source
        clause = _js_advance(clause, toks[k])
    return None


def _js_import(toks: list[Token], i: int) -> str | None:
    j = _skip_lines(toks, i)
    if _kind(toks, j) == "s":
        return toks[j][1]
    return _js_call(toks, j) if _val(toks, j) == "(" else _js_from(toks, j)


def _js_export(toks: list[Token], i: int) -> str | None:
    j = _skip_lines(toks, i)
    return None if _val(toks, j) in EXPORT_DECLARATIONS else _js_from(toks, j)


def _js_require(toks: list[Token], i: int) -> str | None:
    return _js_call(toks, _skip_lines(toks, i))


JS_READERS = {"import": _js_import, "export": _js_export, "require": _js_require}


def _javascript(toks: list[Token], i: int) -> list[tuple[str, str]]:
    reader = JS_READERS.get(toks[i][1]) if _free_word(toks, i) else None
    spec = reader(toks, i + 1) if reader else None
    return [("js", spec)] if spec else []


def _rust_path(toks: list[Token], i: int, prefix: list[str]) -> tuple[list[str], int]:
    segs = list(prefix)
    _spend(toks, len(segs))
    while _kind(toks, i) == "w":
        _spend(toks, 1)
        segs.append(toks[i][1])
        i += 3 if _val(toks, i + 1) == "as" else 1
        if _val(toks, i) != "::":
            break
        i += 1
    return segs, i


def _rust_group(toks: list[Token], i: int, segs: list[str], depth: int) -> tuple[list[str], int]:
    if depth > MAX_NESTING:
        raise ScanLimit(f"a Rust use tree nests more than {MAX_NESTING} groups")
    paths: list[str] = []
    while i < len(toks) and _val(toks, i) != "}":
        sub, i = _rust_item(toks, i, segs, depth)
        paths += sub
    return paths, i + 1


def _rust_item(toks: list[Token], i: int, segs: list[str], depth: int) -> tuple[list[str], int]:
    if _val(toks, i) in (",", "\n"):
        return [], i + 1
    sub, j = _rust_tree(toks, i, segs, depth)
    return sub, max(j, i + 1)


def _rust_tree(toks: list[Token], i: int, prefix: list[str], depth: int) -> tuple[list[str], int]:
    segs, i = _rust_path(toks, i + (_val(toks, i) == "::"), prefix)
    if _val(toks, i) == "{":
        return _rust_group(toks, i + 1, segs, depth + 1)
    return (["::".join(segs)] if segs else []), i + (_val(toks, i) == "*")


def _rust_mod(toks: list[Token], i: int) -> list[tuple[str, str]]:
    return [("rs-mod", toks[i][1])] if _kind(toks, i) == "w" and _val(toks, i + 1) == ";" else []


def _rust_use(toks: list[Token], i: int) -> list[tuple[str, str]]:
    return [("rs-use", p) for p in _rust_tree(toks, i, [], 0)[0]]


RUST_READERS = {"mod": _rust_mod, "use": _rust_use}


def _rust(toks: list[Token], i: int) -> list[tuple[str, str]]:
    reader = RUST_READERS.get(toks[i][1]) if _free_word(toks, i) else None
    return reader(toks, i + 1) if reader else []


def _go_specs(toks: list[Token], i: int) -> list[str]:
    if _val(toks, i) == "(":
        return [tok[1] for tok in _until(toks, i + 1, (")",)) if tok[0] == "s"]
    j = i + (_kind(toks, i) != "s")
    return [toks[j][1]] if _kind(toks, j) == "s" else []


def _go(toks: list[Token], i: int) -> list[tuple[str, str]]:
    if not (_word(toks, i, "import") and _starts(toks, i)):
        return []
    return [("go", s) for s in _go_specs(toks, i + 1)]


def _jvm(toks: list[Token], i: int) -> list[tuple[str, str]]:
    if not (_word(toks, i, "import") and _starts(toks, i)):
        return []
    name, j = _dotted(toks, i + 1 + (_val(toks, i + 1) == "static"))
    return [("jvm", name + (".*" if _val(toks, j) == "*" else ""))] if name else []


SWIFT_KINDS = frozenset(("typealias", "struct", "class", "enum", "protocol", "let", "var", "func"))


def _swift(toks: list[Token], i: int) -> list[tuple[str, str]]:
    if not (_word(toks, i, "import") and (_starts(toks, i) or _val(toks, i - 2) == "@")):
        return []
    j = i + 1 + (_val(toks, i + 1) in SWIFT_KINDS)
    return [("swift", toks[j][1])] if _kind(toks, j) == "w" else []


def _c(toks: list[Token], i: int) -> list[tuple[str, str]]:
    return [("c", toks[i + 1][1])] if _word(toks, i, "#include") and _kind(toks, i + 1) == "s" else []


def _cs_using(toks: list[Token], j: int) -> str | None:
    j += _val(toks, j) == "static"
    j += 2 if _kind(toks, j) == "w" and _val(toks, j + 1) == "=" else 0
    name, k = _dotted(toks, j)
    return name if name and _val(toks, k) == ";" else None


def _csharp(toks: list[Token], i: int) -> list[tuple[str, str]]:
    if not (_word(toks, i, "using") and (_starts(toks, i, ("{", "}")) or _val(toks, i - 1) == "global")):
        return []
    spec = _cs_using(toks, i + 1)
    return [("cs", spec)] if spec else []


RUBY_LOADS = {"require": "rb", "load": "rb", "require_relative": "rb-rel"}


def _ruby(toks: list[Token], i: int) -> list[tuple[str, str]]:
    kind = RUBY_LOADS.get(toks[i][1]) if _free_word(toks, i) else None
    spec = _string_after(toks, i + 1) if kind else None
    return [(kind, spec)] if spec else []


PHP_FILE_WORDS = frozenset(("require", "require_once", "include", "include_once"))
PHP_LOOKAHEAD = 16
PHP_DIR_WORDS = ("__DIR__", "__FILE__")


def _php_file(toks: list[Token], j: int) -> list[tuple[str, str]]:
    window = list(islice(_until(toks, j, (";", "\n")), PHP_LOOKAHEAD))
    first = next((k for k, tok in enumerate(window) if tok[0] == "s"), None)
    if first is None:
        return []
    in_dir = any(tok[1] in PHP_DIR_WORDS for tok in window[:first])
    return [("php-dir" if in_dir else "php-file", window[first][1])]


def _php_name(toks: list[Token], i: int) -> tuple[str, int]:
    return _dotted(toks, i + (_val(toks, i) == "\\"), "\\")


def _php_group(toks: list[Token], i: int, prefix: str) -> tuple[list[str], int]:
    out = []
    while i < len(toks) and _val(toks, i) != "}":
        name, j = _php_name(toks, i)
        out += [prefix + "\\" + name] if name else []
        i = max(j, i + 1)
    return out, i + 1


def _php_clause(toks: list[Token], i: int) -> tuple[list[str], int]:
    name, i = _php_name(toks, i)
    if _val(toks, i) == "{":
        return _php_group(toks, i + 1, name)
    return ([name] if name else []), i


def _php_use(toks: list[Token], i: int) -> list[str]:
    i += _val(toks, i) in ("function", "const")
    names, i = _php_clause(toks, i)
    i += 2 if _val(toks, i) == "as" else 0
    while _val(toks, i) == ",":
        more, i = _php_clause(toks, i + 1)
        names += more
        i += 2 if _val(toks, i) == "as" else 0
    return names


def _php_use_statement(toks: list[Token], i: int) -> bool:
    return _starts(toks, i, ("{", "}")) and _val(toks, i + 1) != "("


def _php(toks: list[Token], i: int) -> list[tuple[str, str]]:
    word = toks[i][1].lower() if _free_word(toks, i) else ""
    if word in PHP_FILE_WORDS:
        return _php_file(toks, i + 1)
    if word == "use" and _php_use_statement(toks, i):
        return [("php-use", n) for n in _php_use(toks, i + 1)]
    return []


LUA_LOADS = {"require": "lua", "dofile": "lua-file", "loadfile": "lua-file"}


def _lua(toks: list[Token], i: int) -> list[tuple[str, str]]:
    kind = LUA_LOADS.get(toks[i][1]) if _free_word(toks, i) else None
    needs_paren = kind == "lua-file"
    spec = _string_after(toks, i + 1) if kind and (_val(toks, i + 1) == "(" or not needs_paren) else None
    return [(kind, spec)] if spec else []


SHELL_STARTS = frozenset((";", "&&", "||", "|", "(", "{", "&", "!", "then", "do", "else"))


def _shell_command_start(toks: list[Token], i: int) -> bool:
    return i == 0 or toks[i - 1][0] == "n" or toks[i - 1][1] in SHELL_STARTS


def _glued(toks: list[Token], i: int) -> str:
    parts = []
    while _kind(toks, i) in ("w", "s") and (not parts or toks[i][2] == toks[i - 1][3]):
        parts.append(toks[i][1])
        i += 1
    return "".join(parts)


def _shell(toks: list[Token], i: int) -> list[tuple[str, str]]:
    if toks[i][0] != "w" or toks[i][1] not in ("source", ".") or not _shell_command_start(toks, i):
        return []
    spec = _glued(toks, i + 1)
    return [("sh", spec)] if spec else []


def _declared(toks: list[Token], keyword: str, sep: str) -> str | None:
    for i, tok in enumerate(toks):
        if tok[0] == "w" and tok[1].lower() == keyword and _starts(toks, i, ("{", "}")):
            return _dotted(toks, i + 1 + (_val(toks, i + 1) == "\\"), sep)[0] or None
    return None


SCANNERS = {
    "python": (_python, None, "."), "javascript": (_javascript, None, "."), "typescript": (_javascript, None, "."),
    "rust": (_rust, None, "."), "go": (_go, None, "."), "java": (_jvm, "package", "."),
    "kotlin": (_jvm, "package", "."), "swift": (_swift, None, "."), "c": (_c, None, "."), "cpp": (_c, None, "."),
    "csharp": (_csharp, "namespace", "."), "ruby": (_ruby, None, "."), "php": (_php, "namespace", "\\"),
    "lua": (_lua, None, "."), "shell": (_shell, None, "."),
}
LANGUAGES = frozenset(SCANNERS)


def _refs(toks: list[Token], refs_of) -> tuple[tuple[str, str], ...]:
    return tuple(sorted({ref for i in range(len(toks)) for ref in refs_of(toks, i)}))


def scan(language: str, text: str) -> Scan:
    toks = _tokens(language, text)
    refs_of, keyword, sep = SCANNERS[language]
    return Scan(_refs(toks, refs_of), _declared(toks, keyword, sep) if keyword else None)


SCRIPT_LANGUAGES = frozenset(("javascript", "typescript"))
EXPORT_KINDS = frozenset(("const", "let", "var", "function", "class"))
EXPORT_SKIP = frozenset(("default", "async", "declare", "abstract"))
COMMAND_CALLS = frozenset(("command", "add_parser", "subcommand"))
SUBCOMMAND = re.compile(r"^[A-Za-z][\w:-]{0,63}$")


def _clause_tails(clauses) -> list[str]:
    tails: list[str] = []
    last = None
    for tok in clauses:
        if tok[1] == ",":
            tails += [last] if last else []
            last = None
        elif tok[0] == "w":
            last = tok[1]
    return tails + ([last] if last else [])


def _export_name(toks: list[Token], i: int) -> list[str]:
    j = i + 1
    while _val(toks, j) in EXPORT_SKIP:
        j += 1
    if _val(toks, j) not in EXPORT_KINDS:
        return []
    j += 1 + (_val(toks, j + 1) == "*")
    return [toks[j][1]] if _kind(toks, j) == "w" else []


def _exported(toks: list[Token], i: int) -> list[str]:
    if not (_word(toks, i, "export") and _free_word(toks, i)):
        return []
    if _val(toks, i + 1) == "{":
        return _clause_tails(_until(toks, i + 2, ("}",)))
    return _export_name(toks, i)


def exports(language: str, text: str) -> list[str]:
    if language not in SCRIPT_LANGUAGES:
        return []
    try:
        toks = _tokens(language, text)
        return sorted({name for i in range(len(toks)) for name in _exported(toks, i)})
    except ScanLimit:
        return []


def _command_word(toks: list[Token], i: int) -> str | None:
    if toks[i][0] != "w":
        return None
    if toks[i][1] in COMMAND_CALLS and _val(toks, i + 1) == "(":
        return _string_after(toks, i + 1)
    return toks[i + 1][1] if toks[i][1] == "case" and _kind(toks, i + 1) == "s" else None


def _command_name(raw: str | None) -> str | None:
    head = raw.split()[0] if raw and raw.split() else ""
    return head if SUBCOMMAND.match(head) else None


def subcommands(language: str, text: str) -> list[str]:
    if language not in LANGUAGES:
        return []
    try:
        toks = _tokens(language, text)
    except ScanLimit:
        return []
    names = (_command_name(_command_word(toks, i)) for i in range(len(toks)))
    return sorted({n for n in names if n})
