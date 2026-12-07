from __future__ import annotations

import re
from dataclasses import asdict, dataclass, fields
from typing import NamedTuple

from .. import overlap

NGRAM_OVERLAP = "ngram-overlap"
NORMALIZED = "normalized-similarity"
LINE_RUN = "line-run"
DATA_RUN = "data-run"

CODE_SHINGLE = 8
PROSE_SHINGLE = 4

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
    "ruby": "BEGIN END alias and begin break case class def defined? do else elsif end ensure false for if in "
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

HASH_COMMENT = frozenset({"python", "ruby", "shell", "php", "yaml", "toml"})
SLASH_COMMENT = frozenset({"javascript", "typescript", "rust", "go", "java", "kotlin", "swift", "c", "cpp",
                           "csharp", "scala", "php", "css", "json"})
CHAR_QUOTE = frozenset({"rust", "go", "java", "kotlin", "c", "cpp", "csharp", "scala"})
BACKTICK = frozenset({"javascript", "typescript", "go", "shell"})
TRIPLE_QUOTE = frozenset({"python", "kotlin", "scala", "swift"})

OPS = (r"===|!==|\*\*=|<<=|>>=|\.\.\.|::|->|=>|==|!=|<=|>=|&&|\|\||\+\+|--|\+=|-=|\*=|/=|%=|&=|\|=|\^="
       r"|<<|>>|:=|\?\?|\?\.|\.\.")
NUMBER = r"0[xX][0-9a-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?[A-Za-z0-9]*"
NAME = r"[A-Za-z_$][A-Za-z0-9_$]*"
DOUBLE = r'"(?:\\.|[^"\\\n])*"'
SINGLE = r"'(?:\\.|[^'\\\n])*'"
CHAR = r"'(?:\\[^\n]{1,10}?|[^'\\\n])'"


def _lexer(lang: str) -> re.Pattern:
    skip = []
    if lang in HASH_COMMENT:
        skip.append(r"#[^\n]*")
    if lang in SLASH_COMMENT:
        skip += [r"//[^\n]*", r"/\*.*?\*/"]
    if lang == "lua":
        skip += [r"--\[\[.*?\]\]", r"--[^\n]*"]
    if lang == "html":
        skip.append(r"<!--.*?-->")
    strings = []
    if lang in TRIPLE_QUOTE:
        strings += [r'"""(?:\\.|.)*?"""', r"'''(?:\\.|.)*?'''"]
    strings.append(DOUBLE)
    strings.append(CHAR if lang in CHAR_QUOTE else SINGLE)
    if lang in BACKTICK:
        strings.append(r"`(?:\\.|[^`\\])*`")
    parts = [f"(?P<skip>{'|'.join(skip)})"] if skip else []
    parts += [f"(?P<str>{'|'.join(strings)})", f"(?P<num>{NUMBER})", f"(?P<id>{NAME})", f"(?P<op>{OPS}|\\S)"]
    return re.compile("|".join(parts), re.S)


LEXERS: dict[str, re.Pattern] = {}


class Token(NamedTuple):
    kind: str
    text: str
    line: int


def lex(text: str, lang: str) -> list[Token]:
    if lang not in LEXERS:
        LEXERS[lang] = _lexer(lang)
    out, line, at = [], 1, 0
    for m in LEXERS[lang].finditer(text):
        line += text.count("\n", at, m.start())
        at = m.start()
        if m.lastgroup != "skip":
            out.append(Token(m.lastgroup, m.group(), line))
    return out


@dataclass(frozen=True)
class Limits:
    code_similarity: float = 0.30
    prose_similarity: float = 0.20
    min_tokens: int = 50
    line_run: int = 5
    data_run: int = 6

    @classmethod
    def build(cls, *layers: dict) -> Limits:
        names = {f.name: f.type for f in fields(cls)}
        merged = {}
        for layer in layers:
            unknown = sorted(set(layer) - set(names))
            if unknown:
                raise ValueError(f"unknown limit(s): {', '.join(unknown)}; known: {', '.join(names)}")
            merged.update({k: v for k, v in layer.items() if v is not None})
        limits = cls(**merged)
        limits._validate()
        return limits

    def _validate(self) -> None:
        for name in ("code_similarity", "prose_similarity"):
            value = getattr(self, name)
            if isinstance(value, bool) or not isinstance(value, (int, float)) or not 0 <= value <= 1:
                raise ValueError(f"{name} must be a number from 0 to 1, got {value!r}")
        for name in ("min_tokens", "line_run", "data_run"):
            value = getattr(self, name)
            if isinstance(value, bool) or not isinstance(value, int) or value < 1:
                raise ValueError(f"{name} must be an integer of 1 or more, got {value!r}")

    def as_dict(self) -> dict:
        return asdict(self)


class Finding(NamedTuple):
    file: str
    start: int
    end: int
    check_kind: str
    rule_id: str


class Doc:
    def __init__(self, name: str, text: str):
        self.name = name
        self.text = text
        dot = name.rfind(".")
        ext = name[dot:].lower() if dot > name.rfind("/") else ""
        self.lang = LANGUAGE_OF.get(ext) or DATA_LANGUAGES.get(ext)
        self.kind = "code" if ext in LANGUAGE_OF else "data" if ext in DATA_LANGUAGES else "prose"
        self.lines = text.split("\n")
        self._tokens: list[Token] | None = None

    @property
    def tokens(self) -> list[Token]:
        if self._tokens is None:
            self._tokens = lex(self.text, self.lang) if self.lang else []
        return self._tokens


def merge(spans: list[tuple[int, int]]) -> list[tuple[int, int]]:
    out: list[list[int]] = []
    for a, b in sorted(spans):
        if out and a <= out[-1][1] + 1:
            out[-1][1] = max(out[-1][1], b)
        else:
            out.append([a, b])
    return [(a, b) for a, b in out]


class Sequence(NamedTuple):
    items: list
    lines: list[int]


def windows(seq: Sequence, n: int):
    for i in range(len(seq.items) - n + 1):
        yield i, tuple(seq.items[i:i + n])


class WindowIndex:
    def __init__(self, n: int):
        self.n = n
        self.postings: dict[tuple, set[int]] = {}
        self.sizes: list[int] = []

    def add(self, seqs: list[Sequence]) -> int:
        ref = len(self.sizes)
        keys = {key for seq in seqs for _, key in windows(seq, self.n)}
        for key in keys:
            self.postings.setdefault(key, set()).add(ref)
        self.sizes.append(len(keys))
        return ref

    def spans(self, seq: Sequence) -> list[tuple[int, int]]:
        hit = [i for i, key in windows(seq, self.n) if key in self.postings]
        return merge([(seq.lines[i], seq.lines[i + self.n - 1]) for i in hit])


TRIVIAL_LINE = re.compile(r"^(?:[{}()\[\];,]*|end|fi|done|esac)$")
IMPORT_LINE = re.compile(r"^(?:import\b|from\s+\S+\s+import\b|use\s|using\s|#\s*include\b|#import\b|require\b"
                         r"|require_relative\b|package\s|@import\b|extern\s+crate\b|mod\s+\w+\s*;|"
                         r"(?:const|let|var)\s+[\w{},\s]+=\s*require\()")


def line_sequence(doc: Doc) -> Sequence:
    items, at = [], []
    for n, raw in enumerate(doc.lines, 1):
        line = raw.strip()
        if TRIVIAL_LINE.match(line) or IMPORT_LINE.match(line):
            continue
        items.append(line)
        at.append(n)
    return Sequence(items, at)


DATA_SEPARATORS = frozenset({",", ";", ":", "=", "(", ")", "[", "]", "{", "}", "=>", "-"})
KEY_MARKS = frozenset({":", "=", "=>"})
CALL_MARKS = frozenset({"(", "{"})
LITERAL_WORDS = frozenset({"true", "false", "null", "none", "nil", "undefined"})
TRIVIAL_VALUES = frozenset({"s:", "n:0", "n:1", "n:-1", "w:true", "w:false", "w:null", "w:none", "w:nil",
                            "w:undefined"})
YAML_KEY = re.compile(r"""^(?:"[^"]*"|'[^']*'|[^'":\[{][^:]*?)\s*:(?:\s+(.*))?$""")
YAML_NUMBER = re.compile(r"^-?\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?$")


def _number(text: str) -> str:
    return "n:" + text.replace("_", "").lower()


def _scalar(text: str) -> str:
    text = text.strip()
    if len(text) >= 2 and text[0] == text[-1] and text[0] in "\"'":
        return "s:" + text[1:-1]
    if YAML_NUMBER.match(text):
        return _number(text)
    if text.lower() in LITERAL_WORDS:
        return "w:" + text.lower()
    return "s:" + text


def _yaml_values(line: str) -> list[str]:
    body = re.sub(r"(^|\s)#.*$", "", line).strip()
    while body.startswith("- ") or body == "-":
        body = body[2:].strip()
    m = YAML_KEY.match(body)
    value = (m.group(1) or "") if m else body
    if value in ("", "|", ">", "|-", ">-", "---"):
        return []
    if value[0] in "[{" and value[-1] in "]}":
        return [_scalar(p.split(":", 1)[-1]) for p in value[1:-1].split(",") if p.strip()]
    return [_scalar(value)]


def yaml_runs(doc: Doc) -> list[list[tuple[str, int]]]:
    return [[(v, n) for n, line in enumerate(doc.lines, 1) for v in _yaml_values(line)]]


def _token_value(tok: Token, nxt: str, data_file: bool) -> str | None:
    if tok.kind in ("str", "num"):
        if nxt in KEY_MARKS:
            return ""
        return _number(tok.text) if tok.kind == "num" else "s:" + tok.text.strip("\"'`")
    if tok.kind == "id":
        if tok.text.lower() in LITERAL_WORDS:
            return "w:" + tok.text.lower()
        if data_file or nxt in KEY_MARKS or nxt in CALL_MARKS:
            return ""
        return None
    return "" if tok.text in DATA_SEPARATORS else None


def token_runs(doc: Doc) -> list[list[tuple[str, int]]]:
    toks = doc.tokens
    runs: list[list[tuple[str, int]]] = [[]]
    data_file = doc.kind == "data"
    for i, tok in enumerate(toks):
        nxt = toks[i + 1].text if i + 1 < len(toks) else ""
        value = _token_value(tok, nxt, data_file)
        if value is None:
            if runs[-1]:
                runs.append([])
        elif value:
            runs[-1].append((value, tok.line))
    return runs


def data_sequences(doc: Doc) -> list[Sequence]:
    if doc.kind == "prose":
        return []
    runs = yaml_runs(doc) if doc.lang == "yaml" else token_runs(doc)
    out = []
    for run in runs:
        kept = [(v, n) for v, n in run if v not in TRIVIAL_VALUES]
        if kept:
            out.append(Sequence([v for v, _ in kept], [n for _, n in kept]))
    return out


def normalized_sequence(doc: Doc) -> Sequence:
    if doc.kind == "prose":
        items, at = [], []
        for n, line in enumerate(doc.lines, 1):
            seq = overlap.words(line)
            items += seq
            at += [n] * len(seq)
        return Sequence(items, at)
    keep = KEYWORD_SETS.get(doc.lang, frozenset())
    keep_all = doc.lang in KEEP_ALL_NAMES
    items = []
    for tok in doc.tokens:
        if tok.kind == "id" and not keep_all and tok.text not in keep:
            items.append("I")
        elif tok.kind in ("str", "num"):
            items.append("S" if tok.kind == "str" else "N")
        else:
            items.append(tok.text)
    return Sequence(items, [tok.line for tok in doc.tokens])


class SimilarityIndex:
    def __init__(self, n: int, floor: int):
        self.index = WindowIndex(n)
        self.floor = floor
        self.refs: list[int] = []

    def add(self, seq: Sequence) -> None:
        if len(seq.items) >= self.floor:
            ref = self.index.add([seq])
            self.refs.append(ref)

    def over(self, seq: Sequence, limit: float) -> list[tuple[int, int]]:
        if len(seq.items) < self.floor:
            return []
        keys = {key for _, key in windows(seq, self.index.n)}
        shared: dict[int, int] = {}
        for key in keys:
            for ref in self.index.postings.get(key, ()):
                shared[ref] = shared.get(ref, 0) + 1
        failing = {ref for ref, s in shared.items() if s / (len(keys) + self.index.sizes[ref] - s) > limit}
        if not failing:
            return []
        hit = [i for i, key in windows(seq, self.index.n) if failing & self.index.postings.get(key, set())]
        return merge([(seq.lines[i], seq.lines[i + self.index.n - 1]) for i in hit])


NGRAMS = {"prose": ("prose", "CT-NGRAM-PROSE"), "word": ("word", "CT-NGRAM-WORD"), "code": ("code", "CT-NGRAM-TOKEN")}


def gram_sequence(doc: Doc, kind: str) -> Sequence:
    split = overlap.tokens if kind == "code" else overlap.words
    items, at = [], []
    for n, line in enumerate(doc.lines, 1):
        seq = split("\n" + line + "\n")
        items += seq
        at += [n] * len(seq)
    return Sequence(items, at)


class NgramIndex:
    def __init__(self, kind: str):
        self.kind = kind
        self.n = overlap.KINDS[kind][1]
        self.postings: dict[str, set[int]] = {}
        self.count = 0

    def add(self, doc: Doc) -> None:
        seq = gram_sequence(doc, self.kind)
        for g in set(overlap.grams(seq.items, self.n)):
            self.postings.setdefault(g, set()).add(self.count)
        self.count += 1

    def spans(self, doc: Doc) -> list[tuple[int, int]]:
        seq = gram_sequence(doc, self.kind)
        runs: dict[int, list[int]] = {}
        found = []
        for i, g in enumerate(overlap.grams(seq.items, self.n)):
            for ref in self.postings.get(g, ()):
                r = runs.get(ref)
                if r and r[1] == i - 1:
                    r[1] = i
                    continue
                if r:
                    found.append((r[0], r[1]))
                runs[ref] = [i, i]
        found += [(a, b) for a, b in runs.values()]
        common_kind = "code" if self.kind == "code" else "word"
        keep = [(a, b) for a, b in set(found)
                if not overlap.is_common(" ".join(seq.items[a:b + self.n]), common_kind)]
        return merge([(seq.lines[a], seq.lines[b + self.n - 1]) for a, b in keep])


class Index:
    def __init__(self, references: list[tuple[str, str]], limits: Limits):
        self.limits = limits
        self.ngrams = {kind: NgramIndex(kind) for kind in NGRAMS}
        self.similar = {"code": SimilarityIndex(CODE_SHINGLE, limits.min_tokens),
                        "prose": SimilarityIndex(PROSE_SHINGLE, limits.min_tokens)}
        self.lines = WindowIndex(limits.line_run)
        self.data = WindowIndex(limits.data_run)
        self.count = 0
        for name, text in references:
            self._add(Doc(name, text))

    def _add(self, doc: Doc) -> None:
        self.count += 1
        self.ngrams["prose"].add(doc)
        self.ngrams["word"].add(doc)
        if doc.kind == "code":
            self.ngrams["code"].add(doc)
        if doc.kind in self.similar:
            self.similar[doc.kind].add(normalized_sequence(doc))
        self.lines.add([line_sequence(doc)])
        self.data.add(data_sequences(doc))

    def check(self, outputs: list[tuple[str, str]]) -> list[Finding]:
        found: set[Finding] = set()
        for name, text in outputs:
            found.update(self._file(Doc(name, text)))
        return sorted(found)

    def _file(self, doc: Doc) -> list[Finding]:
        out = []

        def add(spans: list[tuple[int, int]], kind: str, rule: str) -> None:
            out.extend(Finding(doc.name, a, b, kind, rule) for a, b in spans)

        for kind in (("word", "code") if doc.kind == "code" else ("prose",)):
            add(self.ngrams[kind].spans(doc), NGRAM_OVERLAP, NGRAMS[kind][1])
        if doc.kind == "code":
            add(self.similar["code"].over(normalized_sequence(doc), self.limits.code_similarity),
                NORMALIZED, "CT-NORM-CODE")
        if doc.kind == "prose":
            add(self.similar["prose"].over(normalized_sequence(doc), self.limits.prose_similarity),
                NORMALIZED, "CT-NORM-PROSE")
        add(self.lines.spans(line_sequence(doc)), LINE_RUN, "CT-LINE-RUN")
        for seq in data_sequences(doc):
            add(self.data.spans(seq), DATA_RUN, "CT-DATA-RUN")
        return out
