from __future__ import annotations

import bisect
import re
from collections import Counter, defaultdict
from typing import Callable, NamedTuple

from . import capabilities

MAX_PATTERN = 512
WINDOW = 200
AUTHOR = "recreate routes"
WRITES = frozenset(("POST", "PUT", "PATCH", "DELETE"))
ANY_METHOD = frozenset(("USE", "ALL", "ROUTE", "HANDLE", "HANDLEFUNC", "REQUEST"))
LOWER = {"declared": "derived", "derived": "guessed", "guessed": "guessed"}
HINT_WORDS = ("static", "redirect")
Q = r"(?P<q>['\"`])"
DQ = r"(?P<q>\")"
V_ABS = r"(?P<v>/[^'\"`\s\\<>]{0,%d})(?P=q)" % (MAX_PATTERN - 1)
V_ANY = r"(?P<v>[^'\"`\s\\<>]{0,%d})(?P=q)" % MAX_PATTERN
SERVER_RECEIVERS = "app|router|server|fastify|route|routes|r|e|g|mux|engine|bp|blueprint|hono"
SERVER_METHODS = "get|post|put|patch|delete|options|head|all|use|route|GET|POST|PUT|PATCH|DELETE|Handle|HandleFunc"
ROUTER_HINT = re.compile(r"\b(?:routes|Router|createRouter|createBrowserRouter|RouterModule)\b")
TEMPLATE = re.compile(r"\$\{[^}]{0,200}\}")
SLASHES = re.compile(r"/{2,}")
SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")
CUT = re.compile(r"[?#]")
EXTENSION = re.compile(r"\.[A-Za-z0-9]{1,5}$")
VERSION = re.compile(r"^v[0-9]+$")
PARAM_STARTS = (":", "*", "[", "(")
SEGMENTS = (
    (re.compile(r"^\[\[\.\.\.(\w+)\]\]$"), r"*\1?"),
    (re.compile(r"^\[\.\.\.(\w+)\]$"), r"*\1"),
    (re.compile(r"^\[\[(\w+)\]\]$"), r":\1?"),
    (re.compile(r"^\[(\w+)\]$"), r":\1"),
)
FILE_RULES = (
    re.compile(r"(?:^|/)pages/(?P<rest>.+)\.(?:jsx?|tsx?|vue|mdx)$"),
    re.compile(r"(?:^|/)app/(?P<rest>(?:.+/)?)(?P<leaf>page|route)\.(?:jsx?|tsx?)$"),
    re.compile(r"(?:^|/)routes/(?P<rest>(?:.+/)?)\+(?P<leaf>page|server)\.(?:svelte|js|ts)$"),
)
API_LEAVES = frozenset(("route", "server"))


def _always(path: str, text: str) -> bool:
    return True


def _router_file(path: str, text: str) -> bool:
    return ROUTER_HINT.search(text) is not None


def _url_conf(path: str, text: str) -> bool:
    return path.endswith(".py") and "urlpatterns" in text


class Rule(NamedTuple):
    name: str
    regex: re.Pattern
    confidence: str
    default: str
    guessed: bool = False
    stated: str | None = None
    hints: bool = False
    gate: Callable[[str, str], bool] = _always


RULES = (
    Rule("route-table", re.compile(r"\bpath\s*:\s*" + Q + V_ANY), "declared", "page", hints=True, gate=_router_file),
    Rule("route-element", re.compile(r"<Route\b[^>]{0,500}?\bpath\s*=\s*\{?\s*" + Q + V_ANY), "declared", "page"),
    Rule("route-element", re.compile(r"<Redirect\b[^>]{0,500}?\bfrom\s*=\s*\{?\s*" + Q + V_ABS), "declared", "page",
         stated="redirect"),
    Rule("server", re.compile(r"\b(?:" + SERVER_RECEIVERS + r")\.(?P<m>" + SERVER_METHODS + r")\s*\(\s*" + Q + V_ABS),
         "declared", "unknown", hints=True),
    Rule("server", re.compile(r"\bhttp\.(?P<m>Handle|HandleFunc)\s*\(\s*" + Q + V_ABS), "declared", "unknown"),
    Rule("server", re.compile(r"@(?P<m>Get|Post|Put|Patch|Delete|Request)Mapping\s*\(\s*(?:(?:value|path)\s*=\s*)?"
                              + DQ + V_ABS), "declared", "unknown"),
    Rule("django", re.compile(r"(?<![\w.])path\s*\(\s*r?(?P<q>['\"])" + V_ANY), "declared", "unknown", gate=_url_conf),
    Rule("navigation", re.compile(r"\b(?P<k>navigate|navigateTo|navigateByUrl|push|goto|redirect|assign)\s*\(\s*"
                                  + Q + V_ABS), "guessed", "page", guessed=True),
    Rule("navigation", re.compile(r"\b(?:to|href|routerLink)\s*=\s*\{?\s*" + Q + V_ABS), "guessed", "page",
         guessed=True),
    Rule("navigation", re.compile(r"\blocation(?:\.href)?\s*=\s*" + Q + V_ABS), "guessed", "page", guessed=True),
    Rule("request", re.compile(r"(?:\bfetch|\baxios)\s*\(\s*" + Q + V_ABS), "guessed", "unknown", guessed=True),
    Rule("request", re.compile(r"(?:\baxios|\$http|\bthis\.http)\.(?P<m>get|post|put|patch|delete|head)\s*\(\s*"
                               + Q + V_ABS), "guessed", "unknown", guessed=True),
)


class Lines:
    def __init__(self, text: str):
        self.text = text
        self.breaks = [m.start() for m in re.finditer("\n", text)]

    def number(self, pos: int) -> int:
        return bisect.bisect_right(self.breaks, pos) + 1

    def around(self, start: int, end: int) -> str:
        n = bisect.bisect_right(self.breaks, start)
        first = self.breaks[n - 1] + 1 if n else 0
        last = self.breaks[n] if n < len(self.breaks) else len(self.text)
        return self.text[max(first, start - WINDOW):min(last, end + WINDOW)]


def tidy(pattern: str) -> str | None:
    pattern = SLASHES.sub("/", pattern).rstrip("/") or "/"
    return pattern if len(pattern) <= MAX_PATTERN else None


def _excluded(value: str) -> bool:
    return value.startswith(("//", ".")) or SCHEME.match(value) is not None


def _value(value: str, quote: str, confidence: str) -> tuple[str, str]:
    if quote == "`" and "${" in value:
        return TEMPLATE.sub(":param", value), LOWER[confidence]
    return value, confidence


def _rooted(value: str, confidence: str) -> tuple[str, str]:
    return (value, confidence) if value.startswith("/") else (f"/{value}", LOWER[confidence])


def normalize(value: str, quote: str, rule: Rule) -> tuple[str, str] | None:
    if _excluded(value):
        return None
    if rule.guessed:
        value = CUT.split(value, 1)[0]
    value, confidence = _rooted(*_value(value, quote, rule.confidence))
    pattern = tidy(value)
    return (pattern, confidence) if pattern else None


def _method(raw: str | None) -> str | None:
    if raw is None:
        return None
    upper = raw.upper()
    return None if upper in ANY_METHOD else upper


def _hint(rule: Rule, keyword: str | None, nearby: str) -> str | None:
    if rule.stated or keyword == "redirect":
        return rule.stated or "redirect"
    words = [w for w in HINT_WORDS if w in nearby] if rule.hints else []
    return words[0] if words else None


def _by_pattern(pattern: str) -> str | None:
    segments = pattern.split("/")
    if "api" in segments:
        return "api"
    return "static" if EXTENSION.search(segments[-1]) else None


def _default(rule: Rule, method: str | None) -> str:
    return "api" if rule.name == "server" and method in WRITES else rule.default


def classify(rule: Rule, pattern: str, method: str | None, hint: str | None) -> str:
    return hint or _by_pattern(pattern) or _default(rule, method)


def _source(origin: str, path: str, line: int | None) -> dict:
    return {"origin": origin, "path": path, "line": line}


def _row(pattern: str, method: str | None, kind: str, confidence: str, rule: str, source: dict) -> dict:
    return {"pattern": pattern, "method": method, "classification": kind, "confidence": confidence, "rule": rule,
            "source": source}


def _group_value(m: re.Match, name: str) -> str | None:
    return m.groupdict().get(name)


def _match_row(rule: Rule, m: re.Match, lines: Lines, where: tuple[str, str]) -> dict | None:
    found = normalize(m.group("v"), m.group("q"), rule)
    if found is None:
        return None
    pattern, confidence = found
    method = _method(_group_value(m, "m"))
    hint = _hint(rule, _group_value(m, "k"), lines.around(m.start(), m.end()))
    source = _source(*where, lines.number(m.start()))
    return _row(pattern, method, classify(rule, pattern, method, hint), confidence, rule.name, source)


def _rule_rows(rule: Rule, lines: Lines, where: tuple[str, str]) -> list[dict]:
    rows = (_match_row(rule, m, lines, where) for m in rule.regex.finditer(lines.text))
    return [r for r in rows if r]


def row_order(row: dict) -> tuple:
    src = row["source"]
    return (src["origin"], src["path"], src["line"] or 0, row["pattern"], row["rule"], row["method"] or "",
            row["classification"], row["confidence"])


def unique(rows: list[dict]) -> list[dict]:
    seen = {row_order(r): r for r in rows}
    return [seen[k] for k in sorted(seen)]


def scan(origin: str, path: str, text: str) -> list[dict]:
    lines = Lines(text)
    rules = [r for r in RULES if r.gate(path, text)]
    return unique([row for rule in rules for row in _rule_rows(rule, lines, (origin, path))])


def _segment(part: str) -> str:
    for regex, repl in SEGMENTS:
        if regex.match(part):
            return regex.sub(repl, part)
    return part


def _kept(part: str) -> bool:
    return not (part.startswith("(") and part.endswith(")")) and not part.startswith("@") and part != "index"


def _file_pattern(rest: str) -> str | None:
    parts = [p for p in rest.split("/") if p]
    if any(p.startswith("_") for p in parts):
        return None
    return tidy("/" + "/".join(_segment(p) for p in parts if _kept(p)))


def _file_match(path: str) -> re.Match | None:
    return next((m for m in (rule.search(path) for rule in FILE_RULES) if m), None)


def file_route(path: str) -> dict | None:
    m = _file_match(path)
    pattern = _file_pattern(m.group("rest")) if m else None
    if pattern is None:
        return None
    hint = "api" if _group_value(m, "leaf") in API_LEAVES else None
    kind = hint or _by_pattern(pattern) or "page"
    return _row(pattern, None, kind, "derived", "file-route", _source("tree", path, None))


def _literal(segment: str) -> bool:
    return bool(segment) and not segment.startswith(PARAM_STARTS)


def group_of(pattern: str) -> str:
    head: list[str] = []
    for segment in filter(_literal, pattern.split("/")):
        head.append(segment)
        if segment != "api" and not VERSION.match(segment):
            break
    return capabilities.slug("-".join(head)) if head else "root"


def capture_of(row: dict) -> str | None:
    src = row["source"]
    return src["path"].split("/")[1] if src["origin"] == "script" else None


class Group:
    def __init__(self):
        self.rows: list[dict] = []
        self.candidates: list[str] = []

    def files(self) -> list[str]:
        return sorted({r["source"]["path"] for r in self.rows if r["source"]["origin"] == "tree"})

    def captures(self) -> list[str]:
        return sorted({c for c in map(capture_of, self.rows) if c})

    def record(self, name: str) -> dict:
        kinds = Counter(r["classification"] for r in self.rows)
        return {"group": name, "routes": len(self.rows), "classifications": dict(sorted(kinds.items())),
                "files": self.files(), "captures": self.captures(), "capabilities": self.candidates}


def grouped(rows: list[dict]) -> dict[str, Group]:
    out: dict[str, Group] = defaultdict(Group)
    for row in rows:
        out[group_of(row["pattern"])].rows.append(row)
    return dict(sorted(out.items()))


def _file_groups(groups: dict[str, Group]) -> dict[str, str]:
    counts: dict[str, Counter] = defaultdict(Counter)
    for name, group in groups.items():
        for path in (r["source"]["path"] for r in group.rows if r["source"]["origin"] == "tree"):
            counts[path][name] += 1
    return {path: min(c.items(), key=lambda kv: (-kv[1], kv[0]))[0] for path, c in counts.items()}


def _owners(caps: list[dict]) -> dict[str, str]:
    out: dict[str, str] = {}
    for cap in sorted(caps, key=lambda c: c["capability_id"]):
        for placement in cap.get("placements", []):
            out.setdefault(placement["path"], cap["capability_id"])
    return out


def _by_capability(file_groups: dict[str, str], owners: dict[str, str]) -> dict[str, dict[str, list[str]]]:
    out: dict[str, dict[str, list[str]]] = defaultdict(lambda: defaultdict(list))
    for path in sorted(p for p in file_groups if p in owners):
        out[owners[path]][file_groups[path]].append(path)
    return {cid: dict(sorted(by.items())) for cid, by in sorted(out.items())}


class Ids:
    def __init__(self, taken: set[str]):
        self.taken = set(taken) | capabilities.FOLDER_EXCLUDED_IDS

    def fresh(self, group: str) -> str:
        base = capabilities.slug(f"routes-{group}")
        cid, n = base, 1
        while cid in self.taken:
            n += 1
            cid = f"{base[:capabilities.ID_MAX - len(str(n)) - 1].strip('-')}-{n}"
        self.taken.add(cid)
        return cid


def _head(group: str, count: int) -> dict:
    return {"title": f"Routes {group}", "summary": f"{count} route pattern(s) of the group {group}."}


def _kept_group(by: dict[str, list[str]]) -> str:
    return min(by, key=lambda g: (-len(by[g]), g))


def _part(group: str, files: list[str], groups: dict[str, Group], ids: Ids) -> dict:
    cid = ids.fresh(group)
    groups[group].candidates.append(cid)
    return {"capability_id": cid, "files": files, **_head(group, len(groups[group].rows))}


def _split(cid: str, by: dict[str, list[str]], groups: dict[str, Group], ids: Ids) -> dict | None:
    kept = _kept_group(by)
    groups[kept].candidates.append(cid)
    parts = [_part(g, files, groups, ids) for g, files in by.items() if g != kept]
    return {"op": "split", "capability_id": cid, "parts": parts,
            "reason": f"the files of {cid} hold {len(by)} route groups"} if parts else None


def _target(group: Group, new: set[str]) -> str:
    return next((c for c in group.candidates if c not in new), group.candidates[0])


def _merge(name: str, group: Group, new: set[str]) -> dict | None:
    target = _target(group, new)
    rest = [c for c in group.candidates if c in new and c != target]
    return {"op": "merge", "capability_id": target, "from": rest,
            "reason": f"the route group {name} spans {len(rest) + 1} capabilities"} if rest else None


def _add(name: str, group: Group, ids: Ids) -> dict:
    cid = ids.fresh(name)
    group.candidates.append(cid)
    return {"op": "add", "capability_id": cid, "kind": "feature", **_head(name, len(group.rows)),
            "captures": group.captures(), "reason": f"the route group {name} is found in stored scripts only"}


def _splits(groups: dict[str, Group], caps: list[dict], ids: Ids) -> list[dict]:
    by_cap = _by_capability(_file_groups(groups), _owners(caps))
    return [e for e in (_split(cid, by, groups, ids) for cid, by in by_cap.items()) if e]


def _merges(groups: dict[str, Group], new: set[str]) -> list[dict]:
    return [e for e in (_merge(n, g, new) for n, g in groups.items() if g.candidates) if e]


def _adds(groups: dict[str, Group], ids: Ids) -> list[dict]:
    return [_add(n, g, ids) for n, g in groups.items() if not g.files() and g.captures()]


def propose(groups: dict[str, Group], caps: list[dict]) -> list[dict]:
    existing = {c["capability_id"] for c in caps}
    ids = Ids(existing)
    splits = _splits(groups, caps, ids)
    merges = _merges(groups, ids.taken - existing - capabilities.FOLDER_EXCLUDED_IDS)
    return splits + merges + _adds(groups, ids)
