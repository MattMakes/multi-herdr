from __future__ import annotations

import bisect
import re
from collections import defaultdict
from typing import NamedTuple

from . import standin

MAX_FILE_BYTES = 4 << 20
MAX_TOTAL_BYTES = 128 << 20
MAX_INVENTORY_BYTES = 64 << 20
MAX_CAPTURES = 16
MAX_SITES = 10000
MAX_MATCHES = 20
WINDOW = 600
PARAM = "{param}"
METHODS = frozenset(("GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"))
QUOTES = "'\"`"
OPENERS = "([{"
CLOSERS = ")]}"
MEDIA = ("image/", "font/", "audio/", "video/")
NO_CAPTURE = "No capture was given, so no recording can pair an endpoint: each endpoint is static_only."
SHAPES_UNKNOWN = ("Only the call shapes fetch, XMLHttpRequest open, <name>.<method>(url) and a config object "
                  "with url are found. A call of another shape is not listed.")

FETCH = re.compile(r"\bfetch\s*\(\s*")
OPEN = re.compile(r"\.open\s*\(\s*(['\"`])([A-Za-z]{3,7})\1\s*,\s*")
CLIENT = re.compile(r"(?<![\w$])[A-Za-z_$][\w$]*\s*\.\s*(get|head|post|put|patch|delete|options)\s*\(\s*")
CONFIG = re.compile(r"\b(?:axios|ajax|request)\s*\(\s*(?=\{)")
METHOD_KEY = re.compile(r"\bmethod\s*:\s*")
CONFIG_METHOD_KEY = re.compile(r"\b(?:method|type)\s*:\s*")
URL_KEY = re.compile(r"\burl\s*:\s*")
ABSOLUTE = re.compile(r"^(https?)://([^/{}]+)(.*)$", re.I)
PARAMS = re.compile(r"(?:\{param\})+")
SCHEME = re.compile(r"^https?://[^/]*", re.I)


class Literal(NamedTuple):
    text: str
    end: int


class Call(NamedTuple):
    shape: str
    start: int
    method: str | None
    url: Literal | None


def _brace_end(text: str, j: int) -> int | None:
    depth, limit = 0, min(len(text), j + WINDOW)
    for k in range(j, limit):
        depth += (text[k] == "{") - (text[k] == "}")
        if depth == 0:
            return k
    return None


def _template_part(text: str, j: int, quote: str) -> tuple[str, int] | None:
    if text[j] == "\\":
        return text[j + 1:j + 2], j + 2
    if quote == "`" and text.startswith("${", j):
        end = _brace_end(text, j + 1)
        return None if end is None else (PARAM, end + 1)
    if text[j] == "\n" and quote != "`":
        return None
    return text[j], j + 1


def _string(text: str, i: int) -> Literal | None:
    quote = text[i] if i < len(text) else ""
    if not quote or quote not in QUOTES:
        return None
    out, j = [], i + 1
    while j < len(text) and text[j] != quote:
        part = _template_part(text, j, quote)
        if part is None:
            return None
        out.append(part[0])
        j = part[1]
    return Literal("".join(out), j + 1) if j < len(text) else None


def literal(text: str, i: int) -> Literal | None:
    found = _string(text, i)
    if found is None:
        return None
    rest = text[found.end:found.end + 64].lstrip()
    return Literal(found.text + PARAM, found.end) if rest.startswith("+") else found


def _call_end(text: str, i: int) -> int:
    depth, limit = 0, min(len(text), i + WINDOW)
    for k in range(i, limit):
        depth += (text[k] in OPENERS) - (text[k] in CLOSERS)
        if depth < 0:
            return k
    return limit


def _keyed_method(text: str, start: int, key: re.Pattern, default: str | None) -> str | None:
    region = text[start:_call_end(text, start)]
    found = key.search(region)
    if not found:
        return default
    value = literal(region, found.end())
    method = value.text.upper() if value else None
    return method if method in METHODS else None


def _fetch(text: str, m: re.Match) -> Call:
    url = literal(text, m.end())
    after = url.end if url else m.end()
    return Call("fetch", m.start(), _keyed_method(text, after, METHOD_KEY, "GET"), url)


def _open(text: str, m: re.Match) -> Call | None:
    method = m.group(2).upper()
    return Call("xhr", m.start(), method, literal(text, m.end())) if method in METHODS else None


def _url_shaped(value: Literal | None) -> bool:
    return value is not None and value.text.startswith(("/", "http://", "https://", PARAM))


def _client(text: str, m: re.Match) -> Call | None:
    url = literal(text, m.end())
    return Call("client", m.start(), m.group(1).upper(), url) if _url_shaped(url) else None


def _config(text: str, m: re.Match) -> Call:
    start = m.end() + 1
    region = text[start:_call_end(text, start)]
    key = URL_KEY.search(region)
    url = literal(region, key.end()) if key else None
    return Call("config", m.start(), _keyed_method(text, start, CONFIG_METHOD_KEY, "GET"), url)


SHAPES = ((FETCH, _fetch), (OPEN, _open), (CLIENT, _client), (CONFIG, _config))


def _calls(text: str) -> list[Call]:
    found = (read(text, m) for pattern, read in SHAPES for m in pattern.finditer(text))
    return sorted((c for c in found if c is not None), key=lambda c: c.start)


class Place(NamedTuple):
    base: str
    origin: str | None
    template: str


def place(raw: str) -> Place:
    url = PARAMS.sub(PARAM, re.split(r"[?#]", raw, maxsplit=1)[0])
    absolute = ABSOLUTE.match(url)
    if absolute:
        origin = f"{absolute.group(1).lower()}://{absolute.group(2).lower()}"
        return Place("origin", origin, absolute.group(3) or "/")
    if SCHEME.match(url):
        return Place("unknown", None, SCHEME.sub("", url, count=1))
    return Place("root" if url.startswith("/") else "unknown", None, url)


def _reason(call: Call) -> str | None:
    if call.url is None:
        return "url-not-literal"
    return "url-is-dynamic" if place(call.url.text).template in ("", PARAM) else None


class Site(NamedTuple):
    file: str
    source: str
    lines: list[int]

    def where(self, call: Call) -> dict:
        line = bisect.bisect_right(self.lines, call.start) + 1
        return {"file": self.file, "line": line, "shape": call.shape, "source": self.source}


def _site_row(site: Site, call: Call) -> dict:
    p = place(call.url.text)
    return {"method": call.method, "base": p.base, "origin": p.origin, "template": p.template,
            "site": site.where(call)}


def call_sites(text: str, file: str, source: str) -> tuple[list[dict], list[dict]]:
    site = Site(file, source, [i for i, ch in enumerate(text) if ch == "\n"])
    found, unresolved = [], []
    for call in _calls(text):
        reason = _reason(call)
        if reason:
            unresolved.append({**site.where(call), "reason": reason})
        else:
            found.append(_site_row(site, call))
    return found, unresolved


def _pattern(e: dict) -> re.Pattern:
    template = e["template"]
    loose = e["base"] == "unknown"
    body = template[len(PARAM):] if loose and template.startswith(PARAM) else template
    pieces = re.split(r"(\{param\})", body.lstrip("/") if loose else body)
    parts = ("[^/]+" if part == PARAM else re.escape(part) for part in pieces)
    return re.compile(("(?:.*/)?" if loose else "") + "".join(parts))


class Request(NamedTuple):
    capture: str
    seq: int
    method: str
    origin: str
    path: str
    mime: str | None


def _how(e: dict, r: Request) -> str | None:
    if e["method"] not in (None, r.method) or (e["base"] == "origin" and e["origin"] != r.origin):
        return None
    if e["base"] != "unknown" and PARAM not in e["template"] and e["template"] == r.path:
        return "exact"
    return "template" if e["regex"].fullmatch(r.path) else None


def _request(capture: str, row: dict) -> Request | None:
    url = standin.split_url(row.get("url"), standin.HTTP_SCHEMES)
    if url is None:
        return None
    return Request(capture, row["seq"], str(row.get("method", "")).upper(), url.origin, url.path, row.get("mime"))


def _excluded(r: Request) -> bool:
    mime = r.mime.lower() if isinstance(r.mime, str) else ""
    return standin.source_body(r.mime, r.path, None) or mime.startswith(MEDIA)


def _grouped(found: list[dict]) -> list[dict]:
    groups: dict[tuple, dict] = {}
    for f in found:
        key = (f["method"], f["base"], f["origin"], f["template"])
        entry = groups.setdefault(key, {k: f[k] for k in ("method", "base", "origin", "template")} | {"sites": []})
        entry["sites"].append(f["site"])
    return [{**e, "regex": _pattern(e), "matches": []} for e in groups.values()]


def _match_row(r: Request, how: str) -> dict:
    return {"capture": r.capture, "seq": r.seq, "method": r.method, "path": r.path, "how": how}


def _attach(groups: list[dict], r: Request) -> bool:
    hits = [(e, _how(e, r)) for e in groups]
    for e, how in hits:
        if how:
            e["matches"].append(_match_row(r, how))
    return any(how for _, how in hits)


def _endpoint(e: dict) -> dict:
    out = {k: e[k] for k in ("method", "base", "origin", "template")}
    sites = sorted(e["sites"], key=lambda s: (s["source"], s["file"], s["line"]))
    return {**out, "sites": sites, "status": "paired" if e["matches"] else "static_only",
            "match_count": len(e["matches"]), "matches": e["matches"][:MAX_MATCHES]}


def _recorded_only(left: list[Request]) -> list[dict]:
    groups: dict[tuple, list[Request]] = defaultdict(list)
    for r in left:
        groups[(r.method, r.origin, standin.template(r.path, frozenset()))].append(r)
    return [{"method": m, "origin": o, "template": t, "count": len(rs),
             "requests": [{"capture": r.capture, "seq": r.seq} for r in rs[:MAX_MATCHES]]}
            for (m, o, t), rs in sorted(groups.items())]


def _sort_key(e: dict) -> tuple:
    return e["template"], e["method"] or "", e["origin"] or "", e["base"]


def pair(found: list[dict], rows: list[tuple[str, dict]]) -> dict:
    groups = _grouped(found)
    requests = [r for r in (_request(c, row) for c, row in rows) if r is not None]
    left = [r for r in requests if not _attach(groups, r)]
    kept = [r for r in left if not _excluded(r)]
    return {"endpoints": sorted((_endpoint(e) for e in groups), key=_sort_key),
            "recorded_only": _recorded_only(kept), "recorded_excluded": len(left) - len(kept)}
