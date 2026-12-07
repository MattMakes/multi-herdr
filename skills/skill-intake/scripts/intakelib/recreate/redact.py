from __future__ import annotations

import base64
import json
import re
import urllib.parse
from collections import Counter
from dataclasses import dataclass, field

from ..task import TaskError

MIN_SECRET = 4
SECRETS_LIMIT = 1 << 20
KIND_ORDER = ("secret", "private-key", "header", "userinfo", "token")
SUPPRESSED_KIND = "suppressed"
SUPPRESSED_TEXT = b"[REDACTED:suppressed] redaction would reconstruct a declared secret\n"
SUPPRESSED_JSON = {"suppressed": "[REDACTED:suppressed] redaction would reconstruct a declared secret"}
HEADER_NAMES = ("proxy-authorization", "authorization", "set-cookie", "cookie")
CREDENTIAL_KEYS = frozenset((*HEADER_NAMES, "cookies"))
KEY_WORDS = r"(?:password|passwd|secret|token|api[_-]?key|access[_-]?key|session[_-]?id|auth|credentials?)"
SECRET_KEY = re.compile(KEY_WORDS + r"$", re.I)
URLSAFE = bytes.maketrans(b"+/", b"-_")

HEADER = re.compile(
    rb"\b(?:proxy-authorization|authorization|set-cookie|cookie)[\"']?[ \t]*[:=][ \t]*[\"']?([^\r\n\"']+)", re.I)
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
PATTERNS = (("header", (HEADER,)), ("userinfo", (USERINFO,)), ("private-key", (PRIVATE_KEY,)), ("token", TOKENS))


class RedactError(TaskError):
    pass


@dataclass
class Result:
    data: object
    kinds: Counter = field(default_factory=Counter)
    suppressed: bool = False


def marker(kind: str) -> str:
    return f"[REDACTED:{kind}]"


def _longest_first(form: bytes) -> tuple[int, bytes]:
    return -len(form), form


def _lower_escapes(text: str) -> str:
    head, *rest = text.split("%")
    return head + "".join("%" + part[:2].lower() + part[2:] for part in rest)


def _b64_core(raw: bytes, offset: int) -> bytes:
    encoded = base64.b64encode(b"\0" * offset + raw)
    return encoded[-(-offset * 8 // 6):(offset + len(raw)) * 8 // 6]


def _byte_forms(secret: str, raw: bytes) -> set[bytes]:
    return {raw, raw.hex().encode(), raw.hex().upper().encode(), secret.encode("utf-16-le"),
            secret.encode("utf-16-be")}


def _escaped_forms(secret: str) -> set[bytes]:
    escaped = json.dumps(secret)[1:-1]
    return {escaped.encode(), escaped.replace("/", "\\/").encode(),
            json.dumps(secret, ensure_ascii=False)[1:-1].encode("utf-8")}


def _quoted_forms(secret: str) -> set[bytes]:
    quoted = (urllib.parse.quote(secret, safe=""), urllib.parse.quote(secret), urllib.parse.quote_plus(secret))
    return {q.encode() for q in quoted} | {_lower_escapes(q).encode() for q in quoted}


def _b64_forms(raw: bytes) -> set[bytes]:
    cores = [c for c in (_b64_core(raw, offset) for offset in range(3)) if len(c) >= MIN_SECRET]
    whole = {base64.b64encode(raw), base64.urlsafe_b64encode(raw)}
    return whole | set(cores) | {c.translate(URLSAFE) for c in cores}


def spellings(secret: str) -> list[bytes]:
    raw = secret.encode("utf-8")
    forms = _byte_forms(secret, raw) | _escaped_forms(secret) | _quoted_forms(secret) | _b64_forms(raw)
    return sorted(forms, key=_longest_first)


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
    except ValueError as e:
        raise RedactError(f"the secrets file is not UTF-8 lines or a JSON list: {e}") from e
    short = [v for v in values if len(v) < MIN_SECRET]
    if short:
        raise RedactError(f"{len(short)} declared secret(s) are shorter than {MIN_SECRET} characters")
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
    starts = [0] + [end for _, end, _ in spans]
    pieces = [data[at:start] + marker(kind).encode() for at, (start, _, kind) in zip(starts, spans)]
    return b"".join(pieces) + data[starts[-1]:]


def _occurrences(data: bytes, form: bytes) -> list[tuple[int, int, str]]:
    spans = []
    at = data.find(form)
    while at >= 0:
        spans.append((at, at + len(form), "secret"))
        at = data.find(form, at + 1)
    return spans


def _matches(data: bytes, kind: str, pattern: re.Pattern) -> list[tuple[int, int, str]]:
    group = 1 if pattern.groups else 0
    found = ((m.start(group), m.end(group)) for m in pattern.finditer(data))
    return [(start, end, kind) for start, end in found if end > start]


def _patterns(data: bytes) -> list[tuple[int, int, str]]:
    return [span for kind, group in PATTERNS for pattern in group for span in _matches(data, kind, pattern)]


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


class Redactor:
    def __init__(self, declared: list[str]) -> None:
        self.forms = sorted({f for secret in declared for f in spellings(secret)}, key=_longest_first)

    def _declared(self, data: bytes) -> list[tuple[int, int, str]]:
        return [span for form in self.forms for span in _occurrences(data, form)]

    def reconstructs(self, data: bytes) -> bool:
        return any(form in data for form in self.forms)

    def apply(self, data: bytes, kinds: Counter) -> bytes:
        spans = _merge(self._declared(data) + _patterns(data))
        kinds.update(kind for _, _, kind in spans)
        return _splice(data, spans)

    def text(self, data: bytes) -> Result:
        result = Result(None)
        result.data = self.apply(data, result.kinds)
        if self.reconstructs(result.data):
            result.data, result.suppressed = SUPPRESSED_TEXT, True
            result.kinds[SUPPRESSED_KIND] += 1
        return result

    def _string(self, value: str, kinds: Counter) -> str:
        return self.apply(value.encode("utf-8", "surrogatepass"), kinds).decode("utf-8", "replace")

    def _mask_leaf(self, value, kind: str, kinds: Counter):
        if not _maskable(value):
            return value
        kinds[kind] += 1
        return marker(kind)

    def _mask(self, value, kind: str, kinds: Counter):
        if isinstance(value, dict):
            return {self._string(k, kinds): self._mask(v, kind, kinds) for k, v in value.items()}
        if isinstance(value, list):
            return [self._mask(v, kind, kinds) for v in value]
        return self._mask_leaf(value, kind, kinds)

    def _member(self, key: str, value, pair: str | None, kinds: Counter):
        kind = pair if pair and key == "value" else _key_kind(key)
        return self._mask(value, kind, kinds) if kind else self._walk(value, kinds)

    def _walk_dict(self, value: dict, kinds: Counter) -> dict:
        pair = _pair_kind(value)
        return {self._string(k, kinds): self._member(k, v, pair, kinds) for k, v in value.items()}

    def _walk(self, value, kinds: Counter):
        if isinstance(value, dict):
            return self._walk_dict(value, kinds)
        if isinstance(value, list):
            return [self._walk(v, kinds) for v in value]
        return self._string(value, kinds) if isinstance(value, str) else value

    def json(self, value) -> Result:
        result = Result(None)
        result.data = self._walk(value, result.kinds)
        if self.reconstructs(serialize(result.data)):
            result.data, result.suppressed = SUPPRESSED_JSON, True
            result.kinds[SUPPRESSED_KIND] += 1
        return result


def serialize(value) -> bytes:
    return (json.dumps(value, indent=2, ensure_ascii=True) + "\n").encode("ascii")


def _parsed(data: bytes, fmt: str) -> list:
    if fmt == "text":
        return []
    try:
        return [json.loads(data)]
    except ValueError as e:
        if fmt == "json":
            raise RedactError(f"the input is not JSON: {e}") from e
        return []


def artifact(data: bytes, fmt: str, declared: list[str]) -> tuple[bytes, str, Result]:
    redactor = Redactor(declared)
    parsed = _parsed(data, fmt)
    if parsed:
        result = redactor.json(parsed[0])
        return serialize(result.data), "json", result
    result = redactor.text(data)
    return result.data, "text", result
