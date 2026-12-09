from __future__ import annotations

import base64
import bisect
import itertools
import json
import math
import re
from array import array
from collections import Counter
from dataclasses import dataclass, field

from ..task import TaskError

MIN_SECRET = 4
MAX_SECRETS = 64
SECRETS_LIMIT = 1 << 20
STEP_LIMIT = 1 << 20
WORK_LIMIT = 8 << 30
CALL_COST = 64
JSON_DEPTH = 128
NODE_LIMIT = 1 << 22
SERIAL_LIMIT = 256 << 20
LAYERS = 2
KIND_ORDER = ("secret", "private-key", "header", "userinfo", "token")
SUPPRESSED_KIND = "suppressed"
HEADER_NAMES = ("proxy-authorization", "authorization", "set-cookie", "cookie")
CREDENTIAL_KEYS = frozenset((*HEADER_NAMES, "cookies"))
KEY_WORDS = r"(?:password|passwd|secret|token|api[_-]?key|access[_-]?key|session[_-]?id|auth|credentials?)"
SECRET_KEY = re.compile(KEY_WORDS + r"$", re.I)
URLSAFE = bytes.maketrans(b"+/", b"-_")
NAMES = rb"(?:proxy-authorization|authorization|set-cookie|cookie)"
SEP = rb"[ \t]*[:=][ \t]*"


def _quoted_headers(q: bytes) -> tuple[re.Pattern, ...]:
    body = rb"((?:[^" + q + rb"\\\r\n]|\\.)*)"
    return (
        re.compile(q + NAMES + q + SEP + q + body, re.I),
        re.compile(q + NAMES + q + SEP + rb"([^\s\"',;}\]]+)", re.I),
        re.compile(q + NAMES + SEP + body, re.I),
    )


HEADERS = (re.compile(rb"(?<![\"'])\b" + NAMES + SEP + rb"([^\r\n]+)", re.I),
           *_quoted_headers(b'"'), *_quoted_headers(b"'"))
USERINFO = re.compile(rb"://([^\s/?#\"'<>]*)@")
PRIVATE_KEY = re.compile(rb"-----BEGIN[A-Z ]*PRIVATE KEY-----[\s\S]*?(?:-----END[A-Z ]*PRIVATE KEY-----|\Z)")
TOKENS = (
    re.compile(rb"\b(?:bearer|basic)[ \t]+([A-Za-z0-9._~+/=-]{8,})", re.I),
    re.compile(rb"\beyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]*"),
    re.compile(rb"\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{22,})"),
    re.compile(rb"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b"),
    re.compile(rb"\bxox[abeprs]-[A-Za-z0-9-]{10,}"),
    re.compile(rb"\bsk-[A-Za-z0-9_-]{20,}"),
    re.compile(rb"\bAIza[0-9A-Za-z_-]{35}"),
    re.compile(rb"\b[rsp]k_(?:live|test)_[0-9A-Za-z]{16,}"),
    re.compile(KEY_WORDS.encode() + rb"[\"']?[ \t]*[:=][ \t]*[\"']?([^\s\"'&,;}<>]+)", re.I),
)
PATTERNS = (("header", HEADERS), ("userinfo", (USERINFO,)), ("private-key", (PRIVATE_KEY,)), ("token", TOKENS))
PATTERN_COUNT = sum(len(group) for _, group in PATTERNS)
PERCENT = re.compile(rb"%[0-9A-Fa-f]{2}")
JSON_ESCAPE = re.compile(rb"\\u[dD][89abAB][0-9a-fA-F]{2}\\u[dD][c-fC-F][0-9a-fA-F]{2}|\\u[0-9a-fA-F]{4}"
                         rb"|\\[\"\\/bfnrt]")
JSON_STRING = re.compile(rb'"[^"\\]*(?:\\.[^"\\]*)*"', re.S)
EMPTY_CONTAINER = re.compile(rb"\[\s*\]|\{\s*\}")
JSON_SEPARATORS = (b"[", b"{", b",", b":")


class RedactError(TaskError):
    pass


@dataclass
class Result:
    data: object
    kinds: Counter = field(default_factory=Counter)
    suppressed: bool = False
    format: str = "text"
    encoded: bytes = b""


class Budget:
    def __init__(self) -> None:
        self.steps = 0
        self.work = 0

    def step(self) -> None:
        self.steps += 1
        if self.steps > STEP_LIMIT:
            raise RedactError(f"redaction needs more than {STEP_LIMIT} matches and escapes; nothing was written")

    def scan(self, size: int, needles: int) -> None:
        self.work += (size + CALL_COST) * needles
        if self.work > WORK_LIMIT:
            raise RedactError(f"redaction needs more than {WORK_LIMIT} bytes of scan work; nothing was written")


@dataclass
class Pass:
    kinds: Counter
    budget: Budget


class View:
    def __init__(self, data: bytes, parent: View | None = None) -> None:
        self.data = data
        self.parent = parent
        self.size = 0
        self.read = 0
        self.out_at = array("q")
        self.out_end = array("q")
        self.src_at = array("q")
        self.src_end = array("q")

    def add(self, start: int, end: int, piece: bytes) -> None:
        self.size += start - self.read
        self.out_at.append(self.size)
        self.size += len(piece)
        self.out_end.append(self.size)
        self.src_at.append(start)
        self.src_end.append(end)
        self.read = end

    def _escape(self, i: int) -> int:
        return bisect.bisect_right(self.out_at, i) - 1

    def _plain(self, k: int, i: int) -> int:
        return i if k < 0 else self.src_end[k] + i - self.out_end[k]

    def _inside(self, k: int, i: int) -> bool:
        return k >= 0 and i < self.out_end[k]

    def first(self, i: int) -> int:
        k = self._escape(i)
        return self.src_at[k] if self._inside(k, i) else self._plain(k, i)

    def last(self, i: int) -> int:
        k = self._escape(i)
        return self.src_end[k] if self._inside(k, i) else self._plain(k, i) + 1

    def span(self, start: int, end: int, kind: str) -> tuple[int, int, str]:
        first, last = self.first(start), self.last(end - 1)
        return (first, last, kind) if self.parent is None else self.parent.span(first, last, kind)


def _percent_byte(escape: bytes) -> bytes:
    return bytes((int(escape[1:], 16),))


def _json_char(escape: bytes) -> bytes:
    return json.loads(b'"' + escape + b'"').encode("utf-8", "surrogatepass")


def _counted(items, budget: Budget):
    for item in items:
        budget.step()
        yield item


def _escape(m: re.Match, decode) -> tuple[int, int, bytes]:
    return m.start(), m.end(), decode(m.group())


def _decoded_piece(data: bytes, at: int, escape: tuple[int, int, bytes]) -> bytes:
    return data[at:escape[0]] + escape[2]


def _joined(data: bytes, escapes: list[tuple[int, int, bytes]]) -> bytes:
    ends = [0] + [escape[1] for escape in escapes]
    return b"".join(_decoded_piece(data, at, escape) for at, escape in zip(ends, escapes)) + data[ends[-1]:]


def _rebuilt(parent: View, escapes: list[tuple[int, int, bytes]]) -> View:
    view = View(_joined(parent.data, escapes), parent)
    for escape in escapes:
        view.add(*escape)
    return view


def _decoded(parent: View, pattern: re.Pattern, decode, budget: Budget) -> View | None:
    escapes = [_escape(m, decode) for m in _counted(pattern.finditer(parent.data), budget)]
    return _rebuilt(parent, escapes) if escapes else None


DECODERS = ((PERCENT, _percent_byte), (JSON_ESCAPE, _json_char))


def _layers(view: View, budget: Budget, depth: int):
    yield view
    children = (_decoded(view, pattern, decode, budget) for pattern, decode in DECODERS) if depth else ()
    for child in children:
        if child is not None:
            yield from _layers(child, budget, depth - 1)


def _views(data: bytes, budget: Budget, needles: int):
    for view in _layers(View(data), budget, LAYERS):
        budget.scan(len(view.data), needles)
        yield view


def marker(kind: str) -> str:
    return f"[REDACTED:{kind}]"


def _longest_first(form: bytes) -> tuple[int, bytes]:
    return -len(form), form


def _b64_core(raw: bytes, offset: int) -> bytes:
    encoded = base64.b64encode(b"\0" * offset + raw)
    return encoded[-(-offset * 8 // 6):(offset + len(raw)) * 8 // 6]


def _byte_forms(secret: str, raw: bytes) -> set[bytes]:
    forms = {raw, secret.encode("utf-16-le"), secret.encode("utf-16-be")}
    return forms | {secret.replace(" ", "+").encode("utf-8")}


def _b64_forms(raw: bytes) -> set[bytes]:
    cores = [c for c in (_b64_core(raw, offset) for offset in range(3)) if len(c) >= MIN_SECRET]
    whole = {base64.b64encode(raw), base64.urlsafe_b64encode(raw)}
    return whole | set(cores) | {c.translate(URLSAFE) for c in cores}


def spellings(secret: str) -> list[bytes]:
    raw = secret.encode("utf-8")
    return sorted(_byte_forms(secret, raw) | _b64_forms(raw), key=_longest_first)


def _encodable(value: str) -> bool:
    try:
        value.encode("utf-8")
    except UnicodeEncodeError:
        return False
    return True


def _too_short(values: list[str]) -> str | None:
    short = sum(len(v) < MIN_SECRET for v in values)
    return f"{short} declared secret(s) are shorter than {MIN_SECRET} characters" if short else None


def _too_many(values: list[str]) -> str | None:
    if len(set(values)) > MAX_SECRETS:
        return f"more than {MAX_SECRETS} declared secrets; split the run or the artifact"
    return None


def _not_text(values: list[str]) -> str | None:
    return None if all(_encodable(v) for v in values) else "a declared secret is not valid Unicode text"


SECRET_RULES = (_too_short, _too_many, _not_text)


def check_secrets(values: list[str]) -> None:
    problem = next((text for text in (rule(values) for rule in SECRET_RULES) if text), None)
    if problem:
        raise RedactError(problem)


def _parse_secrets(text: str) -> list:
    if not text.lstrip().startswith("["):
        return [line for line in text.splitlines() if line]
    values = json.loads(text)
    if not isinstance(values, list) or not all(isinstance(v, str) for v in values):
        raise RedactError("a JSON secrets file must be a list of strings")
    return values


def load_secrets(data: bytes) -> list[str]:
    if len(data) > SECRETS_LIMIT:
        raise RedactError(f"the secrets file is larger than {SECRETS_LIMIT} bytes")
    try:
        values = _parse_secrets(data.decode("utf-8"))
    except (ValueError, RecursionError) as e:
        raise RedactError(f"the secrets file is not UTF-8 lines or a JSON list: {e}") from e
    check_secrets(values)
    return sorted(set(values))


def load_secrets_file(path: str | None) -> list[str]:
    if path is None:
        return []
    try:
        with open(path, "rb") as f:
            data = f.read(SECRETS_LIMIT + 1)
    except OSError as e:
        raise RedactError(f"cannot read the secrets file: {e.strerror}") from e
    return load_secrets(data)


def _span_order(span: tuple[int, int, str]) -> tuple[int, int, int]:
    return span[0], -span[1], KIND_ORDER.index(span[2])


def _join(held: tuple[int, int, str], span: tuple[int, int, str]) -> tuple[int, int, str]:
    return held[0], max(held[1], span[1]), min(held[2], span[2], key=KIND_ORDER.index)


def _merge(spans: list[tuple[int, int, str]]) -> list[tuple[int, int, str]]:
    merged: list[tuple[int, int, str]] = []
    for span in sorted(spans, key=_span_order):
        if merged and span[0] <= merged[-1][1]:
            merged[-1] = _join(merged[-1], span)
        else:
            merged.append(span)
    return merged


def _splice(data: bytes, spans: list[tuple[int, int, str]]) -> bytes:
    ends = [0] + [span[1] for span in spans]
    pieces = [data[at:span[0]] + marker(span[2]).encode() for at, span in zip(ends, spans)]
    return b"".join(pieces) + data[ends[-1]:]


def _add_secret(spans: list[tuple[int, int, str]], at: int, end: int) -> None:
    if spans and at <= spans[-1][1]:
        spans[-1] = (spans[-1][0], end, "secret")
    else:
        spans.append((at, end, "secret"))


def _occurrences(data: bytes, form: bytes, budget: Budget) -> list[tuple[int, int, str]]:
    spans: list[tuple[int, int, str]] = []
    at = data.find(form)
    while at >= 0:
        budget.step()
        _add_secret(spans, at, at + len(form))
        at = data.find(form, at + 1)
    return spans


def _group_span(m: re.Match, kind: str) -> tuple[int, int, str]:
    group = 1 if m.re.groups else 0
    return m.start(group), m.end(group), kind


def _matches(data: bytes, kind: str, pattern: re.Pattern, budget: Budget) -> list[tuple[int, int, str]]:
    spans = [_group_span(m, kind) for m in _counted(pattern.finditer(data), budget)]
    return [span for span in spans if span[1] > span[0]]


def _patterns(data: bytes, budget: Budget) -> list[tuple[int, int, str]]:
    return [span for kind, group in PATTERNS for pattern in group for span in _matches(data, kind, pattern, budget)]


def _maskable(value) -> bool:
    return isinstance(value, (str, int, float)) and not isinstance(value, bool)


def _pair_kind(value: dict) -> str | None:
    name = value.get("name")
    if "value" not in value or not isinstance(name, str):
        return None
    if name.lower() in CREDENTIAL_KEYS:
        return "header"
    return "token" if SECRET_KEY.search(name) else None


def _key_kind(key: str) -> str | None:
    if key.lower() in CREDENTIAL_KEYS:
        return "header"
    return "token" if SECRET_KEY.search(key) else None


@dataclass
class Keys:
    taken: set
    out: dict = field(default_factory=dict)
    after: dict = field(default_factory=dict)

    def free(self, key: str, budget: Budget) -> str:
        n, free = self.after.get(key, 2), key
        while free in self.taken:
            budget.step()
            free, n = f"{key}#{n}", n + 1
        self.after[key] = n
        self.taken.add(free)
        return free

    def put(self, key: str, new: str, value, budget: Budget) -> None:
        self.out[new if new == key else self.free(new, budget)] = value


def _children(value) -> list:
    if isinstance(value, dict):
        return list(value.values())
    return value if isinstance(value, list) else []


def _counted_nodes(nodes: int, more: int) -> int:
    nodes += more
    if nodes > NODE_LIMIT:
        raise RedactError(f"the JSON has more than {NODE_LIMIT} values")
    return nodes


def check_shape(value) -> None:
    stack, nodes = [(value, 1)], 1
    while stack:
        item, depth = stack.pop()
        if depth > JSON_DEPTH:
            raise RedactError(f"the JSON is nested deeper than {JSON_DEPTH} levels")
        children = _children(item)
        nodes = _counted_nodes(nodes, len(children) + (len(item) if isinstance(item, dict) else 0))
        stack.extend((child, depth + 1) for child in children if isinstance(child, (dict, list)))


def _suppress(result: Result, empty) -> Result:
    result.data, result.suppressed = empty, True
    result.kinds[SUPPRESSED_KIND] += 1
    return result


class Redactor:
    def __init__(self, declared: list[str]) -> None:
        check_secrets(declared)
        self.forms = sorted({f for secret in declared for f in spellings(secret)}, key=_longest_first)
        self.hexes = sorted({secret.encode("utf-8").hex().encode() for secret in declared}, key=_longest_first)
        self.needles = len(self.forms) + len(self.hexes)

    def _declared(self, data: bytes, budget: Budget) -> list[tuple[int, int, str]]:
        lowered = data.lower() if self.hexes else data
        pairs = [(data, form) for form in self.forms] + [(lowered, form) for form in self.hexes]
        return [span for text, form in pairs for span in _occurrences(text, form, budget)]

    def _found(self, data: bytes, budget: Budget) -> list[tuple[int, int, str]]:
        return self._declared(data, budget) + _patterns(data, budget)

    def _spans(self, data: bytes, budget: Budget) -> list[tuple[int, int, str]]:
        views = _views(data, budget, self.needles + PATTERN_COUNT)
        return [view.span(*span) for view in views for span in self._found(view.data, budget)]

    def reconstructs(self, data: bytes, budget: Budget) -> bool:
        views = _views(data, budget, self.needles)
        return any(self._declared(view.data, budget) for view in views)

    def apply(self, data: bytes, run: Pass) -> bytes:
        spans = _merge(self._spans(data, run.budget))
        run.kinds.update(kind for _, _, kind in spans)
        return _splice(data, spans)

    def text(self, data: bytes) -> Result:
        result, budget = Result(None), Budget()
        result.data = self.apply(data, Pass(result.kinds, budget))
        return _suppress(result, b"") if self.reconstructs(result.data, budget) else result

    def _string(self, value: str, run: Pass) -> str:
        return self.apply(value.encode("utf-8", "surrogatepass"), run).decode("utf-8", "replace")

    def _mask_leaf(self, value, kind: str, run: Pass):
        if not _maskable(value):
            return value
        run.kinds[kind] += 1
        return marker(kind)

    def _mask(self, value, kind: str, run: Pass):
        if isinstance(value, dict):
            return self._rekeyed(((k, self._mask(v, kind, run)) for k, v in value.items()), run)
        if isinstance(value, list):
            return [self._mask(v, kind, run) for v in value]
        return self._mask_leaf(value, kind, run)

    def _rekeyed(self, pairs, run: Pass) -> dict:
        items = [(key, self._string(key, run), value) for key, value in pairs]
        keys = Keys({new for key, new, _ in items if new == key})
        for item in items:
            keys.put(*item, run.budget)
        return keys.out

    def _member(self, key: str, value, pair: str | None, run: Pass):
        kind = pair if pair and key == "value" else _key_kind(key)
        return self._mask(value, kind, run) if kind else self._walk(value, run)

    def _walk_dict(self, value: dict, run: Pass) -> dict:
        pair = _pair_kind(value)
        return self._rekeyed(((k, self._member(k, v, pair, run)) for k, v in value.items()), run)

    def _walk(self, value, run: Pass):
        if isinstance(value, dict):
            return self._walk_dict(value, run)
        if isinstance(value, list):
            return [self._walk(v, run) for v in value]
        return self._string(value, run) if isinstance(value, str) else value

    def json(self, value) -> Result:
        check_shape(value)
        result, budget = Result(None), Budget()
        result.data = self._walk(value, Pass(result.kinds, budget))
        result.encoded = serialize(result.data)
        if self.reconstructs(result.encoded, budget):
            result.encoded = b""
            return _suppress(result, None)
        return result


def _bounded(chunks) -> list[str]:
    parts, size = [], 0
    for chunk in chunks:
        size += len(chunk)
        if size > SERIAL_LIMIT:
            raise RedactError(f"the redacted JSON is larger than {SERIAL_LIMIT} bytes; nothing was written")
        parts.append(chunk)
    return parts


def serialize(value) -> bytes:
    encoder = json.JSONEncoder(indent=2, ensure_ascii=True, allow_nan=False)
    try:
        parts = _bounded(itertools.chain(encoder.iterencode(value), ("\n",)))
    except ValueError as e:
        raise RedactError(f"the value has a number that standard JSON cannot hold: {e}") from e
    return "".join(parts).encode("ascii")


def _no_constant(name: str):
    raise ValueError(f"{name} is not standard JSON")


def _finite(text: str) -> float:
    value = float(text)
    if math.isinf(value):
        raise ValueError(f"{text} is outside the range of a JSON number here")
    return value


def _value_count(data: bytes) -> int:
    bare = JSON_STRING.sub(b'""', data)
    return 1 + sum(bare.count(token) for token in JSON_SEPARATORS) - len(EMPTY_CONTAINER.findall(bare))


def _decoded_json(data: bytes, strict: bool) -> list:
    try:
        return [json.loads(data, parse_constant=_no_constant, parse_float=_finite)]
    except json.JSONDecodeError as e:
        if strict:
            raise RedactError(f"the input is not standard JSON: {e}") from e
        return []
    except (ValueError, RecursionError) as e:
        raise RedactError(f"the input is JSON with a value outside standard JSON ({e}); nothing was written, "
                          "because a text redaction can miss credential values inside JSON") from e


def _json_value(data: bytes, strict: bool) -> list:
    if _value_count(data) > NODE_LIMIT:
        raise RedactError(f"the input has more than {NODE_LIMIT} JSON values; nothing was written")
    parsed = _decoded_json(data, strict)
    for value in parsed:
        check_shape(value)
    return parsed


def artifact(data: bytes, fmt: str, declared: list[str]) -> Result:
    redactor = Redactor(declared)
    parsed = [] if fmt == "text" else _json_value(data, fmt == "json")
    if not parsed:
        return redactor.text(data)
    result = redactor.json(parsed[0])
    result.data, result.format = result.encoded, "json"
    return result
