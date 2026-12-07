from __future__ import annotations

import re
from typing import NamedTuple

Token = tuple[str, str, int, int]

WORD = re.compile(r"[A-Za-z_$\x80-￿][\w$\x80-￿]*|\d(?:[\w.]|'(?=\w))*")
SHELL_WORD = re.compile(r"(?:[^\s;&|()<>'\"`\\]|\\.)+")
JOINED_OPS = ("::", "&&", "||")
JS_KEYWORDS = frozenset(("return", "typeof", "case", "do", "else", "in", "of", "new", "delete", "void", "throw",
                         "instanceof", "yield", "await"))
HEREDOC_END = "(?![\\w])"


class Scan(NamedTuple):
    imports: tuple[tuple[str, str], ...]
    package: str | None


class _Lexer:
    def __init__(self, text: str, rules: dict, word: re.Pattern) -> None:
        self.text = text
        self.rules = rules
        self.word = word
        self.out: list[Token] = []
        self.pending: list[tuple[str, bool]] = []

    def run(self, i: int) -> list[Token]:
        n = len(self.text)
        while i < n:
            i = self.step(i)
        return self.out

    def step(self, i: int) -> int:
        for rx, handler in self.rules.get(self.text[i], ()):
            m = rx.match(self.text, i)
            if m:
                end = handler(self, m)
                if end is not None:
                    return end
        return self.plain(i)

    def plain(self, i: int) -> int:
        t = self.text
        c = t[i]
        if c == "\n":
            return self.newline(i)
        if c.isspace():
            return i + 1
        if c == "\\" and t.startswith("\n", i + 1):
            return i + 2
        m = self.word.match(t, i)
        if m:
            return self.emit("w", m.group(), i, m.end())
        if t[i:i + 2] in JOINED_OPS:
            return self.emit("o", t[i:i + 2], i, i + 2)
        return self.emit("o", c, i, i + 1)

    def emit(self, kind: str, value: str, start: int, end: int) -> int:
        self.out.append((kind, value, start, end))
        return end

    def after_value(self) -> bool:
        if not self.out:
            return False
        kind, value = self.out[-1][:2]
        if kind == "w":
            return value not in JS_KEYWORDS
        return kind == "s" or value in (")", "]")

    def newline(self, i: int) -> int:
        self.emit("n", "\n", i, i + 1)
        j = i + 1
        while self.pending:
            word, indented = self.pending.pop(0)
            j = self.heredoc_body(j, word, indented)
        return j

    def heredoc_body(self, j: int, word: str, indented: bool) -> int:
        end = re.compile(("[ \\t]*" if indented else "") + re.escape(word) + HEREDOC_END, re.M)
        t = self.text
        k = j
        while k < len(t):
            m = end.match(t, k)
            if m:
                self.emit("s", t[j:k], j, k)
                return m.end()
            eol = t.find("\n", k)
            k = len(t) if eol < 0 else eol + 1
        return self.emit("s", t[j:], j, len(t))

    def find_close(self, j: int, close: str, escapes: bool, multiline: bool, doubled: bool) -> tuple[int, int]:
        t = self.text
        n = len(t)
        while j < n:
            c = t[j]
            if c == "\\" and escapes:
                j += 2
            elif t.startswith(close, j):
                if doubled and t.startswith(close, j + len(close)):
                    j += 2 * len(close)
                    continue
                return j, j + len(close)
            elif c == "\n" and not multiline:
                return j, j
            else:
                j += 1
        return n, n

    def quoted(self, start: int, j: int, close: str, escapes: bool, multiline: bool, doubled: bool = False) -> int:
        stop, end = self.find_close(j, close, escapes, multiline, doubled)
        return self.emit("s", self.text[j:stop], start, end)

    def block_end(self, j: int, opener: str, close: str, nests: bool) -> int:
        t = self.text
        depth = 1
        while depth:
            k = t.find(close, j)
            if k < 0:
                return len(t)
            o = t.find(opener, j) if nests else -1
            if 0 <= o < k:
                depth += 1
                j = o + len(opener)
            else:
                depth -= 1
                j = k + len(close)
        return j

    def skip_braces(self, j: int) -> int:
        t = self.text
        depth = 1
        while j < len(t) and depth:
            c = t[j]
            if c in "'\"`":
                j = self.find_close(j + 1, c, True, c == "`", False)[1]
                continue
            depth += (c == "{") - (c == "}")
            j += 1
        return j


def _line_comment(lexer: _Lexer, m: re.Match) -> int:
    k = lexer.text.find("\n", m.end())
    return len(lexer.text) if k < 0 else k


def _block(close: str, nests: bool = False):
    def handler(lexer: _Lexer, m: re.Match) -> int:
        return lexer.block_end(m.end(), m.group(), close, nests)
    return handler


def _long_bracket(lexer: _Lexer, m: re.Match) -> int:
    close = "]" + m.group(1) + "]"
    if m.group().startswith("-"):
        return lexer.block_end(m.end(), close, close, False)
    return lexer.quoted(m.start(), m.end(), close, False, True)


def _string(close: str, escapes: bool = True, multiline: bool = False, doubled: bool = False):
    def handler(lexer: _Lexer, m: re.Match) -> int:
        return lexer.quoted(m.start(), m.end(), close, escapes, multiline, doubled)
    return handler


def _prefixed_close(prefix: str, suffix: str):
    def handler(lexer: _Lexer, m: re.Match) -> int:
        return lexer.quoted(m.start(), m.end(), prefix + m.group(1) + suffix, False, True)
    return handler


def _python_string(lexer: _Lexer, m: re.Match) -> int:
    quote = m.group(2)
    return lexer.quoted(m.start(), m.end(), quote, "r" not in m.group(1).lower(), len(quote) == 3)


def _literal(lexer: _Lexer, m: re.Match) -> int:
    return lexer.emit("s", m.group(), m.start(), m.end())


def _js_regex(lexer: _Lexer, m: re.Match) -> int | None:
    return None if lexer.after_value() else _literal(lexer, m)


def _template(lexer: _Lexer, m: re.Match) -> int:
    t = lexer.text
    j = m.end()
    while j < len(t):
        c = t[j]
        if c == "\\":
            j += 2
        elif c == "`":
            return lexer.emit("s", t[m.end():j], m.start(), j + 1)
        elif t.startswith("${", j):
            j = lexer.skip_braces(j + 2)
        else:
            j += 1
    return lexer.emit("s", t[m.end():], m.start(), len(t))


def _ruby_percent(lexer: _Lexer, m: re.Match) -> int | None:
    spaced = m.start() > 0 and lexer.text[m.start() - 1].isspace()
    if lexer.after_value() and not spaced:
        return None
    opener = m.group(1)
    close = {"(": ")", "[": "]", "{": "}", "<": ">"}.get(opener, opener)
    return lexer.quoted(m.start(), m.end(), close, True, True)


def _heredoc(lexer: _Lexer, m: re.Match) -> int:
    lexer.pending.append((m.group("word"), bool(m.group("indent"))))
    return lexer.emit("s", "", m.start(), m.end())


def _indented_heredoc(lexer: _Lexer, m: re.Match) -> int:
    lexer.pending.append((m.group("word"), True))
    return lexer.emit("s", "", m.start(), m.end())


def _shell_comment(lexer: _Lexer, m: re.Match) -> int | None:
    start = m.start()
    if start and not lexer.text[start - 1].isspace() and lexer.text[start - 1] not in ";&|()":
        return None
    return _line_comment(lexer, m)


def _shell_subst(t: str, j: int) -> int:
    depth = 1
    while j < len(t) and depth:
        c = t[j]
        if c == "\\":
            j += 2
            continue
        depth += (c == "(") - (c == ")")
        j += 1
    return j


def _shell_double(lexer: _Lexer, m: re.Match) -> int:
    t = lexer.text
    j = m.end()
    while j < len(t):
        c = t[j]
        if c == "\\":
            j += 2
        elif c == '"':
            return lexer.emit("s", t[m.end():j], m.start(), j + 1)
        elif t.startswith("$(", j):
            j = _shell_subst(t, j + 2)
        else:
            j += 1
    return lexer.emit("s", t[m.end():], m.start(), len(t))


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


PHP_OPEN = re.compile(r"<\?(?:php\b|=)?")


def _rules(*entries) -> dict:
    table: dict[str, list] = {}
    for keys, pattern, handler in entries:
        rx = re.compile(pattern, re.S | re.M)
        for key in keys:
            table.setdefault(key, []).append((rx, handler))
    return table


SLASH_COMMENTS = (("/", r"//", _line_comment), ("/", r"/\*", _block("*/")))
NESTED_COMMENTS = (("/", r"//", _line_comment), ("/", r"/\*", _block("*/", True)))
DOUBLE = ('"', '"', _string('"'))
SINGLE = ("'", "'", _string("'"))
CHAR = ("'", r"'(?:\\.[^'\n]{0,9}|[^\\'\n])'", _literal)
TRIPLE = ('"', '"""', _string('"""', True, True))

JS_RULES = _rules(
    *SLASH_COMMENTS,
    ("/", r"/(?![*/])(?:\\.|\[(?:\\.|[^\]\\\n])*\]|[^/\\\n\[])+/[A-Za-z]*", _js_regex),
    DOUBLE, SINGLE, ("`", "`", _template),
)
LANG_RULES = {
    "python": _rules(("#", "#", _line_comment), ("rbufRBUF'\"", r"([rbufRBUF]{0,2})('''|\"\"\"|'|\")", _python_string)),
    "javascript": JS_RULES,
    "typescript": JS_RULES,
    "rust": _rules(
        *NESTED_COMMENTS,
        ("bcr", r"[bc]?r(#*)\"", _prefixed_close('"', "")),
        ("bc", r"[bc]\"", _string('"', True, True)),
        ("'b", r"b?'(?:\\[^'\n]{1,10}|[^\\'\n])'", _literal),
        ('"', '"', _string('"', True, True)),
    ),
    "go": _rules(*SLASH_COMMENTS, ("`", "`", _string("`", False, True)), DOUBLE, CHAR),
    "java": _rules(*SLASH_COMMENTS, TRIPLE, DOUBLE, CHAR),
    "kotlin": _rules(*NESTED_COMMENTS, ('"', '"""', _string('"""', False, True)), DOUBLE, CHAR),
    "swift": _rules(*NESTED_COMMENTS, ("#", r"\#(#*)\"", _prefixed_close('"#', "")), TRIPLE, DOUBLE),
    "c": _rules(*SLASH_COMMENTS, ("#", r"#[ \t]*include[ \t]*(?:<([^>\n]*)>)?", _c_include), DOUBLE, CHAR),
    "cpp": _rules(
        *SLASH_COMMENTS,
        ("#", r"#[ \t]*include[ \t]*(?:<([^>\n]*)>)?", _c_include),
        ("uULR", r"(?:u8|[uUL])?R\"([^()\\\s]{0,16})\(", _prefixed_close(")", '"')),
        DOUBLE, CHAR,
    ),
    "csharp": _rules(
        *SLASH_COMMENTS,
        ("$@", r"\$*@\$*\"", _string('"', False, True, True)),
        ('$"', r"\$*(\"{3,})", _prefixed_close("", "")),
        ("$", r"\$+\"", _string('"')),
        DOUBLE, CHAR,
    ),
    "ruby": _rules(
        ("#", "#", _line_comment),
        ("=", r"^=begin\b", _block("\n=end")),
        ("<", r"<<(?P<indent>[~-]?)(['\"]?)(?P<word>[A-Z_][A-Z0-9_]*)\2", _heredoc),
        ("%", r"%[qQwWiIr]?([(\[{<|!/])", _ruby_percent),
        ('"', '"', _string('"', True, True)), ("'", "'", _string("'", True, True)),
        ("`", "`", _string("`", True, True)),
    ),
    "php": _rules(
        *SLASH_COMMENTS,
        ("#", r"#(?!\[)", _line_comment),
        ("?", r"\?>", _php_close),
        ("<", r"<<<[ \t]*(?P<indent>)(['\"]?)(?P<word>[A-Za-z_]\w*)\2", _indented_heredoc),
        ('"', '"', _string('"', True, True)), ("'", "'", _string("'", True, True)),
    ),
    "lua": _rules(
        ("-", r"--\[(=*)\[", _long_bracket), ("-", r"--", _line_comment),
        ("[", r"\[(=*)\[", _long_bracket), DOUBLE, SINGLE,
    ),
    "shell": _rules(
        ("#", "#", _shell_comment),
        ("<", r"<<(?P<indent>-?)[ \t]*(['\"]?)(?P<word>\w+)\2", _heredoc),
        ("$", r"\$'", _string("'", True, True)),
        ("'", "'", _string("'", False, True)),
        ('"', '"', _shell_double),
    ),
}


def _tokens(language: str, text: str) -> list[Token]:
    word = SHELL_WORD if language == "shell" else WORD
    lexer = _Lexer(text, LANG_RULES[language], word)
    if language != "php":
        return lexer.run(0)
    m = PHP_OPEN.search(text)
    return lexer.run(m.end()) if m else []


def _val(toks: list[Token], i: int) -> str:
    return toks[i][1] if 0 <= i < len(toks) else ""


def _kind(toks: list[Token], i: int) -> str:
    return toks[i][0] if 0 <= i < len(toks) else ""


def _starts(toks: list[Token], i: int, extra: tuple[str, ...] = ()) -> bool:
    return i == 0 or toks[i - 1][0] == "n" or toks[i - 1][1] in (";", *extra)


def _member(toks: list[Token], i: int) -> bool:
    return _val(toks, i - 1) in (".", "->", "::", ":")


def _dotted(toks: list[Token], i: int, sep: str = ".") -> tuple[str, int]:
    parts = []
    while _kind(toks, i) == "w":
        parts.append(toks[i][1])
        if _val(toks, i + 1) != sep:
            return sep.join(parts), i + 1
        i += 2
    return sep.join(parts), i


def _python(toks: list[Token]):
    refs: list[tuple[str, str]] = []
    i = 0
    while i < len(toks):
        kind, val = toks[i][:2]
        if kind == "w" and val in ("import", "from") and _starts(toks, i, (":",)):
            i = (_py_import if val == "import" else _py_from)(toks, i + 1, refs)
        else:
            i += 1
    return refs, None


def _py_import(toks: list[Token], i: int, refs: list) -> int:
    while True:
        name, i = _dotted(toks, i)
        if not name:
            return i
        refs.append(("py", name + ":"))
        if _val(toks, i) == "as":
            i += 2
        if _val(toks, i) != ",":
            return i
        i += 1


def _py_from(toks: list[Token], i: int, refs: list) -> int:
    level = 0
    while _val(toks, i) == ".":
        level += 1
        i += 1
    name, i = _dotted(toks, i)
    if _val(toks, i) != "import" or not (level or name):
        return i
    names, i = _py_names(toks, i + 1)
    refs.append(("py", "." * level + name + ":" + ",".join(names)))
    return i


def _py_names(toks: list[Token], i: int) -> tuple[list[str], int]:
    names: list[str] = []
    paren = _val(toks, i) == "("
    i += paren
    while i < len(toks):
        kind, val = toks[i][:2]
        if val in (",", "*") or (kind == "n" and paren):
            i += 1
        elif kind == "w":
            names.append(val)
            i += 3 if _val(toks, i + 1) == "as" else 1
        else:
            break
    return names, i


def _js_spec(toks: list[Token], i: int) -> str | None:
    val = toks[i][1]
    if val in ("from", "import") and _kind(toks, i + 1) == "s":
        return toks[i + 1][1]
    if val in ("import", "require") and _val(toks, i + 1) == "(" and _kind(toks, i + 2) == "s":
        return toks[i + 2][1]
    return None


def _javascript(toks: list[Token]):
    refs = []
    for i, tok in enumerate(toks):
        spec = _js_spec(toks, i) if tok[0] == "w" and not _member(toks, i) else None
        if spec:
            refs.append(("js", spec))
    return refs, None


def _rust_group(toks: list[Token], i: int, segs: list[str]) -> tuple[list[str], int]:
    paths: list[str] = []
    while i < len(toks) and _val(toks, i) != "}":
        if _val(toks, i) in (",", "\n"):
            i += 1
            continue
        sub, j = _rust_tree(toks, i, segs)
        paths += sub
        i = j if j > i else i + 1
    return paths, i + 1


def _rust_tree(toks: list[Token], i: int, prefix: list[str]) -> tuple[list[str], int]:
    segs = list(prefix)
    if _val(toks, i) == "::":
        i += 1
    while True:
        val = _val(toks, i)
        if val == "{":
            return _rust_group(toks, i + 1, segs)
        if _kind(toks, i) != "w":
            return (["::".join(segs)] if segs else []), i + (val == "*")
        segs.append(val)
        i += 1
        if _val(toks, i) == "as":
            i += 2
        if _val(toks, i) != "::":
            return ["::".join(segs)], i
        i += 1


def _rust(toks: list[Token]):
    refs = []
    for i, tok in enumerate(toks):
        if tok[0] != "w" or _member(toks, i):
            continue
        if tok[1] == "mod" and _kind(toks, i + 1) == "w" and _val(toks, i + 2) == ";":
            refs.append(("rs-mod", toks[i + 1][1]))
        elif tok[1] == "use":
            refs.extend(("rs-use", p) for p in _rust_tree(toks, i + 1, [])[0])
    return refs, None


def _go_specs(toks: list[Token], i: int) -> list[str]:
    if _val(toks, i) != "(":
        j = i + (_kind(toks, i) != "s")
        return [toks[j][1]] if _kind(toks, j) == "s" else []
    out = []
    i += 1
    while i < len(toks) and _val(toks, i) != ")":
        if _kind(toks, i) == "s":
            out.append(toks[i][1])
        i += 1
    return out


def _go(toks: list[Token]):
    refs = []
    for i, tok in enumerate(toks):
        if tok[:2] == ("w", "import") and _starts(toks, i):
            refs.extend(("go", s) for s in _go_specs(toks, i + 1))
    return refs, None


def _jvm(toks: list[Token]):
    refs, package = [], None
    for i, tok in enumerate(toks):
        if tok[0] != "w" or not _starts(toks, i):
            continue
        if tok[1] == "package" and package is None:
            package = _dotted(toks, i + 1)[0] or None
        elif tok[1] == "import":
            name, j = _dotted(toks, i + 1 + (_val(toks, i + 1) == "static"))
            if name:
                refs.append(("jvm", name + (".*" if _val(toks, j) == "*" else "")))
    return refs, package


SWIFT_KINDS = frozenset(("typealias", "struct", "class", "enum", "protocol", "let", "var", "func"))


def _swift(toks: list[Token]):
    refs = []
    for i, tok in enumerate(toks):
        if tok[:2] != ("w", "import") or not (_starts(toks, i) or _val(toks, i - 2) == "@"):
            continue
        j = i + 1 + (_val(toks, i + 1) in SWIFT_KINDS)
        if _kind(toks, j) == "w":
            refs.append(("swift", toks[j][1]))
    return refs, None


def _c(toks: list[Token]):
    refs = [("c", toks[i + 1][1]) for i, tok in enumerate(toks)
            if tok[:2] == ("w", "#include") and _kind(toks, i + 1) == "s"]
    return refs, None


def _cs_using(toks: list[Token], j: int) -> str | None:
    j += _val(toks, j) == "static"
    if _kind(toks, j) == "w" and _val(toks, j + 1) == "=":
        j += 2
    name, k = _dotted(toks, j)
    return name if name and _val(toks, k) == ";" else None


def _csharp(toks: list[Token]):
    refs, namespace = [], None
    for i, tok in enumerate(toks):
        if tok[0] != "w" or not (_starts(toks, i, ("{", "}")) or _val(toks, i - 1) == "global"):
            continue
        if tok[1] == "namespace" and namespace is None:
            namespace = _dotted(toks, i + 1)[0] or None
        elif tok[1] == "using":
            spec = _cs_using(toks, i + 1)
            if spec:
                refs.append(("cs", spec))
    return refs, namespace


def _ruby(toks: list[Token]):
    refs = []
    for i, tok in enumerate(toks):
        if tok[0] != "w" or tok[1] not in ("require", "require_relative", "load") or _member(toks, i):
            continue
        j = i + 1 + (_val(toks, i + 1) == "(")
        if _kind(toks, j) == "s":
            refs.append(("rb-rel" if tok[1] == "require_relative" else "rb", toks[j][1]))
    return refs, None


PHP_FILE_WORDS = frozenset(("require", "require_once", "include", "include_once"))
PHP_LOOKAHEAD = 16


def _php_file(toks: list[Token], j: int) -> tuple[str, str] | None:
    in_dir = False
    for k in range(j, min(len(toks), j + PHP_LOOKAHEAD)):
        kind, val = toks[k][:2]
        if val in (";", "\n"):
            return None
        in_dir = in_dir or val in ("__DIR__", "__FILE__")
        if kind == "s":
            return ("php-dir" if in_dir else "php-file", val)
    return None


def _php_name(toks: list[Token], i: int) -> tuple[str, int]:
    i += _val(toks, i) == "\\"
    return _dotted(toks, i, "\\")


def _php_use(toks: list[Token], i: int) -> list[str]:
    i += _val(toks, i) in ("function", "const")
    out = []
    while i < len(toks):
        name, i = _php_name(toks, i)
        if _val(toks, i) == "{":
            inner, i = _php_group(toks, i + 1, name)
            out += inner
        elif name:
            out.append(name)
        i += 2 if _val(toks, i) == "as" else 0
        if _val(toks, i) != ",":
            return out
        i += 1
    return out


def _php_group(toks: list[Token], i: int, prefix: str) -> tuple[list[str], int]:
    out = []
    while i < len(toks) and _val(toks, i) != "}":
        name, j = _php_name(toks, i)
        if name:
            out.append(prefix + "\\" + name)
        i = j if j > i else i + 1
    return out, i + 1


def _php(toks: list[Token]):
    refs, namespace = [], None
    for i, tok in enumerate(toks):
        if tok[0] != "w" or _member(toks, i):
            continue
        low = tok[1].lower()
        if low in PHP_FILE_WORDS:
            ref = _php_file(toks, i + 1)
            refs += [ref] if ref else []
        elif low == "namespace" and namespace is None and _starts(toks, i, ("{", "}")):
            namespace = _php_name(toks, i + 1)[0] or None
        elif low == "use" and _starts(toks, i, ("{", "}")) and _val(toks, i + 1) != "(":
            refs.extend(("php-use", n) for n in _php_use(toks, i + 1))
    return refs, namespace


def _lua(toks: list[Token]):
    refs = []
    for i, tok in enumerate(toks):
        if tok[0] != "w" or _member(toks, i):
            continue
        paren = _val(toks, i + 1) == "("
        j = i + 1 + paren
        if tok[1] == "require" and _kind(toks, j) == "s":
            refs.append(("lua", toks[j][1]))
        elif tok[1] in ("dofile", "loadfile") and paren and _kind(toks, j) == "s":
            refs.append(("lua-file", toks[j][1]))
    return refs, None


SHELL_STARTS = frozenset((";", "&&", "||", "|", "(", "{", "&", "!", "then", "do", "else"))


def _shell_command_start(toks: list[Token], i: int) -> bool:
    return i == 0 or toks[i - 1][0] == "n" or toks[i - 1][1] in SHELL_STARTS


def _glued(toks: list[Token], i: int) -> str:
    parts = []
    while _kind(toks, i) in ("w", "s") and (not parts or toks[i][2] == toks[i - 1][3]):
        parts.append(toks[i][1])
        i += 1
    return "".join(parts)


def _shell(toks: list[Token]):
    refs = []
    for i, tok in enumerate(toks):
        if tok[0] == "w" and tok[1] in ("source", ".") and _shell_command_start(toks, i):
            spec = _glued(toks, i + 1)
            if spec:
                refs.append(("sh", spec))
    return refs, None


SCANNERS = {
    "python": _python, "javascript": _javascript, "typescript": _javascript, "rust": _rust, "go": _go,
    "java": _jvm, "kotlin": _jvm, "swift": _swift, "c": _c, "cpp": _c, "csharp": _csharp, "ruby": _ruby,
    "php": _php, "lua": _lua, "shell": _shell,
}
LANGUAGES = frozenset(SCANNERS)


def scan(language: str, text: str) -> Scan:
    refs, package = SCANNERS[language](_tokens(language, text))
    return Scan(tuple(sorted(set(refs))), package)
