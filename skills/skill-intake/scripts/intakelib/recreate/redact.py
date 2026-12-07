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


class RedactError(TaskError):
    pass


@dataclass
class Result:
    data: object
    kinds: Counter = field(default_factory=Counter)
    suppressed: bool = False


def marker(kind: str) -> str:
    return f"[REDACTED:{kind}]"


def _lower_escapes(text: str) -> str:
    head, *rest = text.split("%")
    return head + "".join("%" + part[:2].lower() + part[2:] for part in rest)


def _b64_core(raw: bytes, offset: int) -> bytes:
    encoded = base64.b64encode(b"\0" * offset + raw)
    return encoded[-(-offset * 8 // 6):(offset + len(raw)) * 8 // 6]


def spellings(secret: str) -> list[bytes]:
    raw = secret.encode("utf-8")
    forms = {raw, raw.hex().encode(), raw.hex().upper().encode(),
             secret.encode("utf-16-le"), secret.encode("utf-16-be"),
             base64.b64encode(raw), base64.urlsafe_b64encode(raw)}
    escaped = json.dumps(secret)[1:-1]
    forms |= {escaped.encode(), escaped.replace("/", "\\/").encode(),
              json.dumps(secret, ensure_ascii=False)[1:-1].encode("utf-8")}
    for quoted in (urllib.parse.quote(secret, safe=""), urllib.parse.quote(secret), urllib.parse.quote_plus(secret)):
        forms |= {quoted.encode(), _lower_escapes(quoted).encode()}
    for offset in range(3):
        core = _b64_core(raw, offset)
        if len(core) >= MIN_SECRET:
            forms |= {core, core.translate(URLSAFE)}
    return sorted(forms, key=lambda f: (-len(f), f))


def load_secrets(data: bytes) -> list[str]:
    if len(data) > SECRETS_LIMIT:
        raise RedactError(f"the secrets file is larger than {SECRETS_LIMIT} bytes")
    text = data.decode("utf-8")
    if text.lstrip().startswith("["):
        values = json.loads(text)
        if not isinstance(values, list) or not all(isinstance(v, str) for v in values):
            raise RedactError("a JSON secrets file must be a list of strings")
    else:
        values = [line for line in text.splitlines() if line]
    short = [v for v in values if len(v) < MIN_SECRET]
    if short:
        raise RedactError(f"{len(short)} declared secret(s) are shorter than {MIN_SECRET} characters")
    return sorted(set(values))


def _merge(spans: list[tuple[int, int, str]]) -> list[tuple[int, int, str]]:
    rank = KIND_ORDER.index
    merged: list[tuple[int, int, str]] = []
    for start, end, kind in sorted(spans, key=lambda s: (s[0], -s[1], rank(s[2]))):
        if merged and start <= merged[-1][1]:
            first, last, held = merged[-1]
            merged[-1] = (first, max(last, end), min(held, kind, key=rank))
        else:
            merged.append((start, end, kind))
    return merged


class Redactor:
    def __init__(self, declared: list[str]) -> None:
        self.forms = sorted({f for secret in declared for f in spellings(secret)}, key=lambda f: (-len(f), f))

    def _declared(self, data: bytes) -> list[tuple[int, int, str]]:
        spans = []
        for form in self.forms:
            at = data.find(form)
            while at >= 0:
                spans.append((at, at + len(form), "secret"))
                at = data.find(form, at + 1)
        return spans

    def _patterns(self, data: bytes) -> list[tuple[int, int, str]]:
        spans = []
        for kind, patterns in (("header", (HEADER,)), ("userinfo", (USERINFO,)),
                               ("private-key", (PRIVATE_KEY,)), ("token", TOKENS)):
            for pattern in patterns:
                for m in pattern.finditer(data):
                    group = 1 if m.re.groups else 0
                    if m.end(group) > m.start(group):
                        spans.append((m.start(group), m.end(group), kind))
        return spans

    def reconstructs(self, data: bytes) -> bool:
        return any(form in data for form in self.forms)

    def apply(self, data: bytes, kinds: Counter) -> bytes:
        out, at = [], 0
        for start, end, kind in _merge(self._declared(data) + self._patterns(data)):
            out += [data[at:start], marker(kind).encode()]
            kinds[kind] += 1
            at = end
        out.append(data[at:])
        return b"".join(out)

    def text(self, data: bytes) -> Result:
        result = Result(None)
        result.data = self.apply(data, result.kinds)
        if self.reconstructs(result.data):
            result.data, result.suppressed = SUPPRESSED_TEXT, True
            result.kinds[SUPPRESSED_KIND] += 1
        return result

    def _string(self, value: str, kinds: Counter) -> str:
        return self.apply(value.encode("utf-8", "surrogatepass"), kinds).decode("utf-8", "replace")

    def _mask(self, value, kind: str, kinds: Counter):
        if isinstance(value, dict):
            return {self._string(k, kinds): self._mask(v, kind, kinds) for k, v in value.items()}
        if isinstance(value, list):
            return [self._mask(v, kind, kinds) for v in value]
        if isinstance(value, (str, int, float)) and not isinstance(value, bool):
            kinds[kind] += 1
            return marker(kind)
        return value

    def _pair_kind(self, value: dict) -> str | None:
        name = value.get("name")
        if "value" not in value or not isinstance(name, str):
            return None
        if name.lower() in CREDENTIAL_KEYS:
            return "header"
        return "token" if SECRET_KEY.search(name) else None

    def _entry(self, key: str, value, kinds: Counter):
        if key.lower() in CREDENTIAL_KEYS:
            return self._mask(value, "header", kinds)
        if SECRET_KEY.search(key):
            return self._mask(value, "token", kinds)
        return self._walk(value, kinds)

    def _walk(self, value, kinds: Counter):
        if isinstance(value, dict):
            pair = self._pair_kind(value)
            return {self._string(k, kinds): (self._mask(v, pair, kinds) if pair and k == "value"
                                             else self._entry(k, v, kinds))
                    for k, v in value.items()}
        if isinstance(value, list):
            return [self._walk(v, kinds) for v in value]
        if isinstance(value, str):
            return self._string(value, kinds)
        return value

    def json(self, value) -> Result:
        result = Result(None)
        result.data = self._walk(value, result.kinds)
        if self.reconstructs(serialize(result.data)):
            result.data, result.suppressed = SUPPRESSED_JSON, True
            result.kinds[SUPPRESSED_KIND] += 1
        return result


def serialize(value) -> bytes:
    return (json.dumps(value, indent=2, ensure_ascii=True) + "\n").encode("ascii")


def artifact(data: bytes, fmt: str, declared: list[str]) -> tuple[bytes, str, Result]:
    redactor = Redactor(declared)
    if fmt in ("json", "auto"):
        try:
            parsed = json.loads(data)
        except ValueError as e:
            if fmt == "json":
                raise RedactError(f"the input is not JSON: {e}") from e
        else:
            result = redactor.json(parsed)
            return serialize(result.data), "json", result
    result = redactor.text(data)
    return result.data, "text", result
