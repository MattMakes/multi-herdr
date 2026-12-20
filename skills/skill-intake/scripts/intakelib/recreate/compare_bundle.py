from __future__ import annotations

import posixpath
import re
from collections import defaultdict
from typing import NamedTuple

WEB_EXTENSIONS = (".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts", ".vue", ".svelte")
SHINGLE = 4
MIN_TOKENS = 16
MIN_SHINGLES = 4
WIDE = 32
SHIPPED_AT = 0.5
PARTIAL_AT = 0.2
NOTE = "evidence counts of the tree against the shipped originals; this is not a claim of the revision"
TOKEN = re.compile(r"//[^\n]*|/\*(?:[^*]|\*(?!/))*(?:\*/|\Z)"
                   r"|\"((?:[^\"\\\n]|\\.)*)\"|'((?:[^'\\\n]|\\.)*)'|`((?:[^`\\]|\\.)*)(?:`|\Z)"
                   r"|([A-Za-z_$][\w$]{2,})", re.S)
SCHEME = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*://[^/]*")
KEYWORDS = frozenset((
    "var", "let", "const", "function", "return", "if", "else", "for", "while", "new", "this", "true", "false",
    "null", "undefined", "typeof", "instanceof", "class", "extends", "import", "export", "from", "default",
    "async", "await", "try", "catch", "finally", "throw", "switch", "case", "break", "continue", "delete",
    "void", "yield", "static", "super", "with", "interface", "type", "enum", "public", "private", "protected",
    "readonly", "implements", "declare", "namespace", "module"))
LINKED = {"digest": ("shipped", "exact"), "name": ("changed", None)}
TOO_SHORT = f"fewer than {MIN_TOKENS} tokens to compare"


def _token(m: re.Match) -> str | None:
    text = m.group(1) or m.group(2) or m.group(3)
    if text:
        return "s:" + text
    word = m.group(4)
    return word if word and word not in KEYWORDS else None


def tokens(text: str) -> list[str]:
    return [t for t in map(_token, TOKEN.finditer(text)) if t]


def shingles(toks: list[str], vocab: set[str]) -> set[int]:
    kept = [t for t in toks if t in vocab]
    return {hash(tuple(kept[i:i + SHINGLE])) for i in range(len(kept) - SHINGLE + 1)}


def normal_name(name: str) -> str:
    parts = SCHEME.sub("", name).split("/")
    return "/".join(p for p in parts if p not in ("", ".", ".."))


def _depth(a: str, b: str) -> int:
    x, y = a.split("/"), b.split("/")
    n = min(len(x), len(y))
    return n if x[-n:] == y[-n:] else 0


def _best(name: str, by_base: dict[str, list[str]]) -> list[str]:
    norm = normal_name(name)
    scored = [(_depth(norm, p), p) for p in by_base.get(posixpath.basename(norm), [])]
    top = max((d for d, _ in scored), default=0)
    return [p for d, p in scored if d == top and d > 0]


def _by_base(paths: list[str]) -> dict[str, list[str]]:
    found: dict[str, list[str]] = defaultdict(list)
    for path in paths:
        found[posixpath.basename(path)].append(path)
    return found


def _ambiguous(name: str, count: int) -> str:
    return f"{name}: the map name fits {count} source files, so no file is paired by name"


def name_pairs(names: list[str], paths: list[str]) -> tuple[dict[str, str], list[str]]:
    by_base = _by_base(paths)
    best = {name: _best(name, by_base) for name in names}
    pairs = {name: found[0] for name, found in best.items() if len(found) == 1}
    return pairs, [_ambiguous(name, len(found)) for name, found in best.items() if len(found) > 1]


def source_verdict(score: float, count: int) -> tuple[str, str]:
    if score >= SHIPPED_AT:
        return "shipped", "high" if count >= WIDE else "medium"
    if score >= PARTIAL_AT:
        return "shipped", "low"
    return "not-shipped", "medium" if count >= WIDE or count < MIN_SHINGLES else "low"


def shipped_verdict(coverage: float) -> str:
    if coverage >= SHIPPED_AT:
        return "sourced"
    return "partial" if coverage >= PARTIAL_AT else "no-source"


def _containment(own: set[int], other: set[int]) -> float:
    return len(own & other) / len(own) if own else 0.0


class _Side(NamedTuple):
    toks: dict
    marks: dict


def _read_tokens(rows: list[dict]) -> dict:
    return {i: tokens(row["text"]) for i, row in enumerate(rows) if row["text"] is not None}


def _union(sets) -> set:
    return set().union(*sets)


def _sides(sources: list[dict], items: list[dict]) -> tuple[_Side, _Side]:
    src, ship = _read_tokens(sources), _read_tokens(items)
    vocab = _union(map(set, src.values())) & _union(map(set, ship.values()))
    return (_Side(src, {i: shingles(t, vocab) for i, t in src.items()}),
            _Side(ship, {i: shingles(t, vocab) for i, t in ship.items()}))


class _Links(NamedTuple):
    digest: dict
    name: dict
    unknowns: list


def _digests(sources: list[dict]) -> dict:
    found: dict = {}
    for row in sources:
        found.setdefault(row["sha256"], row["path"])
    return found


def _originals(items: list[dict]) -> dict[int, dict]:
    return {i: it for i, it in enumerate(items) if it["kind"] == "original"}


def _name_links(originals: dict[int, dict], digest: dict, paths: list[str]) -> tuple[dict, list]:
    rest = {i: it["name"] for i, it in originals.items() if i not in digest}
    pairs, unknowns = name_pairs(sorted(set(rest.values())), paths)
    return {i: pairs[name] for i, name in rest.items() if name in pairs}, unknowns


def _links(sources: list[dict], items: list[dict]) -> _Links:
    originals, digests = _originals(items), _digests(sources)
    digest = {i: digests[it["sha256"]] for i, it in originals.items() if it["sha256"] in digests}
    name, unknowns = _name_links(originals, digest, [row["path"] for row in sources])
    return _Links(digest, name, unknowns)


def _path_links(links: _Links, items: list[dict]) -> dict[str, tuple[str, str]]:
    found = {path: ("name", items[i]["name"]) for i, path in links.name.items()}
    found.update({path: ("digest", items[i]["name"]) for i, path in links.digest.items()})
    return found


def _item_links(links: _Links) -> dict[int, tuple[str, str]]:
    found = {i: ("name", path) for i, path in links.name.items()}
    found.update({i: ("digest", path) for i, path in links.digest.items()})
    return found


class _Context(NamedTuple):
    links: dict
    side: _Side
    other: set


def _source_base(row: dict) -> dict:
    return {"path": row["path"], "sha256": row["sha256"], "status": "unknown", "method": None, "confidence": None,
            "score": None, "shingles": None, "original": None, "reason": row["reason"]}


def _linked_source(base: dict, hit: tuple[str, str]) -> dict:
    status, confidence = LINKED[hit[0]]
    return {**base, "status": status, "method": hit[0], "confidence": confidence, "original": hit[1],
            "reason": None}


def _scored_source(base: dict, toks: list[str], own: set[int], shipped: set[int]) -> dict:
    if len(toks) < MIN_TOKENS:
        return {**base, "reason": TOO_SHORT}
    score = _containment(own, shipped)
    status, confidence = source_verdict(score, len(own))
    return {**base, "status": status, "method": "shingle", "confidence": confidence, "score": round(score, 4),
            "shingles": len(own)}


def _source_row(i: int, row: dict, ctx: _Context) -> dict:
    base = _source_base(row)
    hit = ctx.links.get(row["path"])
    if hit:
        return _linked_source(base, hit)
    if base["reason"]:
        return base
    return _scored_source(base, ctx.side.toks[i], ctx.side.marks[i], ctx.other)


def _item_base(item: dict) -> dict:
    keys = ("capture_id", "kind", "name", "url", "path", "sha256", "vendor", "reason")
    return {**{k: item[k] for k in keys}, "status": "unknown", "method": None, "coverage": None, "source": None}


def _scored_item(base: dict, toks: list[str], own: set[int], sourced: set[int]) -> dict:
    if len(toks) < MIN_TOKENS:
        return {**base, "reason": TOO_SHORT}
    coverage = _containment(own, sourced)
    return {**base, "status": shipped_verdict(coverage), "method": "shingle", "coverage": round(coverage, 4)}


def _item_row(i: int, item: dict, ctx: _Context) -> dict:
    base = _item_base(item)
    hit = ctx.links.get(i)
    if hit:
        return {**base, "status": "sourced", "method": hit[0], "source": hit[1], "reason": None}
    if base["reason"]:
        return base
    return _scored_item(base, ctx.side.toks[i], ctx.side.marks[i], ctx.other)


def _contexts(items: list[dict], links: _Links, src: _Side, ship: _Side) -> tuple[_Context, _Context]:
    return (_Context(_path_links(links, items), src, _union(ship.marks.values())),
            _Context(_item_links(links), ship, _union(src.marks.values())))


def _rows(sources: list[dict], items: list[dict], links: _Links) -> tuple[list[dict], list[dict]]:
    files, shipped = _contexts(items, links, *_sides(sources, items))
    return ([_source_row(i, row, files) for i, row in enumerate(sources)],
            [_item_row(i, item, shipped) for i, item in enumerate(items)])


def _evidence(items: list[dict], links: _Links) -> dict:
    mapped = len(_originals(items))
    identical, changed = len(links.digest), len(links.name)
    return {"mapped": mapped, "identical": identical, "changed": changed,
            "absent": mapped - identical - changed, "note": NOTE}


def _count(rows: list[dict], status: str) -> int:
    return sum(row["status"] == status for row in rows)


def _summary(files: list[dict], shipped: list[dict]) -> dict:
    return {"compared": len(files), "shipped": _count(files, "shipped"), "changed": _count(files, "changed"),
            "not_shipped": _count(files, "not-shipped"), "unknown": _count(files, "unknown"),
            "shipped_items": len(shipped), "sourced": _count(shipped, "sourced"),
            "partial": _count(shipped, "partial"), "no_source": _count(shipped, "no-source"),
            "shipped_unknown": _count(shipped, "unknown")}


def _reasons(rows: list[dict], key: str) -> list[str]:
    return [f"{row[key] or row['url']}: {row['reason']}" for row in rows if row["reason"]]


def compare(sources: list[dict], items: list[dict]) -> dict:
    links = _links(sources, items)
    files, shipped = _rows(sources, items, links)
    return {"source_files": files, "shipped": shipped, "revision_evidence": _evidence(items, links),
            "summary": _summary(files, shipped),
            "unknowns": _reasons(files, "path") + _reasons(shipped, "name") + links.unknowns}
