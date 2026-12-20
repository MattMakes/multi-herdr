from __future__ import annotations

import functools
import itertools
import re
from collections import Counter
from dataclasses import asdict, dataclass, fields
from typing import NamedTuple

from .. import overlap

NGRAM_OVERLAP = "ngram-overlap"
NORMALIZED = "normalized-similarity"
LINE_RUN = "line-run"
DATA_RUN = "data-run"

CODE_SHINGLE = 8
PROSE_SHINGLE = 4
KEY_BUDGET = 3_000_000
KEYS_PER_BYTE = 0.5

EXTENSIONS = {
    "javascript": ".js .mjs .cjs .jsx",
    "typescript": ".ts .tsx .mts .cts",
    "python": ".py .pyi",
    "rust": ".rs",
    "go": ".go",
    "java": ".java",
    "kotlin": ".kt .kts",
    "swift": ".swift",
    "c": ".c .h",
    "cpp": ".cc .cpp .cxx .hpp .hh .hxx",
    "csharp": ".cs",
    "ruby": ".rb",
    "php": ".php",
    "scala": ".scala .sc",
    "lua": ".lua",
    "shell": ".sh .bash .zsh",
    "html": ".html .htm",
    "css": ".css",
}
LANGUAGE_OF = {ext: lang for lang, exts in EXTENSIONS.items() for ext in exts.split()}
DATA_LANGUAGES = {".json": "json", ".yaml": "yaml", ".yml": "yaml", ".toml": "toml"}

KEYWORDS = {
    "javascript": "async await break case catch class const continue debugger default delete do else export "
                  "extends false finally for from function if import in instanceof let new null of return "
                  "static super switch this throw true try typeof undefined var void while yield",
    "typescript": "abstract any as async await boolean break case catch class const continue declare default "
                  "delete do else enum export extends false finally for from function if implements import in "
                  "instanceof interface keyof let namespace never new null number of private protected public "
                  "readonly return static string super switch this throw true try type typeof undefined unknown "
                  "var void while yield",
    "python": "False None True and as assert async await break class continue def del elif else except "
              "finally for from global if import in is lambda nonlocal not or pass raise return self try while "
              "with yield",
    "rust": "as async await break const continue crate dyn else enum extern false fn for if impl in let loop "
            "match mod move mut pub ref return self Self static struct super trait true type unsafe use where while",
    "go": "break case chan const continue default defer else fallthrough false for func go goto if import "
          "interface map nil package range return select struct switch true type var",
    "java": "abstract assert boolean break byte case catch char class const continue default do double else "
            "enum extends false final finally float for if implements import instanceof int interface long native "
            "new null package private protected public return short static super switch synchronized this throw "
            "throws transient true try void volatile while",
    "kotlin": "as break class continue do else false for fun if in interface is null object package return "
              "super this throw true try typealias val var when while by companion data enum import init "
              "internal open override private protected public sealed",
    "swift": "as associatedtype break case catch class continue default defer deinit do else enum extension "
             "false fileprivate for func guard if import in init inout internal is let nil open operator "
             "private protocol public repeat rethrows return self Self static struct subscript super switch "
             "throw throws true try typealias var where while",
    "c": "auto break case char const continue default do double else enum extern float for goto if inline int "
         "long register restrict return short signed sizeof static struct switch typedef union unsigned void "
         "volatile while NULL",
    "cpp": "auto bool break case catch char class const constexpr continue default delete do double else enum "
           "explicit extern false float for friend goto if inline int long namespace new noexcept nullptr "
           "operator private protected public return short signed sizeof static struct switch template this "
           "throw true try typedef typename union unsigned using virtual void volatile while",
    "csharp": "abstract as base bool break byte case catch char class const continue decimal default delegate "
              "do double else enum event explicit extern false finally float for foreach if implicit in int "
              "interface internal is lock long namespace new null object operator out override params private "
              "protected public readonly ref return sealed short static string struct switch this throw true "
              "try typeof uint ulong using var virtual void while",
    "ruby": "BEGIN END alias and begin break case class def do else elsif end ensure false for if in "
            "module next nil not or redo rescue retry return self super then true undef unless until when while "
            "yield",
    "php": "abstract and array as break callable case catch class clone const continue declare default do echo "
           "else elseif empty enddeclare endfor endforeach endif endswitch endwhile extends false final finally "
           "fn for foreach function global goto if implements include instanceof interface isset list match "
           "namespace new null or print private protected public readonly require return static switch throw "
           "trait true try unset use var while xor yield",
    "scala": "abstract case catch class def do else extends false final finally for forSome if implicit import "
             "lazy match new null object override package private protected return sealed super this throw "
             "trait true try type val var while with yield",
    "lua": "and break do else elseif end false for function goto if in local nil not or repeat return then "
           "true until while",
    "shell": "case do done elif else esac fi for function if in local return select then until while echo "
             "export read set shift unset",
}
KEYWORD_SETS = {lang: frozenset(words.split()) for lang, words in KEYWORDS.items()}
KEEP_ALL_NAMES = frozenset({"html", "css"})

SKIP_RULES = (
    (frozenset({"python", "ruby", "shell", "php", "yaml", "toml"}), (r"#[^\n]*",)),
    (frozenset({"javascript", "typescript", "rust", "go", "java", "kotlin", "swift", "c", "cpp", "csharp",
                "scala", "php", "css", "json"}), (r"//[^\n]*", r"/\*.*?\*/")),
    (frozenset({"lua"}), (r"--\[\[.*?\]\]", r"--[^\n]*")),
    (frozenset({"html"}), (r"<!--.*?-->",)),
)
CHAR_QUOTE = frozenset({"rust", "go", "java", "kotlin", "c", "cpp", "csharp", "scala"})
STRING_RULES = (
    (frozenset({"python", "kotlin", "scala", "swift"}), (r'"""(?:\\.|.)*?"""', r"'''(?:\\.|.)*?'''")),
    (frozenset({"javascript", "typescript", "go", "shell"}), (r"`(?:\\.|[^`\\])*`",)),
)
OPS = (r"===|!==|\*\*=|<<=|>>=|\.\.\.|::|->|=>|==|!=|<=|>=|&&|\|\||\+\+|--|\+=|-=|\*=|/=|%=|&=|\|=|\^="
       r"|<<|>>|:=|\?\?|\?\.|\.\.")
NUMBER = r"0[xX][0-9a-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?[A-Za-z0-9]*"
NAME = r"[A-Za-z_$][A-Za-z0-9_$]*"
DOUBLE = r'"(?:\\.|[^"\\\n])*"'
SINGLE = r"'(?:\\.|[^'\\\n])*'"
CHAR = r"'(?:\\[^\n]{1,10}?|[^'\\\n])'"


def _patterns(rules: tuple, lang: str) -> list[str]:
    return [p for langs, pats in rules if lang in langs for p in pats]


@functools.cache
def _lexer(lang: str) -> re.Pattern:
    skip = _patterns(SKIP_RULES, lang)
    strings = _patterns(STRING_RULES, lang) + [DOUBLE, CHAR if lang in CHAR_QUOTE else SINGLE]
    head = [f"(?P<skip>{'|'.join(skip)})"] if skip else []
    tail = [f"(?P<str>{'|'.join(strings)})", f"(?P<num>{NUMBER})", f"(?P<id>{NAME})", f"(?P<op>{OPS}|\\S)"]
    return re.compile("|".join(head + tail), re.S)


class Token(NamedTuple):
    kind: str
    text: str
    line: int


def lex(text: str, lang: str) -> list[Token]:
    out, line, at = [], 1, 0
    for m in _lexer(lang).finditer(text):
        line += text.count("\n", at, m.start())
        at = m.start()
        out.append(Token(m.lastgroup, m.group(), line))
    return [tok for tok in out if tok.kind != "skip"]


@dataclass(frozen=True)
class Limits:
    code_similarity: float = 0.30
    prose_similarity: float = 0.20
    min_tokens: int = 50
    line_run: int = 5
    data_run: int = 6

    @classmethod
    def build(cls, *layers: dict) -> Limits:
        merged = {}
        for layer in layers:
            cls._check_names(layer)
            merged.update({k: v for k, v in layer.items() if v is not None})
        limits = cls(**merged)
        limits._validate()
        return limits

    @classmethod
    def _check_names(cls, layer: dict) -> None:
        names = [f.name for f in fields(cls)]
        unknown = sorted(set(layer) - set(names))
        if unknown:
            raise ValueError(f"unknown limit(s): {', '.join(unknown)}; known: {', '.join(names)}")

    def _validate(self) -> None:
        for name in ("code_similarity", "prose_similarity"):
            _require(getattr(self, name), (int, float), 0, 1, name)
        for name in ("min_tokens", "line_run", "data_run"):
            _require(getattr(self, name), (int,), 1, None, name)

    def as_dict(self) -> dict:
        return asdict(self)


def _require(value, kinds: tuple, low, high, name: str) -> None:
    ok = isinstance(value, kinds) and not isinstance(value, bool) and value >= low and (high is None or value <= high)
    if not ok:
        bounds = f"from {low} to {high}" if high is not None else f"of {low} or more"
        raise ValueError(f"{name} must be a number {bounds}, got {value!r}")


class Finding(NamedTuple):
    file: str
    start: int
    end: int
    check_kind: str
    rule_id: str


def _extension(name: str) -> str:
    dot = name.rfind(".")
    return name[dot:].lower() if dot > name.rfind("/") else ""


class Doc:
    def __init__(self, name: str, text: str):
        self.name = name
        self.text = text
        ext = _extension(name)
        self.lang = LANGUAGE_OF.get(ext) or DATA_LANGUAGES.get(ext)
        self.kind = "code" if ext in LANGUAGE_OF else "data" if ext in DATA_LANGUAGES else "prose"
        self.lines = text.split("\n")

    @functools.cached_property
    def tokens(self) -> list[Token]:
        return lex(self.text, self.lang) if self.lang else []


def _extend(out: list[tuple[int, int]], span: tuple[int, int]) -> list[tuple[int, int]]:
    if out and span[0] <= out[-1][1] + 1:
        out[-1] = (out[-1][0], max(out[-1][1], span[1]))
    else:
        out.append(span)
    return out


def merge(spans: list[tuple[int, int]]) -> list[tuple[int, int]]:
    return functools.reduce(_extend, sorted(spans), [])


class Sequence(NamedTuple):
    items: list
    lines: list[int]


def sequence_of(pairs: list[tuple]) -> Sequence:
    return Sequence([p[0] for p in pairs], [p[1] for p in pairs])


def windows(seq: Sequence, n: int):
    return ((i, tuple(seq.items[i:i + n])) for i in range(len(seq.items) - n + 1))


def line_spans(seq: Sequence, starts: list[int], n: int) -> list[tuple[int, int]]:
    return merge([(seq.lines[i], seq.lines[i + n - 1]) for i in starts])


class WindowIndex:
    def __init__(self, n: int):
        self.n = n
        self.postings: dict[tuple, set[int]] = {}
        self.sizes: list[int] = []
        self.total = 0

    def add(self, seqs: list[Sequence]) -> None:
        ref = len(self.sizes)
        keys = {key for seq in seqs for _, key in windows(seq, self.n)}
        for key in keys:
            self.postings.setdefault(key, set()).add(ref)
        self.sizes.append(len(keys))
        self.total += len(keys)

    def spans(self, seq: Sequence, refs: set[int] | None = None) -> list[tuple[int, int]]:
        starts = [i for i, key in windows(seq, self.n) if self._hits(key, refs)]
        return line_spans(seq, starts, self.n)

    def _hits(self, key: tuple, refs: set[int] | None) -> bool:
        found = self.postings.get(key)
        return bool(found) and (refs is None or not refs.isdisjoint(found))


TRIVIAL_LINE = re.compile(r"^(?:[{}()\[\];,]*|end|fi|done|esac)$")
IMPORT_LINE = re.compile(r"^(?:import\b|from\s+\S+\s+import\b|use\s|using\s|#\s*include\b|#import\b|require\b"
                         r"|require_relative\b|package\s|@import\b|extern\s+crate\b|mod\s+\w+\s*;|"
                         r"(?:const|let|var)\s+[\w{},\s]+=\s*require\()")


def _is_trivial(line: str) -> bool:
    return bool(TRIVIAL_LINE.match(line) or IMPORT_LINE.match(line))


def line_sequence(doc: Doc) -> Sequence:
    stripped = enumerate((raw.strip() for raw in doc.lines), 1)
    return sequence_of([(line, n) for n, line in stripped if not _is_trivial(line)])


DATA_SEPARATORS = frozenset({",", ";", ":", "=", "(", ")", "[", "]", "{", "}", "=>", "-"})
KEY_MARKS = frozenset({":", "=", "=>"})
NAME_SKIP_MARKS = KEY_MARKS | {"(", "{"}
LITERAL_WORDS = frozenset({"true", "false", "null", "none", "nil", "undefined"})
TRIVIAL_VALUES = frozenset({"s:", "n:0", "n:1", "n:-1", "w:true", "w:false", "w:null", "w:none", "w:nil",
                            "w:undefined"})
SKIP = ""
YAML_KEY = re.compile(r"""^(?:"[^"]*"|'[^']*'|[^'":\[{][^:]*?)\s*:(?:\s+(.*))?$""")
YAML_NUMBER = re.compile(r"^-?\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?$")
YAML_COMMENT = re.compile(r"(^|\s)#.*$")
YAML_DASHES = re.compile(r"^(?:-(?:\s+|$))+")
YAML_FLOW = re.compile(r"^[\[{].*[\]}]$")
YAML_EMPTY = frozenset({"", "|", ">", "|-", ">-", "---"})


def _number(text: str) -> str:
    return "n:" + text.replace("_", "").lower()


def _bare(text: str) -> str:
    if YAML_NUMBER.match(text):
        return _number(text)
    word = text.lower()
    return "w:" + word if word in LITERAL_WORDS else "s:" + text


def _scalar(text: str) -> str:
    text = text.strip()
    quoted = len(text) >= 2 and text[0] == text[-1] and text[0] in "\"'"
    return "s:" + text[1:-1] if quoted else _bare(text)


def _yaml_value(line: str) -> str:
    body = YAML_DASHES.sub("", YAML_COMMENT.sub("", line).strip())
    m = YAML_KEY.match(body)
    return (m.group(1) or "").strip() if m else body


def _flow_items(value: str) -> list[str]:
    return [part.split(":", 1)[-1] for part in value[1:-1].split(",") if part.strip()]


def _yaml_values(line: str) -> list[str]:
    value = _yaml_value(line)
    if value in YAML_EMPTY:
        return []
    items = _flow_items(value) if YAML_FLOW.match(value) else [value]
    return [_scalar(item) for item in items]


def yaml_runs(doc: Doc) -> list[list[tuple[str, int]]]:
    return [[(v, n) for n, line in enumerate(doc.lines, 1) for v in _yaml_values(line)]]


def _literal_value(tok: Token, nxt: str, data_file: bool) -> str:
    if nxt in KEY_MARKS:
        return SKIP
    return _number(tok.text) if tok.kind == "num" else "s:" + tok.text.strip("\"'`")


def _name_value(tok: Token, nxt: str, data_file: bool) -> str | None:
    word = tok.text.lower()
    if word in LITERAL_WORDS:
        return "w:" + word
    return SKIP if data_file or nxt in NAME_SKIP_MARKS else None


def _op_value(tok: Token, nxt: str, data_file: bool) -> str | None:
    return SKIP if tok.text in DATA_SEPARATORS else None


VALUE_OF = {"str": _literal_value, "num": _literal_value, "id": _name_value, "op": _op_value}


def _is_break(pair: tuple) -> bool:
    return pair[0] is None


VALUE_ENDS = frozenset({")", "]", "}"})
SIGN_WORDS = frozenset({"return", "yield", "case", "throw", "await", "in", "of", "else", "then", "do", "when",
                        "and", "or", "not", "echo", "print"})


def _sign_context(before: Token | None) -> bool:
    if before is None:
        return True
    if before.kind == "op":
        return before.text not in VALUE_ENDS
    return before.kind == "id" and before.text in SIGN_WORDS


def _unary(out: list[Token], tok: Token) -> bool:
    if tok.kind != "num" or not out or out[-1].text != "-":
        return False
    return _sign_context(out[-2] if len(out) > 1 else None)


def signed(toks: list[Token]) -> list[Token]:
    out: list[Token] = []
    for tok in toks:
        if _unary(out, tok):
            out[-1] = Token("num", "-" + tok.text, out[-1].line)
        else:
            out.append(tok)
    return out


def token_runs(doc: Doc) -> list[list[tuple[str, int]]]:
    toks = signed(doc.tokens)
    nexts = [tok.text for tok in toks[1:]] + [""]
    data_file = doc.kind == "data"
    pairs = [(VALUE_OF[tok.kind](tok, nxt, data_file), tok.line) for tok, nxt in zip(toks, nexts)]
    return [list(group) for broken, group in itertools.groupby(pairs, key=_is_break) if not broken]


def data_sequences(doc: Doc) -> list[Sequence]:
    if doc.kind == "prose":
        return []
    runs = yaml_runs(doc) if doc.lang == "yaml" else token_runs(doc)
    kept = ([(v, n) for v, n in run if v and v not in TRIVIAL_VALUES] for run in runs)
    return [sequence_of(pairs) for pairs in kept if pairs]


LITERAL_MARK = {"str": "S", "num": "N"}


def _normal(tok: Token, keep: frozenset | None) -> str:
    if tok.kind == "id":
        return tok.text if keep is None or tok.text in keep else "I"
    return LITERAL_MARK.get(tok.kind, tok.text)


def code_sequence(doc: Doc) -> Sequence:
    keep = None if doc.lang in KEEP_ALL_NAMES else KEYWORD_SETS.get(doc.lang, frozenset())
    return Sequence([_normal(tok, keep) for tok in doc.tokens], [tok.line for tok in doc.tokens])


def gram_sequence(doc: Doc, kind: str) -> Sequence:
    split = overlap.tokens if kind == "code" else overlap.words
    return sequence_of([(item, n) for n, line in enumerate(doc.lines, 1) for item in split("\n" + line + "\n")])


def normalized_sequence(doc: Doc) -> Sequence:
    return gram_sequence(doc, "prose") if doc.kind == "prose" else code_sequence(doc)


def jaccard(shared: int, a: int, b: int) -> float:
    return shared / (a + b - shared)


class SimilarityIndex:
    def __init__(self, n: int, floor: int):
        self.index = WindowIndex(n)
        self.floor = floor

    def add(self, seq: Sequence) -> None:
        if len(seq.items) >= self.floor:
            self.index.add([seq])

    def over(self, seq: Sequence, limit: float) -> list[tuple[int, int]]:
        if len(seq.items) < self.floor:
            return []
        keys = {key for _, key in windows(seq, self.index.n)}
        return self.index.spans(seq, self._failing(keys, limit))

    def _failing(self, keys: set[tuple], limit: float) -> set[int]:
        shared = Counter(ref for key in keys for ref in self.index.postings.get(key, ()))
        sizes = self.index.sizes
        return {ref for ref, count in shared.items() if jaccard(count, len(keys), sizes[ref]) > limit}


NGRAM_RULES = {"prose": "CT-NGRAM-PROSE", "word": "CT-NGRAM-WORD", "code": "CT-NGRAM-TOKEN"}
NGRAM_KINDS = {"code": ("word", "code")}


def _track(runs: dict[int, list[int]], found: list[tuple[int, int]], ref: int, i: int) -> None:
    r = runs.get(ref)
    if r and r[1] == i - 1:
        r[1] = i
        return
    if r:
        found.append((r[0], r[1]))
    runs[ref] = [i, i]


def gram_runs(grams: list[str], postings: dict[str, set[int]]) -> set[tuple[int, int]]:
    runs: dict[int, list[int]] = {}
    found: list[tuple[int, int]] = []
    for i, g in enumerate(grams):
        for ref in postings.get(g, ()):
            _track(runs, found, ref, i)
    return set(found) | {(a, b) for a, b in runs.values()}


class NgramIndex:
    def __init__(self, kind: str):
        self.kind = kind
        self.common = "code" if kind == "code" else "word"
        self.n = overlap.KINDS[kind][1]
        self.postings: dict[str, set[int]] = {}
        self.count = 0
        self.total = 0

    def add(self, doc: Doc) -> None:
        seq = gram_sequence(doc, self.kind)
        grams = set(overlap.grams(seq.items, self.n))
        for g in grams:
            self.postings.setdefault(g, set()).add(self.count)
        self.count += 1
        self.total += len(grams)

    def spans(self, doc: Doc) -> list[tuple[int, int]]:
        seq = gram_sequence(doc, self.kind)
        runs = gram_runs(overlap.grams(seq.items, self.n), self.postings)
        kept = [(a, b) for a, b in runs if not self._common(seq, a, b)]
        return merge([(seq.lines[a], seq.lines[b + self.n - 1]) for a, b in kept])

    def _common(self, seq: Sequence, a: int, b: int) -> bool:
        return overlap.is_common(" ".join(seq.items[a:b + self.n]), self.common)


SIMILARITY = {"code": ("code_similarity", "CT-NORM-CODE"), "prose": ("prose_similarity", "CT-NORM-PROSE")}


class Index:
    def __init__(self, references: list[tuple[str, str]], limits: Limits):
        self.limits = limits
        self.ngrams = {kind: NgramIndex(kind) for kind in NGRAM_RULES}
        self.similar = {"code": SimilarityIndex(CODE_SHINGLE, limits.min_tokens),
                        "prose": SimilarityIndex(PROSE_SHINGLE, limits.min_tokens)}
        self.lines = WindowIndex(limits.line_run)
        self.data = WindowIndex(limits.data_run)
        for name, text in references:
            self.add(name, text)

    def keys(self) -> int:
        tables = [*self.ngrams.values(), *(s.index for s in self.similar.values()), self.lines, self.data]
        return sum(table.total for table in tables)

    def add(self, name: str, text: str) -> bool:
        if self.keys() + len(text) * KEYS_PER_BYTE > KEY_BUDGET:
            return False
        self._add(Doc(name, text))
        return True

    def _add(self, doc: Doc) -> None:
        self.ngrams["prose"].add(doc)
        self.ngrams["word"].add(doc)
        if doc.kind == "code":
            self.ngrams["code"].add(doc)
        if doc.kind in self.similar:
            self.similar[doc.kind].add(normalized_sequence(doc))
        self.lines.add([line_sequence(doc)])
        self.data.add(data_sequences(doc))

    def check(self, outputs: list[tuple[str, str]]) -> list[Finding]:
        found = {f for name, text in outputs for f in self._file(Doc(name, text))}
        return sorted(found)

    def _file(self, doc: Doc) -> list[Finding]:
        return [Finding(doc.name, a, b, kind, rule) for spans, kind, rule in self._layers(doc) for a, b in spans]

    def _layers(self, doc: Doc):
        for kind in NGRAM_KINDS.get(doc.kind, ("prose",)):
            yield self.ngrams[kind].spans(doc), NGRAM_OVERLAP, NGRAM_RULES[kind]
        yield from self._similarity(doc)
        yield self.lines.spans(line_sequence(doc)), LINE_RUN, "CT-LINE-RUN"
        for seq in data_sequences(doc):
            yield self.data.spans(seq), DATA_RUN, "CT-DATA-RUN"

    def _similarity(self, doc: Doc):
        if doc.kind in SIMILARITY:
            name, rule = SIMILARITY[doc.kind]
            limit = getattr(self.limits, name)
            yield self.similar[doc.kind].over(normalized_sequence(doc), limit), NORMALIZED, rule
